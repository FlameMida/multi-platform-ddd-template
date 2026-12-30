# 五端六边形 DDD Monorepo 骨架

一套 **Rust 六边形内核（Ports & Adapters）+ 轻量 DDD + 五端纯原生 UI** 的 Monorepo 模板：

| 端 | UI 技术 | 接入方式 |
|---|---|---|
| 桌面（macOS / Windows / Linux） | Rust + GPUI | 直接依赖 app + 适配器，不走 FFI |
| iOS | SwiftUI | UniFFI → XCFramework + 生成的 Swift |
| Android | Jetpack Compose | UniFFI → .so（16KB 页对齐）+ 生成的 Kotlin |
| PC Web | React / Vue + Vite | binding-wasm-web 完整版 Wasm |
| 微信小程序 | 原生 TS + WXML + Skyline | binding-wasm-weapp 精简版 .wasm.br（独立分包） |

面向 **70% 联网 / 30% 离线** 场景，采用「本地缓存读 + 乐观更新 + Outbox 写队列」。

当前骨架中所有 Rust crate **只使用标准库，零第三方依赖**，因此可以离线执行 cargo test --workspace，结果为 0 警告、0 失败。GPUI、UniFFI、wasm-bindgen、rusqlite 等依赖的接入位置都已在对应文件中用注释标明。

---

## 一、架构总览

系统分为三圈，依赖只能由外向内：

~~~mermaid
flowchart LR
  subgraph IN[入站适配器 Driving Adapters]
    A1[桌面 GPUI<br/>apps/desktop]
    A2[iOS SwiftUI / Android Compose<br/>binding-uniffi]
    A3[PC Web<br/>binding-wasm-web]
    A4[微信小程序<br/>binding-wasm-weapp]
  end

  subgraph HEX[Rust 六边形核心]
    direction TB
    APP[应用层 app<br/>用例 use_cases + 端口 ports + 只读视图 views]
    DOM[领域层 domain<br/>auth / sync / items 限界上下文]
    SK[共享内核 shared-kernel<br/>强类型 ID / 时间戳 / 平台能力]
    APP --> DOM --> SK
  end

  subgraph OUT[出站适配器 Driven Adapters]
    B1[storage-sqlite<br/>桌面 / iOS / Android]
    B2[storage-memory<br/>测试与演示]
    B3[HttpPort 实现<br/>URLSession / fetch / wx.request]
    B4[EventSink<br/>推送各端 UI]
  end

  IN --> APP
  APP --> OUT
~~~

### 各层职责

- **shared-kernel（共享内核）**：所有上下文共用的最小概念。强类型 ID（UserId / ItemId / OpId）、Timestamp、PlatformKind 与 PlatformCapabilities。
- **domain（领域层，最内圈）**：纯逻辑、零 I/O，不读系统时钟。按限界上下文划分：
  - auth：Email 值对象、Session、AuthState 状态机、AuthEvent。
  - sync：OutboxOp、OutboxQueue、ConflictStrategy（LastWriteWins / VersionCheck）、SyncResult、冲突裁决函数。
  - items：示例核心业务上下文。Item 聚合根（带 version）、ItemTitle 非空值对象、ItemEvent。
  - Cargo features：default = ["auth", "sync", "items"]，weapp-lite = ["auth", "items"]。
- **app（应用层，中间圈）**：
  - ports：出站端口 trait，包括 HttpPort、StoragePort、EventSink、ClockPort。
  - use_cases：ItemService（70/30 读写与同步）、CapabilityService（平台能力查询）。
  - views：ItemView、SyncStatusView、CapabilitiesView。只保留一层只读视图，避免多层 DTO 拷贝。
- **adapters（适配器层，最外圈）**：只做协议翻译，不写业务规则。
  - 出站：storage-memory（完整内存实现）、storage-sqlite（WAL 表结构 + 骨架）。
  - 入站：binding-uniffi、binding-wasm-web、binding-wasm-weapp。
- **apps（五端 UI 壳）**：只负责渲染与系统能力。

---

## 二、依赖方向规则（编译期强制）

~~~text
apps / adapters  ->  app  ->  domain  ->  shared-kernel
~~~

- domain 只能依赖 shared-kernel，不能依赖 app 或任何适配器。
- app 只能依赖 domain 与 shared-kernel，通过 trait 使用存储和网络，不知道具体实现。
- 适配器和 apps 可以依赖 app，反向依赖会直接编译失败。

用下面的命令核对（已验证）：

~~~bash
cargo tree -p shared-kernel --edges normal   # 无内部依赖
cargo tree -p domain --edges normal          # 只有 shared-kernel
cargo tree -p app --edges normal             # 只有 domain、shared-kernel
cargo tree -p storage-sqlite --edges normal  # app、domain、shared-kernel
~~~

---

## 三、70% 联网 / 30% 离线：Outbox 同步流程

实现位于 crates/app/src/use_cases/item_service.rs。

### 读：SWR（Stale-While-Revalidate）

1. list_items() 先读本地 StoragePort 缓存，UI 可以立即显示。
2. 如果 HttpPort::is_online() 为 true，就从服务端拉取最新条目并回写本地，然后返回最新视图。
3. 本地仍有未同步 Outbox 操作的条目不会被服务端数据覆盖，避免乐观更新被冲掉。
4. 拉取失败时直接退回本地缓存，读取不会因此失败。

### 写：乐观更新 + Outbox

1. 用领域层校验输入（例如 ItemTitle 不能为空）。
2. 立即更新本地存储，并通过 EventSink 通知 UI，做到零延迟手感。
3. 同时向 Outbox 追加一条 OutboxOp，记录 base_version（本地修改所基于的服务端版本）。
4. 联网时立即调用 flush_outbox()；离线时操作留在队列中，并发出 SyncDeferred 事件。

### 网络恢复：flush_outbox()

1. 按入队顺序逐条重放。
2. 服务端接受：删除该操作；如果同一条目还有后续操作，把后续操作的 base_version 推进到服务端新版本，这样同一条目的连续离线修改不会被误判为冲突。
3. 服务端版本比 base_version 新：判定为冲突，按策略处理：
   - **LastWriteWins**：比较本地写入时间与服务端更新时间。本地较新就强制覆盖服务端；服务端较新就丢弃该条目的本地待同步操作，并用服务端版本覆盖本地。
   - **VersionCheck**：发出 ConflictDetected 事件，操作保留在队列中等待用户裁决。UI 调用 resolve_conflict_manually(id, keep_local) 选择保留本地或接受服务端。
4. 重放过程中断网：记录尝试次数，停止重放，剩余操作留到下次。

### 冲突与一致性粒度

Item 聚合根是最小一致性单元，version 是冲突检测的依据。每次修改都会让 version 加 1。

---

## 四、PlatformCapabilities：统一隐藏小程序受限功能

定义位于 crates/shared-kernel/src/capabilities.rs：

~~~rust
pub struct PlatformCapabilities {
    pub local_file_export: bool,   // 桌面/App/Web: true, 小程序: false
    pub background_sync: bool,     // 桌面/App: true, Web/小程序: false
    pub offline_full_db: bool,     // 桌面/App/Web: true, 小程序: false
    pub native_push: bool,         // 桌面/App: true, Web/小程序: false
}
~~~

各端启动时通过 CapabilityService::new(PlatformKind::...) 取得能力表。UI 只判断 caps.local_file_export 之类的开关，不写平台判断。示例见 apps/weapp/pages/index/index.wxml 中的 wx:if="{{caps.localFileExport}}"。

小程序体积控制：binding-wasm-weapp 以 default-features = false, features = ["weapp-lite"] 依赖 domain 和 app，不编译 sync 上下文；再配合 profile.release-wasm、wasm-opt -Oz 和 brotli -q 11，目标是 .wasm.br 小于 500KB。

---

## 五、目录树

~~~text
multi-platform-ddd-monorepo/
├── apps/
│   ├── android/
│   │   ├── app/
│   │   │   └── src/
│   │   │       └── main/
│   │   │           └── java/
│   │   │               └── com/
│   │   │                   └── example/
│   │   │                       └── app/
│   │   │                           └── AppScreen.kt  # Compose 消费 UniFFI + close() 生命周期
│   │   └── README.md
│   ├── desktop/
│   │   ├── src/
│   │   │   ├── ui/
│   │   │   │   └── mod.rs  # UI 模块（标注 GPUI 接入位置）
│   │   │   └── main.rs  # 桌面端入口（在线 / 离线演示）
│   │   └── Cargo.toml
│   ├── ios/
│   │   ├── Sources/
│   │   │   └── AppView.swift  # SwiftUI 消费 UniFFI + 能力开关
│   │   └── README.md
│   ├── weapp/
│   │   ├── pages/
│   │   │   └── index/
│   │   │       ├── index.json
│   │   │       ├── index.ts
│   │   │       └── index.wxml  # 按能力开关显隐
│   │   ├── subpackages/
│   │   │   └── core/
│   │   │       └── wasm-loader.ts  # WXWebAssembly.instantiate 加载 .wasm.br
│   │   ├── app.json  # 声明 subpackages/core 独立分包
│   │   ├── app.ts
│   │   ├── package.json
│   │   ├── sitemap.json
│   │   └── tsconfig.json
│   └── web/
│       ├── src/
│       │   └── core-bridge.ts  # fetch + IndexedDB 端口注入
│       ├── README.md
│       └── package.json
├── crates/
│   ├── adapters/
│   │   ├── binding-uniffi/
│   │   │   ├── src/
│   │   │   │   └── lib.rs  # iOS / Android UniFFI 门面骨架
│   │   │   └── Cargo.toml
│   │   ├── binding-wasm-weapp/
│   │   │   ├── src/
│   │   │   │   └── lib.rs  # 微信小程序精简版 Wasm 门面骨架
│   │   │   └── Cargo.toml
│   │   ├── binding-wasm-web/
│   │   │   ├── src/
│   │   │   │   └── lib.rs  # PC Web 完整版 Wasm 门面骨架
│   │   │   └── Cargo.toml
│   │   ├── storage-memory/
│   │   │   ├── src/
│   │   │   │   └── lib.rs  # 内存版 StoragePort / HttpPort（可 set_online）/ EventSink / ClockPort
│   │   │   ├── tests/
│   │   │   │   └── hexagonal_offline_flow.rs  # 六边形离线同步集成测试
│   │   │   └── Cargo.toml
│   │   └── storage-sqlite/
│   │       ├── migrations/
│   │       │   └── 001_init.sql  # WAL 建表：items + outbox_ops
│   │       ├── src/
│   │       │   └── lib.rs  # SQLite StoragePort 骨架
│   │       └── Cargo.toml
│   ├── app/
│   │   ├── src/
│   │   │   ├── ports/
│   │   │   │   ├── clock.rs  # ClockPort
│   │   │   │   ├── events.rs  # EventSink + AppEvent
│   │   │   │   ├── http.rs  # HttpPort（fetch / push_op）
│   │   │   │   ├── mod.rs
│   │   │   │   ├── shared.rs  # 端口的 Arc 转发实现
│   │   │   │   └── storage.rs  # StoragePort（items 缓存 + outbox_ops）
│   │   │   ├── use_cases/
│   │   │   │   ├── capability_service.rs  # 平台能力查询
│   │   │   │   ├── item_service.rs  # 70% 联网 / 30% 离线读写与 flush_outbox
│   │   │   │   └── mod.rs
│   │   │   ├── views/
│   │   │   │   └── mod.rs  # ItemView / SyncStatusView / CapabilitiesView
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   ├── domain/
│   │   ├── src/
│   │   │   ├── auth/
│   │   │   │   └── mod.rs  # Session / AuthState / Email / AuthEvent
│   │   │   ├── items/
│   │   │   │   └── mod.rs  # 示例业务上下文：Item 聚合根 / ItemTitle / ItemEvent
│   │   │   ├── sync/
│   │   │   │   └── mod.rs  # OutboxOp / OutboxQueue / ConflictStrategy / SyncResult
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   └── shared-kernel/
│       ├── src/
│       │   ├── capabilities.rs  # PlatformKind + PlatformCapabilities
│       │   ├── ids.rs  # 强类型 ID：UserId / ItemId / OpId
│       │   ├── lib.rs
│       │   └── time.rs  # 统一时间戳 Timestamp
│       └── Cargo.toml
├── packages/
│   └── shared-ts/
│       ├── src/
│       │   └── index.ts  # Web 与小程序共用 TS 类型
│       └── package.json
├── .gitignore  # 忽略 target、node_modules 等
├── Cargo.lock  # 依赖锁文件（当前无第三方依赖）
├── Cargo.toml  # Rust Workspace 根配置（含 release-mobile / release-wasm 体积优化 profile）
├── README.md  # 架构说明、依赖规则、目录树、快速开始、GitHub 模板用法
├── justfile  # 统一构建入口（test-core / dev-desktop / build-ios / build-android / build-web / build-weapp）
└── pnpm-workspace.yaml  # JS/TS 工作区（apps/web、apps/weapp、packages/*）
~~~

---

## 六、快速开始

~~~bash
# 运行全部单测与六边形集成测试
cargo test --workspace

# 运行桌面端演示（在线写入 → 断网乐观写入 → 恢复网络重放 Outbox）
cargo run -p desktop

# 使用 just 统一入口
just test-core
just dev-desktop
just check

# 各端产物（需要对应工具链：Xcode / cargo-ndk / wasm-bindgen / wasm-opt / brotli）
just build-ios
just build-android      # 已带 -C link-arg=-Wl,-z,max-page-size=16384
just build-web          # wasm-bindgen --target web + wasm-opt -Oz
just build-weapp        # wasm-opt -Oz + brotli -q 11

# JS/TS 工作区（统一使用 pnpm）
pnpm install
cd apps/web && pnpm dev
cd apps/weapp && pnpm typecheck
~~~

集成测试 crates/adapters/storage-memory/tests/hexagonal_offline_flow.rs 覆盖：

- 联网时的创建、更新与 SWR 读穿透；
- 离线乐观写入进入 Outbox，恢复网络后 flush_outbox 同步完成；
- 同一条目的连续离线修改按顺序重放；
- LWW 下远端较新 / 本地较新两种裁决；
- VersionCheck 下等待用户裁决，以及用户选择保留本地或接受远端；
- 微信小程序 PlatformCapabilities 隐藏受限功能。

---

## 七、作为 GitHub 模板使用

1. 把本仓库推送到 GitHub 后，在仓库 Settings 中勾选 **Template repository**。
2. 之后点击 **Use this template** 即可创建自己的项目仓库。
3. 替换示例业务上下文 items：
   - 在 crates/domain/src/ 下新建你的业务上下文目录（例如 notes/、orders/），定义聚合根、值对象、领域事件，并在 domain/src/lib.rs 中声明模块和对应 feature。
   - 在 crates/app/src/ports/ 中按需扩展 StoragePort / HttpPort，在 use_cases/ 中编写业务用例，在 views/ 中补充只读视图。
   - 在 storage-sqlite/migrations/ 中新增迁移脚本，替换 items 表。
   - 同步更新各绑定层（binding-uniffi / binding-wasm-web / binding-wasm-weapp）暴露的方法，以及五端 UI。
   - 全局替换包名、Android 包名 com.example.app 等占位名称。
4. 需要真实基础设施时，取消根 Cargo.toml 与各适配器 Cargo.toml 中注释掉的第三方依赖，再按文件内注释接入。

---

## 八、当前骨架的边界

- apps/desktop 目前是终端演示壳，注释中标明了接入 gpui / gpui-component 的位置。
- storage-sqlite 提供 WAL 建表脚本和 StoragePort 骨架，调用时返回 Unsupported，等待接入 rusqlite。
- binding-uniffi、binding-wasm-web、binding-wasm-weapp 是可编译的门面骨架，目前内部使用内存适配器或纯校验函数，注释中标明了 uniffi / wasm-bindgen 的接入写法。
- iOS、Android、Web、小程序壳是示例代码，依赖各自平台工具链，未在本环境中编译。
- VersionCheck 策略下「等待用户裁决」的状态目前保存在内存中，接入 SQLite 时可持久化。
