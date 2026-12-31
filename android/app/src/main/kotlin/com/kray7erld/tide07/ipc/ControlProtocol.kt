package com.kray7erld.tide07.ipc

internal const val INVALID = """{"ok":false,"code":"INVALID_INPUT","error":"Invalid input or JSON exceeds 192 KiB"}"""
internal const val UNAVAILABLE = """{"ok":false,"code":"UNAVAILABLE","error":"Core unavailable"}"""
internal const val CONFLICT = """{"ok":false,"code":"CONFLICT","error":"Stop VPN before restarting"}"""

internal fun String.bounded(): String {
    val limit = 192 * 1024
    return if (length <= limit && toByteArray().size <= limit) this else INVALID
}

internal class RevisionGate {
    private var latest = -1L

    fun accept(revision: Long): Boolean {
        if (revision <= latest) return false
        latest = revision
        return true
    }
}
