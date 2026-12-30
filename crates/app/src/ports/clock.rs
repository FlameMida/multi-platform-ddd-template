//! 时钟端口：领域层不直接读取系统时间，便于测试中注入可控时间。

use shared_kernel::Timestamp;

pub trait ClockPort: Send + Sync {
    fn now(&self) -> Timestamp;
}
