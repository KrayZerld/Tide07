package com.kray7erld.tide07

import com.kray7erld.tide07.ipc.orderedProbe
import com.kray7erld.tide07.ipc.snapshotData
import com.kray7erld.tide07.ui.model.*
import com.kray7erld.tide07.ui.state.delayRequest
import com.kray7erld.tide07.ui.state.canStandby
import com.kray7erld.tide07.ui.state.LifecycleIntents
import com.kray7erld.tide07.ui.state.RuleAdditions
import com.kray7erld.tide07.vpn.GeoAssetSeeder
import com.kray7erld.tide07.vpn.atomicWrite
import com.kray7erld.tide07.vpn.sha256
import java.nio.file.Files
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class StreamTest {
    @Test fun rulesetMetadataAndInvalidRules() {
        val json = JSONObject("""{"geo":{"ruleset":{"exists":true,"sizeBytes":312,"updatedAtMs":4294967297},
            "rulesetRevision":12,"rulesetRuleCount":136}}""")
        val geo = TideParsers.parseSnapshot(json).geo
        assertTrue(geo.rulesetPresent)
        assertEquals(312L, geo.rulesetSizeBytes)
        assertEquals(4294967297L, geo.rulesetUpdatedAtMs)
        assertEquals(12L, geo.rulesetRevision)
        assertEquals(136, geo.rulesetRuleCount)
        json.getJSONObject("geo").put("rulesetRevision", JSONObject.NULL).remove("rulesetRuleCount")
        val missing = TideParsers.parseSnapshot(json).geo
        assertNull(missing.rulesetRevision)
        assertNull(missing.rulesetRuleCount)
    }

    @Test fun invalidSeedNeverReplacesExistingFile() {
        val file = Files.createTempFile("geo", ".test").toFile()
        try {
            file.writeText("original")
            val data = ByteArray(130001) { it.toByte() }
            val valid = JSONObject().put("sizeBytes", data.size).put("sha256", data.sha256())
            for (bad in listOf(JSONObject().put("sha256", "bad"), JSONObject().put("sizeBytes", 1))) {
                assertThrows(IllegalStateException::class.java) {
                    file.atomicWrite { GeoAssetSeeder.copyVerified(data.inputStream(), it, bad) }
                }
                assertEquals("original", file.readText())
            }
            file.atomicWrite { assertEquals(data.sha256(), GeoAssetSeeder.copyVerified(data.inputStream(), it, valid)) }
            assertArrayEquals(data, file.readBytes())
        } finally {
            file.delete()
        }
    }

    private fun batch(seq: Int) = JSONObject("""{"requestId":"new","runId":7,"seq":$seq,"completed":1,"total":2,
        "active":["b"],"targets":["a","b"],"items":[{"name":"a","id":"a","delayMs":8,"status":"available"}]}""")

    @Test fun delayCommandsShareQueueAndPreserveIssueTime() {
        val nanos = 9_876_543_210L
        val request = JSONObject(delayRequest("new", "proxy", nanos).toString())
        assertEquals(nanos, request.getLong("issuedAtNanos"))
        assertEquals("new", request.getString("requestId"))
        assertTrue(orderedProbe("startDelayTest"))
        assertTrue(orderedProbe("cancelDelayTest"))
        assertFalse(orderedProbe("getDelayResults"))
    }

    @Test fun failedReadbackKeepsStopUntilBaseline() {
        val gate = LifecycleIntents()
        assertFalse(gate.requestStop(busy = true))
        gate.snapshotFailed()
        assertTrue(gate.pendingStop)
        assertFalse(gate.requestVpn(false))
        assertNull(snapshotData("""{"ok":false,"data":{"phase":"Running","revision":4}}"""))
        assertNull(snapshotData("""{"ok":true,"data":{}}"""))
        assertNotNull(snapshotData("""{"ok":true,"data":{"phase":"Running","revision":4}}"""))
        assertEquals(LifecycleIntents.Next.STOP, gate.takeNext())
        assertEquals(LifecycleIntents.Next.IDLE, gate.takeNext())
        gate.requestVpn(true)
        gate.snapshotFailed()
        assertEquals(LifecycleIntents.Next.IDLE, gate.takeNext())
    }

    @Test fun delayHistoryStaysMarkedAfterCancellationFailureAndIncompleteRepair() {
        val history = mapOf("a" to 99, "b" to 77)
        val initial = DelayTestState(requestId = "new", running = true, delays = history, sortSnapshot = history)
        val failed = initial.finish(DelayEnd.Failed)
        assertNull(failed.currentDelay("a"))
        assertEquals("上次 99 ms", failed.historyLabel("a"))
        val cancelled = TideParsers.mergeDelay(initial, batch(1).put("cancelled", true))
        assertEquals(DelayEnd.Cancelled, cancelled.end)
        val repair = TideParsers.mergeDelay(initial, batch(1).put("completed", 2).put("done", true))
        for (state in listOf(cancelled, repair.finish(DelayEnd.Incomplete))) {
            assertEquals(8, state.currentDelay("a"))
            assertNull(state.historyLabel("a"))
            assertNull(state.currentDelay("b"))
            assertEquals("上次 77 ms", state.historyLabel("b"))
            assertFalse(state.running || state.repairing)
        }
    }

    @Test fun delayRejectsLateRunsAndOutOfOrderBatches() {
        val st = TideParsers.mergeDelay(DelayTestState(requestId = "new", running = true), batch(2))
        assertEquals(8, st.delays["a"])
        assertEquals(setOf("b"), st.activeNodes)
        assertSame(st, TideParsers.mergeDelay(st, batch(1)))
        assertSame(st, TideParsers.mergeDelay(st, batch(3).put("runId", 5)))
        val done = TideParsers.mergeDelay(st, batch(4).put("cancelled", true).put("done", true))
        assertFalse(done.running)
        assertTrue(done.activeNodes.isEmpty())
        assertSame(done, TideParsers.mergeDelay(done, batch(5)))
    }

    @Test fun delayTerminalRequestsRepairOnlyForMissingCompletedRows() {
        val initial = DelayTestState(requestId = "new", running = true, delays = mapOf("b" to 77))
        val terminal = batch(3).put("completed", 2).put("done", true)
        val state = TideParsers.mergeDelay(initial, terminal)
        assertTrue(state.repairing && state.running)
        assertSame(state, TideParsers.mergeDelay(state, batch(4)))
        assertFalse(TideParsers.mergeDelay(initial, terminal.put("cancelled", true)).repairing)
        val page = batch(1).put("offset", 0)
        assertEquals(mapOf("a" to 8), TideParsers.delayPage(page, 7, 0, 2))
        assertNull(TideParsers.delayPage(page, 6, 0, 2))
        assertNull(TideParsers.delayPage(page, 7, 1, 2))
        page.getJSONArray("items").put(JSONObject().put("name", "b").put("delayMs", 12))
        val complete = TideParsers.mergeDelay(initial, page.put("done", true).put("completed", 2))
        assertFalse(complete.running || complete.repairing)
        assertEquals(12, complete.delays["b"])
    }

    @Test fun serviceTerminalRepairsMissingBatch() {
        val initial = ServiceProbeState(requestId = "new", running = true)
        assertSame(initial, TideParsers.mergeService(initial, batch(1).put("requestId", "old")))
        val st = TideParsers.mergeService(initial, batch(1))
        assertTrue(st.items.getValue("a").ok)
        assertSame(st, TideParsers.mergeService(st, batch(1)))
        assertSame(st, TideParsers.mergeService(st, batch(2).put("runId", 8)))
        val terminal = batch(3).put("done", true).put("completed", 2)
        terminal.getJSONArray("items").put(JSONObject().put("id", "b").put("status", "unreachable"))
        val done = TideParsers.mergeService(st, terminal)
        assertEquals(2, done.items.size)
        assertFalse(done.running)
        assertSame(done, TideParsers.mergeService(done, batch(4)))
    }

    @Test fun queuedRuleAddsUseOnlyAcknowledgedEdits() {
        val queue = RuleAdditions()
        queue.add("first.example", true)
        queue.add("failed.example", true)
        queue.add("third.example", false)
        val first = requireNotNull(queue.next(CoreSettingsDto()))
        assertEquals(listOf("first.example"), first.directRules)
        assertNotNull(queue.next(first)) // This write fails, so the confirmed snapshot stays unchanged.
        val third = requireNotNull(queue.next(first))
        assertEquals(first.directRules, third.directRules)
        assertEquals(listOf("third.example"), third.proxyRules)
        assertNull(queue.next(third))
    }

    @Test fun autoStandbyIsOnceAndStopWins() {
        val snap = TideSnapshot(phase = CorePhase.CORE_READY, activeProfileId = "a",
            profiles = listOf(ProfileSummary("a", "A")))
        val gate = LifecycleIntents()
        assertFalse(gate.shouldAutoStart(TideSnapshot()))
        assertTrue(gate.shouldAutoStart(snap))
        assertFalse(gate.shouldAutoStart(snap))
        assertFalse(gate.requestVpn(standbyStarting = true))
        assertEquals(LifecycleIntents.Next.VPN, gate.takeNext())
        assertEquals(LifecycleIntents.Next.IDLE, gate.takeNext())
        assertFalse(gate.requestVpn(standbyStarting = true))
        assertFalse(gate.requestStop(busy = true))
        assertFalse(gate.requestVpn(standbyStarting = true))
        assertEquals(LifecycleIntents.Next.STOP, gate.takeNext())
        assertFalse(gate.shouldAutoStart(snap))
        val direct = LifecycleIntents()
        assertFalse(direct.shouldAutoStart(snap.copy(profiles = emptyList())))
        assertFalse(direct.shouldAutoStart(snap))
    }

    @Test fun standbyEligibilityAndNestedSelection() {
        val snap = TideSnapshot(profiles = listOf(ProfileSummary("a", "A", poolEnabled = false)))
        assertFalse(snap.canStandby())
        assertFalse(snap.copy(poolMode = true).canStandby())
        assertTrue(snap.copy(activeProfileId = "a").canStandby())
        val result = TideParsers.proxyGroupsResult(JSONObject("""{"primaryGroupName":"PROXY",
            "groups":[{"name":"other","now":"z"},{"name":"PROXY","now":"g"},{"name":"g","now":"x"}]}"""))
        assertEquals(listOf("PROXY", "g", "x"), result.selectionPath())
    }
}
