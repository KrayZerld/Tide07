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
import java.util.concurrent.atomic.AtomicBoolean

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
    }

    private val worker = Executors.newSingleThreadExecutor()
    private val revoked = AtomicBoolean(false)
    private lateinit var connectivityManager: ConnectivityManager

    override fun onCreate() {
        super.onCreate()
        connectivityManager = getSystemService(ConnectivityManager::class.java)
        ensureNotificationChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action ?: return START_NOT_STICKY
        when (action) {
            ACTION_INIT_CORE -> worker.execute { handleInitCore() }
            ACTION_START_STANDBY -> worker.execute { handleStartStandby() }
            ACTION_START_VPN -> {
                revoked.set(false)
                startForeground(NOTIFICATION_ID, buildNotification("TUN Running (M0 Probe)"))
                worker.execute { handleStartVpn() }
            }
            ACTION_STOP_VPN -> worker.execute { handleStopVpn("manual stop") }
            ACTION_STRESS_100 -> {
                revoked.set(false)
                startForeground(NOTIFICATION_ID, buildNotification("Running 100x TUN stress test..."))
                worker.execute { handleStress100() }
            }
            ACTION_GET_STATS -> worker.execute {
                emitLog("[STATS] ${NativeConcordBridge.nativeGetStats()}")
            }
        }
        return START_NOT_STICKY
    }

    override fun onRevoke() {
        revoked.set(true)
        emitLog("[REVOKE] VpnService.onRevoke() triggered by system")
        worker.execute { handleStopVpn("system revoked") }
        super.onRevoke()
    }

    override fun onDestroy() {
        NativeConcordBridge.nativeStopTun()
        worker.shutdownNow()
        super.onDestroy()
    }

    // Called from Concord Tokio worker threads via JNI; MUST remain lock-free and never call back into worker/UI.
    @Suppress("unused")
    fun protectFromNative(fd: Int): Boolean {
        if (revoked.get()) return false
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

    private fun handleInitCore() {
        val (homeDir, yamlFile) = prepareProbeHome()
        emitLog("[INIT] Starting Concord core (sdkInt=${Build.VERSION.SDK_INT})...")
        val startRes = NativeConcordBridge.nativeStartCore(homeDir.absolutePath, Build.VERSION.SDK_INT)
        emitLog("[INIT] core.hello + core.init => $startRes")
        val applyRes = NativeConcordBridge.nativeApplyYaml(yamlFile.absolutePath)
        emitLog("[INIT] config.apply => $applyRes")
        emitLog("[STATS] ${NativeConcordBridge.nativeGetStats()}")
    }

    private fun handleStartStandby() {
        val (homeDir, yamlFile) = prepareProbeHome()
        NativeConcordBridge.nativeStartCore(homeDir.absolutePath, Build.VERSION.SDK_INT)
        NativeConcordBridge.nativeApplyYaml(yamlFile.absolutePath)
        val res = NativeConcordBridge.nativeStartStandby()
        emitLog("[STANDBY] $res")
        emitLog("[STATS] ${NativeConcordBridge.nativeGetStats()}")
    }

    private fun handleStartVpn(): Boolean {
        val (homeDir, yamlFile) = prepareProbeHome()
        val startRes = NativeConcordBridge.nativeStartCore(homeDir.absolutePath, Build.VERSION.SDK_INT)
        if (!startRes.contains("\"ok\":true")) {
            emitLog("[VPN] core start failed: $startRes")
            return false
        }
        val applyRes = NativeConcordBridge.nativeApplyYaml(yamlFile.absolutePath)
        if (!applyRes.contains("\"ok\":true")) {
            emitLog("[VPN] config apply failed: $applyRes")
            return false
        }
        val hostRc = NativeConcordBridge.nativeSetVpnHost(this)
        if (hostRc != 0) {
            emitLog("[VPN] concord_set_platform_host failed: rc=$hostRc")
            return false
        }
        if (revoked.get()) {
            emitLog("[VPN] Aborted before establish() due to revoke")
            return false
        }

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
            NativeConcordBridge.nativeSetVpnHost(null)
            return false
        }

        val tunFd = pfd.detachFd()
        val res = NativeConcordBridge.nativeStartTun(tunFd, TUN_MTU, TUN_IPV4_CIDR, TUN_DNS_IP)
        emitLog("[VPN] tun.start (fd=$tunFd) => $res")
        emitLog("[STATS] ${NativeConcordBridge.nativeGetStats()}")
        return res.contains("\"ok\":true")
    }

    private fun handleStopVpn(reason: String) {
        val res = NativeConcordBridge.nativeStopTun()
        emitLog("[VPN] stopped ($reason) => $res")
        emitLog("[STATS] ${NativeConcordBridge.nativeGetStats()}")
        stopForeground(STOP_FOREGROUND_REMOVE)
    }

    private fun handleStress100() {
        emitLog("[STRESS] Starting 100x start/stop TUN cycle...")
        emitLog("[STRESS] Initial: ${NativeConcordBridge.nativeGetStats()}")
        var passed = 0
        for (i in 1..100) {
            if (revoked.get()) {
                emitLog("[STRESS] Aborted at cycle $i due to revoke")
                break
            }
            val ok = handleStartVpn()
            NativeConcordBridge.nativeStopTun()
            if (!ok) {
                emitLog("[STRESS] Failed at cycle $i")
                break
            }
            passed = i
            if (i % 10 == 0 || i == 1) {
                emitLog("[STRESS] Cycle $i/100 => ${NativeConcordBridge.nativeGetStats()}")
            }
        }
        emitLog("[STRESS] Finished: $passed/100 passed. Final: ${NativeConcordBridge.nativeGetStats()}")
        stopForeground(STOP_FOREGROUND_REMOVE)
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
