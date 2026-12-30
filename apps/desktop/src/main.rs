//! 桌面端入口：演示 70% 联网 / 30% 离线流程。
//!
//! 运行：cargo run -p desktop
//! 桌面端直接依赖 app + 适配器，不经过 FFI。骨架阶段注入内存适配器；
//! 接入 rusqlite 后把 MemoryStorage 换成 storage_sqlite::SqliteStorage。

mod ui;

use std::sync::Arc;

use app::use_cases::{CapabilityService, ItemService};
use app::views::CapabilitiesView;
use domain::sync::ConflictStrategy;
use shared_kernel::{ItemId, PlatformKind};
use storage_memory::{ManualClock, MemoryEventSink, MemoryHttp, MemoryStorage};

fn main() {
    println!("五端六边形 DDD 骨架 —— 桌面端演示（GPUI 接入前的终端壳）\n");

    let storage = Arc::new(MemoryStorage::new());
    let clock = Arc::new(ManualClock::new(1_000));
    let http = Arc::new(MemoryHttp::new(clock.clone()));
    let events = Arc::new(MemoryEventSink::new());
    let service = ItemService::new(storage, http.clone(), events.clone(), clock.clone(), ConflictStrategy::LastWriteWins);

    let caps = CapabilityService::new(PlatformKind::Desktop);
    ui::render_capabilities(caps.platform().as_str(), &CapabilitiesView::from(caps.capabilities()));
    let weapp = CapabilityService::new(PlatformKind::WeApp);
    ui::render_capabilities(weapp.platform().as_str(), &CapabilitiesView::from(weapp.capabilities()));
    println!();

    // 70% 联网：创建与更新立即同步
    println!("[1] 在线创建与更新");
    service.create_item("整理架构文档").expect("创建失败");
    clock.advance(10);
    service.update_item(ItemId::new(1), "整理架构文档 v2").expect("更新失败");
    ui::render_items("在线列表", &service.list_items().expect("读取失败"));
    ui::render_status(&service.sync_status().expect("状态失败"));
    println!();

    // 30% 离线：乐观写入 + Outbox
    println!("[2] 断网后继续写入（乐观更新 + Outbox）");
    http.set_online(false);
    clock.advance(100);
    service.update_item(ItemId::new(1), "离线修改的标题").expect("更新失败");
    service.create_item("离线新建的条目").expect("创建失败");
    ui::render_items("离线列表（本地缓存）", &service.list_items().expect("读取失败"));
    ui::render_status(&service.sync_status().expect("状态失败"));
    println!();

    // 网络恢复：重放 Outbox
    println!("[3] 网络恢复，重放 Outbox");
    http.set_online(true);
    clock.advance(100);
    let report = service.flush_outbox().expect("同步失败");
    println!("  同步成功 {} 条，冲突 {} 个，剩余 {} 条", report.applied, report.conflicts, report.remaining);
    ui::render_items("同步后列表", &service.list_items().expect("读取失败"));
    ui::render_status(&service.sync_status().expect("状态失败"));
    println!();

    println!("[4] 领域事件（共 {} 条）", events.events().len());
    for e in events.events() {
        println!("  {e:?}");
    }
}
