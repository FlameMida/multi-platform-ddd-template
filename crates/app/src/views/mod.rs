//! 面向 UI 的只读视图模型。各端绑定层直接把这些结构映射为 Swift / Kotlin / TS 类型。

use shared_kernel::PlatformCapabilities;

/// 条目视图。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemView {
    pub id: u64,
    pub title: String,
    pub version: u64,
    pub updated_at_ms: u64,
    /// 是否还有未同步到服务端的本地修改。
    pub pending_sync: bool,
}

/// 同步状态视图。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncStatusView {
    pub online: bool,
    pub pending_ops: usize,
    /// 等待用户裁决的冲突数。
    pub conflicts: usize,
}

/// 平台能力视图（字段与 PlatformCapabilities 一一对应，便于跨 FFI 传输）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapabilitiesView {
    pub local_file_export: bool,
    pub background_sync: bool,
    pub offline_full_db: bool,
    pub native_push: bool,
}

impl From<PlatformCapabilities> for CapabilitiesView {
    fn from(c: PlatformCapabilities) -> Self {
        Self {
            local_file_export: c.local_file_export,
            background_sync: c.background_sync,
            offline_full_db: c.offline_full_db,
            native_push: c.native_push,
        }
    }
}
