//! 条目用例：实现 70% 联网 / 30% 离线的读写流程。
//!
//! - 读（SWR）：先返回本地缓存，联网时再从 HttpPort 拉取最新数据并回写本地。
//! - 写：乐观更新本地 StoragePort + 写入 Outbox；联网则立即尝试同步，离线则留在队列。
//! - flush_outbox：网络恢复后按顺序重放，按 ConflictStrategy 处理版本冲突。

use std::collections::HashSet;
use std::sync::Mutex;

use domain::items::{Item, ItemTitle};
use domain::sync::{
    is_conflict, resolve_conflict, ConflictDecision, ConflictStrategy, OpKind, OutboxOp, OutboxQueue,
    SyncResult,
};
use shared_kernel::{ItemId, OpId, Timestamp};

use crate::ports::{AppEvent, ClockPort, EventSink, HttpPort, PortError, PortResult, PushOutcome, StoragePort, StoredItem};
use crate::views::{ItemView, SyncStatusView};

/// 一次 flush_outbox 的汇总报告。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlushReport {
    pub results: Vec<SyncResult>,
    pub applied: usize,
    pub conflicts: usize,
    pub remaining: usize,
}

pub struct ItemService<S, H, E, C> {
    storage: S,
    http: H,
    events: E,
    clock: C,
    strategy: ConflictStrategy,
    /// 等待用户裁决的条目（VersionCheck 策略下产生）。
    awaiting_user: Mutex<HashSet<ItemId>>,
}

impl<S, H, E, C> ItemService<S, H, E, C>
where
    S: StoragePort,
    H: HttpPort,
    E: EventSink,
    C: ClockPort,
{
    pub fn new(storage: S, http: H, events: E, clock: C, strategy: ConflictStrategy) -> Self {
        Self { storage, http, events, clock, strategy, awaiting_user: Mutex::new(HashSet::new()) }
    }

    pub fn strategy(&self) -> ConflictStrategy {
        self.strategy
    }

    // ---------- 读 ----------

    /// 只读本地缓存（秒开）。
    pub fn list_cached(&self) -> PortResult<Vec<ItemView>> {
        let pending = self.load_queue()?;
        let mut items = self.storage.list_items()?;
        items.retain(|i| !i.deleted);
        items.sort_by_key(|i| i.id);
        Ok(items.iter().map(|i| to_view(i, pending.has_pending_for(i.id))).collect())
    }

    /// SWR 读取：先拿本地缓存；联网时静默拉取服务端并回写，再返回最新本地视图。
    /// 服务端拉取失败不会让读取失败，直接退回缓存。
    pub fn list_items(&self) -> PortResult<Vec<ItemView>> {
        if self.http.is_online() {
            let _ = self.refresh_from_remote();
        }
        self.list_cached()
    }

    /// 从服务端拉取并合并到本地。存在未同步本地修改的条目不会被覆盖。
    pub fn refresh_from_remote(&self) -> PortResult<usize> {
        if !self.http.is_online() {
            return Err(PortError::Offline);
        }
        let remote = self.http.fetch_items()?;
        let pending = self.load_queue()?;
        let mut merged = 0;
        for r in remote {
            if pending.has_pending_for(r.id) {
                continue;
            }
            let local = self.storage.get_item(r.id)?;
            let should_write = match &local {
                Some(l) => r.version > l.version,
                None => true,
            };
            if should_write {
                self.storage.put_item(&StoredItem {
                    id: r.id,
                    title: r.title,
                    version: r.version,
                    updated_at_ms: r.updated_at.as_millis(),
                    deleted: r.deleted,
                })?;
                merged += 1;
            }
        }
        self.events.emit(AppEvent::ItemsRefreshed { count: merged });
        Ok(merged)
    }

    // ---------- 写 ----------

    /// 新建条目：乐观写本地 + 入 Outbox + 联网时立即同步。
    pub fn create_item(&self, title: &str) -> PortResult<ItemView> {
        let title = ItemTitle::parse(title).map_err(|e| PortError::Validation(e.to_string()))?;
        let now = self.clock.now();
        let id = self.storage.next_item_id()?;
        let (item, _event) = Item::create(id, title, now);
        let stored = from_aggregate(&item);
        self.storage.put_item(&stored)?;
        self.enqueue(id, OpKind::Upsert { title: stored.title.clone() }, 0, now)?;
        self.events.emit(AppEvent::ItemSaved { id });
        self.sync_if_online()?;
        self.view_of(id)
    }

    /// 更新标题：乐观写本地 + 入 Outbox + 联网时立即同步。
    pub fn update_item(&self, id: ItemId, title: &str) -> PortResult<ItemView> {
        let title = ItemTitle::parse(title).map_err(|e| PortError::Validation(e.to_string()))?;
        let now = self.clock.now();
        let stored = self
            .storage
            .get_item(id)?
            .ok_or_else(|| PortError::NotFound(format!("item {id}")))?;
        let mut item = to_aggregate(&stored)?;
        let base_version = self.base_version_for(id, stored.version)?;
        item.rename(title, now).map_err(|e| PortError::Validation(e.to_string()))?;
        let stored = from_aggregate(&item);
        self.storage.put_item(&stored)?;
        self.enqueue(id, OpKind::Upsert { title: stored.title.clone() }, base_version, now)?;
        self.events.emit(AppEvent::ItemSaved { id });
        self.sync_if_online()?;
        self.view_of(id)
    }

    /// 删除条目：本地软删除 + 入 Outbox + 联网时立即同步。
    pub fn delete_item(&self, id: ItemId) -> PortResult<()> {
        let now = self.clock.now();
        let stored = self
            .storage
            .get_item(id)?
            .ok_or_else(|| PortError::NotFound(format!("item {id}")))?;
        let mut item = to_aggregate(&stored)?;
        let base_version = self.base_version_for(id, stored.version)?;
        item.mark_deleted(now).map_err(|e| PortError::Validation(e.to_string()))?;
        self.storage.put_item(&from_aggregate(&item))?;
        self.enqueue(id, OpKind::Delete, base_version, now)?;
        self.events.emit(AppEvent::ItemDeleted { id });
        self.sync_if_online()
    }

    // ---------- 同步 ----------

    fn sync_if_online(&self) -> PortResult<()> {
        if self.http.is_online() {
            self.flush_outbox()?;
        } else {
            let pending = self.storage.list_ops()?.len();
            self.events.emit(AppEvent::SyncDeferred { pending });
        }
        Ok(())
    }

    /// 按入队顺序重放 Outbox。离线时直接返回 Deferred；网络错误时停止并保留剩余操作。
    pub fn flush_outbox(&self) -> PortResult<FlushReport> {
        let mut report = FlushReport::default();
        if !self.http.is_online() {
            let pending = self.storage.list_ops()?.len();
            self.events.emit(AppEvent::SyncDeferred { pending });
            report.results.push(SyncResult::Deferred { pending });
            report.remaining = pending;
            return Ok(report);
        }

        let queue = self.load_queue()?;
        let awaiting = self.awaiting_user.lock().map_err(|_| PortError::Backend("锁中毒".into()))?.clone();
        // 同一条目若前面的操作在等待用户裁决，后续操作也必须等待，保持顺序。
        let mut blocked: HashSet<ItemId> = awaiting;

        for queued in queue.pending() {
            // 重新读取：前一条操作成功后可能已推进了本条的 base_version。
            let Some(fresh) = self.storage.list_ops()?.into_iter().find(|o| o.id == queued.id) else {
                continue;
            };
            let op = &fresh;
            if blocked.contains(&op.item_id) {
                continue;
            }
            match self.http.push_op(op, false) {
                Ok(PushOutcome::Accepted { version, updated_at }) => {
                    self.storage.remove_op(op.id)?;
                    self.rebase_following(op.item_id, op.id, version)?;
                    self.confirm_local(op, version, updated_at)?;
                    self.events.emit(AppEvent::OpSynced { id: op.item_id });
                    report.applied += 1;
                    report.results.push(SyncResult::Applied { item_id: op.item_id, new_version: version });
                }
                Ok(PushOutcome::Conflict { remote }) => {
                    let decision = resolve_conflict(self.strategy, op.created_at, remote.updated_at);
                    report.results.push(SyncResult::Conflict {
                        item_id: op.item_id,
                        base_version: op.base_version,
                        remote_version: remote.version,
                        decision,
                    });
                    match decision {
                        ConflictDecision::KeepLocal => {
                            match self.http.push_op(op, true)? {
                                PushOutcome::Accepted { version, updated_at } => {
                                    self.storage.remove_op(op.id)?;
                                    self.rebase_following(op.item_id, op.id, version)?;
                                    self.confirm_local(op, version, updated_at)?;
                                    self.events.emit(AppEvent::ConflictResolved { id: op.item_id, kept_local: true });
                                    report.applied += 1;
                                }
                                PushOutcome::Conflict { .. } => {
                                    return Err(PortError::Conflict(format!("强制覆盖仍冲突：item {}", op.item_id)));
                                }
                            }
                        }
                        ConflictDecision::AcceptRemote => {
                            self.drop_ops_for(op.item_id)?;
                            self.storage.put_item(&StoredItem {
                                id: remote.id,
                                title: remote.title.clone(),
                                version: remote.version,
                                updated_at_ms: remote.updated_at.as_millis(),
                                deleted: remote.deleted,
                            })?;
                            self.events.emit(AppEvent::ConflictResolved { id: op.item_id, kept_local: false });
                            report.conflicts += 1;
                            blocked.insert(op.item_id);
                        }
                        ConflictDecision::AskUser => {
                            self.awaiting_user
                                .lock()
                                .map_err(|_| PortError::Backend("锁中毒".into()))?
                                .insert(op.item_id);
                            self.events.emit(AppEvent::ConflictDetected { id: op.item_id, remote_version: remote.version });
                            report.conflicts += 1;
                            blocked.insert(op.item_id);
                        }
                    }
                }
                Err(PortError::Offline) => {
                    self.storage.update_op(&OutboxOp { attempts: op.attempts + 1, ..op.clone() })?;
                    break;
                }
                Err(e) => {
                    self.storage.update_op(&OutboxOp { attempts: op.attempts + 1, ..op.clone() })?;
                    return Err(e);
                }
            }
        }

        report.remaining = self.storage.list_ops()?.len();
        Ok(report)
    }

    /// 用户裁决 VersionCheck 冲突。keep_local = true 表示以本地覆盖服务端。
    pub fn resolve_conflict_manually(&self, id: ItemId, keep_local: bool) -> PortResult<FlushReport> {
        {
            let mut set = self.awaiting_user.lock().map_err(|_| PortError::Backend("锁中毒".into()))?;
            if !set.remove(&id) {
                return Err(PortError::NotFound(format!("item {id} 没有待裁决冲突")));
            }
        }
        let ops: Vec<OutboxOp> = self.storage.list_ops()?.into_iter().filter(|o| o.item_id == id).collect();
        if keep_local {
            if let Some(first) = ops.first() {
                match self.http.push_op(first, true)? {
                    PushOutcome::Accepted { version, updated_at } => {
                        self.storage.remove_op(first.id)?;
                        self.rebase_following(id, first.id, version)?;
                        self.confirm_local(first, version, updated_at)?;
                    }
                    PushOutcome::Conflict { .. } => {
                        return Err(PortError::Conflict(format!("强制覆盖仍冲突：item {id}")));
                    }
                }
            }
        } else {
            // 接受服务端：丢弃该条目的全部本地待同步操作，并拉取服务端版本覆盖本地。
            self.drop_ops_for(id)?;
            let remote = self.http.fetch_items()?.into_iter().find(|r| r.id == id);
            if let Some(r) = remote {
                self.storage.put_item(&StoredItem {
                    id: r.id,
                    title: r.title,
                    version: r.version,
                    updated_at_ms: r.updated_at.as_millis(),
                    deleted: r.deleted,
                })?;
            }
        }
        self.events.emit(AppEvent::ConflictResolved { id, kept_local: keep_local });
        self.flush_outbox()
    }

    pub fn sync_status(&self) -> PortResult<SyncStatusView> {
        let conflicts = self.awaiting_user.lock().map_err(|_| PortError::Backend("锁中毒".into()))?.len();
        Ok(SyncStatusView {
            online: self.http.is_online(),
            pending_ops: self.storage.list_ops()?.len(),
            conflicts,
        })
    }

    pub fn pending_ops(&self) -> PortResult<Vec<OutboxOp>> {
        self.storage.list_ops()
    }

    // ---------- 内部辅助 ----------

    fn load_queue(&self) -> PortResult<OutboxQueue> {
        Ok(OutboxQueue::from_ops(self.storage.list_ops()?))
    }

    fn enqueue(&self, item_id: ItemId, kind: OpKind, base_version: u64, now: Timestamp) -> PortResult<OpId> {
        let op_id = self.storage.next_op_id()?;
        self.storage.enqueue_op(&OutboxOp::new(op_id, item_id, kind, base_version, now))?;
        Ok(op_id)
    }

    /// 若该条目已有待同步操作，沿用最早操作的 base_version（服务端尚未看到本地的中间版本）。
    fn base_version_for(&self, id: ItemId, current_version: u64) -> PortResult<u64> {
        let ops = self.storage.list_ops()?;
        Ok(ops.iter().find(|o| o.item_id == id).map(|o| o.base_version).unwrap_or(current_version))
    }

    /// 前一条操作同步成功后，把同条目后续操作的 base_version 推进到服务端新版本。
    fn rebase_following(&self, item_id: ItemId, synced: OpId, new_version: u64) -> PortResult<()> {
        for op in self.storage.list_ops()? {
            if op.item_id == item_id && op.id != synced {
                self.storage.update_op(&OutboxOp { base_version: new_version, ..op })?;
            }
        }
        Ok(())
    }

    /// 同步成功后，如果该条目没有后续待同步操作，则用服务端版本号更新本地记录。
    fn confirm_local(&self, op: &OutboxOp, version: u64, _updated_at: Timestamp) -> PortResult<()> {
        let still_pending = self.storage.list_ops()?.iter().any(|o| o.item_id == op.item_id);
        if still_pending {
            return Ok(());
        }
        if let Some(local) = self.storage.get_item(op.item_id)? {
            self.storage.put_item(&StoredItem { version, ..local })?;
        }
        Ok(())
    }

    fn drop_ops_for(&self, id: ItemId) -> PortResult<()> {
        for op in self.storage.list_ops()? {
            if op.item_id == id {
                self.storage.remove_op(op.id)?;
            }
        }
        Ok(())
    }

    fn view_of(&self, id: ItemId) -> PortResult<ItemView> {
        let stored = self
            .storage
            .get_item(id)?
            .ok_or_else(|| PortError::NotFound(format!("item {id}")))?;
        let pending = self.storage.list_ops()?.iter().any(|o| o.item_id == id);
        Ok(to_view(&stored, pending))
    }
}

fn to_view(s: &StoredItem, pending_sync: bool) -> ItemView {
    ItemView {
        id: s.id.get(),
        title: s.title.clone(),
        version: s.version,
        updated_at_ms: s.updated_at_ms,
        pending_sync,
    }
}

fn from_aggregate(item: &Item) -> StoredItem {
    StoredItem {
        id: item.id(),
        title: item.title().as_str().to_string(),
        version: item.version(),
        updated_at_ms: item.updated_at().as_millis(),
        deleted: item.is_deleted(),
    }
}

fn to_aggregate(s: &StoredItem) -> PortResult<Item> {
    let title = ItemTitle::parse(&s.title).map_err(|e| PortError::Backend(e.to_string()))?;
    Ok(Item::restore(s.id, title, s.version, Timestamp::from_millis(s.updated_at_ms), s.deleted))
}

/// 供冲突检测逻辑复用的辅助判断（暴露给绑定层做诊断）。
pub fn would_conflict(base_version: u64, remote_version: u64) -> bool {
    is_conflict(base_version, remote_version)
}
