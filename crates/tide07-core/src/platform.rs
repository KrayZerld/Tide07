//! Cross-platform abstraction boundaries between `tide07-core` and host platforms
//! (Windows Tauri desktop & Android Kotlin/VpnService).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::AppResult;

/// Host application identity injected into `tide07-core` so User-Agent and RPC hello
/// never drift when crate versions differ across workspace members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

impl Default for AppInfo {
    fn default() -> Self {
        Self {
            name: "Tide07".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

/// Active traffic interception session decoupled from Windows-specific `mixed_port`.
///
/// Decouples hot-reload, Geo reload, and rollback verification from assuming a loopback
/// HTTP/SOCKS5 port always exists (Android pure-TUN runs without a mixed port).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ActiveInterception {
    SystemProxy { mixed_port: u16, session_id: String },
    AndroidTun { generation: u64 },
}

impl ActiveInterception {
    pub fn mixed_port(&self) -> Option<u16> {
        match self {
            Self::SystemProxy { mixed_port, .. } => Some(*mixed_port),
            Self::AndroidTun { .. } => None,
        }
    }

    pub fn is_tun(&self) -> bool {
        matches!(self, Self::AndroidTun { .. })
    }
}

/// Explicit network routing intent for control-plane requests (subscriptions, Geo updates, diagnostics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkIntent {
    /// Bypass local proxy/tunnel and use the OS underlying physical network.
    UnderlyingNetwork,
    /// Route through the active VPN tunnel (Android TUN).
    ThroughTunnel,
    /// Route explicitly via Concord's local loopback mixed port (Windows / optional Android).
    LocalProxy(u16),
}

/// Platform-specific secret storage for sensitive credentials (e.g. subscription URLs with tokens).
///
/// - Android: backed by Android Keystore + `noBackupFilesDir`.
/// - Windows: preserves compatibility with portable `profiles.json` or DPAPI-wrapped storage.
pub trait SecretStore: Send + Sync {
    fn get_secret(&self, key: &str) -> AppResult<Option<String>>;
    fn set_secret(&self, key: &str, value: &str) -> AppResult<()>;
    fn delete_secret(&self, key: &str) -> AppResult<()>;
}

/// Platform-specific network path selector for control-plane HTTP requests.
pub trait NetworkPolicy: Send + Sync {
    fn subscription_intents(&self, active: Option<&ActiveInterception>) -> Vec<NetworkIntent>;
    fn exit_ip_intent(&self, active: Option<&ActiveInterception>) -> NetworkIntent;
}

/// Host event sink decoupling controller broadcasts from Tauri's `AppHandle::emit`
/// (Windows forwards to Tauri + Tray; Android forwards over JNI -> AIDL with backpressure).
pub trait EventSink: Send + Sync {
    fn emit_json(&self, topic: &str, payload: &Value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_interception_exposes_mixed_port_only_for_system_proxy() {
        let win = ActiveInterception::SystemProxy {
            mixed_port: 7890,
            session_id: "s1".to_string(),
        };
        assert_eq!(win.mixed_port(), Some(7890));
        assert!(!win.is_tun());

        let android = ActiveInterception::AndroidTun { generation: 3 };
        assert_eq!(android.mixed_port(), None);
        assert!(android.is_tun());
    }
}
