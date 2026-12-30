//! DDD 领域层（最内圈）。
//!
//! 纯 Rust 计算，零 I/O：不访问网络、磁盘、系统时钟。
//! 按限界上下文（Bounded Context）划分模块，并用 Cargo features 控制裁剪：
//!
//! - auth：鉴权（Session / AuthState / Email 值对象）
//! - sync：30% 离线 Outbox 队列与冲突合并策略
//! - items：示例核心业务上下文（Item 聚合根）
//!
//! 微信小程序构建时使用 default-features = false, features = ["weapp-lite"]，
//! 只编译 auth + items。

#![forbid(unsafe_code)]

#[cfg(feature = "auth")]
pub mod auth;
#[cfg(feature = "items")]
pub mod items;
#[cfg(feature = "sync")]
pub mod sync;
