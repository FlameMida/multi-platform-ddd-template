//! 存储端口：本地条目缓存 + Outbox 队列。
//! 桌面 / iOS / Android 用 SQLite；Web 用 IndexedDB / OPFS；小程序用 wx.setStorage。

use shared_kernel::ItemId;

use super::PortResult;
#[cfg(feature = "sync")]
use domain::sync::OutboxOp;

/// 本地持久化的条目记录（扁平结构，便于各存储实现映射）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredItem {
    pub id: ItemId,
    pub title: String,
    pub version: u64,
    pub updated_at_ms: u64,
    pub deleted: bool,
}

#[cfg(feature = "sync")]
pub trait StoragePort: Send + Sync {
    fn get_item(&self, id: ItemId) -> PortResult<Option<StoredItem>>;
    /// 列出全部条目（含已删除的墓碑记录，由用例层过滤）。
    fn list_items(&self) -> PortResult<Vec<StoredItem>>;
    fn put_item(&self, item: &StoredItem) -> PortResult<()>;

    /// 追加一条 Outbox 操作。
    fn enqueue_op(&self, op: &OutboxOp) -> PortResult<()>;
    /// 按入队顺序返回全部待同步操作。
    fn list_ops(&self) -> PortResult<Vec<OutboxOp>>;
    /// 覆盖更新一条操作（例如记录尝试次数）。
    fn update_op(&self, op: &OutboxOp) -> PortResult<()>;
    fn remove_op(&self, id: shared_kernel::OpId) -> PortResult<()>;

    /// 分配下一个条目 ID。
    fn next_item_id(&self) -> PortResult<ItemId>;
    /// 分配下一个操作 ID。
    fn next_op_id(&self) -> PortResult<shared_kernel::OpId>;
}
