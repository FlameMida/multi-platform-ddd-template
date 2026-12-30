// 小程序入口。核心 Wasm 放在独立分包 subpackages/core/，进入相关页面时再加载。
App({
  onLaunch() {
    // 可在此预下载核心分包：wx.preDownloadSubpackage?.({ name: "core" })
  },
});
