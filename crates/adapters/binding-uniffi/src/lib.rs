//! UniFFI 绑定门面（入站适配器）：供 iOS SwiftUI 与 Android Jetpack Compose 调用。
//!
//! 职责仅限“协议翻译”：把 Swift / Kotlin 的调用转成 app 层用例，把 PortError 翻译成跨语言错误。
//! 不在这里写任何业务规则。
//!
//! 接入 UniFFI 后的典型写法（当前骨架未引入 uniffi，保持零第三方依赖）：
//!
//! - 在 crate 根部调用 uniffi::setup_scaffolding!();
//! - 用 #[derive(uniffi::Record)] 标注跨语言结构体，如 ItemViewDto { id, title, version, pending_sync }
//! - 用 #[derive(uniffi::Error)] 标注跨语言错误枚举 CoreError
//! - 用 #[uniffi::export] 标注 CoreApi 的 impl 块及其方法，例如 list_items
//! - 平台端口回调（iOS 用 URLSession 实现 HttpPort）使用 #[uniffi::export(with_foreign)] 声明回调 trait
//!
//! Android 产物必须 16KB 页对齐：RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"（见 justfile build-android）。

use std::sync::Arc;

use app::ports::PortError;
use app::use_cases::{CapabilityService, ItemService};
use app::views::{CapabilitiesView, ItemView, SyncStatusView};
use domain::sync::ConflictStrategy;
use shared_kernel::PlatformKind;
use storage_memory::{ManualClock, MemoryEventSink, MemoryHttp, MemoryStorage};

/// 跨语言错误（对应 Swift / Kotlin 的异常）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreError {
    NotFound(String),
    Offline,
    Conflict(String),
    Validation(String),
    Internal(String),
}

impl From<PortError> for CoreError {
    fn from(e: PortError) -> Self {
        match e {
            PortError::NotFound(m) => CoreError::NotFound(m),
            PortError::Offline => CoreError::Offline,
            PortError::Conflict(m) => CoreError::Conflict(m),
            PortError::Validation(m) => CoreError::Validation(m),
            other => CoreError::Internal(other.to_string()),
        }
    }
}

type Service = ItemService<Arc<MemoryStorage>, Arc<MemoryHttp>, Arc<MemoryEventSink>, Arc<ManualClock>>;

/// 暴露给移动端的核心 API 对象。Swift 侧表现为 class，Kotlin 侧同样为 class，用完需 close()。
pub struct CoreApi {
    service: Service,
    http: Arc<MemoryHttp>,
    capabilities: CapabilityService,
}

impl CoreApi {
    /// 创建核心实例。platform 传 "ios" 或 "android"。
    /// 骨架阶段使用内存适配器；接入 rusqlite 后改为注入 storage-sqlite，并注入原生 HttpPort。
    pub fn new(platform: PlatformKind) -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let clock = Arc::new(ManualClock::default());
        let http = Arc::new(MemoryHttp::new(clock.clone()));
        let events = Arc::new(MemoryEventSink::new());
        let service = ItemService::new(storage, http.clone(), events, clock, ConflictStrategy::LastWriteWins);
        Self { service, http, capabilities: CapabilityService::new(platform) }
    }

    pub fn list_items(&self) -> Result<Vec<ItemView>, CoreError> {
        Ok(self.service.list_items()?)
    }

    pub fn create_item(&self, title: String) -> Result<ItemView, CoreError> {
        Ok(self.service.create_item(&title)?)
    }

    pub fn update_item(&self, id: u64, title: String) -> Result<ItemView, CoreError> {
        Ok(self.service.update_item(shared_kernel::ItemId::new(id), &title)?)
    }

    pub fn delete_item(&self, id: u64) -> Result<(), CoreError> {
        Ok(self.service.delete_item(shared_kernel::ItemId::new(id))?)
    }

    /// 网络恢复时由原生层（NWPathMonitor / ConnectivityManager）调用。
    pub fn set_online(&self, online: bool) {
        self.http.set_online(online);
    }

    pub fn flush_outbox(&self) -> Result<SyncStatusView, CoreError> {
        self.service.flush_outbox()?;
        self.sync_status()
    }

    pub fn sync_status(&self) -> Result<SyncStatusView, CoreError> {
        Ok(self.service.sync_status()?)
    }

    pub fn capabilities(&self) -> CapabilitiesView {
        self.capabilities.capabilities().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facade_round_trip() {
        let api = CoreApi::new(PlatformKind::Ios);
        api.create_item("来自 iOS".into()).unwrap();
        assert_eq!(api.list_items().unwrap().len(), 1);
        api.set_online(false);
        let v = api.create_item("离线".into()).unwrap();
        assert!(v.pending_sync);
        api.set_online(true);
        let status = api.flush_outbox().unwrap();
        assert_eq!(status.pending_ops, 0);
        assert!(api.capabilities().offline_full_db);
        assert_eq!(api.create_item(" ".into()).unwrap_err(), CoreError::Validation("标题不能为空".into()));
    }
}
