package com.filedrop.app.security

import android.os.SystemClock
import com.filedrop.app.core.constantTimeEquals
import com.filedrop.app.core.normalizeCode
import java.net.InetAddress
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedDeque
import java.util.concurrent.TimeUnit

data class PairingInfo(val code: String, val remainingSeconds: Long)

class PairingManager(
    private val ttlSeconds: Long = 300,
    private val maxAttemptsPerMinute: Int = 5,
) {
    private val random = SecureRandom()
    private val alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
    private var code: String = generateCode()
    private var issuedAt: Long = SystemClock.elapsedRealtime()
    private var tokens = ConcurrentHashMap<String, TokenRecord>()
    private val attempts = ConcurrentHashMap<String, ConcurrentLinkedDeque<Long>>()

    data class TokenRecord(val deviceId: String, val expiresAt: Long)

    @Synchronized
    fun info(): PairingInfo {
        rotateIfNeeded()
        val elapsed = SystemClock.elapsedRealtime() - issuedAt
        return PairingInfo(code, ((ttlSeconds * 1000 - elapsed) / 1000).coerceAtLeast(0))
    }

    @Synchronized
    fun rotate() {
        code = generateCode()
        issuedAt = SystemClock.elapsedRealtime()
    }

    fun allowAttempt(address: InetAddress): Boolean {
        val key = address.hostAddress ?: return false
        val queue = attempts[key] ?: return true
        prune(queue)
        return queue.size < maxAttemptsPerMinute
    }

    fun recordFailure(address: InetAddress) {
        val key = address.hostAddress ?: return
        val queue = attempts.getOrPut(key) { ConcurrentLinkedDeque() }
        prune(queue)
        queue.addLast(SystemClock.elapsedRealtime())
    }

    fun recordSuccess(address: InetAddress) {
        attempts.remove(address.hostAddress)
    }

    @Synchronized
    fun verifyAndIssue(input: String, deviceId: String, address: InetAddress): Result<String> {
        if (!allowAttempt(address)) {
            return Result.failure(SecurityException("too many failed pairing attempts; try again later"))
        }
        rotateIfNeeded()
        val normalized = normalizeCode(input)
        if (normalized.length != 6 || !constantTimeEquals(normalized, code)) {
            recordFailure(address)
            return Result.failure(SecurityException("pairing code is invalid or expired"))
        }
        recordSuccess(address)
        val bytes = ByteArray(32).also(random::nextBytes)
        val token = bytes.joinToString("") { "%02x".format(it) }
        tokens[token] = TokenRecord(deviceId, SystemClock.elapsedRealtime() + TimeUnit.HOURS.toMillis(1))
        return Result.success(token)
    }

    fun validateToken(token: String): String? {
        val record = tokens[token] ?: return null
        if (record.expiresAt <= SystemClock.elapsedRealtime()) {
            tokens.remove(token)
            return null
        }
        return record.deviceId
    }

    @Synchronized
    private fun rotateIfNeeded() {
        if (SystemClock.elapsedRealtime() - issuedAt >= ttlSeconds * 1000) {
            rotate()
        }
    }

    private fun prune(queue: ConcurrentLinkedDeque<Long>) {
        val cutoff = SystemClock.elapsedRealtime() - 60_000
        while (true) {
            val first = queue.peekFirst() ?: break
            if (first < cutoff) queue.pollFirst() else break
        }
    }

    private fun generateCode(): String {
        val sb = StringBuilder(6)
        repeat(6) { sb.append(alphabet[random.nextInt(alphabet.length)]) }
        return sb.toString()
    }

    fun tokenCount(): Int = tokens.size

    companion object {
        fun tokenIsWellFormed(token: String): Boolean =
            token.length == 64 && token.all { it.isDigit() || it.lowercaseChar() in 'a'..'f' }

        fun digestEquals(a: String, b: String): Boolean = MessageDigest.isEqual(
            a.toByteArray(), b.toByteArray()
        )
    }
}
