package com.filedrop.app.data

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.util.UUID

@Serializable
data class HistoryEntry(
    val id: String = UUID.randomUUID().toString(),
    val direction: String,
    val peer: String,
    val fileCount: Int,
    val bytes: Long,
    val status: String,
    val startedAt: Long,
    val finishedAt: Long = System.currentTimeMillis(),
    val error: String? = null,
)

class HistoryStore(context: Context) {
    private val file = File(context.filesDir, "history.json")
    private val json = Json { ignoreUnknownKeys = true }
    private val _entries = MutableStateFlow<List<HistoryEntry>>(emptyList())
    val entries: StateFlow<List<HistoryEntry>> = _entries

    init {
        runCatching {
            if (file.isFile) {
                _entries.value = json.decodeFromString<List<HistoryEntry>>(file.readText())
                    .takeLast(500)
            }
        }
    }

    fun add(entry: HistoryEntry) {
        val next = (_entries.value + entry).takeLast(500)
        _entries.value = next
        runCatching { file.writeText(json.encodeToString(next)) }
    }
}
