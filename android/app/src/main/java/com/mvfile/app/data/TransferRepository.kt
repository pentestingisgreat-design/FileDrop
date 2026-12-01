package com.mvfile.app.data

import android.content.Context
import android.net.Uri
import android.util.Log
import com.mvfile.app.core.DeviceIdentity
import com.mvfile.app.core.ManifestFile
import com.mvfile.app.core.PeerDevice
import com.mvfile.app.core.PeerSource
import com.mvfile.app.core.SessionState
import com.mvfile.app.core.normalizeCode
import com.mvfile.app.core.sha256Stream
import com.mvfile.app.net.DiscoveryService
import com.mvfile.app.net.NetworkUtil
import com.mvfile.app.net.ProbeResult
import com.mvfile.app.net.TransferClient
import com.mvfile.app.net.TransferServer
import com.mvfile.app.transfer.ReceiverState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.max

enum class OutgoingPhase(val display: String, val terminal: Boolean = false) {
    PREPARING("Preparing", false),
    AWAITING_APPROVAL("Awaiting approval", false),
    TRANSFERRING("Sending", false),
    COMPLETED("Completed", true),
    FAILED("Failed", true),
    CANCELLED("Cancelled", true),
    REJECTED("Rejected", true),
}

data class OutgoingTransfer(
    val id: String,
    val peerName: String,
    val peerId: String,
    val phase: OutgoingPhase = OutgoingPhase.PREPARING,
    val filesTotal: Int = 0,
    val filesDone: Int = 0,
    val bytes: Long = 0,
    val totalBytes: Long = 0,
    val currentFile: String? = null,
    val error: String? = null,
    val startedAt: Long = System.currentTimeMillis(),
    val speedBps: Double = 0.0,
    val etaSeconds: Long? = null,
    val sessionId: String? = null,
)

data class PairedPeer(val device: PeerDevice, val token: String)

data class PairingInvite(val peer: PeerDevice, val code: String)

data class PreparedFile(val selected: SelectedFile, val manifest: ManifestFile)

class TransferRepository(
    private val context: Context,
    val identity: DeviceIdentity,
    private val settingsStore: SettingsStore,
    private val history: HistoryStore,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    val receiver = ReceiverState(
        context = context,
        deviceName = { settingsStore.settings.value.deviceName },
        port = { settingsStore.settings.value.listenPort },
        fingerprint = identity.fingerprint,
        history = history,
        receiveTree = {
            settingsStore.settings.value.receiveTreeUri?.let(android.net.Uri::parse)
        },
    )
    private val server = TransferServer(
        state = receiver,
        identity = identity,
        deviceName = { settingsStore.settings.value.deviceName },
        portProvider = { settingsStore.settings.value.listenPort },
    )
    private val discovery = DiscoveryService(
        context = context,
        identity = identity,
        deviceName = { settingsStore.settings.value.deviceName },
        port = { settingsStore.settings.value.listenPort },
    )
    private val client = TransferClient(context)

    val devices: StateFlow<List<PeerDevice>> = discovery.devices
    val incoming: StateFlow<List<com.mvfile.app.transfer.IncomingSessionUi>> = receiver.sessionList
    val pairingInfo = receiver.pairingInfo
    val serverStatus = receiver.status
    val historyEntries: StateFlow<List<HistoryEntry>> = history.entries

    private val _paired = MutableStateFlow<PairedPeer?>(null)
    val paired: StateFlow<PairedPeer?> = _paired
    private val _outgoing = MutableStateFlow<List<OutgoingTransfer>>(emptyList())
    val outgoing: StateFlow<List<OutgoingTransfer>> = _outgoing
    private val _messages = MutableSharedFlow<String>(extraBufferCapacity = 16)
    val messages: SharedFlow<String> = _messages

    fun postMessage(message: String) {
        _messages.tryEmit(message)
    }
    private val cancelFlags = ConcurrentHashMap<String, AtomicBoolean>()

    init {
        scope.launch {
            while (isActive) {
                receiver.tick()
                delay(1000)
            }
        }
    }

    fun startReceiver(): Result<Int> {
        if (!settingsStore.settings.value.receiverEnabled) {
            receiver.setServerStatus(false, "Receiver disabled in Settings")
            return Result.success(0)
        }
        val result = server.start()
        discovery.start()
        return result
    }

    fun stopReceiver() {
        server.stop()
        discovery.stop()
    }

    fun restartReceiver(): Result<Int> {
        server.stop()
        discovery.stop()
        return startReceiver()
    }

    fun refreshDiscovery() = discovery.refresh()

    fun rotatePairingCode() = receiver.rotateCode()

    fun approveIncoming(id: String): Result<Unit> = receiver.approve(id)
    fun rejectIncoming(id: String): Result<Unit> = receiver.reject(id)
    fun cancelIncoming(id: String) = receiver.cancel(id)

    fun localAddress(): String? = NetworkUtil.localPrivateAddress()?.hostAddress

    /** Tailscale address, when the official Tailscale app is connected. */
    fun tailnetAddress(): String? = NetworkUtil.tailnetAddress()?.hostAddress

    fun pairingUri(): String? {
        val address = localAddress() ?: return null
        val info = receiver.discoveryInfo()
        val name = java.net.URLEncoder.encode(settingsStore.settings.value.deviceName, "UTF-8")
        return "mvfile://pair?ip=${java.net.URLEncoder.encode(address, "UTF-8")}" +
            "&port=${settingsStore.settings.value.listenPort}" +
            "&fp=${identity.fingerprint}" +
            "&code=${info.code}" +
            "&name=$name&id=${identity.deviceId}"
    }

    fun parsePairingPayload(payload: String): Result<PairingInvite> = runCatching {
        val uri = Uri.parse(payload.trim())
        // Codes printed by pre-rename builds still use the old scheme; accept
        // both so a mixed-version device can still pair.
        if (uri.scheme !in setOf("mvfile", "filedrop") || uri.host != "pair") {
            throw IllegalArgumentException("not a mvFile pairing code")
        }
        val ip = uri.getQueryParameter("ip") ?: throw IllegalArgumentException("missing address")
        val port = uri.getQueryParameter("port")?.toIntOrNull()
            ?: throw IllegalArgumentException("missing port")
        val fingerprint = uri.getQueryParameter("fp")?.lowercase()
            ?: throw IllegalArgumentException("missing certificate fingerprint")
        val code = normalizeCode(uri.getQueryParameter("code") ?: "")
        val name = uri.getQueryParameter("name") ?: "Android device"
        val id = uri.getQueryParameter("id") ?: "qr-$ip-$port"
        if (port !in 1..65535) throw IllegalArgumentException("invalid port")
        if (code.length != 6) throw IllegalArgumentException("invalid pairing code")
        if (fingerprint.length != 64) throw IllegalArgumentException("invalid fingerprint")
        val addresses = java.net.InetAddress.getAllByName(ip)
        if (addresses.none { com.mvfile.app.core.isLocalAddress(it) }) {
            throw IllegalArgumentException("address is not on the local network")
        }
        PairingInvite(
            peer = PeerDevice(
                id = id,
                name = name.take(64),
                address = ip,
                port = port,
                fingerprint = fingerprint,
                source = PeerSource.QR,
            ),
            code = code,
        )
    }

    suspend fun probeManual(host: String, port: Int): Result<ProbeResult> =
        TransferClient.probe(context, host.trim(), port)

    suspend fun pair(invite: PeerDevice, code: String): Result<Unit> = withContext(Dispatchers.IO) {
        client.pair(
            invite,
            normalizeCode(code),
            identity.deviceId,
            settingsStore.settings.value.deviceName,
        ).map { token ->
            _paired.value = PairedPeer(invite, token)
            _messages.tryEmit("Paired with ${invite.name}")
            Unit
        }.onFailure { _messages.tryEmit(it.message ?: "Pairing failed") }
    }

    fun unpair() {
        _paired.value = null
    }

    fun send(files: List<SelectedFile>): Result<Unit> {
        if (files.isEmpty()) return Result.failure(IllegalArgumentException("No files selected"))
        val peer = _paired.value ?: return Result.failure(IllegalStateException("Pair with a device first"))
        if (_outgoing.value.any { !it.phase.terminal }) {
            return Result.failure(IllegalStateException("Another transfer is already running"))
        }
        val unique = uniqueRelativePaths(files)
        val total = unique.sumOf { it.size }
        if (total < 0) return Result.failure(IllegalArgumentException("Invalid file sizes"))
        val id = UUID.randomUUID().toString()
        val transfer = OutgoingTransfer(
            id = id,
            peerName = peer.device.name,
            peerId = peer.device.id,
            filesTotal = unique.size,
            totalBytes = total,
        )
        _outgoing.value = (listOf(transfer) + _outgoing.value).take(30)
        cancelFlags[id] = AtomicBoolean(false)
        scope.launch { executeSend(id, peer, unique) }
        return Result.success(Unit)
    }

    fun cancelOutgoing(id: String) {
        cancelFlags[id]?.set(true)
        val transfer = _outgoing.value.firstOrNull { it.id == id } ?: return
        val peer = _paired.value
        val sessionId = transfer.sessionId
        if (peer != null && sessionId != null) {
            scope.launch { client.cancel(peer.device, peer.token, sessionId) }
        }
        updateOutgoing(id) {
            if (it.phase.terminal) it else it.copy(
                phase = OutgoingPhase.CANCELLED,
                currentFile = null,
                etaSeconds = null,
                speedBps = 0.0,
            )
        }
    }

    private suspend fun executeSend(id: String, paired: PairedPeer, files: List<SelectedFile>) {
        val peer = paired.device
        val cancel = cancelFlags[id] ?: AtomicBoolean(false)
        var sessionId: String? = null
        var baseBytes = 0L
        var lastBytes = 0L
        var lastTime = System.currentTimeMillis()
        fun progress(bytes: Long, extraDone: Int = 0) {
            val now = System.currentTimeMillis()
            if (now - lastTime >= 250) {
                val elapsed = (now - lastTime) / 1000.0
                val speed = if (elapsed > 0) (bytes - lastBytes) / elapsed else 0.0
                lastBytes = bytes
                lastTime = now
                updateOutgoing(id) {
                    val total = it.totalBytes
                    it.copy(
                        bytes = bytes,
                        speedBps = max(0.0, speed),
                        etaSeconds = if (speed > 1.0 && total > bytes) ((total - bytes) / speed).toLong() else null,
                        filesDone = (it.filesDone + extraDone).coerceAtMost(it.filesTotal),
                    )
                }
            }
        }
        try {
            val prepared = ArrayList<PreparedFile>(files.size)
            var hashed = 0L
            updateOutgoing(id) { it.copy(phase = OutgoingPhase.PREPARING, currentFile = "Verifying files") }
            for (selected in files) {
                if (cancel.get()) throw InterruptedException("cancelled")
                val digest = withContext(Dispatchers.IO) {
                    val md = MessageDigest.getInstance("SHA-256")
                    val input = context.contentResolver.openInputStream(selected.uri)
                        ?: throw IllegalStateException("Cannot read ${selected.relativePath}")
                    input.use { stream ->
                        val buffer = ByteArray(128 * 1024)
                        while (true) {
                            val read = stream.read(buffer)
                            if (read < 0) break
                            md.update(buffer, 0, read)
                            hashed += read
                            progress(hashed)
                        }
                    }
                    md.digest().joinToString("") { "%02x".format(it) }
                }
                prepared.add(
                    PreparedFile(
                        selected,
                        ManifestFile(selected.relativePath, selected.size, digest),
                    ),
                )
                if (cancel.get()) throw InterruptedException("cancelled")
            }
            val manifest = prepared.map { it.manifest }
            val session = client.createSession(
                peer,
                paired.token,
                settingsStore.settings.value.deviceName,
                manifest,
            ).getOrThrow()
            sessionId = session.sessionId
            updateOutgoing(id) {
                it.copy(
                    phase = OutgoingPhase.AWAITING_APPROVAL,
                    sessionId = session.sessionId,
                    currentFile = "Waiting for ${peer.name} to accept",
                    bytes = 0,
                )
            }
            var approved = false
            val deadline = System.currentTimeMillis() + 10 * 60 * 1000
            while (System.currentTimeMillis() < deadline) {
                if (cancel.get()) throw InterruptedException("cancelled")
                val status = client.status(peer, paired.token, session.sessionId).getOrThrow()
                when (SessionState.fromWire(status.status)) {
                    SessionState.APPROVED, SessionState.TRANSFERRING -> {
                        approved = true
                        break
                    }
                    SessionState.REJECTED -> {
                        finish(id, OutgoingPhase.REJECTED, "Transfer declined on the receiver")
                        record(id, "rejected")
                        return
                    }
                    SessionState.CANCELLED -> {
                        finish(id, OutgoingPhase.CANCELLED, "Transfer cancelled on the receiver")
                        record(id, "cancelled")
                        return
                    }
                    SessionState.FAILED -> {
                        finish(id, OutgoingPhase.FAILED, status.error ?: "Receiver reported a failure")
                        record(id, "failed", status.error)
                        return
                    }
                    else -> delay(600)
                }
            }
            if (!approved) throw IllegalStateException("Receiver did not approve the transfer in time")
            updateOutgoing(id) {
                it.copy(phase = OutgoingPhase.TRANSFERRING, filesDone = 0, bytes = 0)
            }
            for ((index, item) in prepared.withIndex()) {
                if (cancel.get()) throw InterruptedException("cancelled")
                baseBytes = prepared.take(index).sumOf { it.selected.size }
                updateOutgoing(id) {
                    it.copy(
                        phase = OutgoingPhase.TRANSFERRING,
                        currentFile = item.selected.relativePath,
                        filesDone = index,
                    )
                }
                lastBytes = baseBytes
                lastTime = System.currentTimeMillis()
                client.upload(
                    peer = peer,
                    token = paired.token,
                    sessionId = session.sessionId,
                    index = index,
                    file = item.manifest,
                    uri = item.selected.uri,
                    cancel = cancel,
                    onProgress = { sent -> progress(baseBytes + sent) },
                ).getOrThrow()
                updateOutgoing(id) { it.copy(filesDone = index + 1) }
            }
            finish(id, OutgoingPhase.COMPLETED, null)
            record(id, "completed")
        } catch (err: Exception) {
            val cancelled = cancel.get() || err is InterruptedException
            if (cancelled) {
                finish(id, OutgoingPhase.CANCELLED, null)
                record(id, "cancelled")
            } else {
                Log.w("MvFileSend", "transfer failed", err)
                finish(id, OutgoingPhase.FAILED, err.message ?: "Transfer failed")
                record(id, "failed", err.message)
            }
            sessionId?.let { idValue ->
                runCatching { client.cancel(peer, paired.token, idValue) }
            }
        } finally {
            cancelFlags.remove(id)
        }
    }

    private fun finish(id: String, phase: OutgoingPhase, error: String?) {
        updateOutgoing(id) {
            it.copy(
                phase = phase,
                error = error,
                currentFile = null,
                speedBps = 0.0,
                etaSeconds = null,
            )
        }
        _messages.tryEmit(error ?: phase.display)
    }

    private fun record(id: String, status: String, error: String? = null) {
        val transfer = _outgoing.value.firstOrNull { it.id == id } ?: return
        history.add(
            HistoryEntry(
                direction = "sent",
                peer = transfer.peerName,
                fileCount = transfer.filesTotal,
                bytes = transfer.bytes,
                status = status,
                startedAt = transfer.startedAt,
                error = error,
            ),
        )
    }

    private fun updateOutgoing(id: String, transform: (OutgoingTransfer) -> OutgoingTransfer) {
        _outgoing.value = _outgoing.value.map { if (it.id == id) transform(it) else it }
    }
}
