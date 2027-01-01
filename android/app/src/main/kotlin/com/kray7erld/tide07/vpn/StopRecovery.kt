package com.kray7erld.tide07.vpn

// Stop requests can overlap on Binder, the service main thread and TideCore.
// A write queued before a stop must stay obsolete even after the gate reopens.
internal class StopGate(private val signal: (Boolean, Long) -> Unit) {
    private var pending = 0
    private var generation = 0L

    @Synchronized fun ticket(): Long? = generation.takeIf { pending == 0 }

    @Synchronized fun request() {
        if (pending++ == 0) {
            generation++
            signal(true, generation)
        }
    }

    @Synchronized fun complete() {
        check(pending > 0)
        if (--pending == 0) signal(false, generation)
    }

    inline fun <T> stopping(action: () -> T): T {
        request()
        return try { action() } finally { complete() }
    }
}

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
