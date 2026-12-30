-- 001_init.sql：本地缓存与 Outbox 队列表
-- 启用 WAL，提升读写并发（桌面 / iOS / Android 本地库）
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

-- 条目本地缓存（示例业务上下文 items）
CREATE TABLE IF NOT EXISTS items (
    id            INTEGER PRIMARY KEY,
    title         TEXT    NOT NULL,
    version       INTEGER NOT NULL DEFAULT 1,
    updated_at_ms INTEGER NOT NULL,
    deleted       INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1))
);

-- Outbox 离线写队列：按 seq 顺序重放
CREATE TABLE IF NOT EXISTS outbox_ops (
    seq           INTEGER PRIMARY KEY AUTOINCREMENT,
    id            INTEGER NOT NULL UNIQUE,
    item_id       INTEGER NOT NULL,
    kind          TEXT    NOT NULL CHECK (kind IN ('upsert', 'delete')),
    title         TEXT,
    base_version  INTEGER NOT NULL,
    created_at_ms INTEGER NOT NULL,
    attempts      INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_outbox_item ON outbox_ops (item_id, seq);

-- ID 分配器（条目 ID / 操作 ID）
CREATE TABLE IF NOT EXISTS id_sequences (
    name       TEXT PRIMARY KEY,
    next_value INTEGER NOT NULL
);

INSERT OR IGNORE INTO id_sequences (name, next_value) VALUES ('item', 1), ('op', 1);

-- 迁移版本记录
CREATE TABLE IF NOT EXISTS schema_migrations (
    version    INTEGER PRIMARY KEY,
    applied_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

INSERT OR IGNORE INTO schema_migrations (version) VALUES (1);
