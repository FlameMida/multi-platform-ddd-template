// Web 与微信小程序共用的类型定义，字段与 Rust 侧 app::views 一一对应。

export interface ItemView {
  id: number;
  title: string;
  version: number;
  updatedAtMs: number;
  pendingSync: boolean;
}

export interface SyncStatus {
  online: boolean;
  pendingOps: number;
  conflicts: number;
}

export interface Capabilities {
  localFileExport: boolean;
  backgroundSync: boolean;
  offlineFullDb: boolean;
  nativePush: boolean;
}

export type PlatformKind = "desktop" | "ios" | "android" | "web" | "weapp";

/** 小程序本地存储只放热数据与离线草稿，注意 10MB 上限。 */
export const WEAPP_STORAGE_SOFT_LIMIT_BYTES = 8 * 1024 * 1024;
