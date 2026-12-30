//! 桌面 UI 模块（GPUI）。
//!
//! 当前为终端演示壳：把视图模型渲染成文本，便于在没有 GPUI 依赖时直接运行。
//!
//! 接入 GPUI 后，本模块改为真正的视图：
//!
//! - 引入 use gpui::{div, prelude::*, Context, Render, Window};
//! - 定义 ItemListView，持有 Vec<app::views::ItemView> 与 app::views::CapabilitiesView
//! - 为 ItemListView 实现 Render，在 render 中用 div().children(...) 渲染条目
//! - 导出按钮用 .when(self.caps.local_file_export, ...) 按能力开关显隐，而不是判断平台
//! - main 中调用 gpui::Application::new().run(|cx| { ... }) 打开窗口并挂载视图
//!
//! macOS / Windows / Linux 共用同一套 GPUI 代码；标题栏、快捷键（secondary 修饰键）、
//! 托盘与打包签名等少量差异用 cfg(target_os = "...") 处理。

use app::views::{CapabilitiesView, ItemView, SyncStatusView};

/// 渲染条目列表。
pub fn render_items(title: &str, items: &[ItemView]) {
    println!("── {title} ──");
    if items.is_empty() {
        println!("  （空）");
    }
    for item in items {
        let flag = if item.pending_sync { " [待同步]" } else { "" };
        println!("  #{} v{} {}{}", item.id, item.version, item.title, flag);
    }
}

/// 渲染同步状态。
pub fn render_status(status: &SyncStatusView) {
    let net = if status.online { "在线" } else { "离线" };
    println!("  同步状态：{net}，待同步 {} 条，待裁决冲突 {} 个", status.pending_ops, status.conflicts);
}

/// 渲染平台能力。
pub fn render_capabilities(platform: &str, caps: &CapabilitiesView) {
    println!(
        "  平台 {platform}：本地导出={} 后台同步={} 完整离线库={} 原生推送={}",
        caps.local_file_export, caps.background_sync, caps.offline_full_db, caps.native_push
    );
}
