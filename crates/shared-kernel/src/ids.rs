//! 强类型 ID（newtype）。
//!
//! 用不同类型包装同一个底层整数，避免把 UserId 误传给需要 ItemId 的参数。

use std::fmt;

macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u64);

        impl $name {
            /// 由底层数值构造。
            pub const fn new(value: u64) -> Self {
                Self(value)
            }

            /// 取出底层数值（用于持久化与跨 FFI 传输）。
            pub const fn get(self) -> u64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

define_id!(
    /// 用户 ID。
    UserId
);
define_id!(
    /// 业务条目 ID（示例上下文 items 的聚合根标识）。
    ItemId
);
define_id!(
    /// Outbox 离线操作 ID。
    OpId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        assert_eq!(ItemId::new(7).get(), 7);
        assert_eq!(UserId::new(1).to_string(), "1");
        assert_ne!(OpId::new(1), OpId::new(2));
    }
}
