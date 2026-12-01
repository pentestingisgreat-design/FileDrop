package com.mvfile.app.organizer

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import androidx.documentfile.provider.DocumentFile
import com.mvfile.app.core.copySharedPreferences
import com.mvfile.app.core.formatBytes
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.util.Locale

enum class Category(val label: String) {
    DOCUMENTS("Documents"),
    IMAGES("Images"),
    VIDEOS("Videos"),
    AUDIO("Audio"),
    ARCHIVES("Archives"),
    INSTALLERS("Installers"),
    CODE("Code"),
    OTHER("Other"),
}

data class OrganizerFile(
    val uri: Uri,
    val name: String,
    val size: Long,
    val category: Category,
    val targetName: String,
)

data class OrganizerPlan(
    val treeUri: Uri,
    val rootName: String,
    val files: List<OrganizerFile>,
    val totalBytes: Long,
    val largeFiles: List<OrganizerFile>,
) {
    val groups: Map<Category, Int>
        get() = files.groupingBy { it.category }.eachCount()
}

data class OrganizerUiState(
    val treeUri: String? = null,
    val treeName: String? = null,
    val scanning: Boolean = false,
    val plan: OrganizerPlan? = null,
    val executing: Boolean = false,
    val progress: Int = 0,
    val message: String? = null,
    val error: String? = null,
    val undoAvailable: Int = 0,
)

@Serializable
private data class MoveRecord(
    val sourceParent: String,
    val sourceUri: String,
    val targetParent: String,
    val targetUri: String,
    val name: String,
    val newName: String,
)

@Serializable
private data class JournalBatch(val createdAt: Long, val moves: List<MoveRecord>)

class OrganizerEngine(private val context: Context) {
    private val json = Json { ignoreUnknownKeys = true }
    private val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    init {
        // Carry over the previously granted folder and undo journal once.
        if (prefs.all.isEmpty()) {
            val legacy = context.getSharedPreferences(LEGACY_PREFS_NAME, Context.MODE_PRIVATE)
            if (legacy.all.isNotEmpty()) {
                copySharedPreferences(legacy, prefs)
            }
        }
    }

    fun selectTree(uri: Uri) {
        runCatching {
            context.contentResolver.takePersistableUriPermission(
                uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
            )
        }
        prefs.edit().putString("tree_uri", uri.toString()).apply()
    }

    fun selectedTree(): Uri? = prefs.getString("tree_uri", null)?.let(Uri::parse)

    fun undoCount(): Int = loadJournal().lastOrNull()?.moves?.size ?: 0

    suspend fun scan(uri: Uri): Result<OrganizerPlan> = withContext(Dispatchers.IO) {
        runCatching {
            val root = DocumentFile.fromTreeUri(context, uri)
                ?: throw IllegalStateException("Folder access was revoked")
            if (!root.canRead()) throw IllegalStateException("Cannot read the selected folder")
            val files = root.listFiles()
                .filter { it.isFile }
                .map { doc ->
                    val name = doc.name ?: "Unnamed"
                    val size = doc.length().coerceAtLeast(0)
                    val category = categorize(name)
                    OrganizerFile(doc.uri, name, size, category, name)
                }
                .sortedWith(compareBy({ it.category.ordinal }, { it.name.lowercase(Locale.US) }))
            OrganizerPlan(
                treeUri = uri,
                rootName = root.name ?: "Downloads",
                files = files,
                totalBytes = files.sumOf { it.size },
                largeFiles = files.filter { it.size >= 100L * 1024 * 1024 }.sortedByDescending { it.size },
            )
        }
    }

    suspend fun execute(
        plan: OrganizerPlan,
        onProgress: (Int) -> Unit,
    ): Result<Int> = withContext(Dispatchers.IO) {
        runCatching {
            val root = DocumentFile.fromTreeUri(context, plan.treeUri)
                ?: throw IllegalStateException("Folder access was revoked")
            val folderCache = HashMap<Category, DocumentFile>()
            val moves = ArrayList<MoveRecord>()
            var moved = 0
            for (file in plan.files) {
                val categoryFolder = folderCache.getOrPut(file.category) {
                    root.findFile(file.category.label)?.takeIf { it.isDirectory }
                        ?: root.createDirectory(file.category.label)
                        ?: throw IllegalStateException("Cannot create ${file.category.label} folder")
                }
                if (!categoryFolder.canWrite()) throw IllegalStateException("Cannot write to ${file.category.label}")
                val source = DocumentFile.fromSingleUri(context, file.uri)
                if (source == null || !source.exists()) continue
                if (source.parentFile?.uri == categoryFolder.uri) continue
                val result = moveDocument(root, categoryFolder, source)
                if (result != null) {
                    moves.add(
                        MoveRecord(
                            sourceParent = root.uri.toString(),
                            sourceUri = file.uri.toString(),
                            targetParent = categoryFolder.uri.toString(),
                            targetUri = result.uri.toString(),
                            name = file.name,
                            newName = result.name ?: file.name,
                        ),
                    )
                    moved++
                    onProgress(moved)
                }
            }
            if (moves.isNotEmpty()) appendJournal(JournalBatch(System.currentTimeMillis(), moves))
            moved
        }
    }

    suspend fun undo(): Result<Int> = withContext(Dispatchers.IO) {
        runCatching {
            val batches = loadJournal()
            val batch = batches.lastOrNull() ?: return@runCatching 0
            var restored = 0
            val remaining = ArrayList<MoveRecord>()
            for (record in batch.moves.asReversed()) {
                val target = findDocument(Uri.parse(record.targetUri), Uri.parse(record.targetParent), record.newName)
                if (target == null) continue
                val originalParent = DocumentFile.fromTreeUri(context, Uri.parse(record.sourceParent))
                val currentParent = DocumentFile.fromTreeUri(context, Uri.parse(record.targetParent))
                if (originalParent == null || !originalParent.canWrite() || currentParent == null) {
                    remaining.add(0, record)
                    continue
                }
                val result = moveDocument(currentParent, originalParent, target)
                if (result != null) restored++ else remaining.add(0, record)
            }
            val kept = batches.dropLast(1)
            if (remaining.isEmpty()) {
                saveJournal(kept)
            } else {
                saveJournal(kept + JournalBatch(batch.createdAt, remaining.reversed()))
            }
            restored
        }
    }

    private fun moveDocument(
        sourceParent: DocumentFile,
        targetParent: DocumentFile,
        source: DocumentFile,
    ): DocumentFile? {
        val name = source.name ?: return null
        val existing = targetParent.listFiles().mapNotNull { it.name }.toSet()
        val safeName = com.mvfile.app.core.uniqueName(existing, name)
        if (safeName == name) {
            runCatching {
                val moved = DocumentsContract.moveDocument(
                    context.contentResolver,
                    source.uri,
                    sourceParent.uri,
                    targetParent.uri,
                )
                if (moved != null) return DocumentFile.fromSingleUri(context, moved) ?: targetParent.findFile(name)
            }
        }
        // Provider-independent fallback: copy to a collision-safe name, then delete.
        val mime = source.type ?: "application/octet-stream"
        val created = targetParent.createFile(mime, safeName) ?: return null
        try {
            context.contentResolver.openInputStream(source.uri)?.use { input ->
                context.contentResolver.openOutputStream(created.uri, "wt")?.use { output ->
                    input.copyTo(output, 128 * 1024)
                } ?: throw IllegalStateException("Cannot write ${created.name}")
            } ?: throw IllegalStateException("Cannot read $name")
            if (!source.delete()) {
                created.delete()
                return null
            }
            return created
        } catch (err: Exception) {
            created.delete()
            throw err
        }
    }

    private fun findDocument(uri: Uri, parentUri: Uri, name: String): DocumentFile? {
        val direct = DocumentFile.fromSingleUri(context, uri)
        if (direct?.exists() == true) return direct
        return DocumentFile.fromTreeUri(context, parentUri)?.findFile(name)
    }

    private fun loadJournal(): List<JournalBatch> = runCatching {
        val raw = prefs.getString("journal", null) ?: return emptyList()
        json.decodeFromString<List<JournalBatch>>(raw)
    }.getOrDefault(emptyList())

    private fun saveJournal(batches: List<JournalBatch>) {
        prefs.edit().putString("journal", json.encodeToString(batches.takeLast(10))).apply()
    }

    private fun appendJournal(batch: JournalBatch) {
        saveJournal(loadJournal() + batch)
    }

    companion object {
        private const val PREFS_NAME = "mvfile_organizer"
        private const val LEGACY_PREFS_NAME = "filedrop_organizer"

        private val extensions = mapOf(
            Category.IMAGES to setOf("jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp", "svg", "tif", "tiff"),
            Category.VIDEOS to setOf("mp4", "mkv", "mov", "webm", "avi", "m4v", "3gp"),
            Category.AUDIO to setOf("mp3", "wav", "flac", "ogg", "m4a", "aac", "opus", "wma"),
            Category.DOCUMENTS to setOf("pdf", "doc", "docx", "txt", "md", "rtf", "odt", "xls", "xlsx", "csv", "ppt", "pptx", "epub"),
            Category.ARCHIVES to setOf("zip", "tar", "gz", "bz2", "xz", "7z", "rar", "zst"),
            Category.INSTALLERS to setOf("apk", "aab", "deb", "rpm", "appimage", "exe", "msi", "dmg", "pkg"),
            Category.CODE to setOf(
                "kt", "kts", "java", "py", "rs", "js", "ts", "tsx", "jsx", "go", "c", "h", "cpp", "hpp",
                "html", "css", "scss", "json", "xml", "sh", "yml", "yaml", "toml", "ipynb", "sql", "lua",
            ),
        )

        fun categorize(name: String): Category {
            val extension = name.substringAfterLast('.', "").lowercase(Locale.US)
            return extensions.entries.firstOrNull { extension in it.value }?.key ?: Category.OTHER
        }

        fun describe(file: OrganizerFile): String =
            "${file.category.label} · ${formatBytes(file.size)}"
    }

    fun lastErrorHint(): String = "Moves are per-file: originals are deleted only after a verified copy."
}
