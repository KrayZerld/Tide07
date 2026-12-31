package com.kray7erld.tide07.vpn

object NativeConcordBridge {
    init {
        check(android.app.Application.getProcessName().endsWith(":vpn"))
        System.loadLibrary("tide07_android")
    }

    @JvmStatic
    external fun nativeStartCore(homeDir: String, sdkInt: Int): String

    @JvmStatic
    external fun nativeApplyYaml(yamlPath: String): String

    @JvmStatic
    external fun nativeStartStandby(): String

    @JvmStatic
    external fun nativeSetVpnHost(service: TideVpnService?): Int

    @JvmStatic
    external fun nativeStartTun(tunFd: Int, mtu: Int, ipv4Cidr: String, dnsIp: String): String

    @JvmStatic
    external fun nativeStopTun(): String

    @JvmStatic
    external fun nativeGetStats(): String

    @JvmStatic
    external fun nativeDispatch(commandJson: String): String

    @JvmStatic
    external fun nativeSetSecretStore(store: Any?): Int

    @JvmStatic
    external fun nativeSetEventListener(listener: Any?): Int
}
