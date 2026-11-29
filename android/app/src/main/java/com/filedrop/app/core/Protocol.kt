package com.filedrop.app.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Shared FileDrop v1 wire protocol. Field names must match the Linux implementation. */
object Protocol {
    const val VERSION = "1.0"
    const val DISCOVERY_MAGIC = "FILEDROP_DISCOVER_V1"
    const val DISCOVERY_REPLY_MAGIC = "FILEDROP_DEVICE_V1"
    const val DEFAULT_PORT = 45998
    const val DEFAULT_DISCOVERY_PORT = 45999
    const val MAX_MANIFEST_FILES = 20_000
    const val MAX_PATH_DEPTH = 32
}

@Serializable
data class DiscoveryReply(
    val magic: String = Protocol.DISCOVERY_REPLY_MAGIC,
    val id: String,
    val name: String,
    val version: String = Protocol.VERSION,
    val port: Int,
    val fingerprint: String,
    @SerialName("requires_approval") val requiresApproval: Boolean = true,
)

@Serializable
data class PairRequest(
    val code: String,
    @SerialName("device_id") val deviceId: String,
    @SerialName("device_name") val deviceName: String,
)

@Serializable
data class PairResponse(
    val token: String,
    @SerialName("expires_in_secs") val expiresInSecs: Long,
)

@Serializable
data class ManifestFile(
    val path: String,
    val size: Long,
    val sha256: String,
)

@Serializable
data class CreateSessionRequest(
    val sender: String,
    val files: List<ManifestFile>,
)

@Serializable
data class CreateSessionResponse(
    @SerialName("session_id") val sessionId: String,
    val status: String,
)

@Serializable
data class SessionStatusDto(
    @SerialName("session_id") val sessionId: String,
    val status: String,
    @SerialName("files_total") val filesTotal: Int,
    @SerialName("files_done") val filesDone: Int,
    @SerialName("received_bytes") val receivedBytes: Long,
    @SerialName("total_bytes") val totalBytes: Long,
    @SerialName("current_file") val currentFile: String? = null,
    val error: String? = null,
)

@Serializable
data class UploadResponse(
    val ok: Boolean,
    val path: String,
    val sha256: String,
)

@Serializable
data class ErrorResponse(val error: String)

@Serializable
data class InfoResponse(
    val magic: String = Protocol.DISCOVERY_REPLY_MAGIC,
    val id: String,
    val name: String,
    val version: String = Protocol.VERSION,
    val port: Int,
    val fingerprint: String,
    @SerialName("requires_approval") val requiresApproval: Boolean = true,
)

data class PeerDevice(
    val id: String,
    val name: String,
    val address: String,
    val port: Int,
    val fingerprint: String,
    val version: String = Protocol.VERSION,
    val source: PeerSource = PeerSource.DISCOVERY,
)

enum class PeerSource { DISCOVERY, MANUAL, QR }

enum class SessionState(val wire: String) {
    PENDING("pending"),
    APPROVED("approved"),
    TRANSFERRING("transferring"),
    COMPLETED("completed"),
    FAILED("failed"),
    CANCELLED("cancelled"),
    REJECTED("rejected");

    val display: String
        get() = wire.replaceFirstChar { it.uppercase() }

    val terminal: Boolean
        get() = this == COMPLETED || this == FAILED || this == CANCELLED || this == REJECTED

    companion object {
        fun fromWire(value: String): SessionState =
            entries.firstOrNull { it.wire == value } ?: FAILED
    }
}
