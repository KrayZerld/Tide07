package com.kray7erld.tide07.vpn

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Intent
import android.net.ConnectivityManager
import android.net.InetAddresses
import android.net.VpnService
import android.os.ParcelFileDescriptor
import java.net.InetSocketAddress

class TideVpnService : VpnService() {
    internal class Run(val service: TideVpnService, val startId: Int) {
        @Volatile var revoked = false
    }

    @Volatile private var current: Run? = null
    private lateinit var connectivity: ConnectivityManager

    override fun onCreate() {
        super.onCreate()
        connectivity = getSystemService(ConnectivityManager::class.java)!!
        getSystemService(NotificationManager::class.java)!!.createNotificationChannel(
            NotificationChannel("vpn", "Tide07 VPN", NotificationManager.IMPORTANCE_LOW)
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val run = Run(this, startId)
        val token = intent?.getStringExtra("token")
        if (token == null || !VpnCoreCoordinator.expected(token)) {
            if (current == null) stopSelfResult(startId)
            return START_NOT_STICKY
        }
        current = run
        try {
            startForeground(7001, Notification.Builder(this, "vpn")
                .setContentTitle("Tide07 VPN")
                .setContentText("VPN service active")
                .setSmallIcon(android.R.drawable.ic_lock_lock)
                .setOngoing(true).build())
            if (!VpnCoreCoordinator.attach(token, run)) finish(run)
        } catch (_: Exception) {
            VpnCoreCoordinator.attach(token, null)
            finish(run)
        }
        return START_NOT_STICKY
    }

    internal fun finish(run: Run) {
        run.revoked = true
        mainExecutor.execute {
            if (current === run) {
                current = null
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelfResult(run.startId)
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
        super.onDestroy()
    }

    internal fun establish(plan: TunPlan): ParcelFileDescriptor? {
        val builder = Builder().setSession("Tide07").setMtu(plan.mtu)
            .addAddress(plan.ipv4Address, plan.ipv4Prefix)
            .addRoute("0.0.0.0", 0).addDnsServer(plan.dnsIp)
        if (plan.enableIpv6) builder.addAddress("fdfe:dcba:9876::1", 126).addRoute("::", 0)
        plan.allowedPackages.forEach { builder.addAllowedApplication(it) }
        plan.disallowedPackages.forEach { builder.addDisallowedApplication(it) }
        return builder.establish()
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

    fun resolvePackageFromNative(uid: Int): String =
        runCatching { packageManager.getPackagesForUid(uid)?.firstOrNull().orEmpty() }.getOrDefault("")

    private fun endpoint(raw: String) = InetSocketAddress(
        InetAddresses.parseNumericAddress(raw.substringBeforeLast(':').trim('[', ']')),
        raw.substringAfterLast(':').toInt()
    )
}
