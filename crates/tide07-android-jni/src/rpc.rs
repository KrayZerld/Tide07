//! Minimal JSON-RPC 2.0 request/response framing helpers for the M0 Android probe.

use serde_json::{json, Value};

pub fn build_rpc_request(id: u64, method: &str, params: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    }))
    .expect("JSON-RPC request serialization must not fail")
}

pub fn build_hello_params(client_version: &str) -> Value {
    json!({
        "protocol": { "min": 1, "max": 1 },
        "client": { "name": "Tide07-Android-M0", "version": client_version }
    })
}

pub fn build_init_params(home_dir: &str, sdk_int: i32) -> Value {
    json!({
        "home": home_dir,
        "sdkInt": sdk_int
    })
}

pub fn build_apply_whole_params(yaml_path: &str) -> Value {
    json!({
        "source": {
            "whole": {
                "path": yaml_path,
                "selection": {}
            }
        }
    })
}

pub fn build_tun_start_params(handle: u64, mtu: u32, address: &[&str], dns: &[&str]) -> Value {
    json!({
        "source": {
            "kind": "inherited",
            "handle": handle
        },
        "mtu": mtu,
        "address": address,
        "dns": dns
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_inherited_tun_start_contract() {
        let req: Value = serde_json::from_slice(&build_rpc_request(
            42,
            "tun.start",
            build_tun_start_params(99, 9000, &["172.19.0.1/30"], &["172.19.0.2"]),
        ))
        .unwrap();
        assert_eq!(req["id"], 42);
        assert_eq!(req["method"], "tun.start");
        assert_eq!(req["params"]["source"]["kind"], "inherited");
        assert_eq!(req["params"]["source"]["handle"], 99);
        assert_eq!(req["params"]["mtu"], 9000);
        assert_eq!(req["params"]["address"][0], "172.19.0.1/30");
        assert_eq!(req["params"]["dns"][0], "172.19.0.2");
    }

    #[test]
    fn encodes_core_init_with_sdk_int() {
        let init = build_init_params("/data/user/0/com.kray7erld.tide07/no_backup/concord", 35);
        assert_eq!(init["sdkInt"], 35);
    }
}
