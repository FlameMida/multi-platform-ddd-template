//! 平台能力开关。
//!
//! 五端 UI 不写 if platform == "weapp"，而是读取 PlatformCapabilities
//! 中的布尔开关决定功能显隐，受限平台（如微信小程序）的差异集中在这里维护。

/// 五端平台枚举。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlatformKind {
    /// 桌面端（macOS / Windows / Linux，GPUI）。
    Desktop,
    /// iOS（SwiftUI）。
    Ios,
    /// Android（Jetpack Compose）。
    Android,
    /// PC Web（React / Vue）。
    Web,
    /// 微信小程序。
    WeApp,
}

impl PlatformKind {
    /// 该平台的默认能力表。
    pub const fn default_capabilities(self) -> PlatformCapabilities {
        match self {
            PlatformKind::Desktop => PlatformCapabilities {
                local_file_export: true,
                background_sync: true,
                offline_full_db: true,
                native_push: true,
            },
            PlatformKind::Ios | PlatformKind::Android => PlatformCapabilities {
                local_file_export: true,
                background_sync: true,
                offline_full_db: true,
                native_push: true,
            },
            PlatformKind::Web => PlatformCapabilities {
                local_file_export: true,
                background_sync: false,
                offline_full_db: true,
                native_push: false,
            },
            PlatformKind::WeApp => PlatformCapabilities {
                local_file_export: false,
                background_sync: false,
                offline_full_db: false,
                native_push: false,
            },
        }
    }

    /// 稳定的字符串标识（用于日志与跨端传输）。
    pub const fn as_str(self) -> &'static str {
        match self {
            PlatformKind::Desktop => "desktop",
            PlatformKind::Ios => "ios",
            PlatformKind::Android => "android",
            PlatformKind::Web => "web",
            PlatformKind::WeApp => "weapp",
        }
    }
}

/// 平台能力表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformCapabilities {
    /// 是否允许导出本地文件。桌面 / App / Web: true，小程序: false。
    pub local_file_export: bool,
    /// 是否允许后台同步。桌面 / App: true，Web / 小程序: false。
    pub background_sync: bool,
    /// 是否拥有完整离线数据库。桌面 / App / Web: true，小程序: false。
    pub offline_full_db: bool,
    /// 是否支持原生推送。桌面 / App: true，Web / 小程序: false。
    pub native_push: bool,
}

impl PlatformCapabilities {
    /// 按平台构造默认能力表。
    pub const fn for_platform(kind: PlatformKind) -> Self {
        kind.default_capabilities()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapp_hides_restricted_features() {
        let caps = PlatformCapabilities::for_platform(PlatformKind::WeApp);
        assert!(!caps.local_file_export);
        assert!(!caps.background_sync);
        assert!(!caps.offline_full_db);
        assert!(!caps.native_push);
    }

    #[test]
    fn desktop_enables_all_features() {
        let caps = PlatformCapabilities::for_platform(PlatformKind::Desktop);
        assert!(caps.local_file_export && caps.background_sync && caps.offline_full_db && caps.native_push);
    }

    #[test]
    fn web_has_partial_features() {
        let caps = PlatformCapabilities::for_platform(PlatformKind::Web);
        assert!(caps.local_file_export && caps.offline_full_db);
        assert!(!caps.background_sync && !caps.native_push);
    }
}
