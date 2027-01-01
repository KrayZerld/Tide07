package com.kray7erld.tide07.ui.model

import com.kray7erld.tide07.ui.state.ProbeVersion
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TideModelsTest {
    @Test fun nullFieldsDoNotMaskFallbacksOrBecomeLabels() {
        val ip = TideParsers.parseExitIp(JSONObject(
            """{"info":{"asnOrg":null,"org":"null","isp":"Example","country":null,"countryCode":"JP","location":null,"city":"Tokyo","region":null,"latencyMs":null}}"""
        ))
        assertEquals("Example", ip.org)
        assertEquals("JP · Tokyo", ip.location)
        assertEquals(null, ip.latencyMs)
        val item = TideParsers.parseConnectionsPage(JSONObject(
            """{"items":[{"metadata":{"host":null,"destinationIP":"::1","destinationPort":443,"processPath":null,"process":"app"},"chains":[null,"node","null"],"upload":4294967296}]}"""
        ), "").items.single()
        assertEquals("::1", item.host)
        assertEquals("443", item.destinationPort)
        assertEquals("app", item.processPath)
        assertEquals(listOf("node"), item.chains)
        assertEquals(4294967296L, item.upload)
        val groups = TideParsers.proxyGroupsResult(JSONObject(
            """{"primaryGroupName":null,"groups":[{"name":null},{"name":"Main","now":null,"all":[null,"HK"]}]}"""
        ))
        assertEquals(null, groups.primaryGroupName)
        assertEquals("", groups.groups.single().now)
        assertEquals(listOf("HK"), groups.groups.single().all)
    }

    @Test
    fun exitPathFlagsAreIndependent() {
        val reply = JSONObject().put("info", JSONObject().put("ip", "2001:db8::1"))
        assertFalse(TideParsers.parseExitIp(reply).viaProxy)
        val standby = TideParsers.parseExitIp(reply.put("viaProxy", true))
        assertTrue(standby.viaProxy)
        assertFalse(standby.viaTunnel)
        assertEquals("2001:db8::1", standby.ip)
        val vpn = TideParsers.parseExitIp(reply.put("viaTunnel", true))
        assertTrue(vpn.viaTunnel && vpn.viaProxy)
    }

    @Test
    fun lateProbeCannotCompleteNewRoute() {
        val versions = ProbeVersion()
        val first = versions.current
        versions.invalidate()
        val second = versions.current
        assertFalse(versions.accepts(first))
        assertTrue(versions.accepts(second))
        versions.invalidate()
        assertFalse(versions.accepts(second))
    }

    @Test
    fun filteredPagesCountRawRowsAndKeepLatestValueForEachId() {
        val a = ConnectionItem("a", "a.example", chains = listOf(" direct "))
        val b = ConnectionItem("b", "b.example", chains = listOf("PROXY"))
        val first = ConnectionsPageState(items = listOf(a), total = 3)
        assertTrue(first.hasMore)
        assertTrue(first.shouldAutoPage(0, -1))
        assertFalse(first.shouldAutoPage(4, -1))
        assertFalse(first.shouldAutoPage(1, first.loaded))
        assertFalse(first.copy(loading = true).shouldAutoPage(0, -1))
        assertTrue(first.items.none { it.matchesRoute("PROXY") })
        val second = ConnectionsPageState(items = listOf(a.copy(upload = 9L), b), total = 3)
        val merged = first.mergePage(second)
        assertEquals(3, merged.loaded)
        assertFalse(merged.hasMore)
        assertEquals(listOf("a", "b"), merged.items.map { it.id })
        assertEquals(9L, merged.items.single { it.matchesRoute("DIRECT") }.upload)
        assertEquals(b, merged.items.single { it.matchesRoute("PROXY") })
        val refreshed = ConnectionsPageState().mergePage(ConnectionsPageState(listOf(b), total = 1))
        assertEquals(listOf(b), refreshed.orderedLike(merged).items)
        val reordered = ConnectionsPageState(listOf(b, a.copy(upload = 42L)), total = 2)
        assertEquals(listOf(a.copy(upload = 42L), b), reordered.orderedLike(merged).items)
    }

    @Test
    fun ruleHostsRejectPlaceholders() {
        listOf("", " Unknown ", "-", "null", "N/A", "0.0.0.0", "::", "a b").forEach {
            assertFalse(it.isRuleHost())
        }
        assertTrue("example.org".isRuleHost())
        assertTrue("2001:db8::1".isRuleHost())
    }

    @Test
    fun parseSnapshotMapsCoreFieldsAndGeoObjects() {
        val raw = JSONObject()
            .put("phase", "running")
            .put("revision", 42L)
            .put("poolMode", true)
            .put("activeProfileId", "p-1")
            .put(
                "settings",
                JSONObject()
                    .put("proxyMode", "global")
                    .put("ipv6Enabled", true)
                    .put("directRules", JSONArray(listOf("example.cn")))
                    .put("proxyRules", JSONArray(listOf("openai.com")))
            )
            .put(
                "profiles",
                JSONArray().put(
                    JSONObject()
                        .put("id", "p-1")
                        .put("name", "Airport A")
                        .put("hasUrl", true)
                        .put("enabledInPool", false)
                )
            )
            .put(
                "geo",
                JSONObject()
                    .put("mmdb", JSONObject().put("exists", true))
                    .put("geosite", JSONObject().put("exists", true))
                    .put("pendingRestart", false)
            )
            .put("stats", JSONObject().put("sessionActive", true))

        val snap = TideParsers.parseSnapshot(raw)
        assertTrue(snap.connectedToService)
        assertEquals(CorePhase.RUNNING, snap.phase)
        assertEquals(42L, snap.revision)
        assertEquals(TunnelMode.GLOBAL, snap.settings.proxyMode)
        assertTrue(snap.settings.ipv6Enabled)
        assertEquals(listOf("example.cn"), snap.settings.directRules)
        assertEquals(1, snap.profiles.size)
        assertFalse(snap.profiles.first().poolEnabled)
        assertTrue(snap.geo.mmdbPresent)
        assertTrue(snap.geo.geositePresent)
        assertTrue(snap.sessionActive)
    }

    @Test
    fun parseExitIpAndDirectServiceProbes() {
        val exit = TideParsers.parseExitIp(
            JSONObject()
                .put("viaTunnel", false)
                .put(
                    "info",
                    JSONObject()
                        .put("ip", "1.2.3.4")
                        .put("country", "JP")
                        .put("asnOrg", "Example Telecom")
                )
        )
        assertFalse(exit.viaTunnel)
        assertEquals("1.2.3.4", exit.ip)
        assertEquals("Example Telecom", exit.org)

        val services = TideParsers.parseServiceProbes(
            JSONArray().put(
                JSONObject()
                    .put("id", "github")
                    .put("name", "GitHub")
                    .put("status", "available")
                    .put("latencyMs", 120L)
            )
        )
        assertEquals(1, services.size)
        assertTrue(services.first().ok)
        assertEquals(120L, services.first().latencyMs)
    }

    @Test
    fun parseTrafficAndFormatHelpers() {
        val sample = TideParsers.parseTraffic(
            JSONObject().put("up", 1536L).put("down", 2 * 1024 * 1024L)
        )
        assertEquals("1.5 KB/s", TideFormat.rate(sample.up))
        assertEquals("2.0 MB/s", TideFormat.rate(sample.down))
        assertEquals("TIMEOUT", TideFormat.delay(-1))
        assertEquals("ERR", TideFormat.delay(-2))
        assertEquals("84ms", TideFormat.delay(84))
        assertFalse(CorePhase.CORE_READY.isLive)
        assertTrue(CorePhase.STANDBY.isLive)
    }
}
