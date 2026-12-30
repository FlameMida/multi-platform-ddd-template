//! 应用层（中间圈）：用例编排 + 六边形端口 + 只读视图。
//!
//! - ports：出站端口 trait（HttpPort / StoragePort / EventSink / ClockPort），由外圈适配器实现
//! - use_cases：业务用例编排（70% 联网 / 30% 离线的读写与 Outbox 重放）
//! - views：面向各端 UI 的只读视图模型（仅一层，避免多层 DTO 拷贝）

pub mod ports;
pub mod use_cases;
pub mod views;

pub use ports::{PortError, PortResult};
