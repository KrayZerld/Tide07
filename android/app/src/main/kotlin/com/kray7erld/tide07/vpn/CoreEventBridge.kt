package com.kray7erld.tide07.vpn

import android.os.RemoteCallbackList
import com.kray7erld.tide07.ipc.ITideControlCallback
import com.kray7erld.tide07.ipc.INVALID
import com.kray7erld.tide07.ipc.bounded
import java.util.concurrent.Executors
import org.json.JSONObject

internal object CoreEventBridge {
    val callbacks = RemoteCallbackList<ITideControlCallback>()
    private val events = Executors.newSingleThreadExecutor()

    fun onCoreEvent(topic: String, payloadJson: String) {
        events.execute {
            if (topic !in setOf("state", "traffic", "delay_batch", "error")) return@execute
            val payload = payloadJson.bounded()
            val name = if (payload == INVALID) "error" else topic
            if (name == "state" && runCatching {
                    JSONObject(payload).optString("phase") == "Faulted"
                }.getOrDefault(false)) VpnCoreCoordinator.checkFault()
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
