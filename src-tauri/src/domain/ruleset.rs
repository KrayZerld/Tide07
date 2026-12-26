use std::collections::{HashMap, HashSet};
use std::net::IpAddr;

use serde::{Deserialize, Serialize};
use yaml_rust2::{yaml::Hash, Yaml, YamlEmitter, YamlLoader};

use crate::shell::error::{AppError, AppResult};

pub const UNIFIED_PROXY_GROUP: &str = "PROXY";
pub const UNIFIED_AI_GROUP: &str = "AI";
pub const UNIFIED_STEAM_GROUP: &str = "STEAM";
pub const UNIFIED_AUTO_GROUP: &str = "AUTO";

const MAX_PERSONAL_RULES_PER_LIST: usize = 512;

/// Host-managed connection enhancements, IPv6 toggle, and personal routing overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkTuning {
    pub ipv6_enabled: bool,
    pub direct_rules: Vec<String>,
    pub proxy_rules: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PersonalRuleAction {
    Direct,
    Proxy,
}

const PREFERRED_COUNTRY_ORDER: &[&str] = &[
    "HK", "TW", "JP", "SG", "US", "UK", "KR", "DE", "FR", "NL", "CA", "AU", "MO",
];

fn country_sort_key(code: &str) -> (usize, &str) {
    let idx = PREFERRED_COUNTRY_ORDER
        .iter()
        .position(|&c| c == code)
        .unwrap_or(PREFERRED_COUNTRY_ORDER.len());
    (idx, code)
}

/// Built-in routing preset identifier (kept minimal for future remote-sync expansion).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RulesetPreset {
    #[default]
    BuiltinV1,
}

/// Input subscription slice participating in aggregated Pool Mode.
#[derive(Debug, Clone)]
pub struct PoolSource {
    pub id: String,
    pub name: String,
    pub admitted_yaml: String,
}

/// Output of multi-subscription pool synthesis.
#[derive(Debug, Clone)]
pub struct ComposedPool {
    pub yaml: String,
    /// Maps each normalized node name (`[SubName] HK 01`) to its owning `profile_id`.
    pub node_owner_map: HashMap<String, String>,
    /// Maps each normalized node name (`[SubName] HK 01`) to its original provider node name.
    pub node_original_names: HashMap<String, String>,
    /// Profile ID whose base settings (`dns`/`sniffer`/`hosts`) were embedded.
    pub effective_base_profile_id: Option<String>,
}

/// Detects a standardized 2-letter ISO country/region code (`HK`, `TW`, `JP`, `SG`, `US`, `UK`, ...)
/// from a raw Clash proxy node name. Returns `None` if no country/region can be recognized.
pub fn detect_country_code(raw_name: &str) -> Option<&'static str> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();

    // 1. Explicit Chinese & full English country/city names first
    //    (takes precedence over flag emoji so e.g. `🇨🇳 Taiwan 01` maps to `TW`).
    const SUBSTR_RULES: &[(&str, &[&str])] = &[
        ("HK", &["香港", "hong kong", "hongkong", "kowloon"]),
        (
            "TW",
            &[
                "台湾", "台灣", "台北", "新北", "彰化", "高雄", "台中", "taiwan", "taipei",
            ],
        ),
        ("MO", &["澳门", "澳門", "macao", "macau"]),
        (
            "JP",
            &[
                "日本",
                "东京",
                "東京",
                "大阪",
                "埼玉",
                "名古屋",
                "福冈",
                "japan",
                "tokyo",
                "osaka",
            ],
        ),
        ("SG", &["新加坡", "狮城", "獅城", "singapore"]),
        (
            "US",
            &[
                "美国",
                "美國",
                "美东",
                "美西",
                "洛杉矶",
                "硅谷",
                "圣何塞",
                "西雅图",
                "纽约",
                "达拉斯",
                "芝加哥",
                "凤凰城",
                "迈阿密",
                "united states",
                "america",
                "los angeles",
                "san jose",
                "silicon valley",
                "seattle",
                "new york",
                "dallas",
                "chicago",
                "phoenix",
                "miami",
                "ashburn",
                "oregon",
            ],
        ),
        (
            "UK",
            &[
                "英国",
                "英國",
                "伦敦",
                "倫敦",
                "united kingdom",
                "britain",
                "london",
                "manchester",
            ],
        ),
        (
            "KR",
            &["韩国", "韓國", "首尔", "首爾", "春川", "korea", "seoul"],
        ),
        (
            "DE",
            &[
                "德国",
                "德國",
                "法兰克福",
                "法蘭克福",
                "germany",
                "frankfurt",
                "berlin",
            ],
        ),
        (
            "FR",
            &["法国", "法國", "巴黎", "france", "paris", "marseille"],
        ),
        (
            "NL",
            &[
                "荷兰",
                "荷蘭",
                "阿姆斯特丹",
                "netherlands",
                "holland",
                "amsterdam",
            ],
        ),
        (
            "CA",
            &[
                "加拿大",
                "多伦多",
                "温哥华",
                "蒙特利尔",
                "canada",
                "toronto",
                "vancouver",
                "montreal",
            ],
        ),
        (
            "AU",
            &[
                "澳大利亚",
                "澳大利亞",
                "澳洲",
                "悉尼",
                "墨尔本",
                "australia",
                "sydney",
                "melbourne",
            ],
        ),
        (
            "IN",
            &[
                "印度",
                "孟买",
                "新德里",
                "班加罗尔",
                "india",
                "mumbai",
                "delhi",
                "bangalore",
            ],
        ),
        (
            "RU",
            &["俄罗斯", "俄羅斯", "莫斯科", "圣彼得堡", "russia", "moscow"],
        ),
        (
            "TR",
            &["土耳其", "伊斯坦布尔", "turkey", "turkiye", "istanbul"],
        ),
        ("AR", &["阿根廷", "argentina", "buenos aires"]),
        ("BR", &["巴西", "圣保罗", "brazil", "sao paulo"]),
        ("VN", &["越南", "胡志明", "河内", "vietnam", "hanoi"]),
        ("TH", &["泰国", "泰國", "曼谷", "thailand", "bangkok"]),
        (
            "MY",
            &["马来西亚", "馬來西亞", "吉隆坡", "malaysia", "kuala lumpur"],
        ),
        (
            "PH",
            &["菲律宾", "菲律賓", "马尼拉", "philippines", "manila"],
        ),
        (
            "ID",
            &["印尼", "印度尼西亚", "雅加达", "indonesia", "jakarta"],
        ),
        ("CH", &["瑞士", "苏黎世", "switzerland", "zurich"]),
        (
            "IT",
            &["意大利", "義大利", "米兰", "罗马", "italy", "milan", "rome"],
        ),
        ("ES", &["西班牙", "马德里", "spain", "madrid", "barcelona"]),
        ("SE", &["瑞典", "斯德哥尔摩", "sweden", "stockholm"]),
        ("IE", &["爱尔兰", "愛爾蘭", "都柏林", "ireland", "dublin"]),
        ("AE", &["阿联酋", "阿聯酋", "迪拜", "dubai", "emirates"]),
        ("PL", &["波兰", "波蘭", "华沙", "poland", "warsaw"]),
        ("UA", &["乌克兰", "烏克蘭", "基辅", "ukraine", "kyiv"]),
        (
            "NZ",
            &["新西兰", "新西蘭", "奥克兰", "new zealand", "auckland"],
        ),
        ("MX", &["墨西哥", "mexico"]),
        (
            "ZA",
            &["南非", "约翰内斯堡", "south africa", "johannesburg"],
        ),
        ("FI", &["芬兰", "芬蘭", "赫尔辛基", "finland", "helsinki"]),
        ("NO", &["挪威", "奥斯陆", "norway", "oslo"]),
        ("DK", &["丹麦", "丹麥", "哥本哈根", "denmark", "copenhagen"]),
        ("AT", &["奥地利", "奧地利", "维也纳", "austria", "vienna"]),
        (
            "BE",
            &["比利时", "比利時", "布鲁塞尔", "belgium", "brussels"],
        ),
        ("CZ", &["捷克", "布拉格", "czech", "prague"]),
        ("PT", &["葡萄牙", "里斯本", "portugal", "lisbon"]),
        ("GR", &["希腊", "希臘", "雅典", "greece", "athens"]),
        ("HU", &["匈牙利", "布达佩斯", "hungary", "budapest"]),
        ("RO", &["罗马尼亚", "羅馬尼亞", "romania", "bucharest"]),
        ("IL", &["以色列", "特拉维夫", "israel", "tel aviv"]),
        ("NG", &["尼日利亚", "nigeria", "lagos"]),
        ("PK", &["巴基斯坦", "pakistan"]),
        ("KH", &["柬埔寨", "金边", "cambodia"]),
        ("EG", &["埃及", "开罗", "egypt", "cairo"]),
        ("CL", &["智利", "chile", "santiago"]),
        ("CO", &["哥伦比亚", "colombia", "bogota"]),
    ];

    for &(code, keywords) in SUBSTR_RULES {
        if keywords.iter().any(|kw| lower.contains(kw)) {
            return Some(code);
        }
    }

    // 2. Word-bounded 2/3-letter ASCII country codes (prevents matching `us` inside `russia`).
    const CODE_TOKENS: &[(&str, &[&str])] = &[
        ("HK", &["hk", "hkg"]),
        ("TW", &["tw", "twn"]),
        ("MO", &["mo", "mac"]),
        ("JP", &["jp", "jpn"]),
        ("SG", &["sg", "sgp"]),
        ("US", &["us", "usa"]),
        ("UK", &["uk", "gbr"]),
        ("KR", &["kr", "kor"]),
        ("DE", &["de", "deu"]),
        ("FR", &["fr", "fra"]),
        ("NL", &["nl", "nld"]),
        ("CA", &["ca", "can"]),
        ("AU", &["au", "aus"]),
        ("IN", &["in", "ind"]),
        ("RU", &["ru", "rus"]),
        ("TR", &["tr", "tur"]),
        ("AR", &["ar", "arg"]),
        ("BR", &["br", "bra"]),
        ("VN", &["vn", "vnm"]),
        ("TH", &["th", "tha"]),
        ("MY", &["my", "mys"]),
        ("PH", &["ph", "phl"]),
        ("ID", &["id", "idn"]),
        ("CH", &["ch", "che"]),
        ("IT", &["it", "ita"]),
        ("ES", &["es", "esp"]),
        ("SE", &["se", "swe"]),
        ("IE", &["ie", "irl"]),
        ("AE", &["ae", "uae"]),
        ("PL", &["pl", "pol"]),
        ("UA", &["ua", "ukr"]),
        ("NZ", &["nz", "nzl"]),
        ("MX", &["mx", "mex"]),
        ("ZA", &["za", "zaf"]),
        ("FI", &["fi", "fin"]),
        ("NO", &["no", "nor"]),
        ("DK", &["dk", "dnk"]),
        ("AT", &["at", "aut"]),
        ("BE", &["be", "bel"]),
        ("CZ", &["cz", "cze"]),
        ("PT", &["pt", "prt"]),
        ("GR", &["gr", "grc"]),
        ("HU", &["hu", "hun"]),
        ("RO", &["ro", "rou"]),
        ("IL", &["il", "isr"]),
    ];

    for &(code, tokens) in CODE_TOKENS {
        if tokens.iter().any(|tok| contains_ascii_word(&lower, tok)) {
            return Some(code);
        }
    }

    // 3. Unicode Regional Indicator flag emoji pair (e.g. `🇭🇰` -> `HK`, `🇬🇧` -> `UK`).
    if let Some(flag_code) = extract_flag_emoji_code(trimmed) {
        return Some(flag_code);
    }

    None
}

fn contains_ascii_word(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let n_len = needle.len();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        // Left must not be ASCII alphanumeric (avoids matching `100GB` or `russia`).
        // Right may be a digit (allows `HK01`, `JP02`), just not an ASCII letter.
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let right_idx = abs + n_len;
        let right_ok = right_idx >= bytes.len() || !bytes[right_idx].is_ascii_alphabetic();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn extract_flag_emoji_code(s: &str) -> Option<&'static str> {
    let chars: Vec<char> = s.chars().collect();
    for pair in chars.windows(2) {
        let a = pair[0] as u32;
        let b = pair[1] as u32;
        if (0x1F1E6..=0x1F1FF).contains(&a) && (0x1F1E6..=0x1F1FF).contains(&b) {
            let c1 = ((a - 0x1F1E6) as u8 + b'A') as char;
            let c2 = ((b - 0x1F1E6) as u8 + b'A') as char;
            let mut buf = [0u8; 2];
            buf[0] = c1 as u8;
            buf[1] = c2 as u8;
            let code = std::str::from_utf8(&buf).ok()?;
            return match code {
                "GB" => Some("UK"),
                "CN" => None,
                "HK" => Some("HK"),
                "TW" => Some("TW"),
                "MO" => Some("MO"),
                "JP" => Some("JP"),
                "SG" => Some("SG"),
                "US" => Some("US"),
                "UK" => Some("UK"),
                "KR" => Some("KR"),
                "DE" => Some("DE"),
                "FR" => Some("FR"),
                "NL" => Some("NL"),
                "CA" => Some("CA"),
                "AU" => Some("AU"),
                "IN" => Some("IN"),
                "RU" => Some("RU"),
                "TR" => Some("TR"),
                "AR" => Some("AR"),
                "BR" => Some("BR"),
                "VN" => Some("VN"),
                "TH" => Some("TH"),
                "MY" => Some("MY"),
                "PH" => Some("PH"),
                "ID" => Some("ID"),
                "CH" => Some("CH"),
                "IT" => Some("IT"),
                "ES" => Some("ES"),
                "SE" => Some("SE"),
                "IE" => Some("IE"),
                "AE" => Some("AE"),
                "PL" => Some("PL"),
                "UA" => Some("UA"),
                "NZ" => Some("NZ"),
                "MX" => Some("MX"),
                "ZA" => Some("ZA"),
                "FI" => Some("FI"),
                "NO" => Some("NO"),
                "DK" => Some("DK"),
                "AT" => Some("AT"),
                "BE" => Some("BE"),
                "CZ" => Some("CZ"),
                "PT" => Some("PT"),
                "GR" => Some("GR"),
                "HU" => Some("HU"),
                "RO" => Some("RO"),
                "IL" => Some("IL"),
                "NG" => Some("NG"),
                "PK" => Some("PK"),
                "KH" => Some("KH"),
                "EG" => Some("EG"),
                "CL" => Some("CL"),
                "CO" => Some("CO"),
                _ => None,
            };
        }
    }
    None
}

/// Pure YAML AST composer aggregating all enabled subscriptions into Tide07's
/// global node pool with standardized `[SubName] XX NN` naming + restrained
/// `PROXY` / `AUTO` groups + offline Geo ruleset.
///
/// Nodes whose country/region cannot be recognized are filtered out.
pub fn compose_pool_yaml(
    sources: &[PoolSource],
    preferred_base_profile_id: Option<&str>,
    preset: RulesetPreset,
) -> AppResult<ComposedPool> {
    compose_pool_yaml_with_tuning(
        sources,
        preferred_base_profile_id,
        preset,
        &NetworkTuning::default(),
    )
}

/// Pure YAML AST composer aggregating all enabled subscriptions into Tide07's
/// global node pool with standardized `[SubName] XX NN` naming + restrained
/// `PROXY` / `AI` / `STEAM` / `AUTO (smart)` groups + offline Geo ruleset +
/// silent connection enhancements and personal routing whitelist.
pub fn compose_pool_yaml_with_tuning(
    sources: &[PoolSource],
    preferred_base_profile_id: Option<&str>,
    preset: RulesetPreset,
    tuning: &NetworkTuning,
) -> AppResult<ComposedPool> {
    if sources.is_empty() {
        return Err(AppError::InvalidInput(
            "聚合模式下没有已启用的订阅，请先启用或新增订阅".to_string(),
        ));
    }

    let mut parsed_sources: Vec<(&PoolSource, Hash)> = Vec::with_capacity(sources.len());
    for src in sources {
        let mut docs = YamlLoader::load_from_str(&src.admitted_yaml).map_err(|err| {
            AppError::InvalidInput(format!("解析订阅「{}」YAML 失败: {err}", src.name))
        })?;
        let Some(Yaml::Hash(map)) = docs.drain(..).next() else {
            return Err(AppError::InvalidInput(format!(
                "订阅「{}」顶层必须是 YAML 映射对象",
                src.name
            )));
        };
        parsed_sources.push((src, map));
    }

    let mut aggregated_proxies: Vec<Yaml> = Vec::new();
    let mut node_names: Vec<String> = Vec::new();
    let mut node_owner_map: HashMap<String, String> = HashMap::new();
    let mut node_original_names: HashMap<String, String> = HashMap::new();
    let mut global_seen_lower: HashSet<String> = HashSet::new();
    let mut contributed_servers_by_profile: HashMap<String, HashSet<String>> = HashMap::new();

    for (src, map) in &parsed_sources {
        let Some(proxies_vec) = get_key(map, "proxies").and_then(|v| v.as_vec()) else {
            continue;
        };
        if proxies_vec.is_empty() {
            continue;
        }

        let clean_prefix = sanitize_prefix(&src.name);
        let mut country_counters: HashMap<&'static str, usize> = HashMap::new();
        let mut local_rename_map: HashMap<String, String> = HashMap::new();
        let mut local_entries: Vec<(&'static str, usize, Hash, String, String)> = Vec::new();

        for item in proxies_vec {
            let Some(node_map) = item.as_hash() else {
                continue;
            };
            let Some(raw_name) = get_key(node_map, "name").and_then(|v| v.as_str()) else {
                continue;
            };
            let trimmed = raw_name.trim();
            if trimmed.is_empty() {
                continue;
            }

            // Filter out nodes without a recognizable country/region.
            let Some(country_code) = detect_country_code(trimmed) else {
                continue;
            };

            let seq = country_counters.entry(country_code).or_insert(0);
            *seq += 1;
            let mut final_name = format!("[{clean_prefix}] {country_code} {:02}", *seq);
            while !global_seen_lower.insert(final_name.to_ascii_lowercase()) {
                *seq += 1;
                final_name = format!("[{clean_prefix}] {country_code} {:02}", *seq);
            }

            local_rename_map
                .entry(trimmed.to_string())
                .or_insert_with(|| final_name.clone());
            local_entries.push((
                country_code,
                *seq,
                node_map.clone(),
                final_name,
                trimmed.to_string(),
            ));
        }

        // Order within each subscription by preferred country order, then sequence number.
        local_entries.sort_by(|a, b| {
            country_sort_key(a.0)
                .cmp(&country_sort_key(b.0))
                .then_with(|| a.1.cmp(&b.1))
        });

        for (_, _, mut node_map, final_name, original_name) in local_entries {
            if let Some(dialer) = get_key(&node_map, "dialer-proxy").and_then(|v| v.as_str()) {
                let target = dialer.trim();
                if !target.is_empty() {
                    if let Some(mapped) = local_rename_map.get(target) {
                        node_map.insert(
                            Yaml::String("dialer-proxy".to_string()),
                            Yaml::String(mapped.clone()),
                        );
                    } else {
                        node_map.remove(&Yaml::String("dialer-proxy".to_string()));
                    }
                }
            }

            node_map.insert(
                Yaml::String("name".to_string()),
                Yaml::String(final_name.clone()),
            );
            if let Some(server) = get_key(&node_map, "server")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
            {
                contributed_servers_by_profile
                    .entry(src.id.clone())
                    .or_default()
                    .insert(server);
            } else {
                contributed_servers_by_profile
                    .entry(src.id.clone())
                    .or_default();
            }
            node_owner_map.insert(final_name.clone(), src.id.clone());
            node_original_names.insert(final_name.clone(), original_name);
            node_names.push(final_name);
            aggregated_proxies.push(Yaml::Hash(node_map));
        }
    }

    if aggregated_proxies.is_empty() {
        return Err(AppError::InvalidInput(
            "已启用的订阅中未匹配到可识别国家的代理节点（可关闭「聚合」模式使用原配置）"
                .to_string(),
        ));
    }

    // Pick base settings (`dns`, `sniffer`) from the selected node's source profile.
    let base_entry = preferred_base_profile_id
        .and_then(|pid| parsed_sources.iter().find(|(s, _)| s.id == pid))
        .or_else(|| parsed_sources.first());
    let effective_base_profile_id = base_entry.map(|(s, _)| s.id.clone());

    let mut out = Hash::new();

    // Host-owned safe listener defaults.
    for port_key in [
        "port",
        "socks-port",
        "redir-port",
        "tproxy-port",
        "mixed-port",
    ] {
        out.insert(Yaml::String(port_key.to_string()), Yaml::Integer(0));
    }
    out.insert(Yaml::String("allow-lan".to_string()), Yaml::Boolean(false));
    out.insert(
        Yaml::String("bind-address".to_string()),
        Yaml::String("127.0.0.1".to_string()),
    );
    apply_connection_enhancements(&mut out, tuning.ipv6_enabled);

    if let Some((_, base_map)) = base_entry {
        let dns_yaml = match get_key(base_map, "dns") {
            Some(Yaml::Hash(dns_map)) => sanitize_unified_dns(dns_map, tuning.ipv6_enabled),
            _ => build_default_fallback_dns(tuning.ipv6_enabled),
        };
        out.insert(Yaml::String("dns".to_string()), dns_yaml);

        if let Some(sniffer) = get_key(base_map, "sniffer") {
            if sniffer.as_hash().is_some() {
                out.insert(Yaml::String("sniffer".to_string()), sniffer.clone());
            }
        }
    } else {
        out.insert(
            Yaml::String("dns".to_string()),
            build_default_fallback_dns(tuning.ipv6_enabled),
        );
    }

    // Merge `hosts` across enabled subscriptions safely:
    // - Base subscription keeps its full `hosts` map (and wins on conflicts).
    // - Non-base subscriptions only contribute `hosts` if they actually contributed
    //   nodes, and only for exact (non-wildcard) hostnames matching their contributed
    //   node `server` domains or bounded CNAME targets thereof (prevents cross-profile
    //   pollution of unrelated domains).
    let mut merged_hosts = Hash::new();
    for (src, map) in &parsed_sources {
        if effective_base_profile_id.as_deref() == Some(src.id.as_str()) {
            continue;
        }
        let Some(allowed_servers) = contributed_servers_by_profile.get(&src.id) else {
            continue;
        };
        if allowed_servers.is_empty() {
            continue;
        }
        if let Some(Yaml::Hash(h)) = get_key(map, "hosts") {
            let mut allowed_hosts = allowed_servers.clone();
            let mut frontier = allowed_servers.clone();
            // Resolve up to 3 strict breadth-first hops of exact CNAME chains within
            // the same subscription, independent of YAML key ordering.
            for _ in 0..3 {
                let mut next_frontier: HashSet<String> = HashSet::new();
                for (k, v) in h {
                    let Some(host_key) = k.as_str().map(|s| s.trim().to_ascii_lowercase()) else {
                        continue;
                    };
                    if is_wildcard_host_key(&host_key) || !frontier.contains(&host_key) {
                        continue;
                    }
                    if let Some(target) = v.as_str().map(|s| s.trim().to_ascii_lowercase()) {
                        if !target.is_empty()
                            && !is_wildcard_host_key(&target)
                            && target.parse::<std::net::IpAddr>().is_err()
                            && !allowed_hosts.contains(&target)
                        {
                            next_frontier.insert(target);
                        }
                    }
                }
                if next_frontier.is_empty() {
                    break;
                }
                allowed_hosts.extend(next_frontier.iter().cloned());
                frontier = next_frontier;
            }
            for (k, v) in h {
                let Some(host_key) = k.as_str().map(|s| s.trim().to_ascii_lowercase()) else {
                    continue;
                };
                if is_wildcard_host_key(&host_key) || !allowed_hosts.contains(&host_key) {
                    continue;
                }
                merged_hosts.insert(k.clone(), v.clone());
            }
        }
    }
    if let Some((_, base_map)) = base_entry {
        if let Some(Yaml::Hash(h)) = get_key(base_map, "hosts") {
            for (k, v) in h {
                merged_hosts.insert(k.clone(), v.clone());
            }
        }
    }
    if !merged_hosts.is_empty() {
        out.insert(Yaml::String("hosts".to_string()), Yaml::Hash(merged_hosts));
    }

    out.insert(
        Yaml::String("proxies".to_string()),
        Yaml::Array(aggregated_proxies),
    );
    out.insert(
        Yaml::String("proxy-groups".to_string()),
        build_unified_proxy_groups(&node_names),
    );
    out.insert(
        Yaml::String("rules".to_string()),
        build_preset_rules(preset, &tuning.direct_rules, &tuning.proxy_rules),
    );

    let mut yaml = String::new();
    let mut emitter = YamlEmitter::new(&mut yaml);
    emitter
        .dump(&Yaml::Hash(out))
        .map_err(|err| AppError::Internal(format!("序列化聚合节点池配置失败: {err}")))?;

    Ok(ComposedPool {
        yaml,
        node_owner_map,
        node_original_names,
        effective_base_profile_id,
    })
}

pub(crate) fn sanitize_prefix(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .replace(['[', ']'], "")
        .chars()
        .take(24)
        .collect();
    if cleaned.is_empty() {
        "SUB".to_string()
    } else {
        cleaned
    }
}

fn is_wildcard_host_key(host: &str) -> bool {
    host.is_empty() || host.contains('*') || host.starts_with("+.") || host.starts_with('.')
}

fn apply_connection_enhancements(map: &mut Hash, ipv6_enabled: bool) {
    // Always enforce the user's explicit IPv6 preference.
    map.insert(
        Yaml::String("ipv6".to_string()),
        Yaml::Boolean(ipv6_enabled),
    );
    // Silently fill connection performance defaults when not explicitly set.
    let defaults: [(&str, Yaml); 4] = [
        ("tcp-concurrent", Yaml::Boolean(true)),
        ("unified-delay", Yaml::Boolean(true)),
        ("keep-alive-idle", Yaml::Integer(30)),
        ("keep-alive-interval", Yaml::Integer(15)),
    ];
    for (key, value) in defaults {
        let yaml_key = Yaml::String(key.to_string());
        if !map.contains_key(&yaml_key) {
            map.insert(yaml_key, value);
        }
    }
}

fn ensure_dns_enhancements(dns: &mut Hash, ipv6_enabled: bool) {
    dns.insert(
        Yaml::String("ipv6".to_string()),
        Yaml::Boolean(ipv6_enabled),
    );
    if !dns.contains_key(&Yaml::String("cache-algorithm".to_string())) {
        dns.insert(
            Yaml::String("cache-algorithm".to_string()),
            Yaml::String("arc".to_string()),
        );
    }
    if !dns.contains_key(&Yaml::String("use-hosts".to_string())) {
        dns.insert(Yaml::String("use-hosts".to_string()), Yaml::Boolean(true));
    }

    let has_nameserver = get_key(dns, "nameserver")
        .and_then(|v| v.as_vec())
        .is_some_and(|v| !v.is_empty());
    if !has_nameserver {
        if !dns.contains_key(&Yaml::String("default-nameserver".to_string())) {
            dns.insert(
                Yaml::String("default-nameserver".to_string()),
                Yaml::Array(vec![
                    Yaml::String("223.5.5.5".to_string()),
                    Yaml::String("119.29.29.29".to_string()),
                ]),
            );
        }
        dns.insert(
            Yaml::String("nameserver".to_string()),
            Yaml::Array(vec![
                Yaml::String("https://dns.alidns.com/dns-query".to_string()),
                Yaml::String("https://doh.pub/dns-query".to_string()),
            ]),
        );
    }

    // Concord defaults `fallback-filter.geoip` to false when omitted (unlike mihomo).
    // Fill an explicit CN GeoIP filter whenever `fallback` is configured without one.
    let has_fallback = get_key(dns, "fallback")
        .and_then(|v| v.as_vec())
        .is_some_and(|v| !v.is_empty());
    if has_fallback && !dns.contains_key(&Yaml::String("fallback-filter".to_string())) {
        let mut filter = Hash::new();
        filter.insert(Yaml::String("geoip".to_string()), Yaml::Boolean(true));
        filter.insert(
            Yaml::String("geoip-code".to_string()),
            Yaml::String("CN".to_string()),
        );
        dns.insert(
            Yaml::String("fallback-filter".to_string()),
            Yaml::Hash(filter),
        );
    }
}

fn sanitize_unified_dns(src_dns: &Hash, ipv6_enabled: bool) -> Yaml {
    let mut dns = src_dns.clone();
    for stripped in [
        "listen",
        "nameserver-policy",
        "respect-rules",
        "proxy-server-nameserver",
        "fake-ip-filter",
        "fake-ip-range",
    ] {
        dns.remove(&Yaml::String(stripped.to_string()));
    }
    // Tide07 operates in pure Windows system-proxy mode (no TUN). Forcing `redir-host`
    // avoids 198.18.x.x fake-ip pollution when a base subscription uses `fake-ip` with
    // stripped/incomplete `fake-ip-filter` entries.
    dns.insert(
        Yaml::String("enhanced-mode".to_string()),
        Yaml::String("redir-host".to_string()),
    );
    ensure_dns_enhancements(&mut dns, ipv6_enabled);
    Yaml::Hash(dns)
}

fn build_default_fallback_dns(ipv6_enabled: bool) -> Yaml {
    let mut dns = Hash::new();
    dns.insert(Yaml::String("enable".to_string()), Yaml::Boolean(true));
    dns.insert(
        Yaml::String("enhanced-mode".to_string()),
        Yaml::String("redir-host".to_string()),
    );
    dns.insert(
        Yaml::String("default-nameserver".to_string()),
        Yaml::Array(vec![
            Yaml::String("223.5.5.5".to_string()),
            Yaml::String("119.29.29.29".to_string()),
        ]),
    );
    dns.insert(
        Yaml::String("nameserver".to_string()),
        Yaml::Array(vec![
            Yaml::String("https://dns.alidns.com/dns-query".to_string()),
            Yaml::String("https://doh.pub/dns-query".to_string()),
        ]),
    );
    dns.insert(
        Yaml::String("fallback".to_string()),
        Yaml::Array(vec![
            Yaml::String("https://1.1.1.1/dns-query".to_string()),
            Yaml::String("https://dns.google/dns-query".to_string()),
        ]),
    );
    ensure_dns_enhancements(&mut dns, ipv6_enabled);
    Yaml::Hash(dns)
}

/// Validates and normalizes a single personal routing whitelist entry.
///
/// Supported formats:
/// - `example.com` (or `*.example.com` / `.example.com`) -> `example.com` (`DOMAIN-SUFFIX`)
/// - `=api.example.com` -> `=api.example.com` (exact `DOMAIN`)
/// - `1.2.3.4` / `10.0.0.0/8` / `2001:db8::/32` -> canonical IP / CIDR (`IP-CIDR` / `IP-CIDR6`)
///
/// Blank lines and `#` comments return `Ok(None)`.
pub fn parse_personal_rule_entry(raw: &str) -> AppResult<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(None);
    }

    if let Some(exact_raw) = trimmed.strip_prefix('=') {
        let host = exact_raw.trim().trim_end_matches('.').to_ascii_lowercase();
        if !is_valid_domain_host(&host) {
            return Err(AppError::InvalidInput(format!(
                "精确域名规则格式无效: {trimmed}"
            )));
        }
        return Ok(Some(format!("={host}")));
    }

    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Ok(Some(ip.to_string()));
    }

    if let Some((ip_part, prefix_part)) = trimmed.split_once('/') {
        let ip = ip_part
            .trim()
            .parse::<IpAddr>()
            .map_err(|_| AppError::InvalidInput(format!("IP/CIDR 规则格式无效: {trimmed}")))?;
        let prefix = prefix_part
            .trim()
            .parse::<u8>()
            .map_err(|_| AppError::InvalidInput(format!("CIDR 前缀长度无效: {trimmed}")))?;
        let max_prefix = match ip {
            IpAddr::V4(_) => 32,
            IpAddr::V6(_) => 128,
        };
        if prefix > max_prefix {
            return Err(AppError::InvalidInput(format!(
                "CIDR 前缀超出范围 (0..={max_prefix}): {trimmed}"
            )));
        }
        // Canonicalize host-length CIDRs (`/32` for IPv4, `/128` for IPv6) to bare IPs
        // so `1.2.3.4` and `1.2.3.4/32` deduplicate and conflict-check identically.
        if prefix == max_prefix {
            return Ok(Some(ip.to_string()));
        }
        return Ok(Some(format!("{ip}/{prefix}")));
    }

    let stripped = trimmed
        .strip_prefix("*.")
        .or_else(|| trimmed.strip_prefix('.'))
        .unwrap_or(trimmed);
    let host = stripped.trim().trim_end_matches('.').to_ascii_lowercase();
    if !is_valid_domain_host(&host) {
        return Err(AppError::InvalidInput(format!(
            "分流规则格式无效（支持域名、=精确域名、IP 或 CIDR）: {trimmed}"
        )));
    }
    Ok(Some(host))
}

fn is_valid_domain_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || !host.contains('.') {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// Validates, normalizes, deduplicates, and enforces mutual exclusion across
/// personal direct/proxy rule lists. Returns an error when the same normalized
/// rule appears in both lists.
pub fn sanitize_personal_rules_pair(
    raw_direct: &[String],
    raw_proxy: &[String],
) -> AppResult<(Vec<String>, Vec<String>)> {
    let mut direct = Vec::new();
    let mut direct_seen = HashSet::new();
    for line in raw_direct {
        if let Some(norm) = parse_personal_rule_entry(line)? {
            if direct_seen.insert(norm.clone()) {
                direct.push(norm);
            }
        }
    }
    if direct.len() > MAX_PERSONAL_RULES_PER_LIST {
        return Err(AppError::InvalidInput(format!(
            "直连白名单最多支持 {MAX_PERSONAL_RULES_PER_LIST} 条规则"
        )));
    }

    let mut proxy = Vec::new();
    let mut proxy_seen = HashSet::new();
    for line in raw_proxy {
        if let Some(norm) = parse_personal_rule_entry(line)? {
            if direct_seen.contains(&norm) {
                return Err(AppError::InvalidInput(format!(
                    "规则「{norm}」同时出现在直连与代理白名单中，请只保留一侧"
                )));
            }
            if proxy_seen.insert(norm.clone()) {
                proxy.push(norm);
            }
        }
    }
    if proxy.len() > MAX_PERSONAL_RULES_PER_LIST {
        return Err(AppError::InvalidInput(format!(
            "代理白名单最多支持 {MAX_PERSONAL_RULES_PER_LIST} 条规则"
        )));
    }

    Ok((direct, proxy))
}

/// Compiles a normalized personal whitelist entry into a Clash/Concord rule string.
pub fn compile_personal_rule(entry: &str, target: &str) -> Option<String> {
    let norm = parse_personal_rule_entry(entry).ok()??;
    if let Some(exact) = norm.strip_prefix('=') {
        return Some(format!("DOMAIN,{exact},{target}"));
    }
    if let Ok(ip) = norm.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => Some(format!("IP-CIDR,{v4}/32,{target},no-resolve")),
            IpAddr::V6(v6) => Some(format!("IP-CIDR6,{v6}/128,{target},no-resolve")),
        };
    }
    if let Some((ip_part, prefix_part)) = norm.split_once('/') {
        let ip = ip_part.parse::<IpAddr>().ok()?;
        let prefix = prefix_part.parse::<u8>().ok()?;
        return match ip {
            IpAddr::V4(v4) => Some(format!("IP-CIDR,{v4}/{prefix},{target},no-resolve")),
            IpAddr::V6(v6) => Some(format!("IP-CIDR6,{v6}/{prefix},{target},no-resolve")),
        };
    }
    Some(format!("DOMAIN-SUFFIX,{norm},{target}"))
}

/// Computes a specificity sort key (higher = more specific) so exact domains
/// (`=api.example.com`) and longer CIDR prefixes (`/32` before `/8`) or deeper
/// domain suffixes (`sub.example.com` before `example.com`) always match first,
/// regardless of which list (DIRECT vs PROXY) they belong to.
fn personal_rule_specificity(norm: &str) -> (u8, usize) {
    if let Some(exact) = norm.strip_prefix('=') {
        return (3, exact.len());
    }
    if let Ok(ip) = norm.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(_) => (2, 32),
            IpAddr::V6(_) => (2, 128),
        };
    }
    if let Some((_ip, prefix)) = norm.split_once('/') {
        let bits = prefix.parse::<usize>().unwrap_or(0);
        return (2, bits);
    }
    (1, norm.len())
}

/// Compiles and orders personal DIRECT + PROXY rules by descending specificity
/// (exact DOMAIN > longer IP/CIDR > deeper DOMAIN-SUFFIX; stable within ties).
fn compile_ordered_personal_rules(
    direct_rules: &[String],
    proxy_rules: &[String],
    proxy_target: Option<&str>,
) -> Vec<String> {
    let mut items: Vec<((u8, usize), usize, String)> = Vec::new();
    let mut seq = 0usize;
    for entry in direct_rules {
        if let Ok(Some(norm)) = parse_personal_rule_entry(entry) {
            if let Some(compiled) = compile_personal_rule(&norm, "DIRECT") {
                items.push((personal_rule_specificity(&norm), seq, compiled));
                seq += 1;
            }
        }
    }
    if let Some(target) = proxy_target {
        for entry in proxy_rules {
            if let Ok(Some(norm)) = parse_personal_rule_entry(entry) {
                if let Some(compiled) = compile_personal_rule(&norm, target) {
                    items.push((personal_rule_specificity(&norm), seq, compiled));
                    seq += 1;
                }
            }
        }
    }
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    items.into_iter().map(|(_, _, rule)| rule).collect()
}

/// Applies silent connection enhancements, IPv6 preference, and personal routing
/// rules to a single-profile (non-pool) admitted Clash YAML without clobbering
/// the subscription's own DNS/groups/rules.
pub fn apply_single_profile_tuning(raw_yaml: &str, tuning: &NetworkTuning) -> AppResult<String> {
    let mut docs = YamlLoader::load_from_str(raw_yaml)
        .map_err(|err| AppError::InvalidInput(format!("解析单订阅配置失败: {err}")))?;
    let Some(mut doc) = docs.drain(..).next() else {
        return Err(AppError::InvalidInput("单订阅 YAML 内容为空".to_string()));
    };
    let map = match &mut doc {
        Yaml::Hash(map) => map,
        _ => {
            return Err(AppError::InvalidInput(
                "单订阅配置顶层必须是 YAML 映射对象".to_string(),
            ));
        }
    };

    apply_connection_enhancements(map, tuning.ipv6_enabled);

    if let Some(Yaml::Hash(dns_map)) = map.get_mut(&Yaml::String("dns".to_string())) {
        ensure_dns_enhancements(dns_map, tuning.ipv6_enabled);
    }

    if !tuning.direct_rules.is_empty() || !tuning.proxy_rules.is_empty() {
        let primary_proxy_group = find_primary_proxy_group(map);
        let compiled = compile_ordered_personal_rules(
            &tuning.direct_rules,
            &tuning.proxy_rules,
            primary_proxy_group.as_deref(),
        );
        if !compiled.is_empty() {
            let mut injected: Vec<Yaml> = compiled.into_iter().map(Yaml::String).collect();
            let existing = map
                .remove(&Yaml::String("rules".to_string()))
                .and_then(|v| v.into_vec())
                .unwrap_or_default();
            injected.extend(existing);
            map.insert(Yaml::String("rules".to_string()), Yaml::Array(injected));
        }
    }

    let mut out = String::new();
    let mut emitter = YamlEmitter::new(&mut out);
    emitter
        .dump(&doc)
        .map_err(|err| AppError::Internal(format!("序列化单订阅配置失败: {err}")))?;
    Ok(out)
}

fn find_primary_proxy_group(map: &Hash) -> Option<String> {
    let groups = get_key(map, "proxy-groups")?.as_vec()?;
    let mut fallback_name: Option<String> = None;
    for g in groups {
        let Some(gm) = g.as_hash() else { continue };
        let Some(name) = get_key(gm, "name").and_then(|v| v.as_str()) else {
            continue;
        };
        if name.trim().is_empty() || name.contains(',') || name.chars().any(char::is_control) {
            continue;
        }
        let hidden = get_key(gm, "hidden")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if hidden || name.eq_ignore_ascii_case("GLOBAL") {
            continue;
        }
        if fallback_name.is_none() {
            fallback_name = Some(name.to_string());
        }
        let gtype = get_key(gm, "type")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if gtype.eq_ignore_ascii_case("select") {
            return Some(name.to_string());
        }
    }
    fallback_name
}

fn build_unified_proxy_groups(node_names: &[String]) -> Yaml {
    let mut proxy_members = Vec::with_capacity(node_names.len() + 1);
    proxy_members.push(Yaml::String(UNIFIED_AUTO_GROUP.to_string()));
    for name in node_names {
        proxy_members.push(Yaml::String(name.clone()));
    }

    let mut proxy_group = Hash::new();
    proxy_group.insert(
        Yaml::String("name".to_string()),
        Yaml::String(UNIFIED_PROXY_GROUP.to_string()),
    );
    proxy_group.insert(
        Yaml::String("type".to_string()),
        Yaml::String("select".to_string()),
    );
    proxy_group.insert(
        Yaml::String("proxies".to_string()),
        Yaml::Array(proxy_members),
    );

    // Dedicated AI group defaults to PROXY (zero-config), allowing users to pin a
    // non-HK node (e.g. JP/US/SG) for ChatGPT/Gemini/Claude without slowing daily browsing.
    let mut ai_members = Vec::with_capacity(node_names.len() + 2);
    ai_members.push(Yaml::String(UNIFIED_PROXY_GROUP.to_string()));
    ai_members.push(Yaml::String(UNIFIED_AUTO_GROUP.to_string()));
    for name in node_names {
        ai_members.push(Yaml::String(name.clone()));
    }

    let mut ai_group = Hash::new();
    ai_group.insert(
        Yaml::String("name".to_string()),
        Yaml::String(UNIFIED_AI_GROUP.to_string()),
    );
    ai_group.insert(
        Yaml::String("type".to_string()),
        Yaml::String("select".to_string()),
    );
    ai_group.insert(Yaml::String("proxies".to_string()), Yaml::Array(ai_members));

    // Dedicated Steam group defaults to PROXY (with DIRECT one click away for CN store
    // checkout) while game download CDNs and desktop client `api.steampowered.com` stay DIRECT.
    let mut steam_members = Vec::with_capacity(node_names.len() + 3);
    steam_members.push(Yaml::String(UNIFIED_PROXY_GROUP.to_string()));
    steam_members.push(Yaml::String("DIRECT".to_string()));
    steam_members.push(Yaml::String(UNIFIED_AUTO_GROUP.to_string()));
    for name in node_names {
        steam_members.push(Yaml::String(name.clone()));
    }

    let mut steam_group = Hash::new();
    steam_group.insert(
        Yaml::String("name".to_string()),
        Yaml::String(UNIFIED_STEAM_GROUP.to_string()),
    );
    steam_group.insert(
        Yaml::String("type".to_string()),
        Yaml::String("select".to_string()),
    );
    steam_group.insert(
        Yaml::String("proxies".to_string()),
        Yaml::Array(steam_members),
    );

    let auto_members: Vec<Yaml> = node_names.iter().map(|n| Yaml::String(n.clone())).collect();
    let mut auto_group = Hash::new();
    auto_group.insert(
        Yaml::String("name".to_string()),
        Yaml::String(UNIFIED_AUTO_GROUP.to_string()),
    );
    // Concord's built-in model-free `smart` group combines probe delay with failure
    // decay, remembers the best node per site for 1h, and fails over across up to 5
    // members within 5s on dial/TLS errors.
    auto_group.insert(
        Yaml::String("type".to_string()),
        Yaml::String("smart".to_string()),
    );
    auto_group.insert(
        Yaml::String("url".to_string()),
        Yaml::String("http://www.gstatic.com/generate_204".to_string()),
    );
    auto_group.insert(Yaml::String("interval".to_string()), Yaml::Integer(300));
    auto_group.insert(Yaml::String("tolerance".to_string()), Yaml::Integer(50));
    auto_group.insert(Yaml::String("lazy".to_string()), Yaml::Boolean(true));
    auto_group.insert(
        Yaml::String("proxies".to_string()),
        Yaml::Array(auto_members),
    );

    Yaml::Array(vec![
        Yaml::Hash(proxy_group),
        Yaml::Hash(ai_group),
        Yaml::Hash(steam_group),
        Yaml::Hash(auto_group),
    ])
}

fn build_preset_rules(
    preset: RulesetPreset,
    direct_rules: &[String],
    proxy_rules: &[String],
) -> Yaml {
    match preset {
        RulesetPreset::BuiltinV1 => {
            let private_rules = [
                // 1. Local / private networks, virtual LAN (Tailscale/CGNAT), and Windows NCSI probes
                "GEOSITE,private,DIRECT",
                "GEOIP,private,DIRECT,no-resolve",
                "IP-CIDR,100.64.0.0/10,DIRECT,no-resolve",
                "IP-CIDR,224.0.0.0/4,DIRECT,no-resolve",
                "IP-CIDR6,fe80::/10,DIRECT,no-resolve",
                "DOMAIN-SUFFIX,local,DIRECT",
                "DOMAIN-SUFFIX,ts.net,DIRECT",
                "DOMAIN-SUFFIX,msftconnecttest.com,DIRECT",
                "DOMAIN-SUFFIX,msftncsi.com,DIRECT",
            ];
            let layered_rules = [
                // 2. Dedicated AI services (keeps auth/voice/API on one consistent non-HK exit)
                "GEOSITE,openai,AI",
                "GEOSITE,anthropic,AI",
                "GEOSITE,google-gemini,AI",
                "GEOSITE,perplexity,AI",
                "DOMAIN-SUFFIX,chatgpt.com,AI",
                "DOMAIN-SUFFIX,sora.com,AI",
                "DOMAIN-SUFFIX,oaistatic.com,AI",
                "DOMAIN-SUFFIX,oaiusercontent.com,AI",
                "DOMAIN-SUFFIX,chatgpt.livekit.cloud,AI",
                "DOMAIN,openai-api.arkoselabs.com,AI",
                "DOMAIN-SUFFIX,claude.ai,AI",
                "DOMAIN-SUFFIX,claude.com,AI",
                "DOMAIN-SUFFIX,anthropic.com,AI",
                "DOMAIN-SUFFIX,perplexity.ai,AI",
                "DOMAIN-SUFFIX,pplx.ai,AI",
                "DOMAIN-SUFFIX,gemini.google.com,AI",
                "DOMAIN-SUFFIX,aistudio.google.com,AI",
                "DOMAIN-SUFFIX,generativelanguage.googleapis.com,AI",
                // 3. Steam: keep desktop client API & game download CDNs DIRECT; route store/community/external API to STEAM
                "AND,((PROCESS-NAME,steam.exe),(DOMAIN,api.steampowered.com)),DIRECT",
                "AND,((PROCESS-NAME,steamwebhelper.exe),(DOMAIN,api.steampowered.com)),DIRECT",
                "GEOSITE,steam@cn,DIRECT",
                "DOMAIN-SUFFIX,steamcontent.com,DIRECT",
                "DOMAIN-SUFFIX,content.steamchina.com,DIRECT",
                "DOMAIN-SUFFIX,dl.steam.clngaa.com,DIRECT",
                "DOMAIN-SUFFIX,st.dl.bscstorage.net,DIRECT",
                "DOMAIN-SUFFIX,xz.pphimalayanrt.com,DIRECT",
                "DOMAIN,api.steampowered.com,STEAM",
                "GEOSITE,steam,STEAM",
                "DOMAIN-SUFFIX,steamcommunity.com,STEAM",
                "DOMAIN-SUFFIX,steampowered.com,STEAM",
                "DOMAIN-SUFFIX,steamstatic.com,STEAM",
                "DOMAIN-SUFFIX,steam-chat.com,STEAM",
                "DOMAIN-SUFFIX,steam-api.com,STEAM",
                "DOMAIN-SUFFIX,s.team,STEAM",
                "DOMAIN-SUFFIX,steamcommunity-a.akamaihd.net,STEAM",
                "DOMAIN-SUFFIX,steamstore-a.akamaihd.net,STEAM",
                "DOMAIN-SUFFIX,steamusercontent-a.akamaihd.net,STEAM",
                "DOMAIN-SUFFIX,steamuserimages-a.akamaihd.net,STEAM",
                "DOMAIN-SUFFIX,steamvideo-a.akamaihd.net,STEAM",
                // 4. Explicit overseas / proxy-required traffic (matched before GEOIP,CN to prevent DNS-poisoning misroutes)
                "IP-CIDR,91.108.0.0/16,PROXY,no-resolve",
                "IP-CIDR,149.154.160.0/20,PROXY,no-resolve",
                "IP-CIDR,5.28.192.0/18,PROXY,no-resolve",
                "IP-CIDR,109.239.140.0/24,PROXY,no-resolve",
                "IP-CIDR6,2001:67c:4e8::/48,PROXY,no-resolve",
                "IP-CIDR6,2001:b28:f23c::/47,PROXY,no-resolve",
                "IP-CIDR6,2001:b28:f23f::/48,PROXY,no-resolve",
                "IP-CIDR6,2a0a:f280::/29,PROXY,no-resolve",
                "GEOSITE,telegram,PROXY",
                "GEOSITE,github,PROXY",
                "GEOSITE,google,PROXY",
                "GEOSITE,gfw,PROXY",
                "GEOSITE,geolocation-!cn,PROXY",
                // 5. Mainland China & domestic CDN mirrors (Apple/Microsoft CN)
                "GEOSITE,apple-cn,DIRECT",
                "GEOSITE,microsoft@cn,DIRECT",
                "GEOSITE,cn,DIRECT",
                "DOMAIN-SUFFIX,cn,DIRECT",
                "DOMAIN-KEYWORD,-cn,DIRECT",
                // 6. Fallback IP & final catch-all
                "GEOIP,CN,DIRECT",
                "MATCH,PROXY",
            ];
            let mut combined = Vec::with_capacity(
                private_rules.len() + direct_rules.len() + proxy_rules.len() + layered_rules.len(),
            );
            for r in private_rules {
                combined.push(Yaml::String(r.to_string()));
            }
            // Personal routing overrides take precedence immediately after private/LAN/NCSI,
            // ordered by descending specificity (exact DOMAIN > longer IP/CIDR > deeper suffix).
            for rule in
                compile_ordered_personal_rules(direct_rules, proxy_rules, Some(UNIFIED_PROXY_GROUP))
            {
                combined.push(Yaml::String(rule));
            }
            for r in layered_rules {
                combined.push(Yaml::String(r.to_string()));
            }
            Yaml::Array(combined)
        }
    }
}

fn get_key<'a>(map: &'a Hash, key: &str) -> Option<&'a Yaml> {
    map.get(&Yaml::String(key.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUB_A: &str = r#"
dns:
  enable: true
  listen: 0.0.0.0:53
  nameserver:
    - 1.1.1.1
proxies:
  - name: "🇭🇰 香港Y01 | IEPL"
    type: ss
    server: 1.1.1.1
    port: 443
    cipher: aes-128-gcm
    password: a
  - name: "❇️白羊座-A(通用)"
    type: ss
    server: 1.1.1.2
    port: 443
    cipher: aes-128-gcm
    password: a
  - name: "🇨🇳 Taiwan 01"
    type: ss
    server: 1.1.1.3
    port: 443
    cipher: aes-128-gcm
    password: a
"#;

    const SUB_B: &str = r#"
dns:
  enable: true
  nameserver:
    - 8.8.8.8
proxies:
  - name: "🇭🇰 Hong Kong 01"
    type: ss
    server: 2.2.2.2
    port: 443
    cipher: aes-128-gcm
    password: b
  - name: "🇭🇰 Hong Kong 02"
    type: ss
    server: 2.2.2.3
    port: 443
    cipher: aes-128-gcm
    password: b
"#;

    #[test]
    fn normalizes_names_to_sub_country_seq_and_filters_unrecognized_nodes() {
        assert_eq!(detect_country_code("🇨🇳 Taiwan 01"), Some("TW"));
        assert_eq!(detect_country_code("🇬🇧英国-AI(流量)"), Some("UK"));
        assert_eq!(detect_country_code("🇯🇵 日本Y05 | 下载专用"), Some("JP"));
        assert_eq!(detect_country_code("❇️白羊座-A(通用)"), None);
        assert_eq!(detect_country_code("剩余流量: 100GB"), None);

        let sources = vec![
            PoolSource {
                id: "p-a".into(),
                name: "Alpha".into(),
                admitted_yaml: SUB_A.into(),
            },
            PoolSource {
                id: "p-b".into(),
                name: "Beta".into(),
                admitted_yaml: SUB_B.into(),
            },
        ];

        let composed = compose_pool_yaml(&sources, Some("p-b"), RulesetPreset::BuiltinV1).unwrap();
        assert_eq!(composed.effective_base_profile_id.as_deref(), Some("p-b"));
        assert_eq!(composed.node_owner_map.len(), 4);
        assert_eq!(
            composed
                .node_owner_map
                .get("[Alpha] HK 01")
                .map(String::as_str),
            Some("p-a")
        );
        assert_eq!(
            composed
                .node_original_names
                .get("[Alpha] HK 01")
                .map(String::as_str),
            Some("🇭🇰 香港Y01 | IEPL")
        );
        assert_eq!(
            composed
                .node_owner_map
                .get("[Alpha] TW 01")
                .map(String::as_str),
            Some("p-a")
        );
        assert_eq!(
            composed
                .node_owner_map
                .get("[Beta] HK 01")
                .map(String::as_str),
            Some("p-b")
        );
        assert_eq!(
            composed
                .node_owner_map
                .get("[Beta] HK 02")
                .map(String::as_str),
            Some("p-b")
        );

        let doc = &YamlLoader::load_from_str(&composed.yaml).unwrap()[0];
        let map = doc.as_hash().unwrap();
        let dns = get_key(map, "dns").unwrap().as_hash().unwrap();
        let ns = get_key(dns, "nameserver").unwrap().as_vec().unwrap();
        assert_eq!(ns[0].as_str(), Some("8.8.8.8"));
        assert!(get_key(dns, "listen").is_none());
    }

    #[test]
    fn restricts_non_base_hosts_to_contributed_node_servers_and_cname_targets() {
        let base_yaml = r#"
hosts:
  base.internal: 10.0.0.1
proxies:
  - name: "🇭🇰 HK Base"
    type: ss
    server: hk.base.test
    port: 443
"#;
        let peer_yaml = r#"
hosts:
  jp.peer.test: cname.peer.test
  cname.peer.test: 203.0.113.10
  unrelated.example.com: 1.2.3.4
  "*.wildcard.example.com": 1.2.3.5
proxies:
  - name: "🇯🇵 JP Peer"
    type: ss
    server: jp.peer.test
    port: 443
"#;
        let empty_contributor_yaml = r#"
hosts:
  ghost.example.com: 9.9.9.9
proxies:
  - name: "剩余流量: 100GB"
    type: ss
    server: ghost.example.com
    port: 443
"#;

        let sources = vec![
            PoolSource {
                id: "p-base".into(),
                name: "Base".into(),
                admitted_yaml: base_yaml.into(),
            },
            PoolSource {
                id: "p-peer".into(),
                name: "Peer".into(),
                admitted_yaml: peer_yaml.into(),
            },
            PoolSource {
                id: "p-empty".into(),
                name: "Empty".into(),
                admitted_yaml: empty_contributor_yaml.into(),
            },
        ];

        let composed =
            compose_pool_yaml(&sources, Some("p-base"), RulesetPreset::BuiltinV1).unwrap();
        let doc = &YamlLoader::load_from_str(&composed.yaml).unwrap()[0];
        let map = doc.as_hash().unwrap();
        let hosts = get_key(map, "hosts").unwrap().as_hash().unwrap();

        // Base hosts preserved.
        assert_eq!(
            get_key(hosts, "base.internal").and_then(|v| v.as_str()),
            Some("10.0.0.1")
        );
        // Peer contributed node server + its CNAME target are allowed.
        assert_eq!(
            get_key(hosts, "jp.peer.test").and_then(|v| v.as_str()),
            Some("cname.peer.test")
        );
        assert_eq!(
            get_key(hosts, "cname.peer.test").and_then(|v| v.as_str()),
            Some("203.0.113.10")
        );
        // Unrelated domain, wildcard, and zero-node profile hosts are rejected.
        assert!(get_key(hosts, "unrelated.example.com").is_none());
        assert!(get_key(hosts, "*.wildcard.example.com").is_none());
        assert!(get_key(hosts, "ghost.example.com").is_none());
    }

    #[test]
    fn enforces_strict_three_hop_cname_limit_regardless_of_key_order_or_cycles() {
        let base_yaml = r#"
proxies:
  - name: "🇭🇰 HK Base"
    type: ss
    server: hk.base.test
    port: 443
"#;
        // Forward 4-hop chain (a -> b -> c -> d -> e) + reverse 3-hop chain + cycle.
        let peer_yaml = r#"
hosts:
  a.peer.test: b.peer.test
  b.peer.test: c.peer.test
  c.peer.test: d.peer.test
  d.peer.test: e.peer.test
  e.peer.test: 203.0.113.50
  r3.peer.test: 203.0.113.60
  r2.peer.test: r3.peer.test
  r1.peer.test: r2.peer.test
  r0.peer.test: r1.peer.test
  cyc1.peer.test: cyc2.peer.test
  cyc2.peer.test: cyc1.peer.test
proxies:
  - name: "🇯🇵 JP Forward"
    type: ss
    server: a.peer.test
    port: 443
  - name: "🇸🇬 SG Reverse"
    type: ss
    server: r0.peer.test
    port: 443
  - name: "🇺🇸 US Cycle"
    type: ss
    server: cyc1.peer.test
    port: 443
"#;

        let sources = vec![
            PoolSource {
                id: "p-base".into(),
                name: "Base".into(),
                admitted_yaml: base_yaml.into(),
            },
            PoolSource {
                id: "p-peer".into(),
                name: "Peer".into(),
                admitted_yaml: peer_yaml.into(),
            },
        ];

        let composed =
            compose_pool_yaml(&sources, Some("p-base"), RulesetPreset::BuiltinV1).unwrap();
        let doc = &YamlLoader::load_from_str(&composed.yaml).unwrap()[0];
        let map = doc.as_hash().unwrap();
        let hosts = get_key(map, "hosts").unwrap().as_hash().unwrap();

        // Forward chain: hop 0 (a), hop 1 (b), hop 2 (c), hop 3 (d) admitted; hop 4 (e) rejected.
        assert!(get_key(hosts, "a.peer.test").is_some());
        assert!(get_key(hosts, "b.peer.test").is_some());
        assert!(get_key(hosts, "c.peer.test").is_some());
        assert!(get_key(hosts, "d.peer.test").is_some());
        assert!(get_key(hosts, "e.peer.test").is_none());

        // Reverse-ordered 3-hop chain: all 3 hops admitted.
        assert!(get_key(hosts, "r0.peer.test").is_some());
        assert!(get_key(hosts, "r1.peer.test").is_some());
        assert!(get_key(hosts, "r2.peer.test").is_some());
        assert!(get_key(hosts, "r3.peer.test").is_some());

        // Cyclic chain terminates cleanly and admits cycle members.
        assert!(get_key(hosts, "cyc1.peer.test").is_some());
        assert!(get_key(hosts, "cyc2.peer.test").is_some());
    }

    #[test]
    fn enforces_redir_host_and_layered_ai_proxy_cn_preset_order() {
        let fake_ip_sub = r#"
dns:
  enable: true
  enhanced-mode: fake-ip
  fake-ip-range: 198.18.0.1/16
  fake-ip-filter:
    - "*.lan"
  nameserver:
    - 223.5.5.5
proxies:
  - name: "🇭🇰 HK 01"
    type: ss
    server: 1.1.1.1
    port: 443
"#;
        let composed = compose_pool_yaml(
            &[PoolSource {
                id: "p-1".into(),
                name: "Sub".into(),
                admitted_yaml: fake_ip_sub.into(),
            }],
            Some("p-1"),
            RulesetPreset::BuiltinV1,
        )
        .unwrap();

        let doc = &YamlLoader::load_from_str(&composed.yaml).unwrap()[0];
        let map = doc.as_hash().unwrap();

        let dns = get_key(map, "dns").unwrap().as_hash().unwrap();
        assert_eq!(
            get_key(dns, "enhanced-mode").and_then(|v| v.as_str()),
            Some("redir-host")
        );
        assert!(get_key(dns, "fake-ip-range").is_none());
        assert!(get_key(dns, "fake-ip-filter").is_none());

        let groups = get_key(map, "proxy-groups").unwrap().as_vec().unwrap();
        let group_names: Vec<&str> = groups
            .iter()
            .filter_map(|g| get_key(g.as_hash()?, "name")?.as_str())
            .collect();
        assert_eq!(group_names, vec!["PROXY", "AI", "STEAM", "AUTO"]);

        let ai_proxies = get_key(groups[1].as_hash().unwrap(), "proxies")
            .unwrap()
            .as_vec()
            .unwrap();
        assert_eq!(ai_proxies[0].as_str(), Some("PROXY"));

        let steam_proxies = get_key(groups[2].as_hash().unwrap(), "proxies")
            .unwrap()
            .as_vec()
            .unwrap();
        assert_eq!(steam_proxies[0].as_str(), Some("PROXY"));
        assert_eq!(steam_proxies[1].as_str(), Some("DIRECT"));

        let rules: Vec<&str> = get_key(map, "rules")
            .unwrap()
            .as_vec()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        let pos = |needle: &str| {
            rules
                .iter()
                .position(|r| *r == needle)
                .expect("missing rule")
        };
        assert!(pos("GEOSITE,private,DIRECT") < pos("GEOSITE,openai,AI"));
        assert!(
            pos("AND,((PROCESS-NAME,steam.exe),(DOMAIN,api.steampowered.com)),DIRECT")
                < pos("DOMAIN,api.steampowered.com,STEAM")
        );
        assert!(pos("GEOSITE,steam@cn,DIRECT") < pos("GEOSITE,steam,STEAM"));
        assert!(pos("GEOSITE,steam,STEAM") < pos("GEOSITE,gfw,PROXY"));
        assert!(pos("GEOSITE,geolocation-!cn,PROXY") < pos("GEOSITE,cn,DIRECT"));
        assert!(pos("GEOSITE,cn,DIRECT") < pos("GEOIP,CN,DIRECT"));
        assert!(pos("GEOIP,CN,DIRECT") < pos("MATCH,PROXY"));
    }

    #[test]
    fn enhances_connection_settings_dns_and_smart_auto_group() {
        let fallback_no_filter_sub = r#"
dns:
  enable: true
  nameserver:
    - 223.5.5.5
  fallback:
    - https://1.1.1.1/dns-query
proxies:
  - name: "🇭🇰 HK 01"
    type: ss
    server: 1.1.1.1
    port: 443
"#;
        let composed = compose_pool_yaml_with_tuning(
            &[PoolSource {
                id: "p-1".into(),
                name: "Sub".into(),
                admitted_yaml: fallback_no_filter_sub.into(),
            }],
            Some("p-1"),
            RulesetPreset::BuiltinV1,
            &NetworkTuning {
                ipv6_enabled: false,
                direct_rules: vec![],
                proxy_rules: vec![],
            },
        )
        .unwrap();

        let doc = &YamlLoader::load_from_str(&composed.yaml).unwrap()[0];
        let map = doc.as_hash().unwrap();
        assert_eq!(get_key(map, "ipv6").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(
            get_key(map, "tcp-concurrent").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            get_key(map, "unified-delay").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            get_key(map, "keep-alive-idle").and_then(|v| v.as_i64()),
            Some(30)
        );
        assert_eq!(
            get_key(map, "keep-alive-interval").and_then(|v| v.as_i64()),
            Some(15)
        );

        let dns = get_key(map, "dns").unwrap().as_hash().unwrap();
        assert_eq!(get_key(dns, "ipv6").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(
            get_key(dns, "cache-algorithm").and_then(|v| v.as_str()),
            Some("arc")
        );
        assert_eq!(
            get_key(dns, "use-hosts").and_then(|v| v.as_bool()),
            Some(true)
        );
        let filter = get_key(dns, "fallback-filter").unwrap().as_hash().unwrap();
        assert_eq!(
            get_key(filter, "geoip").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            get_key(filter, "geoip-code").and_then(|v| v.as_str()),
            Some("CN")
        );

        let groups = get_key(map, "proxy-groups").unwrap().as_vec().unwrap();
        let auto_group = groups[3].as_hash().unwrap();
        assert_eq!(
            get_key(auto_group, "name").and_then(|v| v.as_str()),
            Some("AUTO")
        );
        assert_eq!(
            get_key(auto_group, "type").and_then(|v| v.as_str()),
            Some("smart")
        );
        assert_eq!(
            get_key(auto_group, "lazy").and_then(|v| v.as_bool()),
            Some(true)
        );

        // When base subscription omits `dns`, default DoH + fallback-filter + ARC cache are injected.
        let no_dns_sub = r#"
proxies:
  - name: "🇯🇵 JP 01"
    type: ss
    server: 1.1.1.1
    port: 443
"#;
        let composed_no_dns = compose_pool_yaml_with_tuning(
            &[PoolSource {
                id: "p-2".into(),
                name: "NoDns".into(),
                admitted_yaml: no_dns_sub.into(),
            }],
            Some("p-2"),
            RulesetPreset::BuiltinV1,
            &NetworkTuning {
                ipv6_enabled: true,
                direct_rules: vec![],
                proxy_rules: vec![],
            },
        )
        .unwrap();
        let doc2 = &YamlLoader::load_from_str(&composed_no_dns.yaml).unwrap()[0];
        let map2 = doc2.as_hash().unwrap();
        assert_eq!(get_key(map2, "ipv6").and_then(|v| v.as_bool()), Some(true));
        let dns2 = get_key(map2, "dns").unwrap().as_hash().unwrap();
        assert_eq!(get_key(dns2, "ipv6").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(
            get_key(dns2, "cache-algorithm").and_then(|v| v.as_str()),
            Some("arc")
        );
        assert!(get_key(dns2, "nameserver")
            .and_then(|v| v.as_vec())
            .is_some_and(|v| v
                .iter()
                .any(|x| x.as_str() == Some("https://dns.alidns.com/dns-query"))));
        assert!(get_key(dns2, "fallback-filter").is_some());
    }

    #[test]
    fn parses_validates_and_injects_personal_routing_rules_in_pool_and_single_profile() {
        let (direct, proxy) = sanitize_personal_rules_pair(
            &[
                "  # comment".into(),
                "".into(),
                "*.Internal.Corp".into(),
                "=SSO.Example.Com.".into(),
                "192.168.50.10".into(),
                "10.20.0.0/16".into(),
                "internal.corp".into(), // duplicate
            ],
            &["Example.Org".into(), "2001:db8::/32".into()],
        )
        .unwrap();

        assert_eq!(
            direct,
            vec![
                "internal.corp",
                "=sso.example.com",
                "192.168.50.10",
                "10.20.0.0/16"
            ]
        );
        assert_eq!(proxy, vec!["example.org", "2001:db8::/32"]);

        // Mutual exclusion check
        assert!(sanitize_personal_rules_pair(
            &["conflict.example.com".into()],
            &["CONFLICT.EXAMPLE.COM".into()]
        )
        .is_err());

        // Malformed entry rejection
        assert!(parse_personal_rule_entry("not_a_valid_rule").is_err());
        assert!(parse_personal_rule_entry("10.0.0.0/99").is_err());

        let tuning = NetworkTuning {
            ipv6_enabled: false,
            direct_rules: direct,
            proxy_rules: proxy,
        };

        // Pool mode precedence: after private/NCSI, before AI/Steam/CN
        let composed = compose_pool_yaml_with_tuning(
            &[PoolSource {
                id: "p-1".into(),
                name: "Sub".into(),
                admitted_yaml: SUB_A.into(),
            }],
            Some("p-1"),
            RulesetPreset::BuiltinV1,
            &tuning,
        )
        .unwrap();
        let doc = &YamlLoader::load_from_str(&composed.yaml).unwrap()[0];
        let rules: Vec<&str> = get_key(doc.as_hash().unwrap(), "rules")
            .unwrap()
            .as_vec()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        let pos = |needle: &str| rules.iter().position(|r| *r == needle).expect(needle);
        assert!(
            pos("DOMAIN-SUFFIX,msftncsi.com,DIRECT") < pos("DOMAIN-SUFFIX,internal.corp,DIRECT")
        );
        assert!(pos("DOMAIN,sso.example.com,DIRECT") < pos("GEOSITE,openai,AI"));
        assert!(pos("IP-CIDR,192.168.50.10/32,DIRECT,no-resolve") < pos("GEOSITE,openai,AI"));
        assert!(pos("IP-CIDR,10.20.0.0/16,DIRECT,no-resolve") < pos("GEOSITE,openai,AI"));
        assert!(pos("DOMAIN-SUFFIX,example.org,PROXY") < pos("GEOSITE,openai,AI"));
        assert!(pos("IP-CIDR6,2001:db8::/32,PROXY,no-resolve") < pos("GEOSITE,openai,AI"));

        // Single-profile mode injection
        let single_yaml = r#"
proxies:
  - name: "Node A"
    type: ss
    server: 1.1.1.1
    port: 443
proxy-groups:
  - name: "MainSelect"
    type: select
    proxies:
      - "Node A"
rules:
  - "MATCH,MainSelect"
"#;
        let tuned_single = apply_single_profile_tuning(single_yaml, &tuning).unwrap();
        let sdoc = &YamlLoader::load_from_str(&tuned_single).unwrap()[0];
        let smap = sdoc.as_hash().unwrap();
        assert_eq!(
            get_key(smap, "tcp-concurrent").and_then(|v| v.as_bool()),
            Some(true)
        );
        let srules: Vec<&str> = get_key(smap, "rules")
            .unwrap()
            .as_vec()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert_eq!(srules[0], "DOMAIN,sso.example.com,DIRECT");
        assert!(srules.contains(&"DOMAIN-SUFFIX,internal.corp,DIRECT"));
        assert!(srules.contains(&"DOMAIN-SUFFIX,example.org,MainSelect"));
        assert_eq!(srules.last().copied(), Some("MATCH,MainSelect"));

        // Host-length CIDR canonicalization (`/32` == bare IP) & specificity ordering
        assert_eq!(
            parse_personal_rule_entry("1.2.3.4/32").unwrap().as_deref(),
            Some("1.2.3.4")
        );
        assert!(sanitize_personal_rules_pair(&["1.2.3.4".into()], &["1.2.3.4/32".into()]).is_err());

        // Exact PROXY rule beats suffix DIRECT rule on the same parent domain
        let ordered = compile_ordered_personal_rules(
            &["example.com".into(), "10.0.0.0/8".into()],
            &["=api.example.com".into(), "10.0.0.1".into()],
            Some("PROXY"),
        );
        let opos = |needle: &str| ordered.iter().position(|r| r == needle).expect(needle);
        assert!(opos("DOMAIN,api.example.com,PROXY") < opos("DOMAIN-SUFFIX,example.com,DIRECT"));
        assert!(
            opos("IP-CIDR,10.0.0.1/32,PROXY,no-resolve")
                < opos("IP-CIDR,10.0.0.0/8,DIRECT,no-resolve")
        );
    }
}
