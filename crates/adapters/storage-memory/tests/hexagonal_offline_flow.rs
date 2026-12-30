//! 六边形集成测试：用内存适配器验证 70% 联网 / 30% 离线全流程，无需任何真机或模拟器。

use std::sync::Arc;

use app::ports::AppEvent;
use app::use_cases::{CapabilityService, ItemService};
use app::views::CapabilitiesView;
use domain::sync::{ConflictDecision, ConflictStrategy, SyncResult};
use shared_kernel::{ItemId, PlatformKind};
use storage_memory::{ManualClock, MemoryEventSink, MemoryHttp, MemoryStorage};

struct Harness {
    service: ItemService<Arc<MemoryStorage>, Arc<MemoryHttp>, Arc<MemoryEventSink>, Arc<ManualClock>>,
    storage: Arc<MemoryStorage>,
    http: Arc<MemoryHttp>,
    events: Arc<MemoryEventSink>,
    clock: Arc<ManualClock>,
}

fn harness(strategy: ConflictStrategy) -> Harness {
    let storage = Arc::new(MemoryStorage::new());
    let clock = Arc::new(ManualClock::new(1_000));
    let http = Arc::new(MemoryHttp::new(clock.clone()));
    let events = Arc::new(MemoryEventSink::new());
    let service = ItemService::new(storage.clone(), http.clone(), events.clone(), clock.clone(), strategy);
    Harness { service, storage, http, events, clock }
}

#[test]
fn online_create_update_and_read_through() {
    let h = harness(ConflictStrategy::LastWriteWins);

    let created = h.service.create_item("买牛奶").unwrap();
    assert_eq!(created.id, 1);
    assert_eq!(created.version, 1);
    assert!(!created.pending_sync, "联网时创建后应立即同步完成");

    h.clock.advance(10);
    let updated = h.service.update_item(ItemId::new(1), "买牛奶和面包").unwrap();
    assert_eq!(updated.title, "买牛奶和面包");
    assert_eq!(updated.version, 2);
    assert!(!updated.pending_sync);

    // 服务端已收到两次写入
    let remote = h.http.snapshot().unwrap();
    assert_eq!(remote.len(), 1);
    assert_eq!(remote[0].version, 2);
    assert_eq!(remote[0].title, "买牛奶和面包");
    assert!(h.service.pending_ops().unwrap().is_empty());

    // SWR：另一台设备改了服务端，本机读取时先读缓存并在后台刷新
    h.clock.advance(10);
    h.http.remote_write(ItemId::new(1), "来自其他设备").unwrap();
    h.http.remote_write(ItemId::new(99), "其他设备新建").unwrap();
    let list = h.service.list_items().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].title, "来自其他设备");
    assert_eq!(list[0].version, 3);

    let events = h.events.events();
    assert!(events.contains(&AppEvent::ItemSaved { id: ItemId::new(1) }));
    assert!(events.iter().any(|e| matches!(e, AppEvent::ItemsRefreshed { .. })));
    let _ = &h.storage;
}

#[test]
fn validation_errors_do_not_touch_storage() {
    let h = harness(ConflictStrategy::LastWriteWins);
    assert!(h.service.create_item("   ").is_err());
    assert!(h.service.list_cached().unwrap().is_empty());
    assert!(h.service.update_item(ItemId::new(42), "x").is_err());
}

#[test]
fn offline_optimistic_write_then_reconnect_flush() {
    let h = harness(ConflictStrategy::LastWriteWins);

    // 先在线创建一条
    h.service.create_item("初始").unwrap();

    // 断网
    h.http.set_online(false);
    h.clock.advance(100);
    let v = h.service.update_item(ItemId::new(1), "离线修改 1").unwrap();
    assert!(v.pending_sync, "离线写入应标记为待同步");
    assert_eq!(v.title, "离线修改 1", "乐观更新立即对 UI 可见");

    h.clock.advance(100);
    let created = h.service.create_item("离线新建").unwrap();
    assert!(created.pending_sync);

    let status = h.service.sync_status().unwrap();
    assert!(!status.online);
    assert_eq!(status.pending_ops, 2);

    // 离线读取只走缓存
    let cached = h.service.list_items().unwrap();
    assert_eq!(cached.len(), 2);

    // 离线时 flush 只会 Deferred
    let report = h.service.flush_outbox().unwrap();
    assert_eq!(report.results, vec![SyncResult::Deferred { pending: 2 }]);
    assert_eq!(h.http.snapshot().unwrap()[0].title, "初始", "离线期间服务端不变");

    // 恢复网络并重放
    h.http.set_online(true);
    h.clock.advance(100);
    let report = h.service.flush_outbox().unwrap();
    assert_eq!(report.applied, 2);
    assert_eq!(report.conflicts, 0);
    assert_eq!(report.remaining, 0);

    let remote = h.http.snapshot().unwrap();
    assert_eq!(remote.iter().find(|r| r.id == ItemId::new(1)).unwrap().title, "离线修改 1");
    assert_eq!(remote.iter().find(|r| r.id == ItemId::new(2)).unwrap().title, "离线新建");

    let list = h.service.list_cached().unwrap();
    assert!(list.iter().all(|i| !i.pending_sync));
    assert!(h.events.events().iter().any(|e| matches!(e, AppEvent::SyncDeferred { .. })));
}

#[test]
fn offline_multiple_edits_on_same_item_replay_in_order() {
    let h = harness(ConflictStrategy::VersionCheck);
    h.service.create_item("v1").unwrap();
    h.http.set_online(false);
    h.service.update_item(ItemId::new(1), "v2-local").unwrap();
    h.service.update_item(ItemId::new(1), "v3-local").unwrap();
    assert_eq!(h.service.pending_ops().unwrap().len(), 2);

    h.http.set_online(true);
    let report = h.service.flush_outbox().unwrap();
    assert_eq!(report.applied, 2, "同一条目的连续离线修改不应被误判为冲突");
    assert_eq!(report.conflicts, 0);
    assert_eq!(h.http.snapshot().unwrap()[0].title, "v3-local");
}

#[test]
fn offline_delete_syncs() {
    let h = harness(ConflictStrategy::LastWriteWins);
    h.service.create_item("待删除").unwrap();
    h.http.set_online(false);
    h.service.delete_item(ItemId::new(1)).unwrap();
    assert!(h.service.list_cached().unwrap().is_empty());
    h.http.set_online(true);
    h.service.flush_outbox().unwrap();
    assert!(h.http.snapshot().unwrap()[0].deleted);
}

#[test]
fn lww_accepts_newer_remote() {
    let h = harness(ConflictStrategy::LastWriteWins);
    h.service.create_item("base").unwrap();

    h.http.set_online(false);
    h.clock.advance(10);
    h.service.update_item(ItemId::new(1), "本地较早修改").unwrap();

    // 其他设备更晚写入服务端
    h.clock.advance(100);
    h.http.remote_write(ItemId::new(1), "远端较晚修改").unwrap();

    h.http.set_online(true);
    let report = h.service.flush_outbox().unwrap();
    assert_eq!(report.conflicts, 1);
    assert!(matches!(
        report.results[0],
        SyncResult::Conflict { decision: ConflictDecision::AcceptRemote, .. }
    ));
    let list = h.service.list_cached().unwrap();
    assert_eq!(list[0].title, "远端较晚修改");
    assert!(!list[0].pending_sync);
    assert!(h.events.events().contains(&AppEvent::ConflictResolved { id: ItemId::new(1), kept_local: false }));
}

#[test]
fn lww_keeps_newer_local() {
    let h = harness(ConflictStrategy::LastWriteWins);
    h.service.create_item("base").unwrap();

    h.http.set_online(false);
    h.clock.advance(10);
    h.http.remote_write(ItemId::new(1), "远端较早修改").unwrap();
    h.clock.advance(100);
    h.service.update_item(ItemId::new(1), "本地较晚修改").unwrap();

    h.http.set_online(true);
    let report = h.service.flush_outbox().unwrap();
    assert!(matches!(
        report.results[0],
        SyncResult::Conflict { decision: ConflictDecision::KeepLocal, .. }
    ));
    assert_eq!(h.http.snapshot().unwrap()[0].title, "本地较晚修改");
    assert_eq!(h.service.list_cached().unwrap()[0].title, "本地较晚修改");
    assert!(h.service.pending_ops().unwrap().is_empty());
}

#[test]
fn version_check_asks_user_and_resolves_manually() {
    let h = harness(ConflictStrategy::VersionCheck);
    h.service.create_item("base").unwrap();

    h.http.set_online(false);
    h.clock.advance(10);
    h.service.update_item(ItemId::new(1), "本地修改").unwrap();
    h.clock.advance(10);
    h.http.remote_write(ItemId::new(1), "远端修改").unwrap();

    h.http.set_online(true);
    let report = h.service.flush_outbox().unwrap();
    assert!(matches!(
        report.results[0],
        SyncResult::Conflict { decision: ConflictDecision::AskUser, base_version: 1, remote_version: 2, .. }
    ));
    assert_eq!(report.remaining, 1, "等待用户裁决期间操作保留在队列");
    let status = h.service.sync_status().unwrap();
    assert_eq!(status.conflicts, 1);
    assert!(h.events.events().contains(&AppEvent::ConflictDetected { id: ItemId::new(1), remote_version: 2 }));

    // 再次 flush 不会重复上报或覆盖
    let again = h.service.flush_outbox().unwrap();
    assert_eq!(again.applied, 0);
    assert_eq!(h.service.list_cached().unwrap()[0].title, "本地修改");

    // 用户选择保留本地
    let done = h.service.resolve_conflict_manually(ItemId::new(1), true).unwrap();
    assert_eq!(done.remaining, 0);
    assert_eq!(h.http.snapshot().unwrap()[0].title, "本地修改");
    assert_eq!(h.service.sync_status().unwrap().conflicts, 0);
}

#[test]
fn version_check_user_accepts_remote() {
    let h = harness(ConflictStrategy::VersionCheck);
    h.service.create_item("base").unwrap();
    h.http.set_online(false);
    h.service.update_item(ItemId::new(1), "本地修改").unwrap();
    h.http.remote_write(ItemId::new(1), "远端修改").unwrap();
    h.http.set_online(true);
    h.service.flush_outbox().unwrap();

    h.service.resolve_conflict_manually(ItemId::new(1), false).unwrap();
    assert_eq!(h.service.list_cached().unwrap()[0].title, "远端修改");
    assert!(h.service.pending_ops().unwrap().is_empty());
    assert!(h.service.resolve_conflict_manually(ItemId::new(1), false).is_err());
}

#[test]
fn weapp_capabilities_hide_restricted_features() {
    let weapp = CapabilityService::new(PlatformKind::WeApp);
    let view = CapabilitiesView::from(weapp.capabilities());
    assert_eq!(
        view,
        CapabilitiesView { local_file_export: false, background_sync: false, offline_full_db: false, native_push: false }
    );

    for platform in [PlatformKind::Desktop, PlatformKind::Ios, PlatformKind::Android] {
        let svc = CapabilityService::new(platform);
        assert!(svc.can_export_local_file());
        assert!(svc.has_offline_full_db());
    }
    assert_eq!(PlatformKind::WeApp.as_str(), "weapp");
}
