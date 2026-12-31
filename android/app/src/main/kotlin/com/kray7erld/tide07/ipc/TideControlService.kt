package com.kray7erld.tide07.ipc

import android.app.Service
import android.content.Intent
import com.kray7erld.tide07.vpn.CoreEventBridge
import com.kray7erld.tide07.vpn.VpnCoreCoordinator

class TideControlService : Service() {
    private val binder = object : ITideControlService.Stub() {
        override fun getSnapshotJson() = VpnCoreCoordinator.snapshot()
        override fun dispatchCommand(commandJson: String?) =
            commandJson?.let(VpnCoreCoordinator::dispatch) ?: INVALID
        override fun startStandby() = VpnCoreCoordinator.standby()
        override fun startVpn(tunPlanJson: String?) = VpnCoreCoordinator.start(tunPlanJson)
        override fun stopVpn() = VpnCoreCoordinator.stop()
        override fun registerCallback(callback: ITideControlCallback) {
            CoreEventBridge.callbacks.register(callback)
        }
        override fun unregisterCallback(callback: ITideControlCallback) {
            CoreEventBridge.callbacks.unregister(callback)
        }
    }

    override fun onCreate() {
        super.onCreate()
        VpnCoreCoordinator.initialize(applicationContext)
    }

    override fun onBind(intent: Intent) = binder
}
