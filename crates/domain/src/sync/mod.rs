//! 限界上下文：同步（sync）。
//!
//! 面向 70% 联网 / 30% 离线场景的 Outbox 模式：
//! 本地写操作先乐观落库，同时作为一条 OutboxOp 进入队列；
//! 联网时按顺序重放，遇到版本冲突按 ConflictStrategy 裁决。

use std::fmt;

use shared_kernel::{ItemId, OpId, Timestamp};

/// 离线操作类型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpKind {
    /// 新建或更新条目（携带写入后的标题快照）。
    Upsert { title: String },
    /// 删除条目。
    Delete,
}

/// Outbox 中的一条待同步操作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutboxOp {
    pub id: OpId,
    pub item_id: ItemId,
    pub kind: OpKind,
    /// 本地修改时所基于的服务端版本号（用于乐观并发检测）。
    pub base_version: u64,
    /// 本地写入时间（LWW 裁决依据）。
    pub created_at: Timestamp,
    /// 已尝试同步次数。
    pub attempts: u32,
}

impl OutboxOp {
    pub fn new(
        id: OpId,
        item_id: ItemId,
        kind: OpKind,
        base_version: u64,
        created_at: Timestamp,
    ) -> Self {
        Self { id, item_id, kind, base_version, created_at, attempts: 0 }
    }
}

/// Outbox 队列：先进先出，保证同一设备上的写操作按发生顺序重放。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutboxQueue {
    ops: Vec<OutboxOp>,
}

impl OutboxQueue {
    pub fn new() -> Self {
        Self { ops: Vec::new() }
    }

    /// 从持久化记录恢复队列（按传入顺序）。
    pub fn from_ops(ops: Vec<OutboxOp>) -> Self {
        Self { ops }
    }

    pub fn enqueue(&mut self, op: OutboxOp) {
        self.ops.push(op);
    }

    /// 查看队首操作（下一条要重放的）。
    pub fn peek(&self) -> Option<&OutboxOp> {
        self.ops.first()
    }

    /// 移除并返回指定操作。
    pub fn remove(&mut self, id: OpId) -> Option<OutboxOp> {
        let pos = self.ops.iter().position(|op| op.id == id)?;
        Some(self.ops.remove(pos))
    }

    /// 记录一次失败尝试。
    pub fn mark_attempt(&mut self, id: OpId) {
        if let Some(op) = self.ops.iter_mut().find(|op| op.id == id) {
            op.attempts += 1;
        }
    }

    /// 某条目是否还有未同步操作。
    pub fn has_pending_for(&self, item_id: ItemId) -> bool {
        self.ops.iter().any(|op| op.item_id == item_id)
    }

    pub fn pending(&self) -> &[OutboxOp] {
        &self.ops
    }

    pub fn len(&self) -> usize {
        self.ops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

/// 冲突裁决策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictStrategy {
    /// 最后写入者获胜：比较本地与服务端的更新时间。
    LastWriteWins,
    /// 版本校验：版本不一致即上报冲突，交由用户裁决。
    VersionCheck,
}

/// 冲突裁决结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictDecision {
    /// 保留本地修改，覆盖服务端。
    KeepLocal,
    /// 接受服务端版本，丢弃本地修改。
    AcceptRemote,
    /// 无法自动裁决，需要用户选择。
    AskUser,
}

/// 单条操作的同步结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncResult {
    /// 服务端接受，返回新版本号。
    Applied { item_id: ItemId, new_version: u64 },
    /// 检测到冲突。
    Conflict { item_id: ItemId, base_version: u64, remote_version: u64, decision: ConflictDecision },
    /// 当前离线，操作保留在队列中。
    Deferred { pending: usize },
}

/// 同步错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    EmptyQueue,
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyQueue => write!(f, "Outbox 队列为空"),
        }
    }
}

impl std::error::Error for SyncError {}

/// 判断推送是否与服务端冲突：本地基于的版本落后于服务端当前版本即冲突。
pub fn is_conflict(base_version: u64, remote_version: u64) -> bool {
    remote_version > base_version
}

/// 按策略裁决冲突。
pub fn resolve_conflict(
    strategy: ConflictStrategy,
    local_updated_at: Timestamp,
    remote_updated_at: Timestamp,
) -> ConflictDecision {
    match strategy {
        ConflictStrategy::LastWriteWins => {
            if local_updated_at >= remote_updated_at {
                ConflictDecision::KeepLocal
            } else {
                ConflictDecision::AcceptRemote
            }
        }
        ConflictStrategy::VersionCheck => ConflictDecision::AskUser,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(id: u64, item: u64) -> OutboxOp {
        OutboxOp::new(
            OpId::new(id),
            ItemId::new(item),
            OpKind::Upsert { title: format!("t{id}") },
            0,
            Timestamp::from_millis(id * 10),
        )
    }

    #[test]
    fn queue_is_fifo() {
        let mut q = OutboxQueue::new();
        q.enqueue(op(1, 1));
        q.enqueue(op(2, 2));
        assert_eq!(q.peek().unwrap().id, OpId::new(1));
        assert_eq!(q.len(), 2);
        q.remove(OpId::new(1));
        assert_eq!(q.peek().unwrap().id, OpId::new(2));
        assert!(q.has_pending_for(ItemId::new(2)));
        assert!(!q.has_pending_for(ItemId::new(1)));
    }

    #[test]
    fn attempts_are_counted() {
        let mut q = OutboxQueue::new();
        q.enqueue(op(1, 1));
        q.mark_attempt(OpId::new(1));
        q.mark_attempt(OpId::new(1));
        assert_eq!(q.pending()[0].attempts, 2);
    }

    #[test]
    fn conflict_detection() {
        assert!(!is_conflict(3, 3));
        assert!(is_conflict(3, 4));
    }

    #[test]
    fn lww_prefers_latest_write() {
        let early = Timestamp::from_millis(10);
        let late = Timestamp::from_millis(20);
        assert_eq!(resolve_conflict(ConflictStrategy::LastWriteWins, late, early), ConflictDecision::KeepLocal);
        assert_eq!(resolve_conflict(ConflictStrategy::LastWriteWins, early, late), ConflictDecision::AcceptRemote);
    }

    #[test]
    fn version_check_asks_user() {
        let t = Timestamp::from_millis(1);
        assert_eq!(resolve_conflict(ConflictStrategy::VersionCheck, t, t), ConflictDecision::AskUser);
    }
}
