//! 平台能力查询用例：UI 只问“能不能”，不判断“是哪个平台”。

use shared_kernel::{PlatformCapabilities, PlatformKind};

#[derive(Clone, Copy, Debug)]
pub struct CapabilityService {
    platform: PlatformKind,
    caps: PlatformCapabilities,
}

impl CapabilityService {
    /// 按平台默认能力表初始化。
    pub fn new(platform: PlatformKind) -> Self {
        Self { platform, caps: PlatformCapabilities::for_platform(platform) }
    }

    /// 使用自定义能力表初始化（例如服务端下发的灰度开关覆盖默认值）。
    pub fn with_capabilities(platform: PlatformKind, caps: PlatformCapabilities) -> Self {
        Self { platform, caps }
    }

    pub fn platform(&self) -> PlatformKind {
        self.platform
    }

    pub fn capabilities(&self) -> PlatformCapabilities {
        self.caps
    }

    pub fn can_export_local_file(&self) -> bool {
        self.caps.local_file_export
    }

    pub fn can_background_sync(&self) -> bool {
        self.caps.background_sync
    }

    pub fn has_offline_full_db(&self) -> bool {
        self.caps.offline_full_db
    }

    pub fn can_native_push(&self) -> bool {
        self.caps.native_push
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapp_cannot_export() {
        let svc = CapabilityService::new(PlatformKind::WeApp);
        assert!(!svc.can_export_local_file());
        assert!(!svc.has_offline_full_db());
    }

    #[test]
    fn override_capabilities() {
        let mut caps = PlatformCapabilities::for_platform(PlatformKind::Web);
        caps.native_push = true;
        let svc = CapabilityService::with_capabilities(PlatformKind::Web, caps);
        assert!(svc.can_native_push());
        assert_eq!(svc.platform(), PlatformKind::Web);
    }
}
