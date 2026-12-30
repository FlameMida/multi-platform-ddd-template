//! 六边形端口定义。出站适配器实现这些 trait，应用层只依赖 trait。

mod clock;
mod events;
mod http;
mod shared;
mod storage;

pub use clock::ClockPort;
pub use events::{AppEvent, EventSink};
#[cfg(feature = "sync")]
pub use http::{HttpPort, PushOutcome, RemoteItem};
#[cfg(feature = "sync")]
pub use storage::{StoragePort, StoredItem};

use std::fmt;

/// 端口层统一错误。适配器把底层错误（IO、协议、驱动）翻译成这里的语义。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortError {
    NotFound(String),
    Conflict(String),
    /// 网络不可用 / 离线。
    Offline,
    /// 其他后端错误。
    Backend(String),
    /// 领域校验失败。
    Validation(String),
    /// 该适配器尚未实现此能力。
    Unsupported(String),
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(m) => write!(f, "未找到：{m}"),
            Self::Conflict(m) => write!(f, "冲突：{m}"),
            Self::Offline => write!(f, "当前离线"),
            Self::Backend(m) => write!(f, "后端错误：{m}"),
            Self::Validation(m) => write!(f, "校验失败：{m}"),
            Self::Unsupported(m) => write!(f, "暂不支持：{m}"),
        }
    }
}

impl std::error::Error for PortError {}

pub type PortResult<T> = Result<T, PortError>;
