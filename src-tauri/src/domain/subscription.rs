use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use yaml_rust2::{Yaml, YamlEmitter, YamlLoader};

use crate::shell::error::{AppError, AppResult};

/// Maximum subscription payload accepted after HTTP transfer/decompression (16 MiB).
pub const MAX_SUBSCRIPTION_BYTES: usize = 16 * 1024 * 1024;
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
/// Identifies as Clash Meta so mainstream subscription APIs (V2Board/SSPanel/etc.)
/// return full Clash YAML instead of raw Base64 node lists.
const SUBSCRIPTION_USER_AGENT: &str = "clash.meta/1.19.33 Tide07/0.2.0";

pub const CANDIDATE_FILE_NAME: &str = "candidate.yaml";
pub const LAST_KNOWN_GOOD_FILE_NAME: &str = "last_known_good.yaml";

/// Parsed standard `subscription-userinfo` HTTP response header.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionUserInfo {
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub total: u64,
    /// Unix timestamp in seconds (`None` or `0` means no expiration).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expire: Option<u64>,
}

/// Result of downloading a Clash YAML subscription along with optional
/// provider metadata extracted from HTTP response headers.
#[derive(Debug, Clone)]
pub struct FetchedSubscription {
    pub bytes: Vec<u8>,
    pub user_info: Option<SubscriptionUserInfo>,
    pub suggested_name: Option<String>,
}

/// Parses `subscription-userinfo: upload=...; download=...; total=...; expire=...`.
pub fn parse_subscription_userinfo(header_value: &str) -> Option<SubscriptionUserInfo> {
    let mut upload: Option<u64> = None;
    let mut download: Option<u64> = None;
    let mut total: Option<u64> = None;
    let mut expire: Option<u64> = None;

    for part in header_value.split(';') {
        let Some((raw_k, raw_v)) = part.split_once('=') else {
            continue;
        };
        let key = raw_k.trim().to_ascii_lowercase();
        let val = raw_v.trim().parse::<u64>().ok();
        let Some(num) = val else {
            continue;
        };
        match key.as_str() {
            "upload" => upload = Some(num),
            "download" => download = Some(num),
            "total" => total = Some(num),
            "expire" if num > 0 => expire = Some(num),
            _ => {}
        }
    }

    if upload.is_none() && download.is_none() && total.is_none() && expire.is_none() {
        return None;
    }

    Some(SubscriptionUserInfo {
        upload: upload.unwrap_or(0),
        download: download.unwrap_or(0),
        total: total.unwrap_or(0),
        expire,
    })
}

/// Extracts a clean display name from `Content-Disposition` (`filename*` or `filename`).
pub fn parse_content_disposition_filename(header_value: &str) -> Option<String> {
    let mut plain_name: Option<String> = None;
    let mut utf8_name: Option<String> = None;

    for part in header_value.split(';') {
        let trimmed = part.trim();
        if let Some((raw_k, raw_v)) = trimmed.split_once('=') {
            let key = raw_k.trim().to_ascii_lowercase();
            let val = raw_v.trim().trim_matches('"');
            if key == "filename*" {
                let encoded = val.split_once("''").map(|(_, rest)| rest).unwrap_or(val);
                if let Some(decoded) = percent_decode_utf8(encoded) {
                    utf8_name = Some(decoded);
                }
            } else if key == "filename" && !val.is_empty() {
                plain_name = Some(val.to_string());
            }
        }
    }

    let raw = utf8_name.or(plain_name)?;
    let cleaned = raw
        .trim()
        .trim_end_matches(".yaml")
        .trim_end_matches(".yml")
        .trim_end_matches(".YAML")
        .trim_end_matches(".YML")
        .trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.chars().take(48).collect())
    }
}

fn percent_decode_utf8(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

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
pub async fn fetch_subscription(
    url: &str,
    fallback_mixed_port: Option<u16>,
) -> AppResult<FetchedSubscription> {
    let valid_url = validate_subscription_url(url)?;

    let direct_client = reqwest::Client::builder()
        .no_proxy()
        .timeout(FETCH_TIMEOUT)
        .user_agent(SUBSCRIPTION_USER_AGENT)
        .build()
        .map_err(|err| AppError::Internal(format!("初始化 HTTP 客户端失败: {err}")))?;

    match download_bounded(&direct_client, &valid_url).await {
        Ok(fetched) => Ok(fetched),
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
                .user_agent(SUBSCRIPTION_USER_AGENT)
                .build()
                .map_err(|err| AppError::Internal(format!("初始化代理 HTTP 客户端失败: {err}")))?;
            download_bounded(&proxy_client, &valid_url).await
        }
    }
}

async fn download_bounded(client: &reqwest::Client, url: &str) -> AppResult<FetchedSubscription> {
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

    let user_info = resp
        .headers()
        .get("subscription-userinfo")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_subscription_userinfo);

    let suggested_name = resp
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_disposition_filename);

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
    Ok(FetchedSubscription {
        bytes: out,
        user_info,
        suggested_name,
    })
}

/// Host-side admission check & normalizer enforcing Tide07's restrained
/// security boundary while remaining compatible with mainstream Clash
/// subscription APIs.
///
/// - Hard-rejects unauthorized server/extension declarations (`listeners`,
///   `tunnels`, `ss-config`, `vmess-config`, `tuic-server`, `authentication`,
///   `mitm.enable: true`, `mesh.tailscale.enable: true`).
/// - Automatically normalizes host-owned listener/control fields that standard
///   Clash subscription templates commonly include (`port`, `socks-port`,
///   `redir-port`, `tproxy-port` -> `0`; `allow-lan: false`;
///   `bind-address: "127.0.0.1"`; strips `external-controller*`, `external-ui*`,
///   `external-doh-server`, `dns.listen`, and disables `tun.enable`).
pub fn sanitize_and_admit_clash_yaml(raw_yaml: &str) -> AppResult<String> {
    let mut docs = YamlLoader::load_from_str(raw_yaml)
        .map_err(|err| AppError::InvalidInput(format!("订阅不是有效的 Clash YAML: {err}")))?;
    let Some(mut doc) = docs.drain(..).next() else {
        return Err(AppError::InvalidInput("Clash YAML 内容为空".to_string()));
    };

    let map = match &mut doc {
        Yaml::Hash(map) => map,
        _ => {
            return Err(AppError::InvalidInput(
                "Clash 配置顶层必须为 YAML 映射对象".to_string(),
            ));
        }
    };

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

    // Hard-reject unauthorized extensions / servers / auth.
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

    for forbidden_key in [
        "listeners",
        "tunnels",
        "ss-config",
        "vmess-config",
        "tuic-server",
        "authentication",
    ] {
        if has_non_empty_value(map, forbidden_key) {
            return Err(AppError::InvalidInput(format!(
                "安全准入拦截：Tide07 极简模式不允许订阅声明 `{forbidden_key}`"
            )));
        }
    }

    // Normalize host-owned top-level listener & controller keys instead of
    // rejecting standard subscription templates.
    for port_key in [
        "port",
        "socks-port",
        "redir-port",
        "tproxy-port",
        "mixed-port",
    ] {
        map.insert(Yaml::String(port_key.to_string()), Yaml::Integer(0));
    }
    map.insert(Yaml::String("allow-lan".to_string()), Yaml::Boolean(false));
    map.insert(
        Yaml::String("bind-address".to_string()),
        Yaml::String("127.0.0.1".to_string()),
    );

    for stripped_key in [
        "external-controller",
        "external-controller-tls",
        "external-controller-unix",
        "external-controller-pipe",
        "external-doh-server",
        "external-ui",
        "external-ui-url",
        "external-ui-name",
    ] {
        map.remove(&Yaml::String(stripped_key.to_string()));
    }

    // Ensure `tun` is disabled if present.
    if let Some(tun) = map.get_mut(&Yaml::String("tun".to_string())) {
        if let Yaml::Hash(tun_map) = tun {
            tun_map.insert(Yaml::String("enable".to_string()), Yaml::Boolean(false));
        } else if !tun.is_null() {
            return Err(AppError::InvalidInput(
                "安全准入拦截：`tun` 字段类型异常".to_string(),
            ));
        }
    }

    // Remove `dns.listen` so subscription cannot open an extra local DNS port.
    if let Some(Yaml::Hash(dns_map)) = map.get_mut(&Yaml::String("dns".to_string())) {
        dns_map.remove(&Yaml::String("listen".to_string()));
    }

    let mut normalized = String::new();
    let mut emitter = YamlEmitter::new(&mut normalized);
    emitter
        .dump(&doc)
        .map_err(|err| AppError::Internal(format!("规范化 Clash YAML 失败: {err}")))?;
    Ok(normalized)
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
    fn sanitizes_standard_provider_template_and_blocks_unauthorized_features() {
        let provider_yaml = r#"
port: 7890
socks-port: 7891
redir-port: 7892
mixed-port: 7893
external-controller: '127.0.0.1:9090'
allow-lan: true
bind-address: '*'
tun:
  enable: true
dns:
  enable: true
  listen: 0.0.0.0:53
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
        let normalized = sanitize_and_admit_clash_yaml(provider_yaml)
            .expect("standard template should normalize");
        let parsed = &YamlLoader::load_from_str(&normalized).unwrap()[0];
        let map = parsed.as_hash().unwrap();
        assert_eq!(get_key(map, "port"), Some(&Yaml::Integer(0)));
        assert_eq!(get_key(map, "socks-port"), Some(&Yaml::Integer(0)));
        assert_eq!(get_key(map, "redir-port"), Some(&Yaml::Integer(0)));
        assert_eq!(get_key(map, "tproxy-port"), Some(&Yaml::Integer(0)));
        assert_eq!(get_key(map, "mixed-port"), Some(&Yaml::Integer(0)));
        assert_eq!(get_key(map, "allow-lan"), Some(&Yaml::Boolean(false)));
        assert_eq!(
            get_key(map, "bind-address"),
            Some(&Yaml::String("127.0.0.1".into()))
        );
        assert!(get_key(map, "external-controller").is_none());
        assert_eq!(
            get_key(get_key(map, "tun").unwrap().as_hash().unwrap(), "enable"),
            Some(&Yaml::Boolean(false))
        );
        assert!(get_key(get_key(map, "dns").unwrap().as_hash().unwrap(), "listen").is_none());

        for bad_snippet in [
            "mitm:\n  enable: true",
            "mitm:\n  enable: \"yes\"",
            "listeners:\n  - name: bad\n    type: socks",
            "authentication:\n  - user:pass",
            "mesh:\n  tailscale:\n    enable: true",
        ] {
            let candidate = format!("{provider_yaml}\n{bad_snippet}\n");
            assert!(
                sanitize_and_admit_clash_yaml(&candidate).is_err(),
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

    #[test]
    fn parses_subscription_userinfo_and_content_disposition_leniently() {
        let parsed = parse_subscription_userinfo(
            "upload=1024; download=2048; total=107374182400; expire=1790000000",
        )
        .expect("userinfo");
        assert_eq!(parsed.upload, 1024);
        assert_eq!(parsed.download, 2048);
        assert_eq!(parsed.total, 107_374_182_400);
        assert_eq!(parsed.expire, Some(1_790_000_000));

        let no_expire = parse_subscription_userinfo("upload=0; download=512; total=1024; expire=0")
            .expect("zero expire means unlimited");
        assert_eq!(no_expire.expire, None);
        assert!(parse_subscription_userinfo("garbage").is_none());

        assert_eq!(
            parse_content_disposition_filename(
                "attachment; filename*=UTF-8''%E6%B5%8B%E8%AF%95%E6%9C%BA%E5%9C%BA.yaml"
            )
            .as_deref(),
            Some("测试机场")
        );
        assert_eq!(
            parse_content_disposition_filename("attachment; filename=\"MyProvider.yml\"")
                .as_deref(),
            Some("MyProvider")
        );
    }
}
