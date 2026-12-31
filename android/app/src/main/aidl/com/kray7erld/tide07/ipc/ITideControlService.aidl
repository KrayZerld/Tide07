package com.kray7erld.tide07.ipc;

import com.kray7erld.tide07.ipc.ITideControlCallback;

interface ITideControlService {
    String getSnapshotJson();
    String dispatchCommand(String commandJson);
    String startStandby();
    String startVpn(@nullable String tunPlanJson);
    String stopVpn();
    void registerCallback(ITideControlCallback callback);
    void unregisterCallback(ITideControlCallback callback);
}
