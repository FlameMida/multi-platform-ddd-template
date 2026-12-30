# Android 端（Jetpack Compose）

Android 端是纯原生 UI 壳，通过 UniFFI 生成的 Kotlin 绑定 + JNA 加载 Rust .so。

## 接入步骤

1. 安装工具：cargo install cargo-ndk，并在 Android SDK 中安装 NDK。
2. 在仓库根目录执行 just build-android，生成：
   - app/src/main/jniLibs/<abi>/libbinding_uniffi.so（arm64-v8a / armeabi-v7a / x86_64）
   - app/src/main/java/uniffi/ 下的 Kotlin 绑定
3. 在 app/build.gradle.kts 中加入依赖：implementation("net.java.dev.jna:jna:5.14.0@aar")
4. 参考 app/src/main/java/com/example/app/AppScreen.kt 调用核心 API。

## 16KB 页对齐

Google Play 要求 64 位 .so 支持 16KB 内存页。justfile 的 build-android 已设置：

    RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"

可用 llvm-readelf -l libbinding_uniffi.so 检查 LOAD 段 Align 是否为 0x4000。

## 约定

- UniFFI 对象实现 AutoCloseable，Compose 中用 DisposableEffect 在离开组合时调用 close()。
- Rust 调用放到 Dispatchers.IO，通过 suspend 包装。
- 网络状态由 ConnectivityManager.NetworkCallback 监听，恢复联网后调用 flushOutbox()。
- 功能显隐只看 capabilities()。
