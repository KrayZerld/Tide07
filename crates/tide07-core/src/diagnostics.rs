use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;

use crate::error::{AppError, AppResult};

const IP_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const SERVICE_ITEM_TIMEOUT: Duration = Duration::from_secs(6);
const SERVICE_BATCH_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_SNIFF_BYTES: usize = 64 * 1024;
const COOLDOWN_DURATION: Duration = Duration::from_secs(600);

static SOURCE_COOLDOWNS: OnceLock<Mutex<HashMap<&'static str, Instant>>> = OnceLock::new();

fn cooldown_map() -> &'static Mutex<HashMap<&'static str, Instant>> {
    SOURCE_COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_source_cooling_down(name: &'static str) -> bool {
    let guard = cooldown_map().lock().unwrap_or_else(|e| e.into_inner());
    guard.get(name).is_some_and(|until| Instant::now() < *until)
}

fn mark_source_cooldown(name: &'static str) {
    let mut guard = cooldown_map().lock().unwrap_or_else(|e| e.into_inner());
    guard.insert(name, Instant::now() + COOLDOWN_DURATION);
}

fn now_unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeIdentity {
    pub session_epoch: u64,
    pub route_generation: u64,
    pub run_id: u64,
    pub via_proxy: bool,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IpPurityLevel {
    Clean,
    Good,
    Normal,
    Risky,
    Insufficient,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IpNetworkType {
    Residential,
    Datacenter,
    Vpn,
    Proxy,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitIpReport {
    pub identity: ProbeIdentity,
    pub ip: String,
    pub country_code: Option<String>,
    pub location: Option<String>,
    pub asn_org: Option<String>,
    pub ip_type: IpNetworkType,
    pub purity_level: IpPurityLevel,
    pub source: String,
    pub checked_at_ms: u64,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ServiceReachStatus {
    Available,
    Restricted,
    Unreachable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceProbeItem {
    pub id: &'static str,
    pub name: &'static str,
    pub status: ServiceReachStatus,
    pub latency_ms: Option<u64>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConnectivityReport {
    pub identity: ProbeIdentity,
    pub items: Vec<ServiceProbeItem>,
    pub checked_at_ms: u64,
}

/// Builds a fresh, isolated HTTP client:
/// - When `mixed_port` is `Some(port)`: clears env/system proxy first and routes
///   strictly through Tide07's `127.0.0.1:<port>`.
/// - When `mixed_port` is `None`: strictly direct (`no_proxy()`), ignoring any
///   system/env proxy so the machine's true ISP egress is probed.
fn build_probe_client(mixed_port: Option<u16>, timeout: Duration) -> AppResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36");
    if let Some(port) = mixed_port {
        let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}"))
            .map_err(|err| AppError::Internal(format!("构造诊断代理失败: {err}")))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|err| AppError::Internal(format!("初始化诊断 HTTP 客户端失败: {err}")))
}

#[derive(Default)]
struct RawIpEvidence {
    ip: Option<String>,
    country_code: Option<String>,
    location: Option<String>,
    asn_org: Option<String>,
    is_datacenter: Option<bool>,
    is_vpn: Option<bool>,
    is_proxy: Option<bool>,
    is_abuser: Option<bool>,
    is_tor: Option<bool>,
    source: &'static str,
}

fn classify_ip_evidence(ev: &RawIpEvidence) -> (IpNetworkType, IpPurityLevel) {
    if ev.is_abuser == Some(true) || ev.is_tor == Some(true) {
        let ty = if ev.is_vpn == Some(true) {
            IpNetworkType::Vpn
        } else if ev.is_proxy == Some(true) {
            IpNetworkType::Proxy
        } else if ev.is_datacenter == Some(true) {
            IpNetworkType::Datacenter
        } else {
            IpNetworkType::Unknown
        };
        return (ty, IpPurityLevel::Risky);
    }

    if ev.is_vpn == Some(true) {
        return (IpNetworkType::Vpn, IpPurityLevel::Normal);
    }
    if ev.is_proxy == Some(true) {
        return (IpNetworkType::Proxy, IpPurityLevel::Normal);
    }
    if ev.source == "ip-api.com" {
        let ty = if ev.is_datacenter == Some(true) {
            IpNetworkType::Datacenter
        } else {
            IpNetworkType::Unknown
        };
        return (ty, IpPurityLevel::Insufficient);
    }
    if ev.is_datacenter == Some(true) {
        // Datacenter / hosting IPs are normal for VPS/proxies; do not falsely mark as Risky.
        return (IpNetworkType::Datacenter, IpPurityLevel::Good);
    }

    // Classify as Residential / Clean only when full negative security evidence is present
    // (datacenter, proxy, vpn, abuser, tor all explicitly false).
    if ev.is_datacenter == Some(false)
        && ev.is_proxy == Some(false)
        && ev.is_vpn == Some(false)
        && ev.is_abuser == Some(false)
        && ev.is_tor == Some(false)
    {
        return (IpNetworkType::Residential, IpPurityLevel::Clean);
    }

    if ev.is_datacenter == Some(false)
        && ev.is_proxy != Some(true)
        && ev.is_vpn != Some(true)
        && (ev.is_proxy == Some(false) || ev.is_vpn == Some(false))
    {
        return (IpNetworkType::Residential, IpPurityLevel::Good);
    }

    (IpNetworkType::Unknown, IpPurityLevel::Insufficient)
}

fn non_empty_str(val: Option<&Value>) -> Option<String> {
    val.and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Shared by provider parsers and the Android generic JSON fallback.
pub fn exit_ip_response_failed(val: &Value) -> bool {
    val.get("success").is_some_and(|v| v != true)
        || val
            .get("status")
            .is_some_and(|v| v != "success" && v != "ok" && v != 200)
        || val
            .get("error")
            .is_some_and(|v| !v.is_null() && v != false && v != "")
}

fn provider_ip(val: &Value, key: &str) -> Option<String> {
    if exit_ip_response_failed(val) {
        return None;
    }
    Some(
        val.get(key)?
            .as_str()?
            .trim()
            .parse::<std::net::IpAddr>()
            .ok()?
            .to_string(),
    )
}

fn parse_ipapi_is(val: &Value) -> Option<RawIpEvidence> {
    if !val["location"].is_object()
        && !val["asn"].is_object()
        && !["is_datacenter", "is_proxy", "is_vpn", "is_abuser", "is_tor"]
            .iter()
            .any(|key| val[*key].is_boolean())
    {
        return None;
    }
    let ip = provider_ip(val, "ip")?;
    let loc = val.get("location");
    let country_code = non_empty_str(loc.and_then(|l| l.get("country_code")));
    let country = non_empty_str(loc.and_then(|l| l.get("country")));
    let city = non_empty_str(loc.and_then(|l| l.get("city")));
    let location = match (country, city) {
        (Some(c), Some(ct)) if !ct.eq_ignore_ascii_case(&c) => Some(format!("{c} · {ct}")),
        (Some(c), _) => Some(c),
        (None, Some(ct)) => Some(ct),
        (None, None) => None,
    };
    let asn_org = non_empty_str(val.get("asn").and_then(|a| a.get("org")))
        .or_else(|| non_empty_str(val.get("company").and_then(|c| c.get("name"))));

    // Never coerce missing fields to `false`; only read explicit booleans.
    Some(RawIpEvidence {
        ip: Some(ip),
        country_code,
        location,
        asn_org,
        is_datacenter: val.get("is_datacenter").and_then(|v| v.as_bool()),
        is_vpn: val.get("is_vpn").and_then(|v| v.as_bool()),
        is_proxy: val.get("is_proxy").and_then(|v| v.as_bool()),
        is_abuser: val.get("is_abuser").and_then(|v| v.as_bool()),
        is_tor: val.get("is_tor").and_then(|v| v.as_bool()),
        source: "ipapi.is",
    })
}

fn parse_ip_api_com(val: &Value) -> Option<RawIpEvidence> {
    if val.get("status").and_then(|v| v.as_str()) != Some("success") {
        return None;
    }
    let ip = provider_ip(val, "query")?;
    let country_code = non_empty_str(val.get("countryCode"));
    let country = non_empty_str(val.get("country"));
    let city = non_empty_str(val.get("city"));
    let location = match (country, city) {
        (Some(c), Some(ct)) if !ct.eq_ignore_ascii_case(&c) => Some(format!("{c} · {ct}")),
        (Some(c), _) => Some(c),
        (None, Some(ct)) => Some(ct),
        (None, None) => None,
    };
    let asn_org = non_empty_str(val.get("isp")).or_else(|| non_empty_str(val.get("as")));

    Some(RawIpEvidence {
        ip: Some(ip),
        country_code,
        location,
        asn_org,
        is_datacenter: val.get("hosting").and_then(|v| v.as_bool()),
        is_vpn: None,
        is_proxy: val.get("proxy").and_then(|v| v.as_bool()),
        is_abuser: None,
        is_tor: None,
        source: "ip-api.com",
    })
}

fn parse_ipwho_is(val: &Value) -> Option<RawIpEvidence> {
    if !val["connection"].is_object()
        && !(val["success"] == true
            && (val["country_code"].is_string() || val["country"].is_string()))
    {
        return None;
    }
    let ip = provider_ip(val, "ip")?;
    let country_code = non_empty_str(val.get("country_code"));
    let country = non_empty_str(val.get("country"));
    let city = non_empty_str(val.get("city"));
    let location = match (country, city) {
        (Some(c), Some(ct)) if !ct.eq_ignore_ascii_case(&c) => Some(format!("{c} · {ct}")),
        (Some(c), _) => Some(c),
        (None, Some(ct)) => Some(ct),
        (None, None) => None,
    };
    let conn = val.get("connection");
    let asn_org = non_empty_str(conn.and_then(|c| c.get("isp")))
        .or_else(|| non_empty_str(conn.and_then(|c| c.get("org"))));

    Some(RawIpEvidence {
        ip: Some(ip),
        country_code,
        location,
        asn_org,
        is_datacenter: None,
        is_vpn: None,
        is_proxy: None,
        is_abuser: None,
        is_tor: None,
        source: "ipwho.is",
    })
}

async fn query_json_source(
    client: &reqwest::Client,
    name: &'static str,
    url: &str,
) -> Option<Value> {
    if is_source_cooling_down(name) {
        return None;
    }
    let resp = client.get(url).send().await.ok()?;
    let code = resp.status().as_u16();
    if code == 429 {
        mark_source_cooldown(name);
        return None;
    }
    if !resp.status().is_success() {
        return None;
    }
    let body = read_bounded_bytes(resp, MAX_SNIFF_BYTES).await.ok()?;
    serde_json::from_slice::<Value>(&body).ok()
}

async fn query_ip_api(client: &reqwest::Client) -> Option<RawIpEvidence> {
    let data = query_json_source(
        client,
        "ip-api.com",
        "http://ip-api.com/json/?fields=status,country,countryCode,city,isp,as,query,proxy,hosting",
    )
    .await?;
    parse_ip_api_com(&data)
}

/// Probes current exit IP, geolocation/ASN, and evidence-backed purity tier
/// through Tide07's `mixed_port` when running, or strictly direct (`no_proxy`)
/// when system proxy is off.
pub async fn probe_exit_ip(
    mixed_port: Option<u16>,
    identity: ProbeIdentity,
) -> AppResult<ExitIpReport> {
    let client = build_probe_client(mixed_port, IP_PROBE_TIMEOUT)?;

    for (name, url, parse) in [
        (
            "ipapi.is",
            "https://api.ipapi.is/",
            parse_ipapi_is as fn(&Value) -> Option<RawIpEvidence>,
        ),
        ("ipwho.is", "https://ipwho.is/", parse_ipwho_is),
    ] {
        if let Some(ev) = query_json_source(&client, name, url)
            .await
            .as_ref()
            .and_then(parse)
        {
            return Ok(finalize_ip_report(ev, identity));
        }
    }
    if let Some(ev) = query_ip_api(&client).await {
        return Ok(finalize_ip_report(ev, identity));
    }
    Err(AppError::Portable(
        "出口 IP 探测失败（所有公共查询源均不可达或限流）".to_string(),
    ))
}

/// Parses a raw JSON payload returned by a known IP geolocation/evidence provider
/// (`ipapi.is`, `ip-api.com`, `ipwho.is`) and produces a classified `ExitIpReport`.
pub fn parse_exit_ip_json(val: &Value, identity: ProbeIdentity) -> Option<ExitIpReport> {
    let ev = if val.get("query").is_some() {
        parse_ip_api_com(val)
    } else if val.get("success").is_some() || val["connection"].is_object() {
        parse_ipwho_is(val)
    } else {
        parse_ipapi_is(val)
    }?;
    Some(finalize_ip_report(ev, identity))
}

fn finalize_ip_report(ev: RawIpEvidence, identity: ProbeIdentity) -> ExitIpReport {
    let (ip_type, purity_level) = classify_ip_evidence(&ev);
    ExitIpReport {
        identity,
        ip: ev.ip.unwrap_or_else(|| "未知".to_string()),
        country_code: ev.country_code,
        location: ev.location,
        asn_org: ev.asn_org,
        ip_type,
        purity_level,
        source: ev.source.to_string(),
        checked_at_ms: now_unix_millis(),
    }
}

async fn read_bounded_bytes(resp: reqwest::Response, max_bytes: usize) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| AppError::Portable(err.without_url().to_string()))?;
        let remaining = max_bytes.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        out.extend_from_slice(&chunk[..take]);
        if out.len() >= max_bytes {
            break;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServicePresetMeta {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub published_at: Option<String>,
}

#[derive(Clone, Copy)]
struct ServiceTarget {
    id: &'static str,
    name: &'static str,
    url: &'static str,
}

pub const DEFAULT_SERVICE_IDS: &[&str] = &["google", "github", "gemini", "chatgpt", "muse"];
pub const MIN_SERVICE_SELECTION: usize = 1;
pub const MAX_SERVICE_SELECTION: usize = 8;

const SERVICE_TARGETS: &[ServiceTarget] = &[
    ServiceTarget {
        id: "google",
        name: "Google",
        url: "https://www.google.com/generate_204",
    },
    ServiceTarget {
        id: "github",
        name: "GitHub",
        url: "https://api.github.com/",
    },
    ServiceTarget {
        id: "gemini",
        name: "Gemini",
        url: "https://gemini.google.com/app",
    },
    ServiceTarget {
        id: "chatgpt",
        name: "ChatGPT",
        url: "https://chatgpt.com/",
    },
    ServiceTarget {
        id: "muse",
        name: "Muse",
        url: "https://muse.ai/",
    },
    ServiceTarget {
        id: "claude",
        name: "Claude",
        url: "https://claude.ai/",
    },
    ServiceTarget {
        id: "youtube",
        name: "YouTube",
        url: "https://www.youtube.com/generate_204",
    },
    ServiceTarget {
        id: "x",
        name: "X",
        url: "https://x.com/",
    },
    ServiceTarget {
        id: "steam",
        name: "Steam",
        url: "https://store.steampowered.com/",
    },
    ServiceTarget {
        id: "telegram",
        name: "Telegram",
        url: "https://telegram.org/",
    },
];

pub fn all_service_presets() -> Vec<ServicePresetMeta> {
    SERVICE_TARGETS
        .iter()
        .map(|t| ServicePresetMeta {
            id: t.id.to_string(),
            name: t.name.to_string(),
        })
        .collect()
}

/// Validates and deduplicates user-selected service preset IDs against the fixed
/// built-in allowlist (1..=8 items), falling back to the default 5 when unset/empty.
pub fn sanitize_service_ids(raw: Option<&[String]>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(items) = raw {
        for item in items {
            let id = item.trim().to_ascii_lowercase();
            if SERVICE_TARGETS.iter().any(|t| t.id == id) && !out.contains(&id) {
                out.push(id);
                if out.len() >= MAX_SERVICE_SELECTION {
                    break;
                }
            }
        }
    }
    if out.len() < MIN_SERVICE_SELECTION {
        return DEFAULT_SERVICE_IDS.iter().map(|s| s.to_string()).collect();
    }
    out
}

fn classify_service_response(
    id: &str,
    status: u16,
    cf_mitigated: bool,
    location_header: Option<&str>,
    body_text: &str,
) -> (ServiceReachStatus, Option<String>) {
    if cf_mitigated {
        return (
            ServiceReachStatus::Restricted,
            Some("Cloudflare 验证拦截".to_string()),
        );
    }

    if matches!(status, 401 | 403 | 429 | 451) {
        return (
            ServiceReachStatus::Restricted,
            Some(format!("HTTP {status}")),
        );
    }

    if status >= 500 {
        return (
            ServiceReachStatus::Unreachable,
            Some(format!("HTTP {status}")),
        );
    }

    let lower = body_text.to_ascii_lowercase();
    let looks_like_challenge = lower.contains("just a moment...")
        || lower.contains("cf-browser-verification")
        || lower.contains("attention required! | cloudflare")
        || lower.contains("not available in your country")
        || lower.contains("isn't supported in your country")
        || lower.contains("unsupported_country");
    if looks_like_challenge {
        return (
            ServiceReachStatus::Restricted,
            Some("区域受限或人机验证".to_string()),
        );
    }

    match id {
        "google" => {
            if status == 204 {
                (ServiceReachStatus::Available, None)
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "github" => {
            if status == 200 && body_text.contains("current_user_url") {
                (ServiceReachStatus::Available, None)
            } else if status == 200 {
                (
                    ServiceReachStatus::Restricted,
                    Some("响应内容异常".to_string()),
                )
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "gemini" => {
            if status == 200 && (lower.contains("gemini") || lower.contains("google")) {
                (ServiceReachStatus::Available, None)
            } else if (300..400).contains(&status) {
                let loc = location_header.unwrap_or_default().to_ascii_lowercase();
                if loc.contains("accounts.google.com") || loc.contains("gemini.google.com") {
                    (ServiceReachStatus::Available, None)
                } else {
                    (
                        ServiceReachStatus::Restricted,
                        Some("区域重定向".to_string()),
                    )
                }
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "chatgpt" => {
            if status == 200 && (lower.contains("chatgpt") || lower.contains("openai")) {
                (ServiceReachStatus::Available, None)
            } else if (300..400).contains(&status) {
                let loc = location_header.unwrap_or_default().to_ascii_lowercase();
                if loc.contains("chatgpt.com") || loc.contains("auth.openai.com") {
                    (ServiceReachStatus::Available, None)
                } else {
                    (
                        ServiceReachStatus::Restricted,
                        Some(format!("HTTP {status}")),
                    )
                }
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "muse" => {
            if status == 200 && lower.contains("muse") {
                (ServiceReachStatus::Available, None)
            } else if (300..400).contains(&status) {
                let loc = location_header.unwrap_or_default().to_ascii_lowercase();
                if loc.contains("muse.ai") {
                    (ServiceReachStatus::Available, None)
                } else {
                    (
                        ServiceReachStatus::Restricted,
                        Some(format!("HTTP {status}")),
                    )
                }
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "claude" => {
            if status == 200 && (lower.contains("claude") || lower.contains("anthropic")) {
                (ServiceReachStatus::Available, None)
            } else if (300..400).contains(&status) {
                let loc = location_header.unwrap_or_default().to_ascii_lowercase();
                if loc.contains("claude.ai") || loc.contains("anthropic.com") {
                    (ServiceReachStatus::Available, None)
                } else {
                    (
                        ServiceReachStatus::Restricted,
                        Some(format!("HTTP {status}")),
                    )
                }
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "youtube" => {
            if status == 204 || status == 200 {
                (ServiceReachStatus::Available, None)
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "x" => {
            if (200..400).contains(&status) {
                (ServiceReachStatus::Available, None)
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "steam" => {
            if status == 200 && (lower.contains("steam") || lower.contains("valve")) {
                (ServiceReachStatus::Available, None)
            } else if (300..400).contains(&status) {
                let loc = location_header.unwrap_or_default().to_ascii_lowercase();
                if loc.contains("steampowered.com") {
                    (ServiceReachStatus::Available, None)
                } else {
                    (
                        ServiceReachStatus::Restricted,
                        Some(format!("HTTP {status}")),
                    )
                }
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        "telegram" => {
            if status == 200 && lower.contains("telegram") {
                (ServiceReachStatus::Available, None)
            } else if (300..400).contains(&status) {
                let loc = location_header.unwrap_or_default().to_ascii_lowercase();
                if loc.contains("telegram.org") {
                    (ServiceReachStatus::Available, None)
                } else {
                    (
                        ServiceReachStatus::Restricted,
                        Some(format!("HTTP {status}")),
                    )
                }
            } else {
                (
                    ServiceReachStatus::Restricted,
                    Some(format!("HTTP {status}")),
                )
            }
        }
        _ => (ServiceReachStatus::Unreachable, None),
    }
}

async fn probe_single_service(client: reqwest::Client, target: ServiceTarget) -> ServiceProbeItem {
    let start = Instant::now();
    let resp = match client.get(target.url).send().await {
        Ok(r) => r,
        Err(_) => {
            return ServiceProbeItem {
                id: target.id,
                name: target.name,
                status: ServiceReachStatus::Unreachable,
                latency_ms: None,
                detail: Some("连接超时或不可达".to_string()),
            };
        }
    };
    let ttfb_ms = start.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    let cf_mitigated = resp
        .headers()
        .get("cf-mitigated")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("challenge"));
    let location_header = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let body_text = if status == 204 || (300..400).contains(&status) {
        String::new()
    } else {
        match read_bounded_bytes(resp, MAX_SNIFF_BYTES).await {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(_) => String::new(),
        }
    };

    let (reach_status, detail) = classify_service_response(
        target.id,
        status,
        cf_mitigated,
        location_header.as_deref(),
        &body_text,
    );
    ServiceProbeItem {
        id: target.id,
        name: target.name,
        status: reach_status,
        latency_ms: Some(ttfb_ms),
        detail,
    }
}

/// Concurrently probes entry reachability for the user-selected built-in
/// services through `mixed_port` when running, or strictly direct (`no_proxy`)
/// when system proxy is off.
pub async fn probe_service_connectivity(
    mixed_port: Option<u16>,
    identity: ProbeIdentity,
    selected_ids: &[String],
) -> AppResult<ServiceConnectivityReport> {
    probe_service_connectivity_stream(
        mixed_port,
        identity,
        ServiceTargets::new(selected_ids),
        |_| {},
    )
    .await
}

pub struct ServiceTargets(Vec<ServiceTarget>);
impl ServiceTargets {
    pub fn new(ids: &[String]) -> Self {
        Self(
            sanitize_service_ids(Some(ids))
                .iter()
                .filter_map(|id| SERVICE_TARGETS.iter().copied().find(|t| t.id == id))
                .collect(),
        )
    }
    pub fn ids(&self) -> Vec<&'static str> {
        self.0.iter().map(|t| t.id).collect()
    }
}

pub async fn probe_service_connectivity_stream(
    mixed_port: Option<u16>,
    identity: ProbeIdentity,
    targets: ServiceTargets,
    emit: impl FnMut(&ServiceProbeItem),
) -> AppResult<ServiceConnectivityReport> {
    let client = build_probe_client(mixed_port, SERVICE_ITEM_TIMEOUT)?;
    let items = collect_services(
        targets,
        SERVICE_BATCH_TIMEOUT,
        |target| probe_single_service(client.clone(), target),
        emit,
    )
    .await;
    Ok(ServiceConnectivityReport {
        identity,
        items,
        checked_at_ms: now_unix_millis(),
    })
}

async fn collect_services<F: std::future::Future<Output = ServiceProbeItem>>(
    targets: ServiceTargets,
    budget: Duration,
    probe: impl Fn(ServiceTarget) -> F,
    mut emit: impl FnMut(&ServiceProbeItem),
) -> Vec<ServiceProbeItem> {
    let mut results = HashMap::new();
    let mut stream = futures_util::stream::iter(targets.0.iter().copied())
        .map(probe)
        .buffer_unordered(MAX_SERVICE_SELECTION);
    let _ = tokio::time::timeout(budget, async {
        while let Some(item) = stream.next().await {
            emit(&item);
            results.insert(item.id, item);
        }
    })
    .await;
    drop(stream);
    targets
        .0
        .into_iter()
        .map(|target| {
            results.remove(target.id).unwrap_or_else(|| {
                let item = ServiceProbeItem {
                    id: target.id,
                    name: target.name,
                    status: ServiceReachStatus::Unreachable,
                    latency_ms: None,
                    detail: Some("整体探测超时".into()),
                };
                emit(&item);
                item
            })
        })
        .collect()
}

#[cfg(test)]
#[tokio::test]
async fn service_stream_emits_each_failure_without_network() {
    let mut targets = ServiceTargets::new(&[]);
    let expected = targets.ids();
    for target in &mut targets.0 {
        target.url = "invalid://offline";
    }
    let identity = ProbeIdentity {
        session_epoch: 1,
        route_generation: 1,
        run_id: 17,
        via_proxy: false,
    };
    let mut emitted = Vec::new();
    let report =
        probe_service_connectivity_stream(None, identity, targets, |row| emitted.push(row.id))
            .await
            .unwrap();
    assert_eq!(report.identity.run_id, 17);
    assert_eq!(emitted.len(), expected.len());
    assert!(expected.iter().all(|id| emitted.contains(id)));
    assert_eq!(
        report.items.iter().map(|row| row.id).collect::<Vec<_>>(),
        expected
    );
}

#[cfg(test)]
#[tokio::test]
async fn full_service_batch_starts_even_behind_slow_targets() {
    let targets = ServiceTargets(SERVICE_TARGETS[..MAX_SERVICE_SELECTION].to_vec());
    let ids = targets.ids();
    let started = std::cell::Cell::new(0);
    let items = collect_services(
        targets,
        Duration::from_millis(30),
        |t| {
            let slow = ids[..6].contains(&t.id);
            let started = &started;
            async move {
                started.set(started.get() + 1);
                if slow {
                    std::future::pending::<()>().await;
                }
                ServiceProbeItem {
                    id: t.id,
                    name: t.name,
                    status: ServiceReachStatus::Available,
                    latency_ms: Some(1),
                    detail: None,
                }
            }
        },
        |_| {},
    )
    .await;
    assert_eq!(started.get(), 8);
    assert_eq!(items.iter().map(|row| row.id).collect::<Vec<_>>(), ids);
    assert!(items[..6]
        .iter()
        .all(|row| row.status == ServiceReachStatus::Unreachable));
    assert!(items[6..]
        .iter()
        .all(|row| row.status == ServiceReachStatus::Available));
}

#[cfg(test)]
#[tokio::test]
async fn service_stream_preserves_success_on_timeout() {
    let targets = ServiceTargets::new(&[
        "github".into(),
        "google".into(),
        "github".into(),
        "invalid".into(),
    ]);
    let mut seen = Vec::new();
    let items = collect_services(
        targets,
        Duration::from_millis(30),
        |t| async move {
            if t.id == "github" {
                std::future::pending::<()>().await;
            }
            ServiceProbeItem {
                id: t.id,
                name: t.name,
                status: ServiceReachStatus::Available,
                latency_ms: Some(1),
                detail: None,
            }
        },
        |item| seen.push(item.id),
    )
    .await;
    assert_eq!(seen, ["google", "github"]);
    assert_eq!(items[0].status, ServiceReachStatus::Unreachable);
    assert_eq!(items[1].latency_ms, Some(1));
}

const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/KrayZerld/Tide07/releases/latest";
const ALLOWED_RELEASE_URL_PREFIX: &str = "https://github.com/KrayZerld/Tide07/releases";
const ALLOWED_RELEASE_PATH_PREFIX: &str = "/KrayZerld/Tide07/releases";

fn parse_strict_semver(raw: &str) -> Option<semver::Version> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    semver::Version::parse(stripped).ok()
}

#[cfg(test)]
fn is_newer_semver(current: &str, latest: &str) -> bool {
    match (parse_strict_semver(current), parse_strict_semver(latest)) {
        (Some(cur), Some(lat)) => lat.cmp_precedence(&cur).is_gt(),
        _ => false,
    }
}

fn is_valid_release_tag(tag: &str) -> bool {
    !tag.is_empty()
        && !tag.contains('/')
        && !tag.contains('\\')
        && !tag.contains("..")
        && parse_strict_semver(tag).is_some()
}

/// Strictly validates that a URL points to one of the official Tide07 GitHub Releases pages:
/// - `https://github.com/KrayZerld/Tide07/releases`
/// - `https://github.com/KrayZerld/Tide07/releases/latest`
/// - `https://github.com/KrayZerld/Tide07/releases/tag/{valid_semver_tag}`
///
/// Rejects download asset paths (`/releases/download/...`), query strings, fragments,
/// custom ports, userinfo, backslashes, or encoded path separators.
pub fn normalize_allowed_release_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.contains('\\') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("%2f") || lower.contains("%5c") {
        return None;
    }

    let parsed = reqwest::Url::parse(trimmed).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    if parsed.host_str() != Some("github.com") {
        return None;
    }
    if parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }

    let path = parsed.path().trim_end_matches('/');
    if path == ALLOWED_RELEASE_PATH_PREFIX {
        return Some(ALLOWED_RELEASE_URL_PREFIX.to_string());
    }
    if path == format!("{ALLOWED_RELEASE_PATH_PREFIX}/latest") {
        return Some(format!("{ALLOWED_RELEASE_URL_PREFIX}/latest"));
    }
    if let Some(tag) = path.strip_prefix(&format!("{ALLOWED_RELEASE_PATH_PREFIX}/tag/")) {
        if is_valid_release_tag(tag) {
            return Some(format!("{ALLOWED_RELEASE_URL_PREFIX}/tag/{tag}"));
        }
    }
    None
}

pub fn is_allowed_release_url(url: &str) -> bool {
    normalize_allowed_release_url(url).is_some()
}

fn check_release_status(status: reqwest::StatusCode) -> AppResult<()> {
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(AppError::Portable(
            "GitHub 暂无公开发行版或无法获取版本信息（HTTP 404）".into(),
        ));
    }
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return Err(AppError::Portable(format!(
            "GitHub API 访问受限，请稍后重试（HTTP {}）",
            status.as_u16()
        )));
    }
    if !status.is_success() {
        return Err(AppError::Portable(format!(
            "检查更新失败: GitHub 返回 HTTP {}",
            status.as_u16()
        )));
    }
    Ok(())
}

/// Manually checks GitHub Releases for a newer Tide07 version (never auto-runs
/// in background and never self-replaces binaries).
pub async fn check_app_update(
    current_version: &str,
    mixed_port: Option<u16>,
) -> AppResult<AppUpdateInfo> {
    let current_parsed = parse_strict_semver(current_version)
        .ok_or_else(|| AppError::InvalidInput(format!("当前版本号格式无效: {current_version}")))?;

    let client = build_probe_client(mixed_port, Duration::from_secs(8))?;
    let resp = client
        .get(GITHUB_LATEST_RELEASE_API)
        .timeout(Duration::from_secs(10))
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|err| {
            let msg = if err.is_timeout() {
                "检查更新超时，请检查网络连接或代理设置".to_string()
            } else {
                format!("检查更新失败: {}", err.without_url())
            };
            AppError::Portable(msg)
        })?;

    check_release_status(resp.status())?;

    let body = read_bounded_bytes(resp, MAX_SNIFF_BYTES).await?;
    let json: Value = serde_json::from_slice(&body)
        .map_err(|err| AppError::Portable(format!("解析版本响应失败: {err}")))?;

    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Portable("GitHub Release 缺少 tag_name 字段".to_string()))?;
    let latest_parsed = parse_strict_semver(tag)
        .ok_or_else(|| AppError::Portable(format!("GitHub Release 版本号格式无效: {tag}")))?;
    let latest_version = latest_parsed.to_string();

    let raw_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let release_url = normalize_allowed_release_url(raw_url)
        .unwrap_or_else(|| ALLOWED_RELEASE_URL_PREFIX.to_string());
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let has_update = latest_parsed.cmp_precedence(&current_parsed).is_gt();
    Ok(AppUpdateInfo {
        current_version: current_parsed.to_string(),
        latest_version,
        has_update,
        release_url,
        published_at,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn missing_release_is_not_up_to_date() {
        assert!(check_release_status(reqwest::StatusCode::NOT_FOUND)
            .unwrap_err()
            .to_string()
            .contains("暂无公开发行版"));
        assert!(check_release_status(reqwest::StatusCode::OK).is_ok());
    }
    use super::*;

    #[test]
    fn exit_ip_provider_shapes_and_failures() {
        use serde_json::json;
        let parse = |v| {
            parse_exit_ip_json(
                &v,
                ProbeIdentity {
                    session_epoch: 1,
                    route_generation: 2,
                    run_id: 3,
                    via_proxy: true,
                },
            )
        };
        let who = parse(json!({"ip":" 2001:0db8::1 ", "success":true,
            "connection":{"isp":"Example"}}))
        .unwrap();
        assert_eq!(who.source, "ipwho.is");
        assert_eq!(who.ip, "2001:db8::1");
        assert_eq!(who.asn_org.as_deref(), Some("Example"));
        let rich = parse(json!({"ip":"192.0.2.1", "is_datacenter":false,
            "is_proxy":false,"is_vpn":false,"is_tor":false,"is_abuser":false}))
        .unwrap();
        assert_eq!(rich.source, "ipapi.is");
        assert_eq!(rich.purity_level, IpPurityLevel::Clean);
        for hosting in [true, false] {
            let http = parse(json!({"status":"success","query":"192.0.2.2",
                "hosting":hosting,"proxy":false}))
            .unwrap();
            assert_eq!(http.source, "ip-api.com");
            assert_eq!(http.purity_level, IpPurityLevel::Insufficient);
        }
        for bad in [
            json!({"ip":"192.0.2.1","org":"generic"}),
            json!({"ip":"bad","location":{}}),
            json!({"ip":"999.0.0.1","success":true,"connection":{}}),
            json!({"ip":"192.0.2.1","success":true,"org":"generic"}),
            json!({"query":"::x","status":"success"}),
            json!({"query":"192.0.2.1","status":"fail"}),
            json!({"ip":"192.0.2.1","success":false,"location":{}}),
            json!({"ip":"192.0.2.1","error":"quota","is_vpn":false}),
        ] {
            assert!(parse(bad).is_none());
        }
    }

    #[test]
    fn never_fabricates_clean_purity_when_evidence_is_missing() {
        let missing = RawIpEvidence {
            ip: Some("1.2.3.4".to_string()),
            source: "ipwho.is",
            ..Default::default()
        };
        assert_eq!(
            classify_ip_evidence(&missing),
            (IpNetworkType::Unknown, IpPurityLevel::Insufficient)
        );

        let dc = RawIpEvidence {
            ip: Some("1.2.3.4".to_string()),
            is_datacenter: Some(true),
            source: "ip-api.com",
            ..Default::default()
        };
        assert_eq!(
            classify_ip_evidence(&dc),
            (IpNetworkType::Datacenter, IpPurityLevel::Insufficient)
        );

        let resi_partial = RawIpEvidence {
            ip: Some("1.2.3.4".to_string()),
            is_datacenter: Some(false),
            is_proxy: Some(false),
            source: "ip-api.com",
            ..Default::default()
        };
        assert_eq!(
            classify_ip_evidence(&resi_partial),
            (IpNetworkType::Unknown, IpPurityLevel::Insufficient)
        );

        let resi_full = RawIpEvidence {
            ip: Some("1.2.3.4".to_string()),
            is_datacenter: Some(false),
            is_proxy: Some(false),
            is_vpn: Some(false),
            is_abuser: Some(false),
            is_tor: Some(false),
            source: "ipapi.is",
            ..Default::default()
        };
        assert_eq!(
            classify_ip_evidence(&resi_full),
            (IpNetworkType::Residential, IpPurityLevel::Clean)
        );

        let abuser = RawIpEvidence {
            ip: Some("1.2.3.4".to_string()),
            is_datacenter: Some(true),
            is_abuser: Some(true),
            source: "ipapi.is",
            ..Default::default()
        };
        assert_eq!(
            classify_ip_evidence(&abuser),
            (IpNetworkType::Datacenter, IpPurityLevel::Risky)
        );
    }

    #[test]
    fn classifies_cloudflare_challenge_and_service_responses_strictly() {
        assert_eq!(
            classify_service_response("chatgpt", 200, true, None, "<html>chatgpt</html>").0,
            ServiceReachStatus::Restricted
        );
        assert_eq!(
            classify_service_response("google", 204, false, None, "").0,
            ServiceReachStatus::Available
        );
        assert_eq!(
            classify_service_response("github", 200, false, None, r#"{"current_user_url":"..."}"#)
                .0,
            ServiceReachStatus::Available
        );
        assert_eq!(
            classify_service_response(
                "muse",
                200,
                false,
                None,
                "<html><title>Muse.ai</title></html>"
            )
            .0,
            ServiceReachStatus::Available
        );
        assert_eq!(
            classify_service_response("gemini", 403, false, None, "forbidden").0,
            ServiceReachStatus::Restricted
        );
        assert_eq!(
            classify_service_response("gemini", 502, false, None, "bad gateway").0,
            ServiceReachStatus::Unreachable
        );
    }

    #[test]
    fn sanitizes_service_presets_and_validates_semver_and_release_url() {
        let defaults = sanitize_service_ids(None);
        assert_eq!(
            defaults,
            vec!["google", "github", "gemini", "chatgpt", "muse"]
        );

        let custom = sanitize_service_ids(Some(&[
            "Claude".into(),
            "unknown-evil".into(),
            "claude".into(),
            "steam".into(),
        ]));
        assert_eq!(custom, vec!["claude", "steam"]);

        assert!(is_newer_semver("0.3.0", "0.4.0"));
        assert!(is_newer_semver("0.3.0", "v0.3.1"));
        assert!(is_newer_semver("0.4.0-rc.1", "0.4.0"));
        assert!(!is_newer_semver("0.4.0", "0.4.0-rc.1"));
        assert!(!is_newer_semver("0.4.0", "0.4.0"));
        assert!(!is_newer_semver("0.4.0", "0.3.9"));
        assert!(!is_newer_semver("0.3.0", "1.2"));
        assert!(!is_newer_semver("0.3.0", "1.2.3.4"));
        assert!(!is_newer_semver("0.3.0", "vv0.4.0"));
        assert!(parse_strict_semver("01.2.3").is_none());
        assert!(parse_strict_semver("1.2.3-01").is_none());
        assert!(parse_strict_semver("1.2.3+").is_none());
        assert!(parse_strict_semver("1.2.3-alpha!").is_none());
        assert!(parse_strict_semver("v0.4.0+build.1").is_some());

        assert!(is_allowed_release_url(
            "https://github.com/KrayZerld/Tide07/releases/tag/v0.4.0"
        ));
        assert!(!is_allowed_release_url(
            "https://github.com/KrayZerld/Tide07/releases/../issues"
        ));
        assert!(!is_allowed_release_url(
            "https://evil.example/releases/v0.4.0"
        ));
        assert!(!is_allowed_release_url(
            "https://github.com:8443/KrayZerld/Tide07/releases/tag/v0.4.0"
        ));
    }
}
