package com.filedrop.app.data

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.documentfile.provider.DocumentFile
import java.util.Locale

data class SelectedFile(
    val relativePath: String,
    val size: Long,
    val uri: Uri,
)

fun querySelection(context: Context, uri: Uri): SelectedFile? {
    val resolver = context.contentResolver
    var name: String? = null
    var size = -1L
    resolver.query(uri, null, null, null, null)?.use { cursor ->
        val nameIndex = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
        val sizeIndex = cursor.getColumnIndex(OpenableColumns.SIZE)
        if (cursor.moveToFirst()) {
            if (nameIndex >= 0) name = cursor.getString(nameIndex)
            if (sizeIndex >= 0) size = cursor.getLong(sizeIndex)
        }
    }
    if (size < 0) {
        size = runCatching {
            resolver.openAssetFileDescriptor(uri, "r")?.use { it.length } ?: -1L
        }.getOrDefault(-1L)
    }
    if (size < 0) return null
    val cleanName = (name ?: return null)
        .filterNot { it.isISOControl() || it == '/' || it == '\\' }
        .trim()
    if (cleanName.isEmpty()) return null
    return SelectedFile(cleanName.take(255), size, uri)
}

fun collectDirectory(context: Context, treeUri: Uri, defaultName: String = "Folder"): List<SelectedFile> {
    val root = DocumentFile.fromTreeUri(context, treeUri) ?: return emptyList()
    val rootName = root.name?.filterNot { it.isISOControl() || it == '/' } ?: defaultName
    val out = ArrayList<SelectedFile>()
    fun walk(node: DocumentFile, relative: String, depth: Int) {
        if (depth > 32 || out.size >= 20_000) return
        node.listFiles().forEach { child ->
            val name = child.name?.filterNot { it.isISOControl() || it == '/' || it == '\\' }?.trim()
            if (name.isNullOrEmpty()) return@forEach
            val childPath = "$relative/$name"
            if (child.isDirectory) {
                walk(child, childPath, depth + 1)
            } else if (child.isFile) {
                val size = child.length()
                if (size < 0) return@forEach
                out.add(SelectedFile(childPath, size, child.uri))
            }
        }
    }
    walk(root, rootName, 0)
    return out
}

fun uniqueRelativePaths(files: List<SelectedFile>): List<SelectedFile> {
    val used = HashSet<String>()
    return files.map { file ->
        var path = file.relativePath.replace('\\', '/').trimStart('/')
        if (path.split('/').any { it == ".." } || path.isEmpty()) {
            path = path.substringAfterLast('/').ifEmpty { "file" }
        }
        if (!used.add(path.lowercase(Locale.US))) {
            val dot = path.lastIndexOf('.')
            val base = if (dot > 0) path.substring(0, dot) else path
            val ext = if (dot > 0) path.substring(dot) else ""
            var counter = 1
            var candidate: String
            do {
                candidate = "$base ($counter)$ext"
                counter++
            } while (!used.add(candidate.lowercase(Locale.US)))
            path = candidate
        }
        file.copy(relativePath = path)
    }
}
