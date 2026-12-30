# 五端统一构建入口。安装 just：cargo install just
# 查看全部命令：just --list

set shell := ["bash", "-cu"]

default:
    @just --list

# ---------- 核心 ----------

# 跑全部 Rust 单测与六边形集成测试
test-core:
    cargo test --workspace

# 编译检查 + 依赖方向检查
check:
    cargo check --workspace --all-targets
    cargo tree -p domain --edges normal
    cargo tree -p app --edges normal

# 格式与静态检查
lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings

# ---------- 桌面（GPUI）----------

# 桌面端直接依赖 app + 适配器，开发期不走 FFI，调试核心逻辑最快
dev-desktop:
    cargo run -p desktop

build-desktop:
    cargo build -p desktop --profile release-desktop

# ---------- iOS（UniFFI -> XCFramework）----------

build-ios:
    rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
    cargo build -p binding-uniffi --profile release-mobile --target aarch64-apple-ios
    cargo build -p binding-uniffi --profile release-mobile --target aarch64-apple-ios-sim
    cargo build -p binding-uniffi --profile release-mobile --target x86_64-apple-ios
    cargo run -p binding-uniffi --bin uniffi-bindgen -- generate --library target/aarch64-apple-ios/release-mobile/libbinding_uniffi.a --language swift --out-dir apps/ios/Generated
    lipo -create target/aarch64-apple-ios-sim/release-mobile/libbinding_uniffi.a target/x86_64-apple-ios/release-mobile/libbinding_uniffi.a -output target/libbinding_uniffi-sim.a
    rm -rf apps/ios/Frameworks/AppCore.xcframework
    xcodebuild -create-xcframework -library target/aarch64-apple-ios/release-mobile/libbinding_uniffi.a -headers apps/ios/Generated -library target/libbinding_uniffi-sim.a -headers apps/ios/Generated -output apps/ios/Frameworks/AppCore.xcframework

# ---------- Android（UniFFI -> .so + Kotlin，16KB 页对齐）----------

build-android:
    RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384" cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o apps/android/app/src/main/jniLibs build -p binding-uniffi --profile release-mobile
    cargo run -p binding-uniffi --bin uniffi-bindgen -- generate --library apps/android/app/src/main/jniLibs/arm64-v8a/libbinding_uniffi.so --language kotlin --out-dir apps/android/app/src/main/java

# ---------- PC Web（wasm-bindgen）----------

build-web:
    cargo build -p binding-wasm-web --profile release-wasm --target wasm32-unknown-unknown
    wasm-bindgen --target web --out-dir apps/web/src/wasm target/wasm32-unknown-unknown/release-wasm/binding_wasm_web.wasm
    wasm-opt -Oz --enable-bulk-memory apps/web/src/wasm/binding_wasm_web_bg.wasm -o apps/web/src/wasm/binding_wasm_web_bg.wasm
    cd apps/web && pnpm install && pnpm build

# ---------- 微信小程序（精简 Wasm + Brotli）----------

build-weapp:
    cargo build -p binding-wasm-weapp --profile release-wasm --target wasm32-unknown-unknown
    wasm-opt -Oz --enable-bulk-memory --strip-debug target/wasm32-unknown-unknown/release-wasm/binding_wasm_weapp.wasm -o apps/weapp/subpackages/core/app_core.wasm
    brotli -f -q 11 apps/weapp/subpackages/core/app_core.wasm -o apps/weapp/subpackages/core/app_core.wasm.br
    ls -l apps/weapp/subpackages/core/app_core.wasm.br

# ---------- JS/TS ----------

pnpm-install:
    pnpm install
