//! 事件出口端口：把应用事件推送给 UI。
//! GPUI 直推信号；Swift 走 AsyncStream；Kotlin 走 StateFlow；Web / 小程序走回调。

use shared_kernel::ItemId;

/// 应用层对外发布的事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppEvent {
    /// 条目已在本地乐观写入。
    ItemSaved { id: ItemId },
    /// 条目已在本地删除。
    ItemDeleted { id: ItemId },
    /// 从服务端刷新了列表。
    ItemsRefreshed { count: usize },
    /// 一条 Outbox 操作已同步成功。
    OpSynced { id: ItemId },
    /// 检测到冲突，需要 UI 提示或交由用户裁决。
    ConflictDetected { id: ItemId, remote_version: u64 },
    /// 冲突已按策略自动解决。
    ConflictResolved { id: ItemId, kept_local: bool },
    /// 同步因离线而暂停。
    SyncDeferred { pending: usize },
}

/// 事件接收端。实现方必须是线程安全的。
pub trait EventSink: Send + Sync {
    fn emit(&self, event: AppEvent);
}
