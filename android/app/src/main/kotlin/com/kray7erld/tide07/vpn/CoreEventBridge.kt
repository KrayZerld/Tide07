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

    val callbacks = RemoteCallbackList<ITideControlCallback>()
    private val worker = Executors.newSingleThreadExecutor()
    private val lock = Any()
    private var latestState: String? = null
    private var latestTraffic: String? = null
    private val auxQueue = ArrayDeque<Pair<String, String>>(MAX_AUX_QUEUE)
    private var scheduled = false

    fun onCoreEvent(topic: String, payloadJson: String) {
        if (topic !in setOf("state", "traffic", "delay_batch", "error")) return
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

        var triggerDrain = false
        synchronized(lock) {
            when (name) {
                "state" -> latestState = payload
                "traffic" -> latestTraffic = payload
                else -> {
                    if (auxQueue.size >= MAX_AUX_QUEUE) auxQueue.removeFirst()
                    auxQueue.addLast(name to payload)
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
                    auxQueue.isNotEmpty() -> auxQueue.removeFirst()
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
