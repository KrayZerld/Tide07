package com.kray7erld.tide07.vpn

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.net.ConnectivityManager
import android.net.InetAddresses
import android.net.Network
import android.net.NetworkCapabilities
import android.net.VpnService
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import com.kray7erld.tide07.MainActivity
import com.kray7erld.tide07.R
import java.net.InetSocketAddress

class TideVpnService : VpnService() {
    companion object {
        private const val CHANNEL_ID = "vpn"
        private const val NOTIFICATION_ID = 7001
        private const val BRAND_BLUE = 0xFF0284C7.toInt()
        internal const val ACTION_STOP_VPN = "com.kray7erld.tide07.action.STOP_VPN"
    }

    internal class Run(val service: TideVpnService, val token: String) {
        @Volatile var revoked = false
    }

    @Volatile private var current: Run? = null
    private var lastNotification: VpnNotificationContent? = null
    private var latestStartId = 0
    private data class CachedPackage(val name: String, val expiresAt: Long)
    private val uidPackages = object : LinkedHashMap<Int, CachedPackage>(256, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Int, CachedPackage>) = size > 256
    }
    private lateinit var connectivity: ConnectivityManager
    private lateinit var notificationManager: NotificationManager

    override fun onCreate() {
        super.onCreate()
        connectivity = getSystemService(ConnectivityManager::class.java)!!
        notificationManager = getSystemService(NotificationManager::class.java)!!
        notificationManager.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, "Tide07 VPN", NotificationManager.IMPORTANCE_LOW).apply {
                setShowBadge(false)
            }
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        latestStartId = startId
        if (intent?.action == ACTION_STOP_VPN) {
            val active = current
            if (active == null) {
                stopSelfResult(latestStartId)
            } else if (intent.identifier == active.token && !active.revoked) {
                updateNotification(VpnCoreCoordinator.markStoppingNotification())
                VpnCoreCoordinator.requestStopAsync(active)
            }
            return START_NOT_STICKY
        }
        val token = intent?.getStringExtra("token")
        if (token == null || !VpnCoreCoordinator.expected(token)) {
            if (current == null) stopSelfResult(latestStartId)
            return START_NOT_STICKY
        }
        val run = Run(this, token)
        synchronized(uidPackages) {
            current = run
            uidPackages.clear()
        }
        try {
            val initial = VpnCoreCoordinator.currentNotification()
            lastNotification = initial
            startForeground(NOTIFICATION_ID, buildNotification(initial))
            if (!VpnCoreCoordinator.attach(token, run)) finish(run)
        } catch (_: Exception) {
            VpnCoreCoordinator.attach(token, null)
            finish(run)
        }
        return START_NOT_STICKY
    }

    internal fun updateNotification(content: VpnNotificationContent) {
        val run = current ?: return
        mainExecutor.execute {
            if (current !== run || run.revoked) return@execute
            if (lastNotification == content || content != VpnCoreCoordinator.currentNotification()) return@execute
            lastNotification = content
            runCatching {
                notificationManager.notify(NOTIFICATION_ID, buildNotification(content))
            }
        }
    }

    private fun buildNotification(content: VpnNotificationContent): Notification {
        val openAppIntent = Intent(this, MainActivity::class.java).apply {
            addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or
                    Intent.FLAG_ACTIVITY_SINGLE_TOP or
                    Intent.FLAG_ACTIVITY_CLEAR_TOP
            )
        }
        val openAppPendingIntent = PendingIntent.getActivity(
            this,
            1,
            openAppIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        val builder = Notification.Builder(this, CHANNEL_ID)
            .setContentTitle(content.title)
            .setContentText(content.text)
            .setSmallIcon(R.drawable.ic_stat_tide07)
            .setColor(BRAND_BLUE)
            .setCategory(Notification.CATEGORY_SERVICE)
            .setContentIntent(openAppPendingIntent)
            .setShowWhen(false)
            .setOnlyAlertOnce(true)
            .setOngoing(true)

        if (content.showStopAction) {
            val stopIntent = Intent(this, TideVpnService::class.java).apply {
                action = ACTION_STOP_VPN
                // Intent identity distinguishes PendingIntents across sessions, including process restarts.
                identifier = requireNotNull(current).token
            }
            val stopPendingIntent = PendingIntent.getService(
                this,
                2,
                stopIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            builder.addAction(
                Notification.Action.Builder(null, "断开", stopPendingIntent).build()
            )
        }

        return builder.build()
    }

    internal fun finish(run: Run) {
        run.revoked = true
        mainExecutor.execute {
            if (current === run) {
                current = null
                lastNotification = null
                stopForeground(STOP_FOREGROUND_REMOVE)
                synchronized(uidPackages) { uidPackages.clear() }
                stopSelfResult(latestStartId)
            }
        }
    }

    private fun invalidate() {
        val run = current ?: return
        run.revoked = true
        VpnCoreCoordinator.revoke(run)
    }

    override fun onRevoke() = invalidate()

    override fun onDestroy() {
        invalidate()
        current = null
        lastNotification = null
        synchronized(uidPackages) { uidPackages.clear() }
        super.onDestroy()
    }

    internal fun establish(plan: TunPlan): ParcelFileDescriptor? {
        val builder = Builder().setSession("Tide07").setMtu(plan.mtu)
            .addAddress(plan.ipv4Address, plan.ipv4Prefix)
            .addRoute("0.0.0.0", 0).addDnsServer(plan.dnsIp)
        if (plan.enableIpv6) builder.addAddress("fdfe:dcba:9876::1", 126).addRoute("::", 0)
        plan.allowedPackages.forEach { builder.addAllowedApplication(it) }
        plan.disallowedPackages.forEach { builder.addDisallowedApplication(it) }
        val initialNetwork = activePhysicalNetwork()
        builder.setUnderlyingNetworks(initialNetwork?.let { arrayOf(it) })
        return builder.establish()
    }

    internal fun applyUnderlyingNetwork(network: Network?): Boolean {
        val run = current ?: return false
        if (run.revoked) return false
        return runCatching {
            setUnderlyingNetworks(network?.let { arrayOf(it) })
        }.getOrDefault(false)
    }

    private fun activePhysicalNetwork(): Network? {
        val active = connectivity.activeNetwork ?: return null
        val caps = connectivity.getNetworkCapabilities(active) ?: return null
        val isPhysicalInternet = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
        return if (isPhysicalInternet) active else null
    }

    // Tokio callbacks must never wait for the coordinator or UI.
    fun protectFromNative(fd: Int): Boolean =
        current?.revoked == false && runCatching { protect(fd) }.getOrDefault(false)

    fun resolveUidFromNative(protocol: Int, source: String, target: String): Int {
        if (protocol != 6 && protocol != 17) return -1
        return runCatching {
            connectivity.getConnectionOwnerUid(protocol, endpoint(source), endpoint(target))
        }.getOrDefault(-1)
    }

    fun resolvePackageFromNative(uid: Int): String {
        if (uid < 0) return ""
        val run = current?.takeUnless { it.revoked } ?: return ""
        synchronized(uidPackages) {
            uidPackages[uid]?.takeIf { it.expiresAt > SystemClock.elapsedRealtime() }?.let { return it.name }
        }
        val pkg = runCatching { packageManager.getPackagesForUid(uid)?.firstOrNull().orEmpty() }.getOrDefault("")
        synchronized(uidPackages) {
            if (current !== run || run.revoked) return ""
            if (pkg.isNotEmpty()) uidPackages[uid] = CachedPackage(pkg, SystemClock.elapsedRealtime() + 60_000)
        }
        return pkg
    }

    private fun endpoint(raw: String) = InetSocketAddress(
        InetAddresses.parseNumericAddress(raw.substringBeforeLast(':').trim('[', ']')),
        raw.substringAfterLast(':').toInt()
    )
}
