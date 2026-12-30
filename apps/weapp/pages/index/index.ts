import { loadCore } from "../../subpackages/core/wasm-loader";

Page({
  data: {
    items: [] as Array<{ id: number; title: string; pendingSync: boolean }>,
    caps: {
      localFileExport: false,
      backgroundSync: false,
      offlineFullDb: false,
      nativePush: false,
    },
  },

  async onLoad() {
    const core = await loadCore();
    this.setData({ caps: core.capabilities() });
  },

  onExportTap() {
    // 仅当 caps.localFileExport 为 true 时按钮才会渲染
    wx.showToast({ title: "导出", icon: "none" });
  },
});
