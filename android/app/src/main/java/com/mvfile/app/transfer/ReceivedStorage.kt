package com.mvfile.app.transfer

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import androidx.documentfile.provider.DocumentFile
import com.mvfile.app.core.uniqueName
import java.io.File
import java.io.IOException

/** A file that reached its final, user-visible destination. */
data class SavedFile(
    val uri: Uri,
    val name: String,
    /** Directory the file was placed in, e.g. `Downloads/mvFile/Camera`. */
    val folderLabel: String,
    /** Full label including the final name, e.g. `Downloads/mvFile/report.pdf`. */
    val displayPath: String,
)

/**
 * Places verified files where the user can actually reach them.
 *
 * Preferred destination is a Storage Access Framework tree chosen in Settings.
 * Without one, files go to the public Downloads collection under `mvFile/`
 * (Android 10+), or to app-specific external storage on older releases.
 */
class ReceivedStorage(
    private val context: Context,
    private val treeUri: () -> Uri?,
) {
    companion object {
        const val DEFAULT_FOLDER = "mvFile"
        const val DEFAULT_LABEL = "Downloads/$DEFAULT_FOLDER"
        private const val BUFFER_SIZE = 128 * 1024

        /** Split a sanitized relative path into its segments. */
        fun segments(relative: String): List<String> =
            relative.split('/').map { it.trim() }.filter { it.isNotEmpty() }

        fun mimeFor(name: String): String {
            val extension = name.substringAfterLast('.', "").lowercase()
            if (extension.isEmpty()) return "application/octet-stream"
            return MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension)
                ?: "application/octet-stream"
        }
    }

    private val lock = Any()

    /** Human-readable destination currently in effect. */
    fun destinationLabel(): String {
        val tree = treeUri() ?: return DEFAULT_LABEL
        val name = runCatching { DocumentFile.fromTreeUri(context, tree)?.name }.getOrNull()
        return if (name.isNullOrBlank()) "Selected folder" else name
    }

    fun publish(temp: File, relative: String): SavedFile {
        val segments = segments(relative)
        if (segments.isEmpty()) throw IOException("unsafe path: $relative")
        val tree = treeUri()
        if (tree != null) {
            val saved = runCatching { publishToTree(tree, temp, segments) }.getOrNull()
            if (saved != null) return saved
        }
        return publishToDefault(temp, segments)
    }

    fun delete(saved: SavedFile) {
        runCatching {
            if (saved.uri.scheme == "content") {
                context.contentResolver.delete(saved.uri, null, null)
            } else {
                File(saved.uri.path ?: return).delete()
            }
        }
    }

    private fun publishToTree(tree: Uri, temp: File, segments: List<String>): SavedFile =
        synchronized(lock) {
            val resolver = context.contentResolver
            var parentId = DocumentsContract.getTreeDocumentId(tree)
            for (segment in segments.dropLast(1)) {
                parentId = ensureChildDirectory(tree, parentId, segment)
            }
            val wanted = segments.last()
            val existing = childNames(tree, parentId)
            val name = uniqueName(existing, wanted)
            val parentUri = DocumentsContract.buildDocumentUriUsingTree(tree, parentId)
            val document = DocumentsContract.createDocument(resolver, parentUri, mimeFor(name), name)
                ?: throw IOException("cannot create $name in the selected folder")
            try {
                resolver.openOutputStream(document, "w")?.use { output ->
                    temp.inputStream().use { input -> input.copyTo(output, BUFFER_SIZE) }
                    output.flush()
                } ?: throw IOException("cannot write $name in the selected folder")
            } catch (err: Exception) {
                runCatching { DocumentsContract.deleteDocument(resolver, document) }
                throw err
            }
            val rootName = runCatching { DocumentFile.fromTreeUri(context, tree)?.name }
                .getOrNull() ?: "Selected folder"
            val folder = (listOf(rootName) + segments.dropLast(1)).joinToString("/")
            SavedFile(
                uri = document,
                name = name,
                folderLabel = folder,
                displayPath = "$folder/$name",
            )
        }

    private fun ensureChildDirectory(tree: Uri, parentId: String, name: String): String {
        val resolver = context.contentResolver
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId)
        resolver.query(
            children,
            arrayOf(
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE,
            ),
            null,
            null,
            null,
        )?.use { cursor ->
            while (cursor.moveToNext()) {
                val isDir = cursor.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR
                if (isDir && cursor.getString(1) == name) return cursor.getString(0)
            }
        }
        val parentUri = DocumentsContract.buildDocumentUriUsingTree(tree, parentId)
        val created = DocumentsContract.createDocument(
            resolver,
            parentUri,
            DocumentsContract.Document.MIME_TYPE_DIR,
            name,
        ) ?: throw IOException("cannot create folder $name")
        return DocumentsContract.getDocumentId(created)
    }

    private fun childNames(tree: Uri, parentId: String): Set<String> {
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId)
        val names = HashSet<String>()
        context.contentResolver.query(
            children,
            arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME),
            null,
            null,
            null,
        )?.use { cursor ->
            while (cursor.moveToNext()) cursor.getString(0)?.let(names::add)
        }
        return names
    }

    private fun publishToDefault(temp: File, segments: List<String>): SavedFile {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) return publishToMediaStore(temp, segments)
        return publishToPrivate(temp, segments)
    }

    private fun publishToMediaStore(temp: File, segments: List<String>): SavedFile {
        val resolver = context.contentResolver
        val collection = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        val relativePath = (listOf("Download", DEFAULT_FOLDER) + segments.dropLast(1))
            .joinToString("/") + "/"
        val name = uniqueName(existingMediaNames(collection, relativePath), segments.last())
        val pending = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, mimeFor(name))
            put(MediaStore.MediaColumns.RELATIVE_PATH, relativePath)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val uri = resolver.insert(collection, pending)
            ?: throw IOException("cannot create $name in Downloads/$DEFAULT_FOLDER")
        try {
            resolver.openOutputStream(uri)?.use { output ->
                temp.inputStream().use { input -> input.copyTo(output, BUFFER_SIZE) }
                output.flush()
            } ?: throw IOException("cannot write $name in Downloads/$DEFAULT_FOLDER")
            val done = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
            resolver.update(uri, done, null, null)
        } catch (err: Exception) {
            runCatching { resolver.delete(uri, null, null) }
            throw err
        }
        val folder = (listOf("Downloads", DEFAULT_FOLDER) + segments.dropLast(1)).joinToString("/")
        return SavedFile(uri, name, folder, "$folder/$name")
    }

    private fun existingMediaNames(collection: Uri, relativePath: String): Set<String> {
        val names = HashSet<String>()
        context.contentResolver.query(
            collection,
            arrayOf(MediaStore.MediaColumns.DISPLAY_NAME),
            "${MediaStore.MediaColumns.RELATIVE_PATH}=?",
            arrayOf(relativePath),
            null,
        )?.use { cursor ->
            while (cursor.moveToNext()) cursor.getString(0)?.let(names::add)
        }
        return names
    }

    /** Last-resort destination on Android 9 and older when no folder was chosen. */
    private fun publishToPrivate(temp: File, segments: List<String>): SavedFile {
        val root = File(
            context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir,
            DEFAULT_FOLDER,
        )
        var target = File(root, segments.joinToString("/"))
        target.parentFile?.mkdirs()
        if (target.exists()) {
            val parent = target.parentFile ?: root
            target = File(parent, uniqueName(parent.list()?.toSet() ?: emptySet(), target.name))
        }
        if (!temp.renameTo(target)) {
            target.outputStream().use { output ->
                temp.inputStream().use { input -> input.copyTo(output, BUFFER_SIZE) }
            }
            temp.delete()
        }
        // The application id is frozen at its pre-rename value, so the on-disk
        // path keeps that package name even though the product is mvFile.
        val folder = "Android/data/com.filedrop.app/files/Download/$DEFAULT_FOLDER"
        return SavedFile(
            uri = Uri.fromFile(target),
            name = target.name,
            folderLabel = folder,
            displayPath = "$folder/${segments.joinToString("/")}",
        )
    }
}
