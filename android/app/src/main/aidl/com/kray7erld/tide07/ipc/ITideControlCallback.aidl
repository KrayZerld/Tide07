package com.kray7erld.tide07.ipc;

interface ITideControlCallback {
    oneway void onCoreEvent(String topic, String payloadJson);
}
