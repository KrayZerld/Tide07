package com.kray7erld.tide07.vpn

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Intent
import android.net.ConnectivityManager
import android.net.VpnService
import android.os.Build
import android.system.OsConstants
import java.io.File
import java.net.InetSocketAddress
import java.util.concurrent.Executors
import org.json.JSONObject

class TideVpnService : VpnService() {

    companion object {
        const val ACTION_INIT_CORE = "com.kray7erld.tide07.action.INIT_CORE"
        const val ACTION_START_STANDBY = "com.kray7erld.tide07.action.START_STANDBY"
        const val ACTION_START_VPN = "com.kray7erld.tide07.action.START_VPN"
        const val ACTION_STOP_VPN = "com.kray7erld.tide07.action.STOP_VPN"
        const val ACTION_STRESS_100 = "com.kray7erld.tide07.action.STRESS_100"
        const val ACTION_GET_STATS = "com.kray7erld.tide07.action.GET_STATS"

        const val BROADCAST_LOG = "com.kray7erld.tide07.broadcast.PROBE_LOG"
        const val EXTRA_MESSAGE = "message"

        private const val CHANNEL_ID = "tide07_vpn_channel"
        private const val NOTIFICATION_ID = 7001

        private const val TUN_MTU = 9000
        private const val TUN_IPV4_ADDR = "172.19.0.1"
        private const val TUN_IPV4_PREFIX = 30
        private const val TUN_IPV4_CIDR = "172.19.0.1/30"
        private const val TUN_DNS_IP = "172.19.0.2"

        // Queue new starts behind cleanup from a destroyed service instance.
        private val worker = Executors.newSingleThreadExecutor()
        // Worker-only. Retain on failure so a later stop can retry.
        private var pendingCleanup = Cleanup.NONE
    }

    private enum class Cleanup { NONE, HOST, ENGINE }

    @Volatile private var currentRun: Any? = null
    private var destroyed = false
    private var latestStartId = -1
    private lateinit var connectivityManager: ConnectivityManager

    override fun onCreate() {
        super.onCreate()
        connectivityManager = getSystemService(ConnectivityManager::class.java)
        ensureNotificationChannel()
    }

    @Synchronized
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (destroyed) return START_NOT_STICKY
        latestStartId = startId
        val action = intent?.action ?: return START_NOT_STICKY
        when (action) {
            ACTION_INIT_CORE -> if (currentRun == null) worker.execute { handleInitCore() }
            ACTION_START_STANDBY -> if (currentRun == null) worker.execute { handleStartStandby() }
            ACTION_START_VPN, ACTION_STRESS_100 -> {
                if (currentRun != null) return START_NOT_STICKY
                val stress = action == ACTION_STRESS_100
                val label = if (stress) "Running 100x TUN stress test..." else "TUN Running (M0 Probe)"
                startForeground(NOTIFICATION_ID, buildNotification(label))
                val runId = Any()
                currentRun = runId
                worker.execute {
                    var keepRunning = false
                    try {
                        if (currentRun !== runId) return@execute
                        if (stress) handleStress100(runId)
                        else keepRunning = handleStartVpn(runId) && currentRun === runId
                    } catch (t: Throwable) {
                        emitLog("[VPN] Start failed: " + t.message)
                    } finally {
                        if (!keepRunning) cleanup(runId, "start or stress cleanup")
                    }
                }
            }
            ACTION_STOP_VPN -> requestStop("manual stop")
            ACTION_GET_STATS -> worker.execute {
                emitLog("[STATS] " + NativeConcordBridge.nativeGetStats())
            }
        }
        return START_NOT_STICKY
    }

    private fun cleanup(runId: Any?, reason: String) {
        try {
            handleStopVpn(reason)
        } finally {
            synchronized(this) {
                if (currentRun === runId && !destroyed) {
                    currentRun = null
                    stopForeground(STOP_FOREGROUND_REMOVE)
                }
            }
        }
    }

    @Synchronized
    private fun requestStop(reason: String) {
        if (destroyed) return
        // Invalidate immediately, even when the worker is inside the stress loop.
        currentRun = null
        worker.execute { cleanup(null, reason) }
    }

    @Synchronized
    override fun onRevoke() {
        if (destroyed) return
        val revokedStartId = latestStartId
        requestStop("system revoked")
        if (revokedStartId >= 0) {
            stopSelfResult(revokedStartId)
        }
    }

    @Synchronized
    override fun onDestroy() {
        requestStop("service destroyed")
        destroyed = true
        super.onDestroy()
    }

    // Called from Concord Tokio worker threads via JNI; MUST remain lock-free and never call back into worker/UI.
    @Suppress("unused")
    fun protectFromNative(fd: Int): Boolean {
        if (currentRun == null) return false
        return try {
            protect(fd)
        } catch (_: Throwable) {
            false
        }
    }

    @Suppress("unused")
    fun resolveUidFromNative(protocol: Int, source: String, target: String): Int {
        return try {
            val src = parseSocketAddress(source) ?: return -1
            val dst = parseSocketAddress(target) ?: return -1
            val ipProto = when (protocol) {
                6 -> OsConstants.IPPROTO_TCP
                17 -> OsConstants.IPPROTO_UDP
                else -> return -1
            }
            connectivityManager.getConnectionOwnerUid(ipProto, src, dst)
        } catch (_: Throwable) {
            -1
        }
    }

    @Suppress("unused")
    fun resolvePackageFromNative(uid: Int): String {
        return try {
            packageManager.getPackagesForUid(uid)?.firstOrNull() ?: ""
        } catch (_: Throwable) {
            ""
        }
    }

    private fun parseSocketAddress(raw: String): InetSocketAddress? {
        val lastColon = raw.lastIndexOf(':')
        if (lastColon <= 0 || lastColon == raw.lastIndex) return null
        val host = raw.substring(0, lastColon).trim('[', ']')
        val port = raw.substring(lastColon + 1).toIntOrNull() ?: return null
        return InetSocketAddress(host, port)
    }

    private fun prepareProbeHome(): Pair<File, File> {
        val homeDir = File(noBackupFilesDir, "concord-home").apply { mkdirs() }
        val yamlFile = File(homeDir, "m0-probe.yaml")
        if (!yamlFile.exists()) {
            yamlFile.writeText(
                """
                mode: rule
                log-level: info
                ipv6: false
                dns:
                  enable: true
                  listen: 127.0.0.1:0
                  enhanced-mode: fake-ip
                  fake-ip-range: 198.18.0.1/16
                  nameserver:
                    - 223.5.5.5
                    - 119.29.29.29
                rules:
                  - MATCH,DIRECT
                """.trimIndent() + "\n"
            )
        }
        return homeDir to yamlFile
    }

    private fun isOk(reply: String): Boolean =
        runCatching { (JSONObject(reply).get("ok") as? Boolean) == true }.getOrDefault(false)

    private fun handleInitCore(): Boolean {
        val (homeDir, yamlFile) = prepareProbeHome()
        emitLog("[INIT] Starting Concord core (sdkInt=${Build.VERSION.SDK_INT})...")
        val startRes = NativeConcordBridge.nativeStartCore(homeDir.absolutePath, Build.VERSION.SDK_INT)
        emitLog("[INIT] core.hello + core.init => $startRes")
        if (!isOk(startRes)) return false
        val applyRes = NativeConcordBridge.nativeApplyYaml(yamlFile.absolutePath)
        emitLog("[INIT] config.apply => $applyRes")
        return isOk(applyRes)
    }

    private fun handleStartStandby() {
        if (pendingCleanup != Cleanup.NONE || !handleInitCore()) return
        pendingCleanup = Cleanup.ENGINE
        val res = NativeConcordBridge.nativeStartStandby()
        emitLog("[STANDBY] $res")
        if (!isOk(res)) handleStopVpn("standby failed")
    }

    private fun handleStartVpn(runId: Any): Boolean {
        if (!handleStopVpn("before start")) return false
        if (currentRun !== runId || !handleInitCore() || currentRun !== runId) return false
        val hostRc = NativeConcordBridge.nativeSetVpnHost(this)
        if (hostRc != 0) {
            emitLog("[VPN] concord_set_platform_host failed: rc=$hostRc")
            return false
        }
        pendingCleanup = Cleanup.HOST
        if (currentRun !== runId) return false

        val pfd = try {
            Builder()
                .setSession("Tide07-M0")
                .setMtu(TUN_MTU)
                .addAddress(TUN_IPV4_ADDR, TUN_IPV4_PREFIX)
                .addRoute("0.0.0.0", 0)
                .addDnsServer(TUN_DNS_IP)
                .addDisallowedApplication(packageName)
                .establish()
        } catch (t: Throwable) {
            emitLog("[VPN] Builder.establish() threw: ${t.message}")
            null
        }

        if (pfd == null) {
            emitLog("[VPN] establish() returned null (VPN permission missing or revoked)")
            return false
        }

        return pfd.use {
            if (currentRun !== runId) return false
            pendingCleanup = Cleanup.ENGINE
            val res = NativeConcordBridge.nativeStartTun(it.detachFd(), TUN_MTU, TUN_IPV4_CIDR, TUN_DNS_IP)
            emitLog("[VPN] tun.start => $res")
            isOk(res)
        }
    }

    private fun handleStopVpn(reason: String): Boolean {
        if (pendingCleanup == Cleanup.NONE) return true
        if (pendingCleanup == Cleanup.HOST) {
            val rc = runCatching { NativeConcordBridge.nativeSetVpnHost(null) }.getOrNull()
            if (rc == 0) pendingCleanup = Cleanup.NONE
            else emitLog("[VPN] host cleanup failed ($reason) rc=$rc")
            return rc == 0
        }
        val res = runCatching { NativeConcordBridge.nativeStopTun() }
            .getOrElse { "nativeStopTun threw: " + it.message }
        val ok = isOk(res)
        if (ok) pendingCleanup = Cleanup.NONE
        if (!ok) {
            // Also cover JNI exceptions before nativeStopTun reached host cleanup.
            val rc = runCatching { NativeConcordBridge.nativeSetVpnHost(null) }.getOrNull()
            emitLog("[VPN] stop failed ($reason) => $res, host clear retry=$rc")
        } else {
            emitLog("[VPN] stopped ($reason) => $res")
        }
        return ok
    }

    private fun fdCount(): Long = runCatching {
        JSONObject(NativeConcordBridge.nativeGetStats()).getLong("openFdCount")
    }.getOrDefault(-1L)

    private fun handleStress100(runId: Any) {
        var passed = 0
        var baseline = -1L
        var previous = -1L
        var rising = 0
        var sustainedGrowth = false
        var samplingFailed = false
        for (i in 1..100) {
            if (currentRun !== runId) break
            val startOk = runCatching { handleStartVpn(runId) }
                .onFailure { emitLog("[STRESS] Cycle $i threw: " + it.message) }
                .getOrDefault(false)
            val stopOk = handleStopVpn("cycle $i")
            if (!(startOk && stopOk)) {
                emitLog("[STRESS] Failed at cycle $i: start=$startOk stop=$stopOk")
                break
            }
            passed = i
            if (i % 10 == 0) {
                val count = fdCount()
                if (count < 0) samplingFailed = true
                if (i == 10) baseline = count
                rising = if (previous >= 0 && count > previous) rising + 1 else 0
                previous = count
                emitLog("[STRESS] Cycle $i/100 FD=$count")
                if (baseline >= 0 && rising >= 3 && count - baseline >= 8) {
                    sustainedGrowth = true
                    emitLog("[STRESS] WARN sustained FD growth since warmup")
                }
            }
        }
        val end = fdCount()
        val delta = if (baseline >= 0 && end >= 0) end - baseline else null
        val status = when {
            currentRun !== runId -> "ABORTED"
            passed != 100 -> "FAILED"
            samplingFailed || delta == null -> "WARN unavailable FD counts"
            sustainedGrowth || delta >= 8 -> "WARN FD growth"
            else -> "PASS"
        }
        emitLog("[STRESS] $status $passed/100 FD baseline=$baseline end=$end delta=$delta")
    }

    private fun ensureNotificationChannel() {
        val mgr = getSystemService(NotificationManager::class.java)
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Tide07 VPN Tunnel",
            NotificationManager.IMPORTANCE_LOW
        )
        mgr.createNotificationChannel(channel)
    }

    private fun buildNotification(text: String): Notification {
        return Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("TIDE / 07 · M0 Probe")
            .setContentText(text)
            .setSmallIcon(android.R.drawable.ic_lock_lock)
            .setOngoing(true)
            .build()
    }

    private fun emitLog(msg: String) {
        val intent = Intent(BROADCAST_LOG).apply {
            setPackage(packageName)
            putExtra(EXTRA_MESSAGE, msg)
        }
        sendBroadcast(intent)
    }
}
