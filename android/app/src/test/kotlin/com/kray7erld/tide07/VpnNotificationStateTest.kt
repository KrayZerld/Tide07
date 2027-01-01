package com.kray7erld.tide07

import com.kray7erld.tide07.vpn.VpnNotificationTracker
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VpnNotificationStateTest {
    @Test fun selectionUsesWireCommandAndNodeField() {
        val tracker = VpnNotificationTracker()
        tracker.applyStateJson(JSONObject("""{"phase":"Running"}"""))
        val beforeSelection = tracker.groupVersion()
        val command = JSONObject("""{"cmd":"selectProxyNode","group":"Main","node":"JP","proxy":"wrong"}""")
        assertEquals("JP", tracker.applySelectionCommand(command)?.text)
        assertNull(tracker.applySelectionCommand(command.put("group", "Other").put("node", "SG")))
        assertNull(tracker.applySelectionCommand(command.put("group", "Main").put("node", JSONObject.NULL)))
        val stale = JSONObject("""{"ok":true,"data":{"groups":[{"name":"Main","now":"old"}]}}""")
        assertNull(tracker.applyProxyGroupsReply(stale, beforeSelection))
        assertEquals("JP", tracker.current().text)
    }


    @Test
    fun rendersStartingRunningAndStoppingStates() {
        val tracker = VpnNotificationTracker()
        val initial = tracker.prepareForStart(
            JSONObject(
                """
                {
                  "phase": "CoreReady",
                  "activeProfileId": "p1",
                  "poolMode": false,
                  "settings": { "proxyMode": "rule" },
                  "profiles": [{ "id": "p1", "name": "MainSub" }]
                }
                """
            )
        )
        assertEquals("Tide07 · 正在连接", initial.title)
        assertEquals("MainSub · 正在建立通道", initial.text)
        assertTrue(initial.showStopAction)

        val running = tracker.applyStateJson(
            JSONObject(
                """
                {
                  "phase": "Running",
                  "activeProfileId": "p1",
                  "poolMode": false,
                  "settings": { "proxyMode": "rule" },
                  "profiles": [{ "id": "p1", "name": "MainSub" }]
                }
                """
            )
        )
        assertEquals("Tide07 · RULE", running.title)
        assertEquals("MainSub · 已连接", running.text)
        assertTrue(running.showStopAction)

        val stopping = tracker.markStopping()
        assertEquals("Tide07 · 正在断开", stopping.title)
        assertEquals("正在关闭通道", stopping.text)
        assertFalse(stopping.showStopAction)
    }

    @Test
    fun updatesNodeFromProxyGroupsAndSelectProxyAndClearsOnProfileChange() {
        val tracker = VpnNotificationTracker()
        tracker.applyStateJson(
            JSONObject(
                """
                {
                  "phase": "Running",
                  "activeProfileId": "p1",
                  "poolMode": false,
                  "settings": { "proxyMode": "rule" },
                  "profiles": [
                    { "id": "p1", "name": "SubA" },
                    { "id": "p2", "name": "SubB" }
                  ]
                }
                """
            )
        )

        val afterGroups = tracker.applyProxyGroupsReply(
            JSONObject(
                """
                {
                  "ok": true,
                  "data": {
                    "primaryGroupName": "Proxy",
                    "groups": [
                      { "name": "Proxy", "now": "HK-01" },
                      { "name": "Media", "now": "JP-02" }
                    ]
                  }
                }
                """
            )
        )
        assertNotNull(afterGroups)
        assertEquals("Tide07 · RULE", afterGroups!!.title)
        assertEquals("HK-01 · SubA", afterGroups.text)

        // Secondary group selection should not overwrite primary node
        assertNull(tracker.applySelectProxy("Media", "US-01"))

        // Primary group selection updates notification immediately
        val afterSelect = tracker.applySelectProxy("Proxy", "SG-03")
        assertNotNull(afterSelect)
        assertEquals("SG-03 · SubA", afterSelect!!.text)

        // Direct mode displays direct label
        val direct = tracker.applyStateJson(
            JSONObject(
                """
                {
                  "phase": "Running",
                  "activeProfileId": "p1",
                  "poolMode": false,
                  "settings": { "proxyMode": "direct" },
                  "profiles": [{ "id": "p1", "name": "SubA" }]
                }
                """
            )
        )
        assertEquals("Tide07 · DIRECT", direct.title)
        assertEquals("直连模式 · SubA", direct.text)

        // Switching to pool clears stale node from previous profile
        val pool = tracker.applyStateJson(
            JSONObject(
                """
                {
                  "phase": "Running",
                  "activeProfileId": "p1",
                  "poolMode": true,
                  "settings": { "proxyMode": "global" },
                  "profiles": [{ "id": "p1", "name": "SubA" }]
                }
                """
            )
        )
        assertEquals("Tide07 · GLOBAL", pool.title)
        assertEquals("聚合池 · 已连接", pool.text)
    }
}
