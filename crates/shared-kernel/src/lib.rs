//! 共享内核（Shared Kernel）。
//!
//! 存放所有限界上下文都会用到、且语义稳定的最小公共概念：
//! 强类型 ID、统一时间戳、平台能力开关。
//! 本 crate 不依赖任何其他内部 crate，也不依赖第三方库。

mod capabilities;
mod ids;
mod time;

pub use capabilities::{PlatformCapabilities, PlatformKind};
pub use ids::{ItemId, OpId, UserId};
pub use time::Timestamp;
