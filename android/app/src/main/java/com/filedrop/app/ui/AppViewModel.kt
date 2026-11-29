package com.filedrop.app.ui

import android.app.Application
import android.content.Intent
import android.net.Uri
import androidx.documentfile.provider.DocumentFile
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.filedrop.app.FileDropApplication
import com.filedrop.app.data.SelectedFile
import com.filedrop.app.data.SettingsStore
import com.filedrop.app.data.ThemeMode
import com.filedrop.app.data.TransferRepository
import com.filedrop.app.data.collectDirectory
import com.filedrop.app.data.querySelection
import com.filedrop.app.organizer.OrganizerEngine
import com.filedrop.app.organizer.OrganizerUiState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class OrganizerController(private val engine: OrganizerEngine) {
    private val _state = MutableStateFlow(
        OrganizerUiState(
            treeUri = engine.selectedTree()?.toString(),
            undoAvailable = engine.undoCount(),
        ),
    )
    val state: StateFlow<OrganizerUiState> = _state

    fun chooseTree(uri: Uri, context: android.content.Context) {
        engine.selectTree(uri)
        val name = DocumentFile.fromTreeUri(context, uri)?.name
        _state.value = _state.value.copy(treeUri = uri.toString(), treeName = name, plan = null, error = null)
        scan()
    }

    fun scan() {
        val raw = _state.value.treeUri ?: return
        _state.value = _state.value.copy(scanning = true, error = null, message = null)
        kotlinx.coroutines.CoroutineScope(Dispatchers.IO).launch {
            val result = engine.scan(Uri.parse(raw))
            _state.value = result.fold(
                onSuccess = { plan ->
                    _state.value.copy(
                        scanning = false,
                        plan = plan,
                        treeName = plan.rootName,
                        undoAvailable = engine.undoCount(),
                        error = null,
                    )
                },
                onFailure = {
                    _state.value.copy(scanning = false, error = it.message ?: "Scan failed")
                },
            )
        }
    }

    fun execute() {
        val plan = _state.value.plan ?: return
        if (plan.files.isEmpty() || _state.value.executing) return
        _state.value = _state.value.copy(executing = true, progress = 0, error = null, message = null)
        kotlinx.coroutines.CoroutineScope(Dispatchers.IO).launch {
            val result = engine.execute(plan) { moved ->
                _state.value = _state.value.copy(progress = moved)
            }
            _state.value = result.fold(
                onSuccess = { moved ->
                    _state.value.copy(
                        executing = false,
                        plan = null,
                        message = "Moved $moved files. Undo is available.",
                        undoAvailable = engine.undoCount(),
                    )
                },
                onFailure = {
                    _state.value.copy(
                        executing = false,
                        error = it.message ?: "Could not move files",
                        undoAvailable = engine.undoCount(),
                    )
                },
            )
        }
    }

    fun undo() {
        if (_state.value.executing) return
        _state.value = _state.value.copy(executing = true, error = null)
        kotlinx.coroutines.CoroutineScope(Dispatchers.IO).launch {
            val result = engine.undo()
            _state.value = result.fold(
                onSuccess = { count ->
                    _state.value.copy(
                        executing = false,
                        message = if (count == 0) "Nothing to undo" else "Restored $count files.",
                        undoAvailable = engine.undoCount(),
                    )
                },
                onFailure = {
                    _state.value.copy(executing = false, error = it.message ?: "Undo failed")
                },
            )
            if (result.isSuccess) scan()
        }
    }

    fun clearNotice() {
        _state.value = _state.value.copy(message = null, error = null)
    }
}

class AppViewModel(application: Application) : AndroidViewModel(application) {
    private val graph = (application as FileDropApplication).graph
    val repository: TransferRepository = graph.repository
    private val settingsStore: SettingsStore = graph.settings
    val settings = settingsStore.settings
    val organizer = OrganizerController(OrganizerEngine(application))

    private val _selectedFiles = MutableStateFlow<List<SelectedFile>>(emptyList())
    val selectedFiles: StateFlow<List<SelectedFile>> = _selectedFiles
    private val _selecting = MutableStateFlow(false)
    val selecting: StateFlow<Boolean> = _selecting

    fun addDocuments(uris: List<Uri>) {
        if (uris.isEmpty()) return
        _selecting.value = true
        viewModelScope.launch(Dispatchers.IO) {
            val additions = uris.mapNotNull { querySelection(getApplication(), it) }
            _selectedFiles.value = (_selectedFiles.value + additions).distinctBy { it.uri }
            _selecting.value = false
        }
    }

    fun addFolder(uri: Uri) {
        _selecting.value = true
        viewModelScope.launch(Dispatchers.IO) {
            val files = collectDirectory(getApplication(), uri)
            if (files.isEmpty()) {
                repository.postMessage("No readable files in that folder")
            } else {
                _selectedFiles.value = (_selectedFiles.value + files).distinctBy { it.uri }
            }
            _selecting.value = false
        }
    }

    fun removeSelected(index: Int) {
        _selectedFiles.value = _selectedFiles.value.toMutableList().also {
            if (index in it.indices) it.removeAt(index)
        }
    }

    fun clearSelected() {
        _selectedFiles.value = emptyList()
    }

    fun sendSelected(): Result<Unit> {
        val result = repository.send(_selectedFiles.value)
        if (result.isSuccess) _selectedFiles.value = emptyList()
        result.exceptionOrNull()?.let { repository.postMessage(it.message ?: "Could not send") }
        return result
    }

    fun refresh() {
        repository.refreshDiscovery()
    }

    fun setDeviceName(value: String) = settingsStore.updateDeviceName(value)

    fun setPort(value: Int) {
        settingsStore.updatePort(value)
        repository.restartReceiver()
    }

    fun setTheme(mode: ThemeMode) = settingsStore.updateTheme(mode)

    /** Persist the receive folder and the write grant that comes with the picker. */
    fun setReceiveTreeUri(uri: Uri?) {
        if (uri != null) {
            runCatching {
                getApplication<Application>().contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
                )
            }
        }
        settingsStore.setReceiveTreeUri(uri?.toString())
    }

    /** Name of the folder received files land in, for display. */
    suspend fun receiveFolderLabel(): String {
        val uri = settingsStore.settings.value.receiveTreeUri?.let(Uri::parse)
            ?: return com.filedrop.app.transfer.ReceivedStorage.DEFAULT_LABEL
        return withContext(Dispatchers.IO) {
            runCatching { DocumentFile.fromTreeUri(getApplication(), uri)?.name }.getOrNull()
                ?: com.filedrop.app.transfer.ReceivedStorage.DEFAULT_LABEL
        }
    }

    fun setReceiverEnabled(enabled: Boolean) {
        settingsStore.setReceiverEnabled(enabled)
        if (enabled) {
            com.filedrop.app.service.TransferService.start(getApplication())
        } else {
            repository.stopReceiver()
            com.filedrop.app.service.TransferService.stop(getApplication())
        }
    }

    suspend fun probe(host: String, port: Int) = repository.probeManual(host, port)

    suspend fun pair(peer: com.filedrop.app.core.PeerDevice, code: String) = repository.pair(peer, code)
}
