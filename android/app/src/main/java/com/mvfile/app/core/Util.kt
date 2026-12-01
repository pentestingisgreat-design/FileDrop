package com.mvfile.app.core

import android.content.SharedPreferences
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.security.MessageDigest
import java.util.Locale
import kotlin.math.roundToLong

fun sha256Hex(bytes: ByteArray): String =
    MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

fun sha256Hex(text: String): String = sha256Hex(text.toByteArray(Charsets.UTF_8))

fun sha256Stream(input: java.io.InputStream, onProgress: ((Long) -> Unit)? = null): String {
    val digest = MessageDigest.getInstance("SHA-256")
    val buffer = ByteArray(128 * 1024)
    var total = 0L
    input.use { stream ->
        while (true) {
            val read = stream.read(buffer)
            if (read <= 0) break
            digest.update(buffer, 0, read)
            total += read
            onProgress?.invoke(total)
        }
    }
    return digest.digest().joinToString("") { "%02x".format(it) }
}

fun isValidFingerprint(value: String): Boolean =
    value.length == 64 && value.all { it.isDigit() || it.lowercaseChar() in 'a'..'f' }

fun isLocalAddress(address: InetAddress): Boolean {
    if (address.isLoopbackAddress || address.isLinkLocalAddress || address.isSiteLocalAddress || address.isAnyLocalAddress) return true
    return when (address) {
        is Inet4Address -> {
            val bytes = address.address
            val b0 = bytes[0].toInt() and 0xff
            val b1 = bytes[1].toInt() and 0xff
            // Tailscale hands out 100.64.0.0/10 addresses to every node.
            val tailnet = b0 == 100 && b1 in 64..127
            tailnet || b0 == 10 || (b0 == 172 && b1 in 16..31) || (b0 == 192 && b1 == 168) || (b0 == 169 && b1 == 254)
        }
        is Inet6Address -> (address.address[0].toInt() and 0xfe) == 0xfc
        else -> false
    }
}

fun formatBytes(bytes: Long): String {
    if (bytes < 1024) return "$bytes B"
    val units = arrayOf("KiB", "MiB", "GiB", "TiB")
    var value = bytes.toDouble()
    var unit = -1
    while (value >= 1024.0 && unit < units.lastIndex) {
        value /= 1024.0
        unit++
    }
    return if (value >= 100) "%.0f %s".format(Locale.US, value, units[unit])
    else "%.1f %s".format(Locale.US, value, units[unit])
}

fun formatSpeed(bytesPerSecond: Double): String =
    if (bytesPerSecond <= 0.0) "0 B/s" else "${formatBytes(bytesPerSecond.roundToLong())}/s"

fun formatEta(seconds: Long?): String {
    if (seconds == null) return "--"
    return when {
        seconds >= 3600 -> "${seconds / 3600}h ${(seconds % 3600) / 60}m"
        seconds >= 60 -> "${seconds / 60}m ${seconds % 60}s"
        else -> "${seconds}s"
    }
}

fun formatTime(epochMillis: Long): String {
    val formatter = java.text.SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.US)
    return formatter.format(java.util.Date(epochMillis))
}

/** Returns a safe relative path or null when the name is hostile. */
fun sanitizeRelativePath(raw: String): String? {
    val trimmed = raw.trim()
    if (trimmed.isEmpty()) return null
    if (trimmed.contains('\\') || trimmed.contains('\u0000')) return null
    if (trimmed.any { it.isISOControl() }) return null
    if (trimmed.startsWith("/")) return null
    val parts = trimmed.split('/').filter { it.isNotEmpty() && it != "." }
    if (parts.isEmpty() || parts.any { it == ".." }) return null
    if (parts.size > Protocol.MAX_PATH_DEPTH) return null
    if (parts.any { it.length > 255 }) return null
    return parts.joinToString("/")
}

fun uniqueName(existing: Set<String>, desired: String): String {
    if (desired !in existing) return desired
    val dot = desired.lastIndexOf('.')
    val stem: String
    val extension: String?
    if (dot > 0) {
        stem = desired.substring(0, dot)
        extension = desired.substring(dot)
    } else {
        stem = desired
        extension = null
    }
    for (counter in 1..10_000) {
        val candidate = if (extension != null) "$stem ($counter)$extension" else "$stem ($counter)"
        if (candidate !in existing) return candidate
    }
    return "$stem-${java.util.UUID.randomUUID()}"
}

fun normalizeCode(input: String): String =
    input.filter { it.isLetterOrDigit() }.uppercase(Locale.US)

fun constantTimeEquals(a: String, b: String): Boolean =
    MessageDigest.isEqual(a.toByteArray(Charsets.UTF_8), b.toByteArray(Charsets.UTF_8))

/**
 * Copy every value of a legacy preferences file into the current one. Used once
 * on upgrade; typed so the copy works on every supported Android version.
 */
fun copySharedPreferences(from: SharedPreferences, to: SharedPreferences) {
    val editor = to.edit()
    for ((key, value) in from.all) {
        when (value) {
            is String -> editor.putString(key, value)
            is Int -> editor.putInt(key, value)
            is Long -> editor.putLong(key, value)
            is Float -> editor.putFloat(key, value)
            is Boolean -> editor.putBoolean(key, value)
            is Set<*> -> editor.putStringSet(key, value.filterIsInstance<String>().toSet())
        }
    }
    editor.apply()
}
