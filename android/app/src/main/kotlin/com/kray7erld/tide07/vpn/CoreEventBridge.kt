package com.kray7erld.tide07.vpn

import android.os.RemoteCallbackList
import com.kray7erld.tide07.ipc.ITideControlCallback
import com.kray7erld.tide07.ipc.INVALID
import java.util.ArrayDeque
import java.util.concurrent.Executors
import org.json.JSONObject

internal object CoreEventBridge {
    private const val MAX_CALLBACK_UTF8_BYTES = 160 * 1024
    private const val MAX_AUX_QUEUE = 32

    private val callbackLock = Any()
    val callbacks = object : RemoteCallbackList<ITideControlCallback>() {
        override fun onCallbackDied(callback: ITideControlCallback) {
            super.onCallbackDied(callback)
            val empty = synchronized(callbackLock) { registeredCallbackCount == 0 }
            if (empty) VpnCoreCoordinator.clearStreamDemandAsync()
        }
    }

    fun hasActiveCallbacks(): Boolean =
        synchronized(callbackLock) { callbacks.registeredCallbackCount > 0 }

    fun registerCallback(callback: ITideControlCallback) {
        synchronized(callbackLock) {
            callbacks.register(callback)
        }
    }

    fun unregisterCallback(callback: ITideControlCallback) {
        val empty = synchronized(callbackLock) {
            callbacks.unregister(callback)
            callbacks.registeredCallbackCount == 0
        }
        if (empty) VpnCoreCoordinator.clearStreamDemandAsync()
    }
    private val worker = Executors.newSingleThreadExecutor()
    private val lock = Any()
    private var latestState: String? = null
    private var latestTraffic: String? = null
    private data class Event(val topic: String, val payload: String, val terminal: Boolean)
    private val auxQueue = ArrayDeque<Event>(MAX_AUX_QUEUE)
    private var scheduled = false

    fun onCoreEvent(topic: String, payloadJson: String) {
        if (topic !in setOf("state", "traffic", "delay_batch", "service_probe_batch", "error")) return
        // Detect Faulted BEFORE size truncation so oversized snapshots never swallow fault cleanup.
        if (topic == "state" && runCatching {
                JSONObject(payloadJson).optString("phase") == "Faulted"
            }.getOrDefault(false)
        ) {
            VpnCoreCoordinator.checkFault()
        }
        val bytesOk = payloadJson.length <= MAX_CALLBACK_UTF8_BYTES &&
            payloadJson.toByteArray().size <= MAX_CALLBACK_UTF8_BYTES
        val name = if (bytesOk) topic else "error"
        val payload = if (bytesOk) payloadJson else INVALID

        val terminal = name.endsWith("_batch") &&
            runCatching { JSONObject(payload).optBoolean("done") }.getOrDefault(false)
        var triggerDrain = false
        synchronized(lock) {
            when (name) {
                "state" -> latestState = payload
                "traffic" -> latestTraffic = payload
                else -> {
                    // 保持同一轮的顺序，优先淘汰非终态。
                    if (auxQueue.size >= MAX_AUX_QUEUE) {
                        val expendable = auxQueue.firstOrNull { !it.terminal }
                        if (expendable != null) auxQueue.remove(expendable)
                        else if (terminal) auxQueue.removeFirst() else return
                    }
                    auxQueue.addLast(Event(name, payload, terminal))
                }
            }
            if (!scheduled) {
                scheduled = true
                triggerDrain = true
            }
        }
        if (triggerDrain) worker.execute(::drain)
    }

    private fun drain() {
        while (true) {
            val next: Pair<String, String>? = synchronized(lock) {
                when {
                    latestState != null -> {
                        val s = latestState!!
                        latestState = null
                        "state" to s
                    }
                    auxQueue.isNotEmpty() -> auxQueue.removeFirst().let { it.topic to it.payload }
                    latestTraffic != null -> {
                        val t = latestTraffic!!
                        latestTraffic = null
                        "traffic" to t
                    }
                    else -> {
                        scheduled = false
                        null
                    }
                }
            }
            if (next == null) return
            val (name, payload) = next
            if (name == "state") {
                runCatching { VpnCoreCoordinator.onStateJson(payload) }
            }
            val count = callbacks.beginBroadcast()
            try {
                repeat(count) { index ->
                    runCatching { callbacks.getBroadcastItem(index).onCoreEvent(name, payload) }
                }
            } finally {
                callbacks.finishBroadcast()
            }
        }
    }
}
