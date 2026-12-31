package com.kray7erld.tide07.ipc

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.RemoteException
import java.util.concurrent.Executors
import org.json.JSONObject

/** Call from the main thread. Events and command completions also arrive there. */
class TideControlClient(
    context: Context,
    private val onEvent: (String, String) -> Unit
) : AutoCloseable {
    private val app = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    // Serialize lifecycle operations (start/stop/standby/snapshot) to prevent reordering,
    // while keeping a bounded pool for read/network commands so stopVpn is never blocked.
    private val lifecycleIo = Executors.newSingleThreadExecutor()
    private val commandIo = Executors.newFixedThreadPool(4)
    private var binding: Binding? = null
    private var session: Session? = null
    private var closed = false
    private var delay = 250L
    private val retry = Runnable { connect() }

    private inner class Session(val api: ITideControlService) {
        val revisions = RevisionGate()
        private var waitingForSnapshot = true
        private var pendingRevision = -1L
        private var pendingState: String? = null
        val callback = object : ITideControlCallback.Stub() {
            override fun onCoreEvent(topic: String, payloadJson: String) {
                val payload = payloadJson.bounded()
                main.post {
                    if (session !== this@Session) return@post
                    if (payload == INVALID) onEvent("error", INVALID)
                    else if (topic == "state") state(payload)
                    else onEvent(topic, payload)
                }
            }
        }

        fun state(payload: String) {
            val revision = runCatching { JSONObject(payload).getLong("revision") }.getOrNull() ?: return
            if (waitingForSnapshot) {
                if (revision > pendingRevision) {
                    pendingRevision = revision
                    pendingState = payload
                }
                return
            }
            if (revisions.accept(revision)) onEvent("state", payload)
        }

        fun initial(reply: String) {
            if (session !== this) return
            waitingForSnapshot = false
            val snapshot = runCatching { JSONObject(reply).getJSONObject("data") }.getOrNull()
            if (snapshot == null) onEvent("error", reply) else state(snapshot.toString())
            if (session === this) pendingState?.let(::state)
            pendingState = null
        }
    }

    private inner class Binding : ServiceConnection {
        override fun onServiceConnected(name: ComponentName, binder: IBinder) {
            if (binding !== this) return
            delay = 250L
            val connected = Session(ITideControlService.Stub.asInterface(binder))
            session = connected
            // Register first to close the gap between snapshot and event subscription.
            request({
                registerCallback(connected.callback)
                getSnapshotJson()
            }, connected::initial)
        }

        override fun onServiceDisconnected(name: ComponentName) = reconnect(this)
        override fun onBindingDied(name: ComponentName) = reconnect(this)
        override fun onNullBinding(name: ComponentName) = reconnect(this)
    }

    fun connect() {
        if (closed || binding != null) return
        main.removeCallbacks(retry)
        val connection = Binding()
        binding = connection
        val bound = runCatching {
            app.bindService(Intent(app, TideControlService::class.java), connection, Context.BIND_AUTO_CREATE)
        }.getOrDefault(false)
        if (!bound) reconnect(connection)
    }

    private fun reconnect(connection: Binding) {
        if (connection !== binding) return
        disconnect()
        main.postDelayed(retry, delay)
        delay = (delay * 2).coerceAtMost(5000L)
    }

    private fun disconnect() {
        val old = session
        session = null
        if (old != null) lifecycleIo.execute { runCatching { old.api.unregisterCallback(old.callback) } }
        binding?.let { runCatching { app.unbindService(it) } }
        binding = null
    }

    private fun request(
        action: ITideControlService.() -> String,
        done: (String) -> Unit,
        executor: java.util.concurrent.Executor = lifecycleIo
    ) {
        val current = session ?: return done(UNAVAILABLE)
        executor.execute {
            val result = try {
                current.api.action().bounded()
            } catch (_: RemoteException) {
                main.post { if (session === current) binding?.let { reconnect(it) } }
                UNAVAILABLE
            } catch (_: RuntimeException) {
                UNAVAILABLE
            }
            main.post { if (!closed) done(if (session === current) result else UNAVAILABLE) }
        }
    }

    fun getSnapshotJson(done: (String) -> Unit) {
        val current = session ?: return done(UNAVAILABLE)
        request({ getSnapshotJson() }, { reply ->
            if (session === current) {
                runCatching { JSONObject(reply).optJSONObject("data") }.getOrNull()
                    ?.let { current.state(it.toString()) }
            }
            done(reply)
        })
    }

    fun dispatchCommand(commandJson: String, done: (String) -> Unit) {
        if (commandJson.bounded() == INVALID) return done(INVALID)
        request({ dispatchCommand(commandJson) }, done, commandIo)
    }

    fun startStandby(done: (String) -> Unit) = request({ startStandby() }, done)

    fun startVpn(tunPlanJson: String? = null, done: (String) -> Unit) {
        if (tunPlanJson?.bounded() == INVALID) return done(INVALID)
        request({ startVpn(tunPlanJson) }, done)
    }

    fun stopVpn(done: (String) -> Unit) = request({ stopVpn() }, done)

    override fun close() {
        closed = true
        main.removeCallbacks(retry)
        disconnect()
        lifecycleIo.shutdown()
        commandIo.shutdown()
    }
}
