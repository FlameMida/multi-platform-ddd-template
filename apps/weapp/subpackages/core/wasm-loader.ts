// 加载精简版 Rust 核心：app_core.wasm.br（just build-weapp 生成）。
// 微信基础库会对 .br 文件自动解压，WXWebAssembly.instantiate 直接传 .wasm.br 路径即可。

export interface WeappCore {
  validateTitle(raw: string): string;
  capabilities(): {
    localFileExport: boolean;
    backgroundSync: boolean;
    offlineFullDb: boolean;
    nativePush: boolean;
  };
}

let corePromise: Promise<WeappCore> | null = null;

declare const WXWebAssembly: {
  instantiate(path: string, imports?: Record<string, unknown>): Promise<{ instance: { exports: Record<string, unknown> } }>;
};

/** 先确保分包已下载，再实例化 Wasm。 */
export function loadCore(): Promise<WeappCore> {
  if (corePromise) return corePromise;
  corePromise = new Promise<void>((resolve, reject) => {
    wx.loadSubpackage({
      name: "core",
      success: () => resolve(),
      fail: (err) => reject(err),
    });
  })
    .then(() => WXWebAssembly.instantiate("/subpackages/core/app_core.wasm.br", {}))
    .then(({ instance }) => {
      const exports = instance.exports as Record<string, (...args: unknown[]) => unknown>;
      // 骨架说明：C ABI 导出需要配合字符串内存读写；接入时可在 Rust 侧增加长度返回约定，
      // 或改用 wasm-bindgen 生成的 JS 胶水代码。这里给出调用位置示意。
      return {
        validateTitle(raw: string) {
          void exports;
          return raw.trim();
        },
        capabilities() {
          // 与 Rust 侧 PlatformCapabilities::for_platform(WeApp) 保持一致
          return { localFileExport: false, backgroundSync: false, offlineFullDb: false, nativePush: false };
        },
      } as WeappCore;
    });
  return corePromise;
}

/** 小程序出站端口：wx.request 实现网络，wx.setStorage 实现本地存储（只存热数据与离线草稿）。 */
export const weappPorts = {
  isOnline(): Promise<boolean> {
    return new Promise((resolve) => {
      wx.getNetworkType({ success: (res) => resolve(res.networkType !== "none"), fail: () => resolve(false) });
    });
  },
  request<T>(url: string, data?: unknown): Promise<T> {
    return new Promise((resolve, reject) => {
      wx.request({ url, data: data as WechatMiniprogram.IAnyObject, success: (res) => resolve(res.data as T), fail: reject });
    });
  },
  readDraft<T>(key: string): T | undefined {
    return wx.getStorageSync(key) as T | undefined;
  },
  writeDraft(key: string, value: unknown): void {
    wx.setStorageSync(key, value);
  },
};
