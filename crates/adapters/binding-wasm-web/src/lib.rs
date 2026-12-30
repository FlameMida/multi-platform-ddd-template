//! PC Web 完整版 Wasm 绑定门面（入站适配器）。
//!
//! 构建：just build-web（wasm-pack / wasm-bindgen --target web + wasm-opt -Oz）。
//! JS 侧通过 apps/web/src/core-bridge.ts 注入 fetch 与 IndexedDB 实现的端口。
//!
//! 接入 wasm-bindgen 后的典型写法：
//!
//! - 引入 use wasm_bindgen::prelude::*;
//! - 用 #[wasm_bindgen] 标注 WebCore 结构体及其 impl 块
//! - 用 #[wasm_bindgen(constructor)] 标注 new
//! - list_items 等方法返回 JsValue，由 serde-wasm-bindgen 序列化 ItemView 列表
//! - 由 JS 实现的出站端口（fetch / IndexedDB）通过 js_sys::Function 或导入函数回调

use std::sync::Arc;

use app::use_cases::{CapabilityService, ItemService};
use app::views::{CapabilitiesView, ItemView};
use domain::sync::ConflictStrategy;
use shared_kernel::PlatformKind;
use storage_memory::{ManualClock, MemoryEventSink, MemoryHttp, MemoryStorage};

type Service = ItemService<Arc<MemoryStorage>, Arc<MemoryHttp>, Arc<MemoryEventSink>, Arc<ManualClock>>;

/// Web 端核心句柄。
pub struct WebCore {
    service: Service,
    http: Arc<MemoryHttp>,
    capabilities: CapabilityService,
}

impl Default for WebCore {
    fn default() -> Self {
        Self::new()
    }
}

impl WebCore {
    pub fn new() -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let clock = Arc::new(ManualClock::default());
        let http = Arc::new(MemoryHttp::new(clock.clone()));
        let events = Arc::new(MemoryEventSink::new());
        Self {
            service: ItemService::new(storage, http.clone(), events, clock, ConflictStrategy::LastWriteWins),
            http,
            capabilities: CapabilityService::new(PlatformKind::Web),
        }
    }

    pub fn list_items(&self) -> Result<Vec<ItemView>, String> {
        self.service.list_items().map_err(|e| e.to_string())
    }

    pub fn create_item(&self, title: &str) -> Result<ItemView, String> {
        self.service.create_item(title).map_err(|e| e.to_string())
    }

    /// 浏览器 online / offline 事件触发时调用。
    pub fn set_online(&self, online: bool) {
        self.http.set_online(online);
    }

    pub fn flush_outbox(&self) -> Result<usize, String> {
        self.service.flush_outbox().map(|r| r.remaining).map_err(|e| e.to_string())
    }

    pub fn capabilities(&self) -> CapabilitiesView {
        self.capabilities.capabilities().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_core_offline_then_flush() {
        let core = WebCore::new();
        core.set_online(false);
        assert!(core.create_item("web 离线").unwrap().pending_sync);
        core.set_online(true);
        assert_eq!(core.flush_outbox().unwrap(), 0);
        assert_eq!(core.list_items().unwrap().len(), 1);
        assert!(core.capabilities().offline_full_db);
    }
}
