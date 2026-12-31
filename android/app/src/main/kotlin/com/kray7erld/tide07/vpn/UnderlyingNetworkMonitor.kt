package com.kray7erld.tide07.vpn

import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Handler

// Both callbacks run on the coordinator. The app is excluded from its own VPN,
// so its default network selects the actual route among matching networks.
internal class UnderlyingNetworkMonitor(
    private val manager: ConnectivityManager,
    private val handler: Handler,
    private val update: (List<String>, Boolean) -> Unit
) {
    private val links = mutableMapOf<Network, LinkProperties>()
    private var default: Network? = null
    private var last: Pair<Network, String?>? = null
    private var dns = emptyList<String>()
    private var active = false

    private fun publish() {
        if (!active) return
        val network = default
        val link = links[network]
        if (network != null && link == null) return
        val route = network?.let { it to link?.interfaceName }
        val servers = link?.dnsServers.orEmpty()
            .filterNot { it.isAnyLocalAddress || it.isLoopbackAddress || it.isMulticastAddress }
            .mapNotNull { it.hostAddress?.substringBefore('%')?.takeIf(String::isNotBlank) }.distinct()
        if (last != route || dns != servers) {
            val changed = last != route
            last = route
            dns = servers
            update(servers, changed)
        }
    }

    private val physical = object : ConnectivityManager.NetworkCallback() {
        override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
            links[network] = properties
            publish()
        }

        override fun onLost(network: Network) {
            links.remove(network)
            lost(network)
        }
    }

    private fun lost(network: Network) {
        if (default == network) {
            default = null
            publish()
        }
    }

    private val selection = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            default = network
            publish()
        }

        override fun onLost(network: Network) = lost(network)
    }

    fun start() {
        val request = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN).build()
        active = true
        manager.registerNetworkCallback(request, physical, handler)
        manager.registerDefaultNetworkCallback(selection, handler)
    }

    fun stop() {
        active = false
        runCatching { manager.unregisterNetworkCallback(selection) }
        runCatching { manager.unregisterNetworkCallback(physical) }
        links.clear()
    }
}
