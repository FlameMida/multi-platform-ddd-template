//! 内存适配器：实现全部出站端口。
//!
//! - MemoryStorage：StoragePort
//! - MemoryHttp：HttpPort，可用 set_online(bool) 模拟断网 / 恢复，并可模拟“其他设备”写入
//! - MemoryEventSink：EventSink，收集事件供断言
//! - ManualClock：ClockPort，可手动推进时间

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use app::ports::{
    AppEvent, ClockPort, EventSink, HttpPort, PortError, PortResult, PushOutcome, RemoteItem, StoragePort,
    StoredItem,
};
use domain::sync::{OpKind, OutboxOp};
use shared_kernel::{ItemId, OpId, Timestamp};

fn poisoned() -> PortError {
    PortError::Backend("内存适配器锁中毒".into())
}

/// 内存存储。
#[derive(Debug, Default)]
pub struct MemoryStorage {
    items: Mutex<Vec<StoredItem>>,
    ops: Mutex<Vec<OutboxOp>>,
    next_item: AtomicU64,
    next_op: AtomicU64,
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(Vec::new()),
            ops: Mutex::new(Vec::new()),
            next_item: AtomicU64::new(1),
            next_op: AtomicU64::new(1),
        }
    }
}

impl StoragePort for MemoryStorage {
    fn get_item(&self, id: ItemId) -> PortResult<Option<StoredItem>> {
        Ok(self.items.lock().map_err(|_| poisoned())?.iter().find(|i| i.id == id).cloned())
    }

    fn list_items(&self) -> PortResult<Vec<StoredItem>> {
        Ok(self.items.lock().map_err(|_| poisoned())?.clone())
    }

    fn put_item(&self, item: &StoredItem) -> PortResult<()> {
        let mut items = self.items.lock().map_err(|_| poisoned())?;
        match items.iter_mut().find(|i| i.id == item.id) {
            Some(slot) => *slot = item.clone(),
            None => items.push(item.clone()),
        }
        self.next_item.fetch_max(item.id.get() + 1, Ordering::SeqCst);
        Ok(())
    }

    fn enqueue_op(&self, op: &OutboxOp) -> PortResult<()> {
        self.ops.lock().map_err(|_| poisoned())?.push(op.clone());
        Ok(())
    }

    fn list_ops(&self) -> PortResult<Vec<OutboxOp>> {
        Ok(self.ops.lock().map_err(|_| poisoned())?.clone())
    }

    fn update_op(&self, op: &OutboxOp) -> PortResult<()> {
        let mut ops = self.ops.lock().map_err(|_| poisoned())?;
        if let Some(slot) = ops.iter_mut().find(|o| o.id == op.id) {
            *slot = op.clone();
        }
        Ok(())
    }

    fn remove_op(&self, id: OpId) -> PortResult<()> {
        self.ops.lock().map_err(|_| poisoned())?.retain(|o| o.id != id);
        Ok(())
    }

    fn next_item_id(&self) -> PortResult<ItemId> {
        Ok(ItemId::new(self.next_item.fetch_add(1, Ordering::SeqCst)))
    }

    fn next_op_id(&self) -> PortResult<OpId> {
        Ok(OpId::new(self.next_op.fetch_add(1, Ordering::SeqCst)))
    }
}

/// 内存版“服务端”。
#[derive(Debug)]
pub struct MemoryHttp {
    online: AtomicBool,
    items: Mutex<Vec<RemoteItem>>,
    clock: Arc<ManualClock>,
}

impl MemoryHttp {
    pub fn new(clock: Arc<ManualClock>) -> Self {
        Self { online: AtomicBool::new(true), items: Mutex::new(Vec::new()), clock }
    }

    /// 切换联网状态：false 模拟断网，true 模拟恢复。
    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::SeqCst);
    }

    /// 模拟“其他设备”在服务端写入：版本号 +1，更新时间取当前时钟。
    pub fn remote_write(&self, id: ItemId, title: &str) -> PortResult<u64> {
        let mut items = self.items.lock().map_err(|_| poisoned())?;
        let now = self.clock.now();
        match items.iter_mut().find(|i| i.id == id) {
            Some(slot) => {
                slot.title = title.to_string();
                slot.version += 1;
                slot.updated_at = now;
                slot.deleted = false;
                Ok(slot.version)
            }
            None => {
                items.push(RemoteItem { id, title: title.to_string(), version: 1, updated_at: now, deleted: false });
                Ok(1)
            }
        }
    }

    /// 服务端当前全部条目（含墓碑）。
    pub fn snapshot(&self) -> PortResult<Vec<RemoteItem>> {
        Ok(self.items.lock().map_err(|_| poisoned())?.clone())
    }
}

impl HttpPort for MemoryHttp {
    fn is_online(&self) -> bool {
        self.online.load(Ordering::SeqCst)
    }

    fn fetch_items(&self) -> PortResult<Vec<RemoteItem>> {
        if !self.is_online() {
            return Err(PortError::Offline);
        }
        self.snapshot()
    }

    fn push_op(&self, op: &OutboxOp, force: bool) -> PortResult<PushOutcome> {
        if !self.is_online() {
            return Err(PortError::Offline);
        }
        let mut items = self.items.lock().map_err(|_| poisoned())?;
        let now = self.clock.now();
        let existing = items.iter().position(|i| i.id == op.item_id);
        if let Some(idx) = existing {
            let remote = &items[idx];
            if !force && remote.version > op.base_version {
                return Ok(PushOutcome::Conflict { remote: remote.clone() });
            }
            let slot = &mut items[idx];
            match &op.kind {
                OpKind::Upsert { title } => {
                    slot.title = title.clone();
                    slot.deleted = false;
                }
                OpKind::Delete => slot.deleted = true,
            }
            slot.version += 1;
            slot.updated_at = now;
            Ok(PushOutcome::Accepted { version: slot.version, updated_at: now })
        } else {
            let (title, deleted) = match &op.kind {
                OpKind::Upsert { title } => (title.clone(), false),
                OpKind::Delete => (String::new(), true),
            };
            items.push(RemoteItem { id: op.item_id, title, version: 1, updated_at: now, deleted });
            Ok(PushOutcome::Accepted { version: 1, updated_at: now })
        }
    }
}

/// 事件收集器。
#[derive(Debug, Default)]
pub struct MemoryEventSink {
    events: Mutex<Vec<AppEvent>>,
}

impl MemoryEventSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> Vec<AppEvent> {
        self.events.lock().map(|e| e.clone()).unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut e) = self.events.lock() {
            e.clear();
        }
    }
}

impl EventSink for MemoryEventSink {
    fn emit(&self, event: AppEvent) {
        if let Ok(mut e) = self.events.lock() {
            e.push(event);
        }
    }
}

/// 可手动推进的时钟。
#[derive(Debug)]
pub struct ManualClock {
    now_ms: AtomicU64,
}

impl ManualClock {
    pub fn new(start_ms: u64) -> Self {
        Self { now_ms: AtomicU64::new(start_ms) }
    }

    pub fn advance(&self, ms: u64) {
        self.now_ms.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Default for ManualClock {
    fn default() -> Self {
        Self::new(1_000)
    }
}

impl ClockPort for ManualClock {
    fn now(&self) -> Timestamp {
        Timestamp::from_millis(self.now_ms.load(Ordering::SeqCst))
    }
}
