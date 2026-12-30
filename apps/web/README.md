# PC Web 端

PC Web 是纯前端 UI 壳（React / Vue + Vite），消费 crates/adapters/binding-wasm-web 产出的完整版 Wasm。

## 命令（统一使用 pnpm）

    pnpm install            # 在仓库根目录执行，安装整个 JS/TS 工作区
    just build-web          # 编译 Wasm（wasm-bindgen + wasm-opt -Oz）并构建前端
    cd apps/web && pnpm dev # 本地开发

## 端口注入

- HttpPort：fetch（见 src/core-bridge.ts）
- StoragePort：IndexedDB / OPFS
- 监听 window 的 online / offline 事件，恢复联网后调用 flushOutbox()
- 功能显隐只看 capabilities()
