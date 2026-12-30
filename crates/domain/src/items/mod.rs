//! 限界上下文：条目（items）——示例核心业务域。
//!
//! Item 是聚合根，也是离线同步的最小一致性单元：每次修改 version + 1。
//! 接入真实业务时，把本模块替换为你的业务上下文即可。

use std::fmt;

use shared_kernel::{ItemId, Timestamp};

/// 标题最大长度（字符数）。
pub const MAX_TITLE_CHARS: usize = 120;

/// 非空标题值对象。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemTitle(String);

/// 条目校验错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemError {
    EmptyTitle,
    TitleTooLong { max: usize, actual: usize },
    AlreadyDeleted,
}

impl fmt::Display for ItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTitle => write!(f, "标题不能为空"),
            Self::TitleTooLong { max, actual } => write!(f, "标题过长：最多 {max} 字，实际 {actual} 字"),
            Self::AlreadyDeleted => write!(f, "条目已删除"),
        }
    }
}

impl std::error::Error for ItemError {}

impl ItemTitle {
    pub fn parse(raw: &str) -> Result<Self, ItemError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ItemError::EmptyTitle);
        }
        let len = trimmed.chars().count();
        if len > MAX_TITLE_CHARS {
            return Err(ItemError::TitleTooLong { max: MAX_TITLE_CHARS, actual: len });
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 条目聚合根。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    id: ItemId,
    title: ItemTitle,
    version: u64,
    updated_at: Timestamp,
    deleted: bool,
}

impl Item {
    /// 新建条目，初始版本号为 1。
    pub fn create(id: ItemId, title: ItemTitle, now: Timestamp) -> (Self, ItemEvent) {
        let item = Self { id, title, version: 1, updated_at: now, deleted: false };
        (item, ItemEvent::Created { id })
    }

    /// 从持久化数据还原（不做校验，假定写入时已校验）。
    pub fn restore(id: ItemId, title: ItemTitle, version: u64, updated_at: Timestamp, deleted: bool) -> Self {
        Self { id, title, version, updated_at, deleted }
    }

    /// 修改标题：版本号 +1。
    pub fn rename(&mut self, title: ItemTitle, now: Timestamp) -> Result<ItemEvent, ItemError> {
        if self.deleted {
            return Err(ItemError::AlreadyDeleted);
        }
        self.title = title;
        self.version += 1;
        self.updated_at = now;
        Ok(ItemEvent::Renamed { id: self.id, version: self.version })
    }

    /// 软删除：版本号 +1。
    pub fn mark_deleted(&mut self, now: Timestamp) -> Result<ItemEvent, ItemError> {
        if self.deleted {
            return Err(ItemError::AlreadyDeleted);
        }
        self.deleted = true;
        self.version += 1;
        self.updated_at = now;
        Ok(ItemEvent::Deleted { id: self.id })
    }

    /// 用服务端快照覆盖本地（同步回写时使用）。
    pub fn apply_remote(&mut self, title: ItemTitle, version: u64, updated_at: Timestamp, deleted: bool) {
        self.title = title;
        self.version = version;
        self.updated_at = updated_at;
        self.deleted = deleted;
    }

    pub fn id(&self) -> ItemId {
        self.id
    }
    pub fn title(&self) -> &ItemTitle {
        &self.title
    }
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn updated_at(&self) -> Timestamp {
        self.updated_at
    }
    pub fn is_deleted(&self) -> bool {
        self.deleted
    }
}

/// 条目领域事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemEvent {
    Created { id: ItemId },
    Renamed { id: ItemId, version: u64 },
    Deleted { id: ItemId },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_must_be_non_empty() {
        assert_eq!(ItemTitle::parse("   ").unwrap_err(), ItemError::EmptyTitle);
        assert_eq!(ItemTitle::parse(" 买牛奶 ").unwrap().as_str(), "买牛奶");
    }

    #[test]
    fn title_length_limited() {
        let long = "字".repeat(MAX_TITLE_CHARS + 1);
        assert_eq!(
            ItemTitle::parse(&long).unwrap_err(),
            ItemError::TitleTooLong { max: MAX_TITLE_CHARS, actual: MAX_TITLE_CHARS + 1 }
        );
    }

    #[test]
    fn aggregate_version_increments() {
        let (mut item, ev) = Item::create(ItemId::new(1), ItemTitle::parse("a").unwrap(), Timestamp::from_millis(1));
        assert_eq!(ev, ItemEvent::Created { id: ItemId::new(1) });
        assert_eq!(item.version(), 1);
        let ev = item.rename(ItemTitle::parse("b").unwrap(), Timestamp::from_millis(2)).unwrap();
        assert_eq!(ev, ItemEvent::Renamed { id: ItemId::new(1), version: 2 });
        item.mark_deleted(Timestamp::from_millis(3)).unwrap();
        assert_eq!(item.version(), 3);
        assert!(item.is_deleted());
        assert_eq!(item.rename(ItemTitle::parse("c").unwrap(), Timestamp::from_millis(4)).unwrap_err(), ItemError::AlreadyDeleted);
    }
}
