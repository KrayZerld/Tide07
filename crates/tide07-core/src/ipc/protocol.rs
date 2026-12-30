use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CONCORD_PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolRange {
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HelloParams {
    pub protocol: ProtocolRange,
    pub client: ClientInfo,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CoreInitParams {
    pub home: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sdk_int: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_credential: Option<String>,
}

/// Externally-tagged `ApplySource` matching Concord `schema/api.json`.
///
/// Serializes as `{"replay":{"platform":{}}}` or
/// `{"whole":{"path":"...","selection":{}}}` (strict `additionalProperties: false`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ApplySource {
    Replay {
        platform: PlatformInput,
    },
    Whole {
        path: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        selection: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRef {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigValidateParams {
    pub profile: ProfileRef,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigApplyParams {
    pub source: ApplySource,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TunnelMode {
    Rule,
    Global,
    Direct,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigPatchParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixed_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_lan: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<TunnelMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_level: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProxySelectParams {
    pub group: String,
    pub proxy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DelayRunParams {
    pub proxies: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concurrency: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrafficWatchParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval_ms: Option<u32>,
    #[serde(default)]
    pub only_proxy: bool,
    #[serde(default)]
    pub changes_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LogWatchParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(default)]
    pub ignore_log_level: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EventsWatchParams {
    #[serde(default)]
    pub delays: bool,
    #[serde(default)]
    pub state: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EngineFault {
    pub service: String,
    #[serde(default)]
    pub address: Option<String>,
    pub reason: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub faults: Vec<EngineFault>,
}

/// Verified against `crates/rpc/src/session.rs::Session::credit`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StreamCreditParams {
    pub sub: u64,
    pub n: u64,
}

/// Verified against `crates/rpc/src/session.rs::Session::cancel`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CancelParams {
    pub id: u64,
}

/// Verified against `crates/rpc/src/session.rs::Session::stream`.
#[derive(Debug, Clone, Deserialize)]
pub struct StreamOpenResult {
    pub sub: u64,
    #[serde(default)]
    pub snapshot: Option<Value>,
}

/// Verified against `crates/rpc/src/envelope.rs::event_params` and `resync_params`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct StreamEventBatch {
    pub sub: u64,
    pub seq: u64,
    #[serde(default)]
    pub data: Vec<Value>,
    #[serde(default)]
    pub dropped: u64,
    #[serde(default)]
    pub resync: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct RpcErrorObject {
    pub code: i32,
    pub message: String,
    #[serde(default)]
    pub data: Option<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_source_uses_external_tagging_matching_concord_schema() {
        let replay = ConfigApplyParams {
            source: ApplySource::Replay {
                platform: PlatformInput::default(),
            },
        };
        assert_eq!(
            serde_json::to_value(&replay).unwrap(),
            serde_json::json!({
                "source": {
                    "replay": {
                        "platform": {}
                    }
                }
            })
        );

        let whole = ConfigApplyParams {
            source: ApplySource::Whole {
                path: r"D:\Tide07\data\concord-home\staging\candidate.yaml".to_string(),
                selection: BTreeMap::new(),
            },
        };
        assert_eq!(
            serde_json::to_value(&whole).unwrap(),
            serde_json::json!({
                "source": {
                    "whole": {
                        "path": r"D:\Tide07\data\concord-home\staging\candidate.yaml"
                    }
                }
            })
        );
    }

    #[test]
    fn config_validate_wraps_path_in_profile_ref() {
        let params = ConfigValidateParams {
            profile: ProfileRef {
                path: r"D:\Tide07\data\concord-home\staging\candidate.yaml".to_string(),
            },
        };
        assert_eq!(
            serde_json::to_value(&params).unwrap(),
            serde_json::json!({
                "profile": {
                    "path": r"D:\Tide07\data\concord-home\staging\candidate.yaml"
                }
            })
        );
    }

    #[test]
    fn config_patch_flattens_fields_directly_in_params() {
        let patch = ConfigPatchParams {
            mixed_port: Some(7890),
            allow_lan: Some(false),
            mode: Some(TunnelMode::Rule),
            log_level: Some("warning".to_string()),
        };
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            serde_json::json!({
                "mixedPort": 7890,
                "allowLan": false,
                "mode": "rule",
                "logLevel": "warning"
            })
        );
    }
}
