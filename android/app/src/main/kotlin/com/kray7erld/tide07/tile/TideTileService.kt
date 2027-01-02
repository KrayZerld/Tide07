package com.kray7erld.tide07.tile

import android.app.PendingIntent
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import com.kray7erld.tide07.MainActivity
import com.kray7erld.tide07.ipc.TideControlClient
import com.kray7erld.tide07.ui.model.CorePhase
import com.kray7erld.tide07.ui.model.TideParsers
import com.kray7erld.tide07.ui.model.TideSnapshot
import com.kray7erld.tide07.ui.state.TideUiPrefs
import org.json.JSONObject

class TideTileService : TileService() {

    private var client: TideControlClient? = null
    private var latestSnapshot: TideSnapshot? = null

    override fun onStartListening() {
        super.onStartListening()
        if (client == null) {
            client = TideControlClient(applicationContext) { topic, payload ->
                if (topic == "state") {
                    runCatching { JSONObject(payload) }.getOrNull()?.let { json ->
                        latestSnapshot = TideParsers.parseSnapshot(json)
                        refreshTileUi()
                    }
                }
            }.also { it.connect() }
        }
        refreshTileUi()
    }

    override fun onStopListening() {
        super.onStopListening()
        client?.close()
        client = null
        latestSnapshot = null
    }

    override fun onClick() {
        super.onClick()
        val snap = latestSnapshot
        if (snap == null || !snap.connectedToService) {
            openApp()
            return
        }
        if (snap.phase == CorePhase.RUNNING || snap.phase == CorePhase.STARTING) {
            client?.stopVpn { refreshTileUi() }
            return
        }
        if (snap.profiles.isEmpty() || VpnService.prepare(this) != null) {
            openApp()
            return
        }
        val tunPlan = TideUiPrefs(applicationContext).buildTunPlanJson(snap.settings.ipv6Enabled)
        if (tunPlan == null) {
            openApp()
            return
        }
        client?.startVpn(tunPlan) { refreshTileUi() }
    }

    private fun refreshTileUi() {
        val tile = qsTile ?: return
        val snap = latestSnapshot
        tile.label = "Tide07"
        when {
            snap == null || !snap.connectedToService -> {
                tile.state = Tile.STATE_INACTIVE
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    tile.subtitle = "Idle"
                }
            }
            snap.phase == CorePhase.RUNNING -> {
                tile.state = Tile.STATE_ACTIVE
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    tile.subtitle = when (snap.settings.proxyMode.wire) {
                        "global" -> "Global"
                        "direct" -> "Direct"
                        else -> "Rule"
                    }
                }
            }
            snap.phase == CorePhase.STARTING || snap.phase == CorePhase.STOPPING -> {
                tile.state = Tile.STATE_ACTIVE
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    tile.subtitle = if (snap.phase == CorePhase.STARTING) "Starting" else "Stopping"
                }
            }
            else -> {
                tile.state = Tile.STATE_INACTIVE
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    tile.subtitle = if (snap.profiles.isEmpty()) "No Profile" else "Off"
                }
            }
        }
        tile.updateTile()
    }

    private fun openApp() {
        val intent = Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val pi = PendingIntent.getActivity(
                this,
                0,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            startActivityAndCollapse(pi)
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
    }
}
