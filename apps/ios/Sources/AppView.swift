// iOS SwiftUI 壳：演示如何消费 UniFFI 生成的绑定与平台能力开关。
// 下面引用的 CoreApi / ItemView / CapabilitiesView 由 just build-ios 生成。

import SwiftUI

// MARK: - 核心桥接

@MainActor
final class CoreStore: ObservableObject {
    @Published var items: [ItemRow] = []
    @Published var pendingOps: UInt32 = 0
    @Published var capabilities: CapabilityFlags = .allDisabled

    // UniFFI 生成的对象。骨架阶段以协议形式占位，接入后替换为生成的 CoreApi。
    private let core: CoreApiProtocol

    init(core: CoreApiProtocol) {
        self.core = core
    }

    func reload() async {
        // Rust 调用放到后台线程，结果回到主线程更新 @Published
        let (rows, pending, caps) = await Task.detached { [core] in
            let items = (try? core.listItems()) ?? []
            let status = try? core.syncStatus()
            return (items, status?.pendingOps ?? 0, core.capabilities())
        }.value
        self.items = rows
        self.pendingOps = pending
        self.capabilities = caps
    }

    func add(title: String) async {
        _ = await Task.detached { [core] in try? core.createItem(title: title) }.value
        await reload()
    }

    /// 由 NWPathMonitor 回调
    func networkChanged(online: Bool) async {
        core.setOnline(online: online)
        if online { _ = try? core.flushOutbox() }
        await reload()
    }
}

// MARK: - 占位协议（接入 UniFFI 生成代码后删除）

struct ItemRow: Identifiable {
    let id: UInt64
    let title: String
    let version: UInt64
    let pendingSync: Bool
}

struct SyncStatus {
    let online: Bool
    let pendingOps: UInt32
    let conflicts: UInt32
}

struct CapabilityFlags {
    let localFileExport: Bool
    let backgroundSync: Bool
    let offlineFullDb: Bool
    let nativePush: Bool

    static let allDisabled = CapabilityFlags(localFileExport: false, backgroundSync: false, offlineFullDb: false, nativePush: false)
}

protocol CoreApiProtocol: AnyObject, Sendable {
    func listItems() throws -> [ItemRow]
    func createItem(title: String) throws -> ItemRow
    func setOnline(online: Bool)
    func flushOutbox() throws -> SyncStatus
    func syncStatus() throws -> SyncStatus
    func capabilities() -> CapabilityFlags
}

// MARK: - 视图

struct AppView: View {
    @StateObject var store: CoreStore
    @State private var draft = ""

    var body: some View {
        NavigationStack {
            List(store.items) { item in
                HStack {
                    Text(item.title)
                    Spacer()
                    if item.pendingSync {
                        Image(systemName: "arrow.triangle.2.circlepath")
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .navigationTitle("条目")
            .toolbar {
                // 按能力开关显隐，而不是判断平台
                if store.capabilities.localFileExport {
                    ToolbarItem(placement: .primaryAction) {
                        Button("导出") { /* 调用导出用例 */ }
                    }
                }
            }
            .safeAreaInset(edge: .bottom) {
                HStack {
                    TextField("新条目", text: $draft)
                    Button("添加") {
                        let title = draft
                        draft = ""
                        Task { await store.add(title: title) }
                    }
                }
                .padding()
                Text("待同步 \(store.pendingOps) 条")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
            .task { await store.reload() }
        }
    }
}
