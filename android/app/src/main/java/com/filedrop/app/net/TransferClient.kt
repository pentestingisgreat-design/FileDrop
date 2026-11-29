package com.filedrop.app.net

import android.content.Context
import android.net.Uri
import android.util.Log
import com.filedrop.app.core.CreateSessionRequest
import com.filedrop.app.core.CreateSessionResponse
import com.filedrop.app.core.ErrorResponse
import com.filedrop.app.core.InfoResponse
import com.filedrop.app.core.ManifestFile
import com.filedrop.app.core.PairRequest
import com.filedrop.app.core.PairResponse
import com.filedrop.app.core.PeerDevice
import com.filedrop.app.core.SessionStatusDto
import com.filedrop.app.core.UploadResponse
import com.filedrop.app.core.constantTimeEquals
import com.filedrop.app.core.isLocalAddress
import com.filedrop.app.core.sha256Hex
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okio.BufferedSink
import java.io.IOException
import java.net.InetAddress
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager

data class ProbeResult(
    val host: String,
    val port: Int,
    val id: String,
    val name: String,
    val fingerprint: String,
    val version: String,
)

class FingerprintTrustManager(private val expected: String) : X509TrustManager {
    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        throw CertificateException("client certificates are not accepted")
    }

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull() ?: throw CertificateException("server presented no certificate")
        val actual = sha256Hex(leaf.encoded)
        if (!constantTimeEquals(actual.lowercase(), expected.lowercase())) {
            throw CertificateException("pinned certificate mismatch")
        }
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

class RecordingTrustManager : X509TrustManager {
    @Volatile var fingerprint: String? = null

    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        throw CertificateException("client certificates are not accepted")
    }

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull() ?: throw CertificateException("server presented no certificate")
        fingerprint = sha256Hex(leaf.encoded)
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

private fun pinnedClient(fingerprint: String): OkHttpClient {
    val trust = FingerprintTrustManager(fingerprint)
    val context = SSLContext.getInstance("TLS").apply {
        init(null, arrayOf(trust), SecureRandom())
    }
    return OkHttpClient.Builder()
        .sslSocketFactory(context.socketFactory, trust)
        .hostnameVerifier { _, _ -> true }
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(120, TimeUnit.SECONDS)
        .writeTimeout(120, TimeUnit.SECONDS)
        .retryOnConnectionFailure(false)
        .build()
}

private fun baseUrl(peer: PeerDevice): String {
    val host = if (peer.address.contains(':') && !peer.address.startsWith("[")) "[${peer.address}]" else peer.address
    return "https://$host:${peer.port}"
}

class TransferClient(private val context: Context) {
    private val json = Json { ignoreUnknownKeys = true }

    suspend fun pair(peer: PeerDevice, code: String, deviceId: String, deviceName: String): Result<String> =
        withContext(Dispatchers.IO) {
            runCatching {
                val client = pinnedClient(peer.fingerprint)
                val body = json.encodeToString(
                    PairRequest.serializer(),
                    PairRequest(code, deviceId, deviceName),
                ).toRequestBody(JSON)
                val request = Request.Builder()
                    .url("${baseUrl(peer)}/api/pair")
                    .post(body)
                    .build()
                client.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) throw IOException(errorMessage(response))
                    val decoded = json.decodeFromString(
                        PairResponse.serializer(),
                        response.body?.string() ?: throw IOException("empty pairing response"),
                    )
                    if (decoded.token.length != 64) throw IOException("invalid pairing token")
                    decoded.token
                }
            }
        }

    suspend fun createSession(
        peer: PeerDevice,
        token: String,
        sender: String,
        files: List<ManifestFile>,
    ): Result<CreateSessionResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val client = pinnedClient(peer.fingerprint)
            val payload = json.encodeToString(
                CreateSessionRequest.serializer(),
                CreateSessionRequest(sender, files),
            ).toRequestBody(JSON)
            val request = Request.Builder()
                .url("${baseUrl(peer)}/api/session")
                .header("Authorization", "Bearer $token")
                .post(payload)
                .build()
            client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) throw IOException(errorMessage(response))
                json.decodeFromString(
                    CreateSessionResponse.serializer(),
                    response.body?.string() ?: throw IOException("empty session response"),
                )
            }
        }
    }

    suspend fun status(peer: PeerDevice, token: String, sessionId: String): Result<SessionStatusDto> =
        withContext(Dispatchers.IO) {
            runCatching {
                val client = pinnedClient(peer.fingerprint)
                val request = Request.Builder()
                    .url("${baseUrl(peer)}/api/session/$sessionId")
                    .header("Authorization", "Bearer $token")
                    .get()
                    .build()
                client.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) throw IOException(errorMessage(response))
                    json.decodeFromString(
                        SessionStatusDto.serializer(),
                        response.body?.string() ?: throw IOException("empty status response"),
                    )
                }
            }
        }

    suspend fun upload(
        peer: PeerDevice,
        token: String,
        sessionId: String,
        index: Int,
        file: ManifestFile,
        uri: Uri,
        cancel: AtomicBoolean,
        onProgress: (Long) -> Unit,
    ): Result<UploadResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val resolver = context.contentResolver
            val client = pinnedClient(peer.fingerprint)
            val body = object : RequestBody() {
                override fun contentType(): okhttp3.MediaType = BINARY
                override fun contentLength(): Long = file.size
                override fun writeTo(sink: BufferedSink) {
                    val input = resolver.openInputStream(uri)
                        ?: throw IOException("cannot read ${file.path}")
                    input.use { stream ->
                        val buffer = ByteArray(128 * 1024)
                        var sent = 0L
                        while (sent < file.size) {
                            if (cancel.get()) throw IOException("transfer cancelled")
                            val want = minOf(buffer.size.toLong(), file.size - sent).toInt()
                            val read = stream.read(buffer, 0, want)
                            if (read < 0) break
                            sink.write(buffer, 0, read)
                            sent += read
                            onProgress(sent)
                        }
                        if (sent != file.size) {
                            throw IOException("source changed size while reading")
                        }
                    }
                }
            }
            val request = Request.Builder()
                .url("${baseUrl(peer)}/api/session/$sessionId/file/$index")
                .header("Authorization", "Bearer $token")
                .header("X-File-SHA256", file.sha256)
                .put(body)
                .build()
            client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) throw IOException(errorMessage(response))
                val decoded = json.decodeFromString(
                    UploadResponse.serializer(),
                    response.body?.string() ?: throw IOException("empty upload response"),
                )
                if (!decoded.ok || !decoded.sha256.equals(file.sha256, ignoreCase = true)) {
                    throw IOException("receiver verification failed")
                }
                decoded
            }
        }
    }

    suspend fun cancel(peer: PeerDevice, token: String, sessionId: String): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val client = pinnedClient(peer.fingerprint)
                val request = Request.Builder()
                    .url("${baseUrl(peer)}/api/session/$sessionId/cancel")
                    .header("Authorization", "Bearer $token")
                    .post("{}".toRequestBody(JSON))
                    .build()
                client.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) throw IOException(errorMessage(response))
                }
            }
        }

    private fun errorMessage(response: Response): String {
        val body = runCatching { response.body?.string() }.getOrNull()
        val decoded = runCatching {
            json.decodeFromString(ErrorResponse.serializer(), body ?: "")
        }.getOrNull()
        return decoded?.error ?: "HTTP ${response.code}"
    }

    companion object {
        private val JSON = "application/json; charset=utf-8".toMediaType()
        private val BINARY = "application/octet-stream".toMediaType()

        /**
         * Trust-on-first-use probe for manually entered addresses. The caller must show
         * the returned fingerprint and require explicit confirmation before pairing.
         */
        suspend fun probe(context: Context, host: String, port: Int): Result<ProbeResult> =
            withContext(Dispatchers.IO) {
                runCatching {
                    val addresses = InetAddress.getAllByName(host)
                    if (addresses.isEmpty() || addresses.none { isLocalAddress(it) }) {
                        throw IOException("address is not on the local network")
                    }
                    val trust = RecordingTrustManager()
                    val ssl = SSLContext.getInstance("TLS").apply {
                        init(null, arrayOf(trust), SecureRandom())
                    }
                    val client = OkHttpClient.Builder()
                        .sslSocketFactory(ssl.socketFactory, trust)
                        .hostnameVerifier { _, _ -> true }
                        .connectTimeout(6, TimeUnit.SECONDS)
                        .readTimeout(10, TimeUnit.SECONDS)
                        .build()
                    val displayHost = if (host.contains(':') && !host.startsWith("[")) "[$host]" else host
                    val request = Request.Builder()
                        .url("https://$displayHost:$port/api/info")
                        .get()
                        .build()
                    client.newCall(request).execute().use { response ->
                        if (!response.isSuccessful) throw IOException("HTTP ${response.code}")
                        val info = Json { ignoreUnknownKeys = true }.decodeFromString(
                            InfoResponse.serializer(),
                            response.body?.string() ?: throw IOException("empty response"),
                        )
                        val fingerprint = trust.fingerprint
                            ?: throw IOException("server certificate unavailable")
                        ProbeResult(
                            host = host,
                            port = port,
                            id = info.id,
                            name = info.name,
                            fingerprint = fingerprint,
                            version = info.version,
                        )
                    }
                }.onFailure { Log.w("FileDropClient", "probe failed: ${it.message}") }
            }
    }
}
