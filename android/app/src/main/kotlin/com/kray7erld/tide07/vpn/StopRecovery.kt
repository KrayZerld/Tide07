package com.kray7erld.tide07.vpn

// A failed cleanup must never be mistaken for permission to start a new TUN.
internal fun stopWithRecovery(
    needsReconnect: () -> Boolean,
    reconnect: () -> String,
    stop: () -> String,
    succeeded: (String) -> Boolean,
    conflict: (String) -> Boolean,
    pause: (Long) -> Unit = Thread::sleep
): String {
    var reconnected = false
    var retries = 0
    var reconnectRequired = needsReconnect()
    while (true) {
        if (reconnectRequired) {
            val reply = reconnect()
            if (!succeeded(reply)) return reply
            reconnected = true
        }
        val reply = stop()
        if (succeeded(reply)) return reply
        val busy = conflict(reply)
        if (busy) {
            if (retries == 8) return reply
            pause((25L shl retries++).coerceAtMost(500L))
        }
        reconnectRequired = !reconnected && needsReconnect()
        if (!busy && !reconnectRequired) return reply
    }
}
