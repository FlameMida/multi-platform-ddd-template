//! HTTP 端口：与服务端同步条目。
//! 桌面 / Android 可用 Rust 客户端；iOS 建议回调 URLSession；Web 用 fetch；小程序用 wx.request。

use shared_kernel::{ItemId, Timestamp};

use super::PortResult;
#[cfg(feature = "sync")]
use domain::sync::OutboxOp;

/// 服务端条目快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteItem {
    pub id: ItemId,
    pub title: String,
    pub version: u64,
    pub updated_at: Timestamp,
    pub deleted: bool,
}

/// 推送一条 Outbox 操作的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushOutcome {
    /// 服务端接受，返回新版本号与服务端时间。
    Accepted { version: u64, updated_at: Timestamp },
    /// 服务端版本比本地基于的版本更新，发生冲突。
    Conflict { remote: RemoteItem },
}

#[cfg(feature = "sync")]
pub trait HttpPort: Send + Sync {
    /// 当前是否联网。
    fn is_online(&self) -> bool;

    /// 拉取服务端全部条目（真实项目中可改为增量拉取）。
    fn fetch_items(&self) -> PortResult<Vec<RemoteItem>>;

    /// 推送一条操作。force = true 表示冲突裁决后强制以本地覆盖服务端。
    fn push_op(&self, op: &OutboxOp, force: bool) -> PortResult<PushOutcome>;
}
