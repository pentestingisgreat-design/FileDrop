package com.filedrop.app.net

import android.content.Context
import android.net.wifi.WifiManager
import android.util.Log
import com.filedrop.app.core.DeviceIdentity
import com.filedrop.app.core.DiscoveryReply
import com.filedrop.app.core.PeerDevice
import com.filedrop.app.core.PeerSource
import com.filedrop.app.core.Protocol
import com.filedrop.app.core.isLocalAddress
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.SocketTimeoutException
import java.util.concurrent.ConcurrentHashMap

class DiscoveryService(
    context: Context,
    private val identity: DeviceIdentity,
    private val deviceName: () -> String,
    private val port: () -> Int,
) {
    // encodeDefaults keeps fields like "magic" and "version" on the wire; peers
    // that do not supply serializer defaults reject replies otherwise.
    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val _devices = MutableStateFlow<List<PeerDevice>>(emptyList())
    val devices: StateFlow<List<PeerDevice>> = _devices
    private val seen = ConcurrentHashMap<String, PeerDevice>()
    private val lastSeen = ConcurrentHashMap<String, Long>()
    private var responder: Job? = null
    private var scanner: Job? = null
    private var responderSocket: DatagramSocket? = null
    private var scannerSocket: DatagramSocket? = null
    private var multicastLock: WifiManager.MulticastLock? = null
    private val appContext = context.applicationContext

    fun start() {
        if (responder != null) return
        runCatching {
            val wifi = appContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            multicastLock = wifi?.createMulticastLock("filedrop-discovery")?.apply {
                setReferenceCounted(false)
                acquire()
            }
        }
        responder = scope.launch { respondLoop() }
        scanner = scope.launch { scanLoop() }
    }

    fun refresh() {
        seen.clear()
        lastSeen.clear()
        _devices.value = emptyList()
    }

    fun stop() {
        responder?.cancel()
        scanner?.cancel()
        responder = null
        scanner = null
        runCatching { responderSocket?.close() }
        runCatching { scannerSocket?.close() }
        responderSocket = null
        scannerSocket = null
        runCatching { multicastLock?.release() }
        multicastLock = null
        seen.clear()
        lastSeen.clear()
        _devices.value = emptyList()
    }

    private suspend fun respondLoop() {
        var socket: DatagramSocket? = null
        while (scope.isActive) {
            try {
                if (socket == null) {
                    socket = DatagramSocket(null).apply {
                        reuseAddress = true
                        broadcast = true
                        bind(InetSocketAddress("0.0.0.0", Protocol.DEFAULT_DISCOVERY_PORT))
                    }
                    responderSocket = socket
                }
                val buffer = ByteArray(4096)
                val packet = DatagramPacket(buffer, buffer.size)
                socket.soTimeout = 1000
                socket.receive(packet)
                if (!isLocalAddress(packet.address)) continue
                val text = String(packet.data, packet.offset, packet.length, Charsets.UTF_8).trim()
                if (text != Protocol.DISCOVERY_MAGIC) continue
                val reply = DiscoveryReply(
                    id = identity.deviceId,
                    name = deviceName().take(64),
                    port = port(),
                    fingerprint = identity.fingerprint,
                )
                val body = json.encodeToString(DiscoveryReply.serializer(), reply).toByteArray()
                socket.send(DatagramPacket(body, body.size, packet.address, packet.port))
            } catch (err: SocketTimeoutException) {
                // normal; keep listening
            } catch (err: Exception) {
                Log.w("FileDropDiscovery", "responder error: ${err.message}")
                runCatching { socket?.close() }
                socket = null
                responderSocket = null
                delay(2000)
            }
        }
        runCatching { socket?.close() }
    }

    private suspend fun scanLoop() {
        var socket: DatagramSocket? = null
        while (scope.isActive) {
            try {
                if (socket == null) {
                    socket = DatagramSocket().apply {
                        broadcast = true
                        soTimeout = 300
                    }
                    scannerSocket = socket
                }
                val probe = Protocol.DISCOVERY_MAGIC.toByteArray()
                NetworkUtil.broadcastTargets().forEach { target ->
                    runCatching {
                        socket.send(
                            DatagramPacket(
                                probe,
                                probe.size,
                                target,
                                Protocol.DEFAULT_DISCOVERY_PORT,
                            ),
                        )
                    }
                }
                val deadline = System.currentTimeMillis() + 700
                while (System.currentTimeMillis() < deadline) {
                    val buffer = ByteArray(4096)
                    val packet = DatagramPacket(buffer, buffer.size)
                    try {
                        socket.receive(packet)
                    } catch (_: SocketTimeoutException) {
                        continue
                    }
                    if (!isLocalAddress(packet.address)) continue
                    val text = String(packet.data, packet.offset, packet.length, Charsets.UTF_8)
                    val reply = runCatching {
                        json.decodeFromString(DiscoveryReply.serializer(), text)
                    }.getOrNull() ?: continue
                    if (reply.magic != Protocol.DISCOVERY_REPLY_MAGIC) continue
                    if (reply.id == identity.deviceId) continue
                    if (reply.fingerprint.length != 64 || reply.port !in 1..65535) continue
                    val device = PeerDevice(
                        id = reply.id,
                        name = reply.name.filterNot { it.isISOControl() }.take(64),
                        address = packet.address.hostAddress ?: continue,
                        port = reply.port,
                        fingerprint = reply.fingerprint.lowercase(),
                        version = reply.version,
                        source = PeerSource.DISCOVERY,
                    )
                    seen[device.id] = device
                    lastSeen[device.id] = System.currentTimeMillis()
                }
                val cutoff = System.currentTimeMillis() - 15_000
                val stale = lastSeen.filterValues { it < cutoff }.keys
                stale.forEach {
                    seen.remove(it)
                    lastSeen.remove(it)
                }
                _devices.value = seen.values.sortedBy { it.name.lowercase() }
            } catch (err: Exception) {
                Log.w("FileDropDiscovery", "scanner error: ${err.message}")
                runCatching { socket?.close() }
                socket = null
                scannerSocket = null
                delay(2000)
            }
        }
        runCatching { socket?.close() }
    }

}

