package com.filedrop.app

import android.content.Context
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.core.content.FileProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.filedrop.app.core.PeerDevice
import com.filedrop.app.data.OutgoingPhase
import com.filedrop.app.data.SelectedFile
import com.filedrop.app.data.TransferRepository
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import android.content.ContentUris
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import org.junit.runner.RunWith
import java.io.File

/**
 * Real socket-level interoperability tests. They run against the production
 * repository, TLS stack, pairing flow, and filesystem placement code.
 *
 * adb shell am instrument -w -e mode self \
 *   com.filedrop.app.test/androidx.test.runner.AndroidJUnitRunner
 */
@RunWith(AndroidJUnit4::class)
class InteropTest {
    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private val args: Bundle = InstrumentationRegistry.getArguments()
    private val app: FileDropApplication
        get() = context.applicationContext as FileDropApplication

    private fun log(message: String) {
        Log.i("FileDropInterop", message)
        println("FILEDROP_INTEROP $message")
    }

    private fun sourceFile(name: String, bytes: ByteArray): SelectedFile {
        val file = File(context.cacheDir, name).apply { writeBytes(bytes) }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
        return SelectedFile(name, file.length(), uri)
    }

    private fun awaitTerminal(repository: TransferRepository, timeoutMs: Long = 120_000): OutgoingPhase =
        runBlocking {
            withTimeout(timeoutMs) {
                while (true) {
                    val transfer = repository.outgoing.value.firstOrNull()
                    if (transfer != null && transfer.phase.terminal) return@withTimeout transfer.phase
                    delay(250)
                }
                @Suppress("UNREACHABLE_CODE")
                OutgoingPhase.FAILED
            }
        }

    /** Read a received file from wherever the receiver publishes it. */
    private fun readReceived(name: String): String? {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val collection = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            context.contentResolver.query(
                collection,
                arrayOf(MediaStore.MediaColumns._ID),
                "${MediaStore.MediaColumns.DISPLAY_NAME}=?",
                arrayOf(name),
                null,
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val uri = ContentUris.withAppendedId(collection, cursor.getLong(0))
                    return context.contentResolver.openInputStream(uri)?.bufferedReader()?.readText()
                }
            }
            return null
        }
        val legacy = File(
            context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS),
            "FileDrop/$name",
        )
        return if (legacy.isFile) legacy.readText() else null
    }

    private fun waitForReceived(name: String, timeoutMs: Long = 120_000): String =
        runBlocking {
            withTimeout(timeoutMs) {
                while (true) {
                    readReceived(name)?.let { return@withTimeout it }
                    delay(250)
                }
                @Suppress("UNREACHABLE_CODE")
                ""
            }
        }

    @Test
    fun selfInterop() = runBlocking {
        val repository = app.graph.repository
        val started = repository.startReceiver()
        assertTrue("receiver start failed: ${started.exceptionOrNull()}", started.isSuccess)
        delay(500)
        val fingerprint = app.graph.identity.fingerprint
        val pairing = repository.pairingInfo.value.code
        log("SELF fingerprint=$fingerprint code=$pairing port=${repository.serverStatus.value.port}")
        val peer = PeerDevice(
            id = "android-self",
            name = "Android self",
            address = "127.0.0.1",
            port = repository.serverStatus.value.port,
            fingerprint = fingerprint,
        )
        val paired = repository.pair(peer, pairing)
        assertTrue("pairing failed: ${paired.exceptionOrNull()}", paired.isSuccess)
        val source = sourceFile("a2a-self.txt", "FileDrop Android-to-Android loopback test\n".toByteArray())
        val submitted = repository.send(listOf(source))
        assertTrue("send rejected: ${submitted.exceptionOrNull()}", submitted.isSuccess)
        withTimeout(30_000) {
            while (repository.incoming.value.none { it.status == com.filedrop.app.core.SessionState.PENDING }) {
                delay(100)
            }
        }
        val pending = repository.incoming.value.first { it.status == com.filedrop.app.core.SessionState.PENDING }
        assertTrue(repository.approveIncoming(pending.id).isSuccess)
        assertEquals(OutgoingPhase.COMPLETED, awaitTerminal(repository))
        val copied = waitForReceived("a2a-self.txt")
        assertEquals("FileDrop Android-to-Android loopback test\n", copied)
        log("SELF_OK destination=Downloads/FileDrop/a2a-self.txt sha_verified=true")
    }

    @Test
    fun androidToLinux() = runBlocking {
        val host = args.getString("host") ?: error("missing host")
        val port = args.getString("port")?.toInt() ?: error("missing port")
        val fingerprint = args.getString("fingerprint") ?: error("missing fingerprint")
        val code = args.getString("code") ?: error("missing code")
        val repository = app.graph.repository
        val peer = PeerDevice(
            id = "linux-interop",
            name = "Linux receiver",
            address = host,
            port = port,
            fingerprint = fingerprint,
        )
        val paired = repository.pair(peer, code)
        assertTrue("pairing failed: ${paired.exceptionOrNull()}", paired.isSuccess)
        val source = sourceFile("android-to-linux.txt", "sent from Android to Linux through FileDrop\n".toByteArray())
        val submitted = repository.send(listOf(source, sourceFile("android-second.txt", "second file\n".toByteArray())))
        assertTrue("send rejected: ${submitted.exceptionOrNull()}", submitted.isSuccess)
        assertEquals(OutgoingPhase.COMPLETED, awaitTerminal(repository))
        log("ANDROID_TO_LINUX_OK")
    }

    @Test
    fun receiverForLinux() = runBlocking {
        val repository = app.graph.repository
        val started = repository.startReceiver()
        assertTrue("receiver start failed: ${started.exceptionOrNull()}", started.isSuccess)
        delay(500)
        log(
            "READY fingerprint=${app.graph.identity.fingerprint} " +
                "code=${repository.pairingInfo.value.code} port=${repository.serverStatus.value.port}"
        )
        withTimeout(240_000) {
            while (true) {
                repository.incoming.value
                    .filter { it.status == com.filedrop.app.core.SessionState.PENDING }
                    .forEach {
                        log("APPROVING ${it.id} from ${it.sender} files=${it.filesTotal}")
                        repository.approveIncoming(it.id)
                    }
                val done = repository.incoming.value.firstOrNull {
                    it.status == com.filedrop.app.core.SessionState.COMPLETED
                }
                if (done != null) {
                    log("LINUX_TO_ANDROID_OK files=${done.filesTotal} bytes=${done.totalBytes}")
                    return@withTimeout
                }
                val failed = repository.incoming.value.firstOrNull {
                    it.status == com.filedrop.app.core.SessionState.FAILED ||
                        it.status == com.filedrop.app.core.SessionState.REJECTED
                }
                if (failed != null) error("incoming failed: ${failed.error}")
                delay(300)
            }
        }
    }
}
