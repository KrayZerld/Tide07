package com.kray7erld.tide07.vpn

import org.json.JSONArray
import org.json.JSONObject

data class TunPlan(
    val mtu: Int = 9000,
    val ipv4Address: String = "172.19.0.1",
    val ipv4Prefix: Int = 30,
    val dnsIp: String = "172.19.0.2",
    val enableIpv6: Boolean = false,
    val disallowedPackages: List<String> = emptyList(),
    val allowedPackages: List<String> = emptyList()
) {
    val ipv4Cidr = "$ipv4Address/$ipv4Prefix"

    init {
        require(mtu in 1280..65535 && ipv4Prefix in 0..32)
        require(ipv4Address != dnsIp)
        for (ip in listOf(ipv4Address, dnsIp)) {
            val parts = ip.split('.')
            require(parts.size == 4 && parts.all {
                it.length in 1..3 && it.toIntOrNull() in 0..255 && it.toInt().toString() == it
            })
            require(parts.first().toInt() in 1..223 && parts.first() != "127")
        }
        require(allowedPackages.isEmpty() || disallowedPackages.isEmpty())
        require((allowedPackages + disallowedPackages).all { it.isNotBlank() && it == it.trim() })
    }

    fun excludingSelf(self: String): TunPlan {
        if (allowedPackages.isEmpty()) return copy(disallowedPackages = (disallowedPackages + self).distinct())
        val allowed = allowedPackages.distinct() - self
        require(allowed.isNotEmpty()) // Never widen a self-only allowlist to all apps.
        return copy(allowedPackages = allowed)
    }

    fun toJson(): String = JSONObject()
        .put("mtu", mtu).put("ipv4Address", ipv4Address).put("ipv4Prefix", ipv4Prefix)
        .put("ipv4Cidr", ipv4Cidr).put("dnsIp", dnsIp).put("enableIpv6", enableIpv6)
        .put("allowedPackages", JSONArray(allowedPackages))
        .put("disallowedPackages", JSONArray(disallowedPackages)).toString()

    companion object {
        fun parse(raw: String?): TunPlan {
            if (raw.isNullOrBlank()) return TunPlan()
            val json = JSONObject(raw)
            fun packages(key: String): List<String> {
                if (!json.has(key)) return emptyList()
                val array = json.getJSONArray(key)
                return List(array.length()) { array.get(it) as String }
            }
            val defaults = TunPlan()
            val plan = TunPlan(
                (json.opt("mtu") ?: defaults.mtu) as Int,
                (json.opt("ipv4Address") ?: defaults.ipv4Address) as String,
                (json.opt("ipv4Prefix") ?: defaults.ipv4Prefix) as Int,
                (json.opt("dnsIp") ?: defaults.dnsIp) as String,
                (json.opt("enableIpv6") ?: false) as Boolean,
                packages("disallowedPackages"), packages("allowedPackages")
            )
            require(!json.has("ipv4Cidr") || json.get("ipv4Cidr") == plan.ipv4Cidr)
            return plan
        }
    }
}
