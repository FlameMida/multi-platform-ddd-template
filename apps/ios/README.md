# iOS 端（SwiftUI）

iOS 端是纯原生 UI 壳，通过 UniFFI 生成的 Swift 绑定调用 Rust 核心。

## 接入步骤

1. 在仓库根目录执行 just build-ios，生成：
   - apps/ios/Frameworks/AppCore.xcframework（真机 arm64 + 模拟器 arm64/x86_64）
   - apps/ios/Generated/ 下的 Swift 绑定与 C 头文件 / modulemap
2. 用 Xcode 新建 SwiftUI App，把 AppCore.xcframework 拖入工程并设为 Embed & Sign。
3. 把 Generated 中的 .swift 文件加入 target，并在 Bridging Header 中引入生成的头文件。
4. 参考 Sources/AppView.swift 调用核心 API。

## 约定

- Rust 的同步方法在 Swift 中可包装为 async，放到后台 Task 执行，避免阻塞主线程。
- 网络状态由 NWPathMonitor 监听，变化时调用 core.setOnline(online:)，恢复联网后调用 flushOutbox()。
- HttpPort 建议由 Swift 的 URLSession 实现（省电，原生支持弱网切换与 VPN），通过 UniFFI 回调接口注入。
- 事件通过 EventSink 转为 AsyncStream，驱动 SwiftUI 刷新。
- 功能显隐只看 capabilities()，不写平台判断。
