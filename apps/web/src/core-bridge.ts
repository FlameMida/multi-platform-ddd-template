// PC Web 核心桥接：加载 Wasm，并把 fetch / IndexedDB 作为出站端口注入。
// Wasm 产物由 just build-web 生成到 src/wasm/。

import type { Capabilities, ItemView, SyncStatus } from "@app/shared-ts";

/** 与 Rust 侧 HttpPort 对应的浏览器实现。 */
export interface HttpPort {
  isOnline(): boolean;
  fetchItems(): Promise<ItemView[]>;
  pushOp(op: OutboxOpDto, force: boolean): Promise<PushOutcomeDto>;
}

/** 与 Rust 侧 StoragePort 对应的浏览器实现。 */
export interface StoragePort {
  listItems(): Promise<ItemView[]>;
  putItem(item: ItemView): Promise<void>;
  listOps(): Promise<OutboxOpDto[]>;
  enqueueOp(op: OutboxOpDto): Promise<void>;
  removeOp(id: number): Promise<void>;
}

export interface OutboxOpDto {
  id: number;
  itemId: number;
  kind: "upsert" | "delete";
  title?: string;
  baseVersion: number;
  createdAtMs: number;
}

export type PushOutcomeDto =
  | { type: "accepted"; version: number }
  | { type: "conflict"; remote: ItemView };

/** fetch 实现的 HttpPort。 */
export function createFetchHttpPort(baseUrl: string): HttpPort {
  return {
    isOnline: () => navigator.onLine,
    async fetchItems() {
      const res = await fetch(baseUrl + "/items");
      if (!res.ok) throw new Error("拉取失败: " + res.status);
      return (await res.json()) as ItemView[];
    },
    async pushOp(op, force) {
      const res = await fetch(baseUrl + "/sync/ops?force=" + String(force), {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(op),
      });
      if (res.status === 409) return { type: "conflict", remote: (await res.json()) as ItemView };
      if (!res.ok) throw new Error("同步失败: " + res.status);
      const body = (await res.json()) as { version: number };
      return { type: "accepted", version: body.version };
    },
  };
}

const DB_NAME = "app-core";
const DB_VERSION = 1;

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains("items")) db.createObjectStore("items", { keyPath: "id" });
      if (!db.objectStoreNames.contains("outbox_ops")) db.createObjectStore("outbox_ops", { keyPath: "id" });
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

function tx<T>(db: IDBDatabase, store: string, mode: IDBTransactionMode, run: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    const req = run(db.transaction(store, mode).objectStore(store));
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

/** IndexedDB 实现的 StoragePort（items 缓存 + outbox_ops 队列）。 */
export async function createIndexedDbStoragePort(): Promise<StoragePort> {
  const db = await openDb();
  return {
    listItems: () => tx<ItemView[]>(db, "items", "readonly", (s) => s.getAll() as IDBRequest<ItemView[]>),
    putItem: async (item) => {
      await tx(db, "items", "readwrite", (s) => s.put(item));
    },
    listOps: () => tx<OutboxOpDto[]>(db, "outbox_ops", "readonly", (s) => s.getAll() as IDBRequest<OutboxOpDto[]>),
    enqueueOp: async (op) => {
      await tx(db, "outbox_ops", "readwrite", (s) => s.put(op));
    },
    removeOp: async (id) => {
      await tx(db, "outbox_ops", "readwrite", (s) => s.delete(id));
    },
  };
}

/** Wasm 核心对外暴露的最小接口（由 binding-wasm-web 生成）。 */
export interface WasmCore {
  list_items(): ItemView[];
  create_item(title: string): ItemView;
  set_online(online: boolean): void;
  flush_outbox(): number;
  capabilities(): Capabilities;
}

/** 初始化：加载 Wasm，注册网络状态监听。 */
export async function initCore(): Promise<{ core: WasmCore; storage: StoragePort; http: HttpPort }> {
  // const wasm = await import("./wasm/binding_wasm_web.js");
  // await wasm.default();
  // const core = new wasm.WebCore() as WasmCore;
  const core = null as unknown as WasmCore; // 骨架占位：接入 Wasm 产物后替换为上面三行
  const storage = await createIndexedDbStoragePort();
  const http = createFetchHttpPort("/api");

  const syncNetwork = () => {
    core?.set_online(navigator.onLine);
    if (navigator.onLine) core?.flush_outbox();
  };
  window.addEventListener("online", syncNetwork);
  window.addEventListener("offline", syncNetwork);

  return { core, storage, http };
}

export type { Capabilities, ItemView, SyncStatus };
