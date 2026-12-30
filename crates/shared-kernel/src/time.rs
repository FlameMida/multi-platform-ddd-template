//! 统一时间戳：Unix 毫秒。领域层不读取系统时钟，时间一律由 ClockPort 注入。

use std::fmt;

/// Unix 纪元以来的毫秒数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(u64);

impl Timestamp {
    pub const fn from_millis(millis: u64) -> Self {
        Self(millis)
    }

    pub const fn as_millis(self) -> u64 {
        self.0
    }

    /// 两个时间戳之间的毫秒差（不会下溢）。
    pub const fn saturating_diff(self, earlier: Timestamp) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordering_and_diff() {
        let a = Timestamp::from_millis(100);
        let b = Timestamp::from_millis(350);
        assert!(a < b);
        assert_eq!(b.saturating_diff(a), 250);
        assert_eq!(a.saturating_diff(b), 0);
    }
}
