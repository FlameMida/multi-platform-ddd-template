//! 微信小程序精简版 Wasm 绑定门面（入站适配器）。
//!
//! 体积控制：
//! - domain / app 使用 default-features = false, features = ["weapp-lite"]，不编译 sync 上下文；
//! - 使用 [profile.release-wasm]（opt-level = "z"、LTO、单 codegen unit、strip）；
//! - 产物经 wasm-opt -Oz 与 brotli -q 11 压缩为 app_core.wasm.br，放入 subpackages/core/ 独立分包；
//! - 由 WXWebAssembly.instantiate 加载（见 apps/weapp/subpackages/core/wasm-loader.ts）。
//!
//! 小程序的网络（wx.request）与存储（wx.setStorage）由 TS 侧实现；
//! 精简核心只负责纯领域校验与视图数据整理，离线草稿队列也放在 TS 侧的轻量实现中。
//!
//! 导出函数采用 C ABI，避免引入 wasm-bindgen 运行时代码以进一步压缩体积：
//!
//! #[no_mangle]
//! pub extern "C" fn core_validate_title(ptr: *const u8, len: usize) -> i32 { ... }

use app::use_cases::CapabilityService;
use app::views::CapabilitiesView;
use domain::auth::Email;
use domain::items::ItemTitle;
use shared_kernel::PlatformKind;

/// 校验标题，返回规范化后的标题。
pub fn validate_title(raw: &str) -> Result<String, String> {
    ItemTitle::parse(raw).map(|t| t.as_str().to_string()).map_err(|e| e.to_string())
}

/// 校验邮箱。
pub fn validate_email(raw: &str) -> Result<String, String> {
    Email::parse(raw).map(|e| e.as_str().to_string()).map_err(|e| e.to_string())
}

/// 小程序平台能力表。
pub fn capabilities() -> CapabilitiesView {
    CapabilityService::new(PlatformKind::WeApp).capabilities().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lite_core_validates_and_reports_caps() {
        assert_eq!(validate_title("  标题 ").unwrap(), "标题");
        assert!(validate_title("").is_err());
        assert!(validate_email("bad").is_err());
        assert!(!capabilities().local_file_export);
    }
}
