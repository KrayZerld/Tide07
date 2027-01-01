package com.kray7erld.tide07

import com.kray7erld.tide07.ipc.INVALID
import com.kray7erld.tide07.ipc.RevisionGate
import com.kray7erld.tide07.ipc.bounded
import com.kray7erld.tide07.vpn.GeoAssetSeeder
import com.kray7erld.tide07.vpn.TunPlan
import com.kray7erld.tide07.vpn.atomicWrite
import com.kray7erld.tide07.vpn.sha256
import com.kray7erld.tide07.vpn.stopWithRecovery
import com.kray7erld.tide07.vpn.StopGate
import com.kray7erld.tide07.ui.state.RefreshCounts
import com.kray7erld.tide07.ui.state.RefreshResult
import com.kray7erld.tide07.ui.state.refreshBatch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.launch
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.yield
import java.nio.file.Files
import org.junit.Assert.*
import org.junit.Test

class ControlTest {
    @Test fun overlappingStopsInvalidateQueuedWritesAndReleaseOnce() {
        val events = mutableListOf<Boolean>()
        val gate = StopGate { stopping, _ -> events.add(stopping) }
        val old = gate.ticket()
        gate.request()
        assertThrows(IllegalStateException::class.java) {
            gate.stopping { error("failed cleanup") }
        }
        assertNull(gate.ticket())
        gate.complete()
        assertNotEquals(old, gate.ticket())
        assertEquals(listOf(true, false), events)
    }

    @Test fun batchCountsBusySkippedAndFailedIndependently() = runBlocking {
        val pauses = mutableListOf<Long>()
        val counts = refreshBatch(listOf("retry", "busy", "skip", "fail"), { pauses.add(it) }) {
            when (it) {
                "retry" -> if (pauses.isEmpty()) RefreshResult.CONFLICT else RefreshResult.SUCCESS
                "busy" -> RefreshResult.CONFLICT
                "skip" -> RefreshResult.SKIPPED
                else -> RefreshResult.FAILED
            }
        }
        assertEquals(RefreshCounts(1, 2, 1), counts)
        assertEquals(listOf(100L, 100L, 200L, 400L), pauses)
    }

    @Test fun cancellationDuringBackoffEndsBatch() = runBlocking {
        val calls = mutableListOf<String>()
        val batch = launch {
            refreshBatch(listOf("one", "two"), { awaitCancellation() }) {
                calls.add(it)
                RefreshResult.CONFLICT
            }
        }
        yield()
        batch.cancelAndJoin()
        assertEquals(listOf("one"), calls)
    }

    @Test fun stopRecoversLostSessionAndBacksOff() {
        val trace = mutableListOf<String>()
        val replies = ArrayDeque(listOf("lost", "busy", "busy", "ok"))
        val result = stopWithRecovery(
            needsReconnect = { trace.lastOrNull() == "lost" },
            reconnect = { trace.add("reconnect"); "ok" },
            stop = { replies.removeFirst().also { trace.add(it) } },
            succeeded = { it == "ok" },
            conflict = { it == "busy" },
            pause = { trace.add(it.toString()) }
        )
        assertEquals("ok", result)
        assertEquals(listOf("lost", "reconnect", "busy", "25", "busy", "50", "ok"), trace)
    }

    @Test fun failedRecoveryNeverReportsSuccess() {
        val pauses = mutableListOf<Long>()
        val busy = stopWithRecovery({ false }, { error("unexpected reconnect") }, { "busy" },
            { false }, { true }, { pauses.add(it) })
        assertEquals("busy", busy)
        assertEquals(8, pauses.size)
        assertEquals(500L, pauses.last())
        val failed = stopWithRecovery({ true }, { "offline" }, { error("no session") },
            { false }, { false })
        assertEquals("offline", failed)
    }

    @Test fun binderCountsBytes() {
        val ascii = "x".repeat(192 * 1024)
        val unicode = "\u6d77".repeat(64 * 1024)
        for (value in listOf(ascii, unicode)) {
            assertEquals(value, value.bounded())
            assertEquals(INVALID, (value + "x").bounded())
        }
    }

    @Test fun revisionOrderingIsPerConnection() {
        val gate = RevisionGate()
        assertTrue(gate.accept(0))
        assertTrue(gate.accept(5))
        assertFalse(gate.accept(5))
        assertFalse(gate.accept(3))
        assertTrue(RevisionGate().accept(0))
    }

    @Test fun planDefaultsAndRanges() {
        assertEquals("172.19.0.1/30", TunPlan.parse(null).ipv4Cidr)
        assertEquals(9000, TunPlan.parse(" ").mtu)
        assertEquals("10.0.0.1/24", TunPlan(1280, "10.0.0.1", 24).ipv4Cidr)
        rejects { TunPlan(1279) }
        rejects { TunPlan(ipv4Prefix = 33) }
        rejects { TunPlan(ipv4Address = "hostname") }
        rejects { TunPlan(dnsIp = "172.19.0.256") }
        rejects { TunPlan(dnsIp = "127.0.0.1") }
    }

    @Test fun selfNeverIncluded() {
        assertEquals(listOf("self"), TunPlan().excludingSelf("self").disallowedPackages)
        val plan = TunPlan(allowedPackages = listOf("other", "self"))
        assertEquals(listOf("other"), plan.excludingSelf("self").allowedPackages)
        rejects { plan.copy(disallowedPackages = listOf("other")) }
        rejects { TunPlan(allowedPackages = listOf("self")).excludingSelf("self") }
    }

    @Test fun geoProtectsNewerAndUnknownAssets() {
        assertTrue(GeoAssetSeeder.shouldSeed(false, null, null, false))
        assertTrue(GeoAssetSeeder.shouldSeed(true, 3, 2, true))
        assertFalse(GeoAssetSeeder.shouldSeed(true, 3, 3, true))
        assertFalse(GeoAssetSeeder.shouldSeed(true, 2, 3, true))
        assertFalse(GeoAssetSeeder.shouldSeed(true, 3, 2, false))
        assertFalse(GeoAssetSeeder.shouldSeed(true, null, null, true))
    }

    @Test fun partialWritesNeverReplaceCommittedData() {
        val dir = Files.createTempDirectory("tide-test").toFile()
        val file = dir.resolve("profile_url:../a".toByteArray().sha256())
        try {
            assertTrue(file.name.matches(Regex("[0-9a-f]{64}")))
            file.atomicWrite { it.write(1) }
            rejects { file.atomicWrite { it.write(2); require(false) } }
            assertArrayEquals(byteArrayOf(1), file.readBytes())
            file.atomicWrite { it.write(3) }
            assertArrayEquals(byteArrayOf(3), file.readBytes())
            assertEquals(1, dir.list()?.size)
        } finally {
            file.delete()
            dir.delete()
        }
    }

    private fun rejects(block: () -> Unit) {
        assertTrue(runCatching(block).exceptionOrNull() is IllegalArgumentException)
    }
}
