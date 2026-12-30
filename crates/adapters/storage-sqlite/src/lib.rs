//! SQLite 存储适配器骨架（桌面 / iOS / Android）。
//!
//! 当前骨架不引入 rusqlite，保持零第三方依赖、离线可编译。
//! 接入步骤：
//! 1. 在本 crate 的 Cargo.toml 取消 rusqlite 注释；
//! 2. 打开数据库后执行 MIGRATION_001（建表 + WAL）；
//! 3. 在 SqliteStorage 中持有 rusqlite::Connection，按下方 SQL 实现 StoragePort 各方法。

use app::ports::{PortError, PortResult, StoragePort, StoredItem};
use domain::sync::OutboxOp;
use shared_kernel::{ItemId, OpId};

/// 初始化迁移脚本（编译期嵌入）。
pub const MIGRATION_001: &str = include_str!("../migrations/001_init.sql");

/// 各方法对应的 SQL（接入 rusqlite 时直接使用）。
pub mod sql {
    pub const GET_ITEM: &str =
        "SELECT id, title, version, updated_at_ms, deleted FROM items WHERE id = ?1";
    pub const LIST_ITEMS: &str =
        "SELECT id, title, version, updated_at_ms, deleted FROM items ORDER BY id";
    pub const PUT_ITEM: &str = "INSERT INTO items (id, title, version, updated_at_ms, deleted) VALUES (?1, ?2, ?3, ?4, ?5)          ON CONFLICT(id) DO UPDATE SET title = excluded.title, version = excluded.version,          updated_at_ms = excluded.updated_at_ms, deleted = excluded.deleted";
    pub const ENQUEUE_OP: &str = "INSERT INTO outbox_ops (id, item_id, kind, title, base_version, created_at_ms, attempts)          VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
    pub const LIST_OPS: &str =
        "SELECT id, item_id, kind, title, base_version, created_at_ms, attempts FROM outbox_ops ORDER BY seq";
    pub const UPDATE_OP: &str =
        "UPDATE outbox_ops SET base_version = ?2, attempts = ?3 WHERE id = ?1";
    pub const REMOVE_OP: &str = "DELETE FROM outbox_ops WHERE id = ?1";
    pub const NEXT_ID: &str =
        "UPDATE id_sequences SET next_value = next_value + 1 WHERE name = ?1 RETURNING next_value - 1";
}

/// SQLite 存储骨架。接入 rusqlite 后在此增加字段：
/// conn: std::sync::Mutex<rusqlite::Connection>
#[derive(Debug, Default)]
pub struct SqliteStorage {
    path: String,
    migrated: bool,
}

impl SqliteStorage {
    /// 记录数据库路径。接入 rusqlite 后在此打开连接并执行迁移。
    pub fn open(path: impl Into<String>) -> PortResult<Self> {
        Ok(Self { path: path.into(), migrated: false })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// 执行初始化迁移。接入 rusqlite 后改为 conn.execute_batch(MIGRATION_001)。
    pub fn migrate(&mut self) -> PortResult<()> {
        if MIGRATION_001.contains("CREATE TABLE IF NOT EXISTS outbox_ops") {
            self.migrated = true;
            Ok(())
        } else {
            Err(PortError::Backend("迁移脚本缺少 outbox_ops 表".into()))
        }
    }

    pub fn is_migrated(&self) -> bool {
        self.migrated
    }

    fn not_wired<T>(&self) -> PortResult<T> {
        Err(PortError::Unsupported(format!("SQLite 适配器尚未接入 rusqlite（{}）", self.path)))
    }
}

impl StoragePort for SqliteStorage {
    fn get_item(&self, _id: ItemId) -> PortResult<Option<StoredItem>> {
        self.not_wired()
    }
    fn list_items(&self) -> PortResult<Vec<StoredItem>> {
        self.not_wired()
    }
    fn put_item(&self, _item: &StoredItem) -> PortResult<()> {
        self.not_wired()
    }
    fn enqueue_op(&self, _op: &OutboxOp) -> PortResult<()> {
        self.not_wired()
    }
    fn list_ops(&self) -> PortResult<Vec<OutboxOp>> {
        self.not_wired()
    }
    fn update_op(&self, _op: &OutboxOp) -> PortResult<()> {
        self.not_wired()
    }
    fn remove_op(&self, _id: OpId) -> PortResult<()> {
        self.not_wired()
    }
    fn next_item_id(&self) -> PortResult<ItemId> {
        self.not_wired()
    }
    fn next_op_id(&self) -> PortResult<OpId> {
        self.not_wired()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_contains_required_tables() {
        assert!(MIGRATION_001.contains("journal_mode = WAL"));
        assert!(MIGRATION_001.contains("CREATE TABLE IF NOT EXISTS items"));
        assert!(MIGRATION_001.contains("CREATE TABLE IF NOT EXISTS outbox_ops"));
        let mut db = SqliteStorage::open("app.db").unwrap();
        db.migrate().unwrap();
        assert!(db.is_migrated());
    }

    #[test]
    fn unwired_calls_report_unsupported() {
        let db = SqliteStorage::open("app.db").unwrap();
        assert!(matches!(db.list_items(), Err(PortError::Unsupported(_))));
    }
}
