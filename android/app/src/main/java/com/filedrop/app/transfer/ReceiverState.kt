package com.filedrop.app.transfer

import android.content.Context
import android.os.Environment
import android.os.SystemClock
import com.filedrop.app.core.ManifestFile
import com.filedrop.app.core.Protocol
import com.filedrop.app.core.SessionState
import com.filedrop.app.core.UploadResponse
import com.filedrop.app.core.isValidFingerprint
import com.filedrop.app.core.sanitizeRelativePath
import com.filedrop.app.core.uniqueName
import com.filedrop.app.data.HistoryEntry
import com.filedrop.app.data.HistoryStore
import com.filedrop.app.security.PairingInfo
import com.filedrop.app.security.PairingManager
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

data class IncomingSessionUi(
    val id: String,
    val sender: String,
    val status: SessionState,
    val filesTotal: Int,
    val filesDone: Int,
    val receivedBytes: Long,
    val totalBytes: Long,
    val currentFile: String? = null,
    val error: String? = null,
    val createdAt: Long = System.currentTimeMillis(),
)

data class ServerStatus(
    val running: Boolean = false,
    val port: Int = Protocol.DEFAULT_PORT,
    val message: String = "Starting…",
)

class IncomingSession(
    val id: String,
    val sender: String,
    val deviceId: String,
    val files: List<ManifestFile>,
    val safePaths: List<String>,
    val totalBytes: Long,
    val tempDir: File,
) {
    @Volatile var status: SessionState = SessionState.PENDING
    @Volatile var filesDone: Int = 0
    @Volatile var completedBytes: Long = 0
    @Volatile var currentFile: String? = null
    @Volatile var error: String? = null
    @Volatile var activeUpload: Boolean = false
    val received = BooleanArray(files.size)
    val cancel = AtomicBoolean(false)
    val recorded = AtomicBoolean(false)
    val createdAt: Long = System.currentTimeMillis()
    val lock = Any()

    fun ui(): IncomingSessionUi = IncomingSessionUi(
        id = id,
        sender = sender,
        status = status,
        filesTotal = files.size,
        filesDone = filesDone,
        receivedBytes = completedBytes,
        totalBytes = totalBytes,
        currentFile = currentFile,
        error = error,
        createdAt = createdAt,
    )
}

/**
 * Receiver-side session store shared by the HTTPS server and Compose UI.
 * All filesystem work is confined to the app-specific external Downloads dir.
 */
class ReceiverState(
    context: Context,
    private val deviceName: () -> String,
    private val port: () -> Int,
    private val fingerprint: String,
    private val history: HistoryStore,
) {
    val receiveDir: File = File(
        context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir,
        "FileDrop",
    )
    private val tempRoot = File(receiveDir, ".filedrop-tmp")
    private val pairing = PairingManager()
    private val sessions = ConcurrentHashMap<String, IncomingSession>()
    private val _sessionList = MutableStateFlow<List<IncomingSessionUi>>(emptyList())
    val sessionList: StateFlow<List<IncomingSessionUi>> = _sessionList
    private val _pairingInfo = MutableStateFlow(PairingInfo("", 0))
    val pairingInfo: StateFlow<PairingInfo> = _pairingInfo
    private val _status = MutableStateFlow(ServerStatus())
    val status: StateFlow<ServerStatus> = _status
    private val lastEmit = AtomicLong(0)

    init {
        receiveDir.mkdirs()
        tempRoot.mkdirs()
        cleanupStaleTemp()
        _pairingInfo.value = pairing.info()
    }

    fun setServerStatus(running: Boolean, message: String) {
        _status.value = ServerStatus(running, port(), message)
    }

    fun tick() {
        _pairingInfo.value = pairing.info()
        emitSessions(force = false)
    }

    fun rotateCode() {
        pairing.rotate()
        _pairingInfo.value = pairing.info()
    }

    fun discoveryInfo(): PairingInfo = pairing.info()

    fun validateToken(token: String): String? = pairing.validateToken(token)

    fun verifyPairing(input: String, deviceId: String, address: java.net.InetAddress): Result<String> =
        pairing.verifyAndIssue(input, deviceId, address)

    fun createSession(
        deviceId: String,
        sender: String,
        files: List<ManifestFile>,
    ): Result<String> {
        if (files.isEmpty()) return Result.failure(IllegalArgumentException("manifest is empty"))
        if (files.size > Protocol.MAX_MANIFEST_FILES) {
            return Result.failure(IllegalArgumentException("manifest is too large"))
        }
        val safe = ArrayList<String>(files.size)
        val seen = HashSet<String>()
        var total = 0L
        for (file in files) {
            if (!isValidFingerprint(file.sha256)) {
                return Result.failure(IllegalArgumentException("invalid SHA-256 for ${file.path}"))
            }
            val path = sanitizeRelativePath(file.path)
                ?: return Result.failure(IllegalArgumentException("unsafe path: ${file.path}"))
            if (!seen.add(path)) {
                return Result.failure(IllegalArgumentException("duplicate path: ${file.path}"))
            }
            if (file.size < 0) return Result.failure(IllegalArgumentException("invalid size"))
            total = runCatching { Math.addExact(total, file.size) }
                .getOrElse { return Result.failure(IllegalArgumentException("session size overflow")) }
            safe.add(path)
        }
        synchronized(sessions) {
            val open = sessions.values.count { !it.status.terminal }
            if (open >= 8) {
                return Result.failure(IllegalStateException("too many concurrent incoming transfers"))
            }
            val id = UUID.randomUUID().toString()
            val tempDir = File(tempRoot, id)
            if (!tempDir.mkdirs()) {
                return Result.failure(IllegalStateException("cannot create temporary storage"))
            }
            val session = IncomingSession(
                id = id,
                sender = sender.take(64),
                deviceId = deviceId,
                files = files,
                safePaths = safe,
                totalBytes = total,
                tempDir = tempDir,
            )
            sessions[id] = session
            emitSessionsLocked(force = true)
            return Result.success(id)
        }
    }

    fun approve(id: String): Result<Unit> {
        val session = sessions[id] ?: return Result.failure(NoSuchElementException("session not found"))
        synchronized(session.lock) {
            if (session.status != SessionState.PENDING) {
                return Result.failure(IllegalStateException("session is ${session.status.wire}"))
            }
            session.status = SessionState.APPROVED
        }
        emitSessions(force = true)
        return Result.success(Unit)
    }

    fun reject(id: String): Result<Unit> {
        val session = sessions[id] ?: return Result.failure(NoSuchElementException("session not found"))
        synchronized(session.lock) {
            if (session.status != SessionState.PENDING) {
                return Result.failure(IllegalStateException("only pending sessions can be rejected"))
            }
            session.status = SessionState.REJECTED
            session.cancel.set(true)
            session.tempDir.deleteRecursively()
            recordHistory(session)
        }
        emitSessions(force = true)
        return Result.success(Unit)
    }

    fun cancel(id: String, deviceId: String? = null): Result<Unit> {
        val session = sessions[id] ?: return Result.failure(NoSuchElementException("session not found"))
        synchronized(session.lock) {
            if (deviceId != null && session.deviceId != deviceId) {
                return Result.failure(SecurityException("not your transfer session"))
            }
            if (session.status.terminal) {
                return Result.failure(IllegalStateException("session is already ${session.status.wire}"))
            }
            session.status = SessionState.CANCELLED
            session.cancel.set(true)
            session.currentFile = null
            session.activeUpload = false
            session.tempDir.deleteRecursively()
            recordHistory(session)
        }
        emitSessions(force = true)
        return Result.success(Unit)
    }

    fun statusFor(id: String, deviceId: String): com.filedrop.app.core.SessionStatusDto? {
        val session = sessions[id] ?: return null
        if (session.deviceId != deviceId) return null
        return com.filedrop.app.core.SessionStatusDto(
            sessionId = session.id,
            status = session.status.wire,
            filesTotal = session.files.size,
            filesDone = session.filesDone,
            receivedBytes = session.completedBytes,
            totalBytes = session.totalBytes,
            currentFile = session.currentFile,
            error = session.error,
        )
    }

    /**
     * Stream one verified file from the network. Called on an IO thread.
     * Returns only after integrity verification and placement.
     */
    fun receiveFile(
        sessionId: String,
        deviceId: String,
        index: Int,
        headerDigest: String,
        contentLength: Long,
        input: InputStream,
    ): Result<UploadResponse> {
        val session = sessions[sessionId]
            ?: return Result.failure(NoSuchElementException("session not found"))
        if (session.deviceId != deviceId) {
            return Result.failure(SecurityException("not your transfer session"))
        }
        val declared: ManifestFile
        val safePath: String
        synchronized(session.lock) {
            if (session.status == SessionState.PENDING) {
                return Result.failure(SecurityException("transfer has not been approved by the receiver"))
            }
            if (session.status != SessionState.APPROVED && session.status != SessionState.TRANSFERRING) {
                return Result.failure(IllegalStateException("session is ${session.status.wire}"))
            }
            if (index !in session.files.indices) {
                return Result.failure(IllegalArgumentException("file index out of range"))
            }
            if (session.received[index]) {
                return Result.failure(IllegalStateException("file already received"))
            }
            if (session.activeUpload) {
                return Result.failure(IllegalStateException("another file is active"))
            }
            declared = session.files[index]
            if (!declared.sha256.equals(headerDigest.trim(), ignoreCase = true) ||
                !isValidFingerprint(headerDigest.trim())
            ) {
                return Result.failure(IllegalArgumentException("digest does not match manifest"))
            }
            if (contentLength != declared.size) {
                return Result.failure(IllegalArgumentException("content length does not match manifest"))
            }
            safePath = session.safePaths[index]
            session.status = SessionState.TRANSFERRING
            session.currentFile = declared.path
            session.activeUpload = true
        }
        val tempFile = File(session.tempDir, "$index.part")
        tempFile.delete()
        val digest = MessageDigest.getInstance("SHA-256")
        var written = 0L
        try {
            FileOutputStream(tempFile).use { output ->
                val buffer = ByteArray(128 * 1024)
                while (written < declared.size) {
                    if (session.cancel.get()) {
                        tempFile.delete()
                        return Result.failure(IllegalStateException("transfer cancelled"))
                    }
                    val want = minOf(buffer.size.toLong(), declared.size - written).toInt()
                    val read = input.read(buffer, 0, want)
                    if (read < 0) break
                    output.write(buffer, 0, read)
                    digest.update(buffer, 0, read)
                    written += read
                    session.completedBytes = completedBytes(session) + written
                    emitSessions(force = false)
                }
                output.fd.sync()
            }
        } catch (err: Exception) {
            tempFile.delete()
            fail(session, err.message ?: "upload interrupted")
            return Result.failure(err)
        }
        if (written != declared.size) {
            tempFile.delete()
            fail(session, "received size does not match manifest")
            return Result.failure(IllegalStateException("incomplete file"))
        }
        val observed = digest.digest().joinToString("") { "%02x".format(it) }
        if (!observed.equals(declared.sha256, ignoreCase = true)) {
            tempFile.delete()
            fail(session, "SHA-256 integrity check failed")
            return Result.failure(SecurityException("SHA-256 integrity check failed"))
        }
        val destination = try {
            placeFile(tempFile, safePath)
        } catch (err: Exception) {
            tempFile.delete()
            fail(session, err.message ?: "could not place file")
            return Result.failure(err)
        }
        synchronized(session.lock) {
            if (session.status == SessionState.CANCELLED) {
                destination.delete()
                return Result.failure(IllegalStateException("transfer cancelled"))
            }
            session.received[index] = true
            session.filesDone += 1
            session.activeUpload = false
            session.currentFile = null
            session.completedBytes = completedBytes(session)
            if (session.filesDone == session.files.size) {
                session.status = SessionState.COMPLETED
                recordHistory(session)
            } else {
                session.status = SessionState.APPROVED
            }
        }
        if (session.status == SessionState.COMPLETED) {
            session.tempDir.deleteRecursively()
        }
        emitSessions(force = true)
        return Result.success(
            UploadResponse(
                ok = true,
                path = destination.absolutePath,
                sha256 = observed,
            ),
        )
    }

    private fun completedBytes(session: IncomingSession): Long {
        var sum = 0L
        for ((i, received) in session.received.withIndex()) {
            if (received) sum += session.files[i].size
        }
        return sum
    }

    private fun placeFile(temp: File, relative: String): File {
        var target = File(receiveDir, relative)
        target.parentFile?.mkdirs()
        if (target.exists()) {
            val parent = target.parentFile ?: receiveDir
            val names = parent.list()?.toSet() ?: emptySet()
            target = File(parent, uniqueName(names, target.name))
        }
        if (target.exists()) throw IllegalStateException("destination already exists")
        if (!temp.renameTo(target)) {
            temp.inputStream().use { input ->
                target.outputStream().use { output -> input.copyTo(output) }
            }
            temp.delete()
        }
        return target
    }

    private fun fail(session: IncomingSession, message: String) {
        synchronized(session.lock) {
            if (session.status != SessionState.APPROVED && session.status != SessionState.TRANSFERRING) {
                return
            }
            session.status = SessionState.FAILED
            session.error = message
            session.activeUpload = false
            session.currentFile = null
            session.tempDir.deleteRecursively()
            recordHistory(session)
        }
        emitSessions(force = true)
    }

    private fun recordHistory(session: IncomingSession) {
        if (!session.recorded.compareAndSet(false, true)) return
        history.add(
            HistoryEntry(
                direction = "received",
                peer = session.sender,
                fileCount = session.files.size,
                bytes = session.completedBytes,
                status = session.status.wire,
                startedAt = session.createdAt,
                error = session.error,
            ),
        )
    }

    private fun emitSessions(force: Boolean) {
        val now = SystemClock.elapsedRealtime()
        if (!force && now - lastEmit.get() < 150) return
        lastEmit.set(now)
        synchronized(sessions) { emitSessionsLocked(force = true) }
    }

    private fun emitSessionsLocked(force: Boolean) {
        val now = System.currentTimeMillis()
        sessions.entries.removeAll { (_, value) ->
            value.status.terminal && now - value.createdAt > 60 * 60 * 1000
        }
        _sessionList.value = sessions.values
            .sortedWith(
                compareBy<IncomingSession> {
                    when (it.status) {
                        SessionState.PENDING -> 0
                        SessionState.APPROVED, SessionState.TRANSFERRING -> 1
                        else -> 2
                    }
                }.thenByDescending { it.createdAt },
            )
            .map { it.ui() }
    }

    private fun cleanupStaleTemp() {
        val cutoff = System.currentTimeMillis() - 24L * 3600 * 1000
        tempRoot.listFiles()?.forEach { child ->
            if (child.isDirectory && child.lastModified() < cutoff) child.deleteRecursively()
        }
    }

    fun receiveDirectoryPath(): String = receiveDir.absolutePath
}
