//! 端口的 Arc 转发实现。

use std::sync::Arc;

use shared_kernel::{ItemId, OpId, Timestamp};

use super::{AppEvent, ClockPort, EventSink, PortResult};
#[cfg(feature = "sync")]
use super::{HttpPort, PushOutcome, RemoteItem, StoragePort, StoredItem};
#[cfg(feature = "sync")]
use domain::sync::OutboxOp;

// 让 Arc<T> 也能直接作为端口注入，便于测试与多处共享同一个适配器实例。
// （放在 app crate 内，满足孤儿规则：trait 定义在本 crate。）
#[cfg(feature = "sync")]
impl<T: StoragePort + ?Sized> StoragePort for Arc<T> {
    fn get_item(&self, id: ItemId) -> PortResult<Option<StoredItem>> {
        (**self).get_item(id)
    }
    fn list_items(&self) -> PortResult<Vec<StoredItem>> {
        (**self).list_items()
    }
    fn put_item(&self, item: &StoredItem) -> PortResult<()> {
        (**self).put_item(item)
    }
    fn enqueue_op(&self, op: &OutboxOp) -> PortResult<()> {
        (**self).enqueue_op(op)
    }
    fn list_ops(&self) -> PortResult<Vec<OutboxOp>> {
        (**self).list_ops()
    }
    fn update_op(&self, op: &OutboxOp) -> PortResult<()> {
        (**self).update_op(op)
    }
    fn remove_op(&self, id: OpId) -> PortResult<()> {
        (**self).remove_op(id)
    }
    fn next_item_id(&self) -> PortResult<ItemId> {
        (**self).next_item_id()
    }
    fn next_op_id(&self) -> PortResult<OpId> {
        (**self).next_op_id()
    }
}

#[cfg(feature = "sync")]
impl<T: HttpPort + ?Sized> HttpPort for Arc<T> {
    fn is_online(&self) -> bool {
        (**self).is_online()
    }
    fn fetch_items(&self) -> PortResult<Vec<RemoteItem>> {
        (**self).fetch_items()
    }
    fn push_op(&self, op: &OutboxOp, force: bool) -> PortResult<PushOutcome> {
        (**self).push_op(op, force)
    }
}

impl<T: EventSink + ?Sized> EventSink for Arc<T> {
    fn emit(&self, event: AppEvent) {
        (**self).emit(event)
    }
}

impl<T: ClockPort + ?Sized> ClockPort for Arc<T> {
    fn now(&self) -> Timestamp {
        (**self).now()
    }
}
