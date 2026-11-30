package com.filedrop.app

import com.filedrop.app.core.SessionState
import com.filedrop.app.core.isLocalAddress
import java.net.InetAddress
import com.filedrop.app.core.formatBytes
import com.filedrop.app.core.sanitizeRelativePath
import com.filedrop.app.core.uniqueName
import com.filedrop.app.organizer.Category
import com.filedrop.app.organizer.OrganizerEngine
import com.filedrop.app.transfer.ReceivedStorage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CoreTest {
    @Test
    fun receiveStorageSplitsRelativePaths() {
        assertEquals(
            listOf("folder", "sub", "file.txt"),
            ReceivedStorage.segments("folder/sub/file.txt"),
        )
        assertEquals(listOf("top.txt"), ReceivedStorage.segments("/top.txt"))
        assertTrue(ReceivedStorage.segments("//").isEmpty())
    }

    @Test
    fun safeRelativePathsAreAccepted() {
        assertEquals("photo.jpg", sanitizeRelativePath("photo.jpg"))
        assertEquals("folder/sub/file.txt", sanitizeRelativePath("folder/sub/file.txt"))
        assertEquals("folder/file", sanitizeRelativePath("./folder//file"))
    }

    @Test
    fun traversalAndHostileNamesAreRejected() {
        assertNull(sanitizeRelativePath("../secret"))
        assertNull(sanitizeRelativePath("a/../../b"))
        assertNull(sanitizeRelativePath("/etc/passwd"))
        assertNull(sanitizeRelativePath("a\\b"))
        assertNull(sanitizeRelativePath(""))
        assertNull(sanitizeRelativePath("bad\u0000name"))
    }

    @Test
    fun collisionsGetNumberedNames() {
        assertEquals("report.pdf", uniqueName(setOf("other.pdf"), "report.pdf"))
        assertEquals("report (1).pdf", uniqueName(setOf("report.pdf"), "report.pdf"))
        assertEquals("report (2).pdf", uniqueName(setOf("report.pdf", "report (1).pdf"), "report.pdf"))
        assertEquals("README (1)", uniqueName(setOf("README"), "README"))
    }

    @Test
    fun organizerCategoriesAreStable() {
        assertEquals(Category.IMAGES, OrganizerEngine.categorize("holiday.JPG"))
        assertEquals(Category.VIDEOS, OrganizerEngine.categorize("clip.mp4"))
        assertEquals(Category.AUDIO, OrganizerEngine.categorize("song.flac"))
        assertEquals(Category.DOCUMENTS, OrganizerEngine.categorize("notes.pdf"))
        assertEquals(Category.ARCHIVES, OrganizerEngine.categorize("src.zip"))
        assertEquals(Category.INSTALLERS, OrganizerEngine.categorize("app.apk"))
        assertEquals(Category.CODE, OrganizerEngine.categorize("main.kt"))
        assertEquals(Category.OTHER, OrganizerEngine.categorize("unknown.bin"))
    }

    @Test
    fun wireStatusesMapBothWays() {
        SessionState.entries.forEach { state ->
            assertEquals(state, SessionState.fromWire(state.wire))
        }
        assertTrue(SessionState.COMPLETED.terminal)
        assertTrue(SessionState.REJECTED.terminal)
        assertTrue(!SessionState.APPROVED.terminal)
        assertEquals(SessionState.FAILED, SessionState.fromWire("garbage"))
    }

    @Test
    fun tailnetAddressesAreAcceptedButPublicOnesAreNot() {
        assertTrue(isLocalAddress(InetAddress.getByName("100.86.217.106")))
        assertTrue(isLocalAddress(InetAddress.getByName("100.64.0.1")))
        assertTrue(isLocalAddress(InetAddress.getByName("100.127.255.254")))
        assertTrue(isLocalAddress(InetAddress.getByName("192.168.10.11")))
        assertTrue(!isLocalAddress(InetAddress.getByName("8.8.8.8")))
        assertTrue(!isLocalAddress(InetAddress.getByName("100.0.0.1")))
        assertTrue(!isLocalAddress(InetAddress.getByName("100.128.0.1")))
    }

    @Test
    fun byteFormattingIsReadable() {
        assertEquals("512 B", formatBytes(512))
        assertEquals("1.0 KiB", formatBytes(1024))
        assertEquals("1.5 MiB", formatBytes(1024L * 1024 + 512 * 1024))
    }
}
