use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use yaml_rust2::{Yaml, YamlLoader};

use crate::shell::error::{AppError, AppResult};

/// Maximum subscription payload accepted after HTTP transfer/decompression (16 MiB).
pub const MAX_SUBSCRIPTION_BYTES: usize = 16 * 1024 * 1024;
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);

pub const CANDIDATE_FILE_NAME: &str = "candidate.yaml";
pub const LAST_KNOWN_GOOD_FILE_NAME: &str = "last_known_good.yaml";

/// Validates the subscription URL scheme before making any network request.
pub fn validate_subscription_url(url: &str) -> AppResult<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("订阅链接不能为空".to_string()));
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|err| AppError::InvalidInput(format!("订阅链接格式无效: {err}")))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed.to_string()),
        other => Err(AppError::InvalidInput(format!(
            "仅支持 http/https 订阅链接，不支持 {other}://"
        ))),
    }
}

/// Downloads a Clash YAML subscription using direct connection first (`no_proxy`),
/// and if that fails while `fallback_mixed_port` is verified ready, retries once
/// explicitly through `http://127.0.0.1:<port>`.
pub async fn fetch_subscription(url: &str, fallback_mixed_port: Option<u16>) -> AppResult<Vec<u8>> {
    let valid_url = validate_subscription_url(url)?;

    let direct_client = reqwest::Client::builder()
        .no_proxy()
        .timeout(FETCH_TIMEOUT)
        .user_agent("Tide07/0.1.0 (Concord)")
        .build()
        .map_err(|err| AppError::Internal(format!("初始化 HTTP 客户端失败: {err}")))?;

    match download_bounded(&direct_client, &valid_url).await {
        Ok(bytes) => Ok(bytes),
        Err(direct_err) => {
            let Some(port) = fallback_mixed_port else {
                return Err(direct_err);
            };
            tracing::warn!(
                reason = %direct_err,
                port,
                "direct subscription fetch failed; retrying once via local mixed port"
            );
            let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}"))
                .map_err(|err| AppError::Internal(format!("构造本地代理失败: {err}")))?;
            let proxy_client = reqwest::Client::builder()
                .proxy(proxy)
                .timeout(FETCH_TIMEOUT)
                .user_agent("Tide07/0.1.0 (Concord)")
                .build()
                .map_err(|err| AppError::Internal(format!("初始化代理 HTTP 客户端失败: {err}")))?;
            download_bounded(&proxy_client, &valid_url).await
        }
    }
}

async fn download_bounded(client: &reqwest::Client, url: &str) -> AppResult<Vec<u8>> {
    // Strip URL from reqwest errors so subscription tokens never leak into logs/UI.
    let resp = client.get(url).send().await.map_err(|err| {
        let sanitized = err.without_url();
        AppError::Portable(format!("拉取订阅失败: {sanitized}"))
    })?;

    if !resp.status().is_success() {
        return Err(AppError::Portable(format!(
            "订阅服务器返回异常状态码: HTTP {}",
            resp.status().as_u16()
        )));
    }

    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| {
            let sanitized = err.without_url();
            AppError::Portable(format!("读取订阅响应流失败: {sanitized}"))
        })?;
        if out.len().saturating_add(chunk.len()) > MAX_SUBSCRIPTION_BYTES {
            return Err(AppError::InvalidInput(format!(
                "订阅体积超过最大限制（{} MiB）",
                MAX_SUBSCRIPTION_BYTES / (1024 * 1024)
            )));
        }
        out.extend_from_slice(&chunk);
    }

    if out.is_empty() {
        return Err(AppError::InvalidInput("订阅返回内容为空".to_string()));
    }
    Ok(out)
}

/// Host-side admission check enforcing Tide07's restrained security boundary.
///
/// Rejects Clash profiles that attempt to open unauthorized services (TUN,
/// MITM, extra inbound listeners/ports/tunnels, external controllers/UI,
/// LAN exposure, local DNS listener, Tailscale mesh, or proxy authentication).
pub fn admit_clash_yaml(raw_yaml: &str) -> AppResult<()> {
    let docs = YamlLoader::load_from_str(raw_yaml)
        .map_err(|err| AppError::InvalidInput(format!("订阅不是有效的 Clash YAML: {err}")))?;
    let doc = docs
        .first()
        .ok_or_else(|| AppError::InvalidInput("Clash YAML 内容为空".to_string()))?;

    let map = doc
        .as_hash()
        .ok_or_else(|| AppError::InvalidInput("Clash 配置顶层必须为 YAML 映射对象".to_string()))?;

    let has_proxies = get_key(map, "proxies")
        .and_then(|v| v.as_vec())
        .is_some_and(|s| !s.is_empty());
    let has_providers = get_key(map, "proxy-providers")
        .and_then(|v| v.as_hash())
        .is_some_and(|m| !m.is_empty());
    if !has_proxies && !has_providers {
        return Err(AppError::InvalidInput(
            "订阅中未找到任何节点（proxies 或 proxy-providers）".to_string(),
        ));
    }

    // Strict boolean check for disabled-only sections (reject non-boolean types too).
    ensure_section_disabled(map, "tun")?;
    ensure_section_disabled(map, "mitm")?;
    if let Some(mesh) = get_key(map, "mesh") {
        if let Some(mesh_map) = mesh.as_hash() {
            ensure_section_disabled(mesh_map, "tailscale")?;
        } else if !mesh.is_null() {
            return Err(AppError::InvalidInput(
                "安全准入拦截：`mesh` 字段类型异常".to_string(),
            ));
        }
    }

    // Disallow extra top-level listener ports.
    for port_key in ["port", "socks-port", "redir-port", "tproxy-port"] {
        if let Some(val) = get_key(map, port_key) {
            match val {
                Yaml::Null => {}
                Yaml::Integer(0) => {}
                _ => {
                    return Err(AppError::InvalidInput(format!(
                        "安全准入拦截：Tide07 极简模式不允许订阅开启额外顶层端口 `{port_key}`"
                    )));
                }
            }
        }
    }

    // Disallow LAN exposure or non-loopback bind-address.
    if let Some(allow_lan) = get_key(map, "allow-lan") {
        match allow_lan {
            Yaml::Null | Yaml::Boolean(false) => {}
            _ => {
                return Err(AppError::InvalidInput(
                    "安全准入拦截：Tide07 极简模式不允许订阅启用 `allow-lan`".to_string(),
                ));
            }
        }
    }
    if let Some(bind) = get_key(map, "bind-address") {
        match bind {
            Yaml::Null => {}
            Yaml::String(s) if s.trim().is_empty() || s.trim() == "127.0.0.1" => {}
            _ => {
                return Err(AppError::InvalidInput(
                    "安全准入拦截：Tide07 极简模式不允许订阅修改 `bind-address`".to_string(),
                ));
            }
        }
    }

    // Disallow extra inbound servers, tunnels, external controllers/UI, and auth.
    for forbidden_key in [
        "listeners",
        "tunnels",
        "ss-config",
        "vmess-config",
        "tuic-server",
        "authentication",
        "external-controller",
        "external-controller-tls",
        "external-controller-unix",
        "external-controller-pipe",
        "external-doh-server",
        "external-ui",
        "external-ui-url",
        "external-ui-name",
    ] {
        if has_non_empty_value(map, forbidden_key) {
            return Err(AppError::InvalidInput(format!(
                "安全准入拦截：Tide07 极简模式不允许订阅声明 `{forbidden_key}`"
            )));
        }
    }

    // Disallow opening local DNS listener port.
    if let Some(dns) = get_key(map, "dns").and_then(|v| v.as_hash()) {
        if let Some(listen) = get_key(dns, "listen") {
            match listen {
                Yaml::Null => {}
                Yaml::String(s) if s.trim().is_empty() => {}
                _ => {
                    return Err(AppError::InvalidInput(
                        "安全准入拦截：Tide07 极简模式不允许订阅开启 `dns.listen` 本地监听"
                            .to_string(),
                    ));
                }
            }
        }
    }

    Ok(())
}

fn get_key<'a>(map: &'a yaml_rust2::yaml::Hash, key: &str) -> Option<&'a Yaml> {
    map.get(&Yaml::String(key.to_string()))
}

fn ensure_section_disabled(map: &yaml_rust2::yaml::Hash, key: &str) -> AppResult<()> {
    let Some(section) = get_key(map, key) else {
        return Ok(());
    };
    if section.is_null() {
        return Ok(());
    }
    let Some(sub) = section.as_hash() else {
        return Err(AppError::InvalidInput(format!(
            "安全准入拦截：`{key}` 字段类型异常"
        )));
    };
    if let Some(enable) = get_key(sub, "enable") {
        match enable {
            Yaml::Null | Yaml::Boolean(false) => {}
            _ => {
                return Err(AppError::InvalidInput(format!(
                    "安全准入拦截：Tide07 极简模式不允许订阅启用 `{key}`"
                )));
            }
        }
    }
    Ok(())
}

fn has_non_empty_value(map: &yaml_rust2::yaml::Hash, key: &str) -> bool {
    match get_key(map, key) {
        None | Some(Yaml::Null) => false,
        Some(Yaml::Array(seq)) => !seq.is_empty(),
        Some(Yaml::Hash(m)) => !m.is_empty(),
        Some(Yaml::String(s)) => !s.trim().is_empty(),
        Some(_) => true,
    }
}

/// Atomically writes and fsyncs `bytes` to `target` without ever deleting
/// `target` before replacement succeeds (uses `MoveFileExW` on Windows).
pub fn write_bytes_atomic(target: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
    {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };

        let src: Vec<u16> = tmp
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let dst: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: Both `src` and `dst` are valid NUL-terminated UTF-16 paths.
        // On failure, `target` remains untouched and only `tmp` is removed.
        let ok = unsafe {
            MoveFileExW(
                src.as_ptr(),
                dst.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Io(err));
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        if let Err(err) = fs::rename(&tmp, target) {
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Io(err));
        }
        Ok(())
    }
}

pub fn candidate_path(staging_dir: &Path) -> PathBuf {
    staging_dir.join(CANDIDATE_FILE_NAME)
}

pub fn last_known_good_path(profiles_dir: &Path) -> PathBuf {
    profiles_dir.join(LAST_KNOWN_GOOD_FILE_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_http_and_https_urls_only() {
        assert!(validate_subscription_url("https://example.com/sub.yaml").is_ok());
        assert!(validate_subscription_url("file:///etc/passwd").is_err());
        assert!(validate_subscription_url("   ").is_err());
    }

    #[test]
    fn admits_clean_clash_yaml_and_blocks_unauthorized_features() {
        let clean = r#"
mixed-port: 7890
proxies:
  - name: Tokyo-01
    type: ss
    server: 1.2.3.4
    port: 443
    cipher: aes-128-gcm
    password: secret
proxy-groups:
  - name: Proxy
    type: select
    proxies: [Tokyo-01]
rules:
  - MATCH,Proxy
"#;
        admit_clash_yaml(clean).expect("clean profile must pass");

        for bad_snippet in [
            "tun:\n  enable: true",
            "tun:\n  enable: \"yes\"",
            "mitm:\n  enable: true",
            "listeners:\n  - name: bad\n    type: socks",
            "authentication:\n  - user:pass",
            "dns:\n  listen: 0.0.0.0:53",
            "socks-port: 7891",
            "port: 7890",
            "external-controller: 127.0.0.1:9090",
            "allow-lan: true",
            "bind-address: \"*\"",
        ] {
            let candidate = format!("{clean}\n{bad_snippet}\n");
            assert!(
                admit_clash_yaml(&candidate).is_err(),
                "expected rejection for snippet: {bad_snippet}"
            );
        }
    }

    #[test]
    fn write_bytes_atomic_replaces_existing_file_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("last_known_good.yaml");
        write_bytes_atomic(&path, b"first").unwrap();
        write_bytes_atomic(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
    }
}
