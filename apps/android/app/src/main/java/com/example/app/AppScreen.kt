// Android Jetpack Compose 壳：演示如何消费 UniFFI 生成的绑定与平台能力开关。
// 下面引用的 CoreApi / ItemView 等类型由 just build-android 生成到 uniffi 包中。

package com.example.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// ---- 占位类型（接入 UniFFI 生成代码后替换为 uniffi.binding_uniffi.*）----

data class ItemView(val id: ULong, val title: String, val version: ULong, val pendingSync: Boolean)
data class SyncStatusView(val online: Boolean, val pendingOps: UInt, val conflicts: UInt)
data class CapabilitiesView(
    val localFileExport: Boolean,
    val backgroundSync: Boolean,
    val offlineFullDb: Boolean,
    val nativePush: Boolean,
)

/** UniFFI 生成的 CoreApi 实现 AutoCloseable。 */
interface CoreApi : AutoCloseable {
    fun listItems(): List<ItemView>
    fun createItem(title: String): ItemView
    fun setOnline(online: Boolean)
    fun flushOutbox(): SyncStatusView
    fun syncStatus(): SyncStatusView
    fun capabilities(): CapabilitiesView
}

// ---- ViewModel ----

data class ScreenState(
    val items: List<ItemView> = emptyList(),
    val pendingOps: UInt = 0u,
    val caps: CapabilitiesView? = null,
)

class ItemsViewModel(private val core: CoreApi) : ViewModel() {
    private val _state = MutableStateFlow(ScreenState())
    val state: StateFlow<ScreenState> = _state

    // UniFFI 的同步方法包装为 suspend，切到 IO 线程执行
    private suspend fun refresh() = withContext(Dispatchers.IO) {
        val items = core.listItems()
        val status = core.syncStatus()
        val caps = core.capabilities()
        _state.value = ScreenState(items, status.pendingOps, caps)
    }

    fun load() = viewModelScope.launch { refresh() }

    fun add(title: String) = viewModelScope.launch {
        withContext(Dispatchers.IO) { core.createItem(title) }
        refresh()
    }

    /** 由 ConnectivityManager.NetworkCallback 调用 */
    fun onNetworkChanged(online: Boolean) = viewModelScope.launch {
        withContext(Dispatchers.IO) {
            core.setOnline(online)
            if (online) core.flushOutbox()
        }
        refresh()
    }

    override fun onCleared() {
        // ViewModel 销毁时释放 Rust 侧对象
        core.close()
        super.onCleared()
    }
}

// ---- Compose UI ----

@Composable
fun AppScreen(viewModel: ItemsViewModel) {
    val state by viewModel.state.collectAsState()
    var draft by remember { mutableStateOf("") }

    DisposableEffect(Unit) {
        viewModel.load()
        onDispose { /* CoreApi 的生命周期由 ViewModel.onCleared 负责 close() */ }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("条目") },
                actions = {
                    // 按能力开关显隐，而不是判断平台
                    if (state.caps?.localFileExport == true) {
                        TextButton(onClick = { /* 调用导出用例 */ }) { Text("导出") }
                    }
                },
            )
        },
    ) { padding ->
        Column(Modifier.padding(padding).padding(16.dp)) {
            Row {
                OutlinedTextField(value = draft, onValueChange = { draft = it }, modifier = Modifier.weight(1f))
                Button(onClick = { viewModel.add(draft); draft = "" }) { Text("添加") }
            }
            Text("待同步 ${state.pendingOps} 条", style = MaterialTheme.typography.bodySmall)
            LazyColumn {
                items(state.items, key = { it.id.toLong() }) { item ->
                    ListItem(
                        headlineContent = { Text(item.title) },
                        trailingContent = { if (item.pendingSync) Text("待同步") },
                    )
                }
            }
        }
    }
}
