package com.filedrop.app.net

import android.util.Log
import com.filedrop.app.core.CreateSessionRequest
import com.filedrop.app.core.CreateSessionResponse
import com.filedrop.app.core.DeviceIdentity
import com.filedrop.app.core.DiscoveryReply
import com.filedrop.app.core.ErrorResponse
import com.filedrop.app.core.PairRequest
import com.filedrop.app.core.PairResponse
import com.filedrop.app.core.Protocol
import com.filedrop.app.core.SessionStatusDto
import com.filedrop.app.core.isLocalAddress
import com.filedrop.app.testing.TransferServerHooks
import com.filedrop.app.transfer.ReceiverState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.SocketException
import javax.net.ssl.SSLServerSocket
import javax.net.ssl.SSLSocket

/**
 * Minimal HTTP/1.1 over TLS receiver implementing the shared FileDrop protocol.
 * Every connection is rejected unless the peer address is local/private.
 */
class TransferServer(
    private val state: ReceiverState,
    private val identity: DeviceIdentity,
    private val deviceName: () -> String,
    private val portProvider: () -> Int,
) {
    private val json = Json { ignoreUnknownKeys = true }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var serverSocket: SSLServerSocket? = null
    private var acceptJob: Job? = null
    @Volatile private var running = false

    fun start(): Result<Int> {
        if (running) return Result.success(portProvider())
        return runCatching {
            val context = identity.sslContext()
            val socket = context.serverSocketFactory.createServerSocket() as SSLServerSocket
            socket.reuseAddress = true
            // Bind all interfaces so the port also works through adb port forwarding
            // and when Wi-Fi addresses change; every accepted peer is still checked
            // against the private/local address policy before any HTTP is parsed.
            socket.bind(InetSocketAddress("0.0.0.0", portProvider()), 50)
            socket.soTimeout = 1000
            serverSocket = socket
            running = true
            state.setServerStatus(true, "Listening on port ${portProvider()}")
            acceptJob = scope.launch { acceptLoop(socket) }
            TransferServerHooks.onStarted(portProvider())
            portProvider()
        }.onFailure {
            Log.e("FileDropServer", "receiver failed to start", it)
            state.setServerStatus(false, it.message ?: "receiver failed to start")
        }
    }

    fun stop() {
        running = false
        runCatching { serverSocket?.close() }
        acceptJob?.cancel()
        serverSocket = null
        state.setServerStatus(false, "Receiver stopped")
    }

    private suspend fun acceptLoop(socket: SSLServerSocket) {
        while (running) {
            val client = try {
                socket.accept() as SSLSocket
            } catch (err: SocketException) {
                break
            } catch (err: Exception) {
                Log.w("FileDropServer", "accept failed", err)
                continue
            }
            scope.launch { handle(client) }
        }
    }

    private fun handle(socket: SSLSocket) {
        socket.use { client ->
            try {
                client.soTimeout = 30_000
                if (!isLocalAddress(client.inetAddress)) {
                    Log.w("FileDropServer", "rejected non-local peer ${client.inetAddress}")
                    return
                }
                val input = BufferedInputStream(client.getInputStream())
                val output = client.getOutputStream()
                val requestLine = readLine(input) ?: return
                val parts = requestLine.split(' ')
                if (parts.size < 2) return
                val method = parts[0].uppercase()
                val path = parts[1].substringBefore('?')
                val headers = readHeaders(input)
                when {
                    method == "GET" && path == "/api/info" -> respondInfo(output)
                    method == "POST" && path == "/api/pair" -> handlePair(input, headers, output, client.inetAddress)
                    method == "POST" && path == "/api/session" -> handleCreateSession(input, headers, output)
                    method == "GET" && path.startsWith("/api/session/") -> handleStatus(path, headers, output)
                    method == "PUT" && path.startsWith("/api/session/") && path.contains("/file/") ->
                        handleUpload(path, headers, input, output)
                    method == "POST" && path.endsWith("/cancel") -> handleCancel(path, headers, output)
                    else -> respondError(output, 404, "not found")
                }
                output.flush()
            } catch (err: Exception) {
                Log.d("FileDropServer", "connection ended: ${err.message}")
            }
        }
    }

    private fun respondInfo(output: OutputStream) {
        val reply = DiscoveryReply(
            id = identity.deviceId,
            name = deviceName().take(64),
            port = portProvider(),
            fingerprint = identity.fingerprint,
        )
        respondJson(output, 200, json.encodeToString(DiscoveryReply.serializer(), reply))
    }

    private fun handlePair(
        input: InputStream,
        headers: Map<String, String>,
        output: OutputStream,
        address: InetAddress,
    ) {
        val body = readBody(input, headers, 64 * 1024) ?: return respondError(output, 411, "length required")
        val request = runCatching {
            json.decodeFromString(PairRequest.serializer(), body.toString(Charsets.UTF_8))
        }.getOrElse { return respondError(output, 400, "invalid pairing request") }
        if (request.deviceId.isBlank() || request.deviceId.length > 128) {
            return respondError(output, 400, "invalid device identifier")
        }
        state.verifyPairing(request.code, request.deviceId, address).fold(
            onSuccess = { token ->
                respondJson(
                    output,
                    200,
                    json.encodeToString(
                        PairResponse.serializer(),
                        PairResponse(token, 3600),
                    ),
                )
            },
            onFailure = { err ->
                val message = err.message ?: "pairing failed"
                val code = if (message.contains("too many")) 429 else 401
                respondError(output, code, message)
            },
        )
    }

    private fun handleCreateSession(
        input: InputStream,
        headers: Map<String, String>,
        output: OutputStream,
    ) {
        val deviceId = authorize(headers) ?: return respondError(output, 401, "missing or expired token")
        val body = readBody(input, headers, 8 * 1024 * 1024)
            ?: return respondError(output, 411, "length required")
        val request = runCatching {
            json.decodeFromString(CreateSessionRequest.serializer(), body.toString(Charsets.UTF_8))
        }.getOrElse { return respondError(output, 400, "invalid manifest") }
        state.createSession(deviceId, request.sender.filterNot { it.isISOControl() }.take(64), request.files)
            .fold(
                onSuccess = { id ->
                    respondJson(
                        output,
                        200,
                        json.encodeToString(
                            CreateSessionResponse.serializer(),
                            CreateSessionResponse(id, "pending"),
                        ),
                    )
                },
                onFailure = { err ->
                    val message = err.message ?: "could not create session"
                    respondError(
                        output,
                        if (message.contains("too many")) 429 else 400,
                        message,
                    )
                },
            )
    }

    private fun handleStatus(path: String, headers: Map<String, String>, output: OutputStream) {
        val deviceId = authorize(headers) ?: return respondError(output, 401, "missing or expired token")
        val id = path.removePrefix("/api/session/").substringBefore('/')
        val status = state.statusFor(id, deviceId)
            ?: return respondError(output, 404, "session not found")
        respondJson(output, 200, json.encodeToString(SessionStatusDto.serializer(), status))
    }

    private fun handleUpload(
        path: String,
        headers: Map<String, String>,
        input: InputStream,
        output: OutputStream,
    ) {
        val deviceId = authorize(headers) ?: return respondError(output, 401, "missing or expired token")
        val rest = path.removePrefix("/api/session/")
        val id = rest.substringBefore('/')
        val index = rest.substringAfter("/file/", "").toIntOrNull()
            ?: return respondError(output, 400, "invalid file index")
        val digest = headers["x-file-sha256"]
            ?: return respondError(output, 400, "missing X-File-SHA256 header")
        val length = headers["content-length"]?.toLongOrNull()
            ?: return respondError(output, 411, "length required")
        state.receiveFile(id, deviceId, index, digest, length, input).fold(
            onSuccess = { response ->
                respondJson(
                    output,
                    200,
                    json.encodeToString(
                        com.filedrop.app.core.UploadResponse.serializer(),
                        response,
                    ),
                )
            },
            onFailure = { err ->
                val message = err.message ?: "upload failed"
                val code = when {
                    err is SecurityException -> 403
                    message.contains("cancelled", true) -> 409
                    message.contains("approved") -> 403
                    else -> 400
                }
                respondError(output, code, message)
            },
        )
    }

    private fun handleCancel(path: String, headers: Map<String, String>, output: OutputStream) {
        val deviceId = authorize(headers) ?: return respondError(output, 401, "missing or expired token")
        val id = path.removePrefix("/api/session/").substringBefore('/')
        state.cancel(id, deviceId).fold(
            onSuccess = { respondJson(output, 200, """{"ok":true}""") },
            onFailure = { respondError(output, 409, it.message ?: "could not cancel") },
        )
    }

    private fun authorize(headers: Map<String, String>): String? {
        val header = headers["authorization"] ?: return null
        if (!header.startsWith("Bearer ")) return null
        return state.validateToken(header.removePrefix("Bearer ").trim())
    }

    private fun readBody(input: InputStream, headers: Map<String, String>, max: Int): ByteArray? {
        val length = headers["content-length"]?.toLongOrNull() ?: return null
        if (length < 0 || length > max) throw IllegalArgumentException("body too large")
        val bytes = ByteArray(length.toInt())
        var offset = 0
        while (offset < bytes.size) {
            val read = input.read(bytes, offset, bytes.size - offset)
            if (read < 0) break
            offset += read
        }
        return if (offset == bytes.size) bytes else null
    }

    private fun readHeaders(input: InputStream): Map<String, String> {
        val headers = LinkedHashMap<String, String>()
        while (true) {
            val line = readLine(input) ?: break
            if (line.isEmpty()) break
            val index = line.indexOf(':')
            if (index > 0) {
                headers[line.substring(0, index).trim().lowercase()] =
                    line.substring(index + 1).trim()
            }
        }
        return headers
    }

    private fun readLine(input: InputStream): String? {
        val out = ByteArrayOutputStream()
        while (out.size() < 8192) {
            val b = input.read()
            if (b < 0) return if (out.size() == 0) null else out.toString(Charsets.ISO_8859_1.name())
            if (b == '\n'.code) break
            if (b != '\r'.code) out.write(b)
        }
        return out.toString(Charsets.ISO_8859_1.name())
    }

    private fun respondJson(output: OutputStream, code: Int, body: String) {
        val bytes = body.toByteArray(Charsets.UTF_8)
        val header = buildString {
            append("HTTP/1.1 $code ${reason(code)}\r\n")
            append("Content-Type: application/json\r\n")
            append("Content-Length: ${bytes.size}\r\n")
            append("Connection: close\r\n")
            append("\r\n")
        }
        output.write(header.toByteArray(Charsets.ISO_8859_1))
        output.write(bytes)
        output.flush()
    }

    private fun respondError(output: OutputStream, code: Int, message: String) {
        respondJson(output, code, json.encodeToString(ErrorResponse.serializer(), ErrorResponse(message)))
    }

    private fun reason(code: Int): String = when (code) {
        200 -> "OK"
        400 -> "Bad Request"
        401 -> "Unauthorized"
        403 -> "Forbidden"
        404 -> "Not Found"
        409 -> "Conflict"
        411 -> "Length Required"
        429 -> "Too Many Requests"
        else -> "Error"
    }
}
