package com.kray7erld.tide07.vpn

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.VpnService
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import com.kray7erld.tide07.ipc.CONFLICT
import com.kray7erld.tide07.ipc.INVALID
import com.kray7erld.tide07.ipc.UNAVAILABLE
import com.kray7erld.tide07.ipc.bounded
import com.kray7erld.tide07.vpn.NativeConcordBridge as Native
import java.io.File
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import org.json.JSONArray
import org.json.JSONObject

internal object VpnCoreCoordinator {
    private const val SNAPSHOT = """{"cmd":"snapshot"}"""
    private const val COMPILE = """{"cmd":"compileAndApply"}"""
    private const val DENIED = """{"ok":false,"code":"VPN_PERMISSION","error":"VPN authorization required"}"""
    private val handler = Handler(HandlerThread("TideCore").apply { start() }.looper)
    // Bounded pool + permit gate for offloaded network/read-only commands so Binder threads
    // cannot be exhausted while stop/revoke remain responsive on TideCore.
    private val networkIo = java.util.concurrent.Executors.newFixedThreadPool(4)
    private val networkPermits = java.util.concurrent.Semaphore(4)
    private val OFFLOAD_CMDS = setOf(
        "probeExitIp", "probeServices", "checkAndUpdateGeo", "checkAppUpdate",
        "importSubscription", "refreshSubscription",
        "getConnections", "getLogs", "flushLogs", "setStreamDemand", "getProxyGroups", "getGeoStatus", "getServicePresets"
    )
    private lateinit var app: Context
    private var home: File? = null
    @Volatile private var ready = false
    private val stopGate = StopGate { stopping, generation ->
        // Local admission signal only. No RPC, storage or waiting for a transaction.
        if (ready || !stopping) {
            Native.nativeDispatch("""{"cmd":"setStopping","stopping":$stopping,"generation":$generation}""")
        }
    }
    private val slowWrites = setOf("importSubscription", "refreshSubscription", "checkAndUpdateGeo")
    private var cleanupRequired = false
    @Volatile private var owner: TideVpnService.Run? = null
    private var monitor: UnderlyingNetworkMonitor? = null
    private val notificationTracker = VpnNotificationTracker()

    fun currentNotification(): VpnNotificationContent = notificationTracker.current()

    fun markStoppingNotification(): VpnNotificationContent = notificationTracker.markStopping()

    fun onStateJson(payloadJson: String) {
        val json = runCatching { JSONObject(payloadJson) }.getOrNull() ?: return
        val content = notificationTracker.applyStateJson(json)
        owner?.service?.updateNotification(content)
    }

    fun requestStopAsync(run: TideVpnService.Run) {
        stopGate.request()
        handler.postAtFrontOfQueue {
            try {
                if (owner === run) cleanup()
            } finally {
                stopGate.complete()
            }
        }
    }

    fun clearStreamDemandAsync() {
        handler.post {
            // Re-verify no new UI client attached between callback death/unregister and handler run.
            if (ready && !CoreEventBridge.hasActiveCallbacks()) {
                runCatching {
                    Native.nativeDispatch("""{"cmd":"setStreamDemand","traffic":false,"connections":false}""")
                }
            }
        }
    }

    private class Launch {
        val token = UUID.randomUUID().toString()
        val result = CompletableFuture<TideVpnService.Run?>()
    }
    @Volatile private var pending: Launch? = null

    fun expected(token: String) = pending?.let { it.token == token && !it.result.isDone } == true

    fun attach(token: String, run: TideVpnService.Run?): Boolean =
        pending?.takeIf { it.token == token }?.result?.complete(run) == true

    private fun launch(): TideVpnService.Run? {
        val launch = Launch()
        pending = launch
        try {
            app.startForegroundService(Intent(app, TideVpnService::class.java)
                .putExtra("token", launch.token)) ?: return null
            return try {
                launch.result.get(8, TimeUnit.SECONDS)
            } catch (_: TimeoutException) {
                launch.result.complete(null)
                launch.result.get()
            }
        } finally {
            pending = null
        }
    }

    fun initialize(context: Context) {
        val application = context.applicationContext
        handler.post {
            app = application
            runCatching { ensureReady() }
        }
    }

    private fun String.ok() = runCatching { JSONObject(this).optBoolean("ok") }.getOrDefault(false)
    private fun startCore() = Native.nativeStartCore(requireNotNull(home).absolutePath, Build.VERSION.SDK_INT)

    private fun ensureReady(): String? {
        if (ready) {
            if (JSONObject(Native.nativeGetStats()).optBoolean("sessionActive")) return null
            // A lost live session may only reconnect inside stopWithRetry.
            if (state().optString("phase") != "CoreReady") return null
            ready = false
        }
        if (home == null) {
            check(Native.nativeSetSecretStore(AndroidKeystoreSecretStore(app)) == 0)
            check(Native.nativeSetEventListener(CoreEventBridge) == 0)
            val version = app.packageManager.getPackageInfo(app.packageName, 0).versionName
            val reply = Native.nativeDispatch(JSONObject().put("cmd", "bootstrap")
                .put("dataDir", File(app.noBackupFilesDir, "data").absolutePath)
                .put("sdkInt", Build.VERSION.SDK_INT).put("appVersion", version).toString())
            if (!reply.ok()) return reply
            val directory = File(JSONObject(reply).getJSONObject("data").getString("concordHome"))
            GeoAssetSeeder.seedIfNeeded(app, directory)
            val refreshed = Native.nativeDispatch("""{"cmd":"refreshGeoMetadata"}""")
            if (!refreshed.ok()) return refreshed
            home = directory
        }
        val reply = startCore()
        ready = reply.ok()
        return reply.takeUnless { ready }
    }

    private fun safe(action: () -> String): String =
        runCatching { action().bounded() }.getOrDefault(UNAVAILABLE)

    // Only synchronous Binder entry points wait here. Neither main nor JNI callbacks wait.
    private fun call(action: () -> String): String {
        val task = FutureTask<String> { safe { ensureReady() ?: action() } }
        handler.post(task)
        return task.get()
    }

    fun snapshot() = call { Native.nativeDispatch(SNAPSHOT) }

    fun dispatch(raw: String): String {
        if (raw.bounded() == INVALID) return INVALID
        val command = runCatching { JSONObject(raw) }.getOrNull() ?: return INVALID
        val cmd = command.optString("cmd")
        if (cmd in setOf("bootstrap", "networkUpdate", "refreshGeoMetadata", "setStopping")) return INVALID
        val ticket = stopGate.ticket()
        if (cmd in slowWrites) command.put("ticket", ticket ?: return CONFLICT)
        val serialized = command.toString()
        if (cmd in OFFLOAD_CMDS) {
            if (!networkPermits.tryAcquire()) return CONFLICT
            return try {
                val readyErr = call { """{"ok":true}""" }
                if (!readyErr.ok()) return readyErr
                val groupVersion = notificationTracker.groupVersion()
                val future = networkIo.submit<String> { safe { Native.nativeDispatch(serialized) } }
                try {
                    val reply = future.get(60, TimeUnit.SECONDS)
                    if (cmd == "getProxyGroups") {
                        runCatching { JSONObject(reply) }.getOrNull()
                            ?.let { notificationTracker.applyProxyGroupsReply(it, groupVersion) }
                            ?.let { owner?.service?.updateNotification(it) }
                    }
                    reply
                } catch (_: TimeoutException) {
                    future.cancel(true)
                    UNAVAILABLE
                } catch (_: Exception) {
                    UNAVAILABLE
                }
            } finally {
                networkPermits.release()
            }
        }
        // Serialize the validated object so duplicate fields cannot bypass the command guard.
        return call {
            if (ticket == null || ticket != stopGate.ticket()) return@call CONFLICT
            val reply = Native.nativeDispatch(serialized)
            if (reply.ok()) {
                notificationTracker.applySelectionCommand(command)?.let {
                    owner?.service?.updateNotification(it)
                }
            }
            reply
        }
    }

    fun standby(): String {
        val ticket = stopGate.ticket() ?: return CONFLICT
        return call {
            if (owner != null || cleanupRequired || stopGate.ticket() != ticket) return@call CONFLICT
            startChecked {
                val compiled = Native.nativeDispatch(COMPILE)
                if (!compiled.ok()) compiled else Native.nativeStartStandby()
            }
        }
    }

    fun start(raw: String?): String {
        val ticket = stopGate.ticket() ?: return CONFLICT
        if (raw?.bounded() == INVALID) return INVALID
        val requested = runCatching { TunPlan.parse(raw) }.getOrNull() ?: return INVALID
        return call {
            if (owner != null || cleanupRequired || stopGate.ticket() != ticket) return@call CONFLICT
            val plan = runCatching { requested.excludingSelf(app.packageName) }.getOrNull()
                ?: return@call INVALID
            if (VpnService.prepare(app) != null) return@call DENIED
            startChecked {
                notificationTracker.prepareForStart(runCatching { state() }.getOrNull())
                val run = launch() ?: return@startChecked UNAVAILABLE
                owner = run
                val service = run.service
                if (run.revoked || VpnService.prepare(service) != null) return@startChecked DENIED
                val compiled = Native.nativeDispatch(COMPILE)
                if (!compiled.ok()) return@startChecked compiled
                if (run.revoked || Native.nativeSetVpnHost(service) != 0) return@startChecked UNAVAILABLE
                val descriptor = service.establish(plan) ?: return@startChecked DENIED
                if (run.revoked) {
                    descriptor.close()
                    return@startChecked DENIED
                }
                val fd = try {
                    descriptor.detachFd()
                } catch (failure: Exception) {
                    descriptor.close()
                    throw failure
                }
                val result = Native.nativeStartTun(fd, plan.mtu, plan.ipv4Cidr, plan.dnsIp)
                if (run.revoked) return@startChecked DENIED
                if (result.ok()) {
                    monitor = UnderlyingNetworkMonitor(app.getSystemService(ConnectivityManager::class.java)!!,
                        handler) { network, servers, changed ->
                        val boundOk = if (owner === run && !run.revoked) {
                            service.applyUnderlyingNetwork(network)
                        } else {
                            true
                        }
                        val response = safe {
                            Native.nativeDispatch(JSONObject().put("cmd", "networkUpdate")
                                .put("dnsServers", JSONArray(servers))
                                .put("interfaceChanged", changed).toString())
                        }
                        if (!response.ok()) CoreEventBridge.onCoreEvent("error", response)
                        boundOk
                    }
                    monitor!!.start()
                    runCatching { notificationTracker.applyStateJson(state()) }
                        .getOrNull()
                        ?.let { service.updateNotification(it) }
                }
                result
            }
        }
    }

    private fun startChecked(action: () -> String): String {
        val reply = safe(action)
        if (!reply.ok()) {
            val cleanup = cleanup()
            if (!cleanup.ok()) return cleanup
        }
        return reply
    }

    fun stop() = stopGate.stopping {
        val task = FutureTask<String> {
            safe { if (ready) cleanup() else ensureReady() ?: cleanup() }
        }
        if (ready) handler.postAtFrontOfQueue(task) else handler.post(task)
        task.get()
    }

    fun revoke(run: TideVpnService.Run) {
        stopGate.request()
        handler.postAtFrontOfQueue {
            try {
                if (owner === run) cleanup(forceFinishOnFailure = true) else run.service.finish(run)
            } finally {
                stopGate.complete()
            }
        }
    }

    fun checkFault() {
        handler.post {
            if (!cleanupRequired && runCatching { state().optString("phase") == "Faulted" }.getOrDefault(false)) {
                cleanup()
            }
        }
    }

    private fun state() = JSONObject(Native.nativeDispatch(SNAPSHOT)).getJSONObject("data")

    private fun cleanup(forceFinishOnFailure: Boolean = false): String {
        cleanupRequired = true
        monitor?.stop()
        monitor = null
        val run = owner
        run?.revoked = true
        val result = stopGate.stopping { safe { stopWithRetry() } }
        cleanupRequired = !result.ok()
        if (!cleanupRequired || forceFinishOnFailure) {
            owner = null
            run?.let { it.service.finish(it) }
        }
        if (cleanupRequired) CoreEventBridge.onCoreEvent("error", result)
        return result
    }

    private fun stopWithRetry() = stopWithRecovery(
        needsReconnect = {
            val snapshot = runCatching { state() }.getOrNull()
            snapshot?.optString("phase") == "Faulted" &&
                snapshot.optJSONObject("stats")?.optBoolean("sessionActive") == false
        },
        reconnect = ::startCore,
        stop = Native::nativeStopTun,
        succeeded = { it.ok() },
        conflict = { JSONObject(it).optString("code") == "CONFLICT" }
    )
}
