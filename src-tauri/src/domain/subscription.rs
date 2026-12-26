use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use yaml_rust2::{Yaml, YamlEmitter, YamlLoader};

use crate::shell::error::{AppError, AppResult};

/// Maximum subscription payload accepted after HTTP transfer/decompression (16 MiB).
pub const MAX_SUBSCRIPTION_BYTES: usize = 16 * 1024 * 1024;
/// Single HTTP attempt timeout (keeps total retry budget bounded within 30s).
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(8);
/// Overall wall-clock budget for all UA/proxy fallback attempts.
const TOTAL_FETCH_BUDGET: Duration = Duration::from_secs(30);
/// Maximum total attempts across direct and proxy paths.
const MAX_TOTAL_ATTEMPTS: usize = 6;
/// Identifies as Clash Meta first so mainstream subscription APIs return full Clash YAML,
/// then falls back to other widely accepted Clash client UAs on HTTP 403/406.
const SUBSCRIPTION_USER_AGENTS: &[&str] = &[
    concat!("clash.meta/1.19.33 Tide07/", env!("CARGO_PKG_VERSION")),
    "clash-verge/v2.2.3",
    "ClashforWindows/0.20.39",
    "mihomo/1.19.1",
];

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FetchFailureKind {
    /// HTTP 403/406: retry with next UA, and if 403 persists, allow proxy fallback.
    UaBlocked { status: u16 },
    /// Connection error / timeout / 5xx: prefer switching to proxy path.
    NetworkOrServer,
    /// HTTP 401/404/410, 429, TLS error, size limit, empty payload: stop immediately.
    Terminal,
}

fn retry_seconds(raw: &str) -> Option<u64> {
    let digits = raw.trim();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

struct FetchAttemptError {
    kind: FetchFailureKind,
    error: AppError,
}

fn build_safe_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("重定向次数过多");
        }
        // Reject HTTPS -> HTTP downgrade redirects to protect subscription tokens in transit.
        if let Some(prev) = attempt.previous().last() {
            if prev.scheme() == "https" && attempt.url().scheme() == "http" {
                return attempt.error("安全策略拦截：禁止 HTTPS 降级重定向至 HTTP");
            }
        }
        match attempt.url().scheme() {
            "http" | "https" => attempt.follow(),
            _ => attempt.error("不支持的重定向协议"),
        }
    })
}

fn build_http_client(
    proxy_port: Option<u16>,
    user_agent: &str,
    timeout: Duration,
) -> AppResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .referer(false)
        .redirect(build_safe_redirect_policy())
        .timeout(timeout)
        .user_agent(user_agent);
    if let Some(port) = proxy_port {
        let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}"))
            .map_err(|err| AppError::Internal(format!("构造本地代理失败: {err}")))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|err| AppError::Internal(format!("初始化 HTTP 客户端失败: {err}")))
}

/// Downloads a Clash YAML subscription with structured error classification,
/// UA fallback ladder (on 403/406), bounded total budget (30s / 6 attempts),
/// and optional local mixed-port fallback (reserving budget for the proxy path).
pub async fn fetch_subscription(
    url: &str,
    fallback_mixed_port: Option<u16>,
    cancel: Option<&CancellationToken>,
) -> AppResult<FetchedSubscription> {
    let valid_url = validate_subscription_url(url)?;
    let deadline = Instant::now() + TOTAL_FETCH_BUDGET;
    let mut total_attempts = 0usize;
    let direct_cap = if fallback_mixed_port.is_some() {
        3
    } else {
        MAX_TOTAL_ATTEMPTS
    };

    let mut last_err: Option<AppError> = None;
    let mut try_proxy = false;
    let mut next_ua_idx = 0usize;

    // Phase 1: Direct attempts (capped to reserve budget for proxy fallback if available).
    for (ua_idx, ua) in SUBSCRIPTION_USER_AGENTS.iter().enumerate() {
        if total_attempts >= direct_cap || Instant::now() >= deadline {
            if fallback_mixed_port.is_some() {
                try_proxy = true;
            }
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        let timeout = remaining.min(ATTEMPT_TIMEOUT);
        let client = build_http_client(None, ua, timeout)?;
        total_attempts += 1;

        match download_bounded_cancellable(&client, &valid_url, cancel).await {
            Ok(fetched) => return Ok(fetched),
            Err(attempt_err) => match attempt_err.kind {
                FetchFailureKind::Terminal => return Err(attempt_err.error),
                FetchFailureKind::NetworkOrServer => {
                    last_err = Some(attempt_err.error);
                    if fallback_mixed_port.is_some() {
                        try_proxy = true;
                    }
                    break;
                }
                FetchFailureKind::UaBlocked { status } => {
                    tracing::warn!(
                        status,
                        ua_index = ua_idx,
                        "direct subscription fetch blocked by status; trying fallback"
                    );
                    last_err = Some(attempt_err.error);
                    next_ua_idx = (ua_idx + 1) % SUBSCRIPTION_USER_AGENTS.len();
                    if status == 403 && fallback_mixed_port.is_some() {
                        try_proxy = true;
                    }
                }
            },
        }
    }

    // Phase 2: Proxy fallback path (when direct failed with network/timeout/403 and proxy is running).
    // Start from `next_ua_idx` so the 4th UA (`mihomo/...`) is always reachable within the 6-attempt budget.
    if try_proxy {
        if let Some(port) = fallback_mixed_port {
            for offset in 0..SUBSCRIPTION_USER_AGENTS.len() {
                if total_attempts >= MAX_TOTAL_ATTEMPTS || Instant::now() >= deadline {
                    break;
                }
                let ua_idx = (next_ua_idx + offset) % SUBSCRIPTION_USER_AGENTS.len();
                let ua = SUBSCRIPTION_USER_AGENTS[ua_idx];
                let remaining = deadline.saturating_duration_since(Instant::now());
                let timeout = remaining.min(ATTEMPT_TIMEOUT);
                let client = build_http_client(Some(port), ua, timeout)?;
                total_attempts += 1;

                match download_bounded_cancellable(&client, &valid_url, cancel).await {
                    Ok(fetched) => return Ok(fetched),
                    Err(attempt_err) => match attempt_err.kind {
                        FetchFailureKind::Terminal => return Err(attempt_err.error),
                        FetchFailureKind::NetworkOrServer => {
                            last_err = Some(attempt_err.error);
                            break;
                        }
                        FetchFailureKind::UaBlocked { status } => {
                            tracing::warn!(
                                status,
                                ua_index = ua_idx,
                                port,
                                "proxied subscription fetch blocked by status; trying next UA"
                            );
                            last_err = Some(attempt_err.error);
                        }
                    },
                }
            }
        }
    }

    Err(last_err
        .unwrap_or_else(|| AppError::Portable("拉取订阅超时或超过最大重试次数".to_string())))
}

async fn download_bounded_cancellable(
    client: &reqwest::Client,
    url: &str,
    cancel: Option<&CancellationToken>,
) -> Result<FetchedSubscription, FetchAttemptError> {
    if let Some(tok) = cancel {
        if tok.is_cancelled() {
            return Err(FetchAttemptError {
                kind: FetchFailureKind::Terminal,
                error: AppError::Conflict("订阅拉取已取消".to_string()),
            });
        }
        tokio::select! {
            biased;
            () = tok.cancelled() => Err(FetchAttemptError {
                kind: FetchFailureKind::Terminal,
                error: AppError::Conflict("订阅拉取已取消".to_string()),
            }),
            res = download_bounded(client, url) => res,
        }
    } else {
        download_bounded(client, url).await
    }
}

async fn download_bounded(
    client: &reqwest::Client,
    url: &str,
) -> Result<FetchedSubscription, FetchAttemptError> {
    // Strip URL from reqwest errors so subscription tokens never leak into logs/UI.
    let resp = client.get(url).send().await.map_err(|err| {
        let sanitized = err.without_url();
        let mut is_tls_or_redirect = sanitized.is_redirect();
        let mut cursor: Option<&(dyn std::error::Error + 'static)> = Some(&sanitized);
        while let Some(src) = cursor {
            let lower = src.to_string().to_ascii_lowercase();
            if lower.contains("certificate")
                || lower.contains("tls")
                || lower.contains("降级重定向")
                || lower.contains("重定向次数过多")
                || lower.contains("不支持的重定向协议")
            {
                is_tls_or_redirect = true;
                break;
            }
            cursor = src.source();
        }
        FetchAttemptError {
            kind: if is_tls_or_redirect {
                FetchFailureKind::Terminal
            } else {
                FetchFailureKind::NetworkOrServer
            },
            error: AppError::Portable(format!("拉取订阅失败: {sanitized}")),
        }
    })?;

    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        let kind = match code {
            403 | 406 => FetchFailureKind::UaBlocked { status: code },
            401 | 404 | 410 => FetchFailureKind::Terminal,
            429 => {
                let retry_hint = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(retry_seconds)
                    .map(|v| format!("（建议等待 {v} 秒后重试）"))
                    .unwrap_or_default();
                return Err(FetchAttemptError {
                    kind: FetchFailureKind::Terminal,
                    error: AppError::Portable(format!("订阅服务器限流: HTTP 429{retry_hint}")),
                });
            }
            500..=599 => FetchFailureKind::NetworkOrServer,
            _ => FetchFailureKind::Terminal,
        };
        return Err(FetchAttemptError {
            kind,
            error: AppError::Portable(format!("订阅服务器返回异常状态码: HTTP {code}")),
        });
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
            FetchAttemptError {
                kind: FetchFailureKind::NetworkOrServer,
                error: AppError::Portable(format!("读取订阅响应流失败: {sanitized}")),
            }
        })?;
        if out.len().saturating_add(chunk.len()) > MAX_SUBSCRIPTION_BYTES {
            return Err(FetchAttemptError {
                kind: FetchFailureKind::Terminal,
                error: AppError::InvalidInput(format!(
                    "订阅体积超过最大限制（{} MiB）",
                    MAX_SUBSCRIPTION_BYTES / (1024 * 1024)
                )),
            });
        }
        out.extend_from_slice(&chunk);
    }

    if out.is_empty() {
        return Err(FetchAttemptError {
            kind: FetchFailureKind::Terminal,
            error: AppError::InvalidInput("订阅返回内容为空".to_string()),
        });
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
    #[test]
    fn retry_hint_only_accepts_decimal_seconds() {
        assert_eq!(retry_seconds(" 0042 "), Some(42));
        for invalid in [
            "",
            "+42",
            "-1",
            "1.5",
            "18446744073709551616",
            "10\r\nsecret",
            "Mon, 01 Jan",
        ] {
            assert_eq!(retry_seconds(invalid), None);
        }
        assert!(SUBSCRIPTION_USER_AGENTS[0].ends_with(env!("CARGO_PKG_VERSION")));
    }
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

    #[tokio::test]
    async fn fetch_subscription_retries_ua_on_403_and_stops_immediately_on_401() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        // 1) Server rejects first UA with 403 and accepts second UA with 200.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = hits.clone();
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let n = sock.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                let attempt = hits_clone.fetch_add(1, Ordering::SeqCst);
                let resp = if attempt == 0 || req.contains("Tide07/") {
                    "HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nforbidden"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 12\r\nConnection: close\r\n\r\nproxies: []\n"
                };
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let fetched = fetch_subscription(&format!("http://{addr}/sub"), None, None)
            .await
            .expect("should succeed after UA fallback");
        assert_eq!(fetched.bytes, b"proxies: []\n");
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        server.await.unwrap();

        // 2) Server returns 401: must terminate immediately on first attempt without retrying.
        let listener_401 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_401 = listener_401.local_addr().unwrap();
        let hits_401 = Arc::new(AtomicUsize::new(0));
        let hits_401_clone = hits_401.clone();
        let server_401 = tokio::spawn(async move {
            let (mut sock, _) = listener_401.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            hits_401_clone.fetch_add(1, Ordering::SeqCst);
            let _ = sock
                .write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
        });

        let err = fetch_subscription(&format!("http://{addr_401}/sub"), None, None)
            .await
            .expect_err("401 should fail");
        assert!(err.to_string().contains("401"));
        assert_eq!(hits_401.load(Ordering::SeqCst), 1);
        server_401.await.unwrap();

        // 3) Pre-cancelled token terminates immediately.
        let tok = CancellationToken::new();
        tok.cancel();
        let cancel_err = fetch_subscription(&format!("http://{addr_401}/sub"), None, Some(&tok))
            .await
            .expect_err("cancelled");
        assert!(cancel_err.to_string().contains("已取消"));
    }
}
