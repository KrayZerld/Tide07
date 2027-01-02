use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::IpAddr;
use std::path::Path;

use serde::{Deserialize, Serialize};
use yaml_rust2::{yaml::Hash, Yaml, YamlEmitter, YamlLoader};

use crate::atomic_json::write_bytes_atomic;
use crate::error::{AppError, AppResult};

pub const UNIFIED_PROXY_GROUP: &str = "PROXY";
pub const UNIFIED_AI_GROUP: &str = "AI";
pub const UNIFIED_STEAM_GROUP: &str = "STEAM";
pub const UNIFIED_AUTO_GROUP: &str = "AUTO";

/// Embedded default routing ruleset (single source of truth compiled from `rules/ruleset.yaml`).
pub const BUILTIN_RULESET_YAML: &str = include_str!("../../../rules/ruleset.yaml");
pub const RULESET_SCHEMA_VERSION: u32 = 1;
pub const MAX_RULESET_BYTES: usize = 1024 * 1024;
const MAX_RULESET_ENTRIES: usize = 10_000;
const ALLOWED_RULE_TARGETS: &[&str] = &["DIRECT", "PROXY", "AI", "STEAM", "REJECT"];

const MAX_PERSONAL_RULES_PER_LIST: usize = 512;

/// Parsed external/hot-updatable routing ruleset (`rules/ruleset.yaml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalRuleset {
    pub version: u32,
    pub revision: u32,
    pub rules: Vec<String>,
}

/// Validates and parses raw `ruleset.yaml` bytes (used by both offline loader and remote updater).
pub fn parse_and_validate_ruleset_bytes(bytes: &[u8]) -> AppResult<ExternalRuleset> {
    if bytes.is_empty() {
        return Err(AppError::InvalidInput("ruleset.yaml 内容为空".to_string()));
    }
    if bytes.len() > MAX_RULESET_BYTES {
        return Err(AppError::InvalidInput(format!(
            "ruleset.yaml 超过最大允许体积（{} KiB）",
            MAX_RULESET_BYTES / 1024
        )));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| AppError::InvalidInput("ruleset.yaml 不是有效的 UTF-8 文本".to_string()))?;
    let mut docs = YamlLoader::load_from_str(text)
        .map_err(|err| AppError::InvalidInput(format!("解析 ruleset.yaml 失败: {err}")))?;
    let Some(Yaml::Hash(map)) = docs.drain(..).next() else {
        return Err(AppError::InvalidInput(
            "ruleset.yaml 顶层必须是 YAML 映射对象".to_string(),
        ));
    };

    let version = get_key(&map, "version")
        .and_then(|v| v.as_i64())
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| {
            AppError::InvalidInput("ruleset.yaml 缺少有效的 version 字段".to_string())
        })?;
    if version != RULESET_SCHEMA_VERSION {
        return Err(AppError::InvalidInput(format!(
            "不支持的 ruleset.yaml schema 版本: {version}（仅支持 {RULESET_SCHEMA_VERSION}）"
        )));
    }

    let revision = get_key(&map, "revision")
        .and_then(|v| v.as_i64())
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&r| r >= 1)
        .ok_or_else(|| {
            AppError::InvalidInput("ruleset.yaml 缺少有效的 revision 修订号（需 >= 1）".to_string())
        })?;

    let raw_rules = get_key(&map, "rules")
        .and_then(|v| v.as_vec())
        .ok_or_else(|| AppError::InvalidInput("ruleset.yaml 缺少 rules 列表".to_string()))?;
    if raw_rules.is_empty() {
        return Err(AppError::InvalidInput(
            "ruleset.yaml 的 rules 列表不能为空".to_string(),
        ));
    }
    if raw_rules.len() > MAX_RULESET_ENTRIES {
        return Err(AppError::InvalidInput(format!(
            "ruleset.yaml 规则数量超过上限（最多 {MAX_RULESET_ENTRIES} 条）"
        )));
    }

    let mut rules = Vec::with_capacity(raw_rules.len());
    for (idx, item) in raw_rules.iter().enumerate() {
        let Some(raw) = item.as_str() else {
            return Err(AppError::InvalidInput(format!(
                "ruleset.yaml 第 {} 条规则必须是字符串",
                idx + 1
            )));
        };
        let rule = raw.trim();
        if rule.is_empty() || rule.chars().any(|c| c.is_control()) {
            return Err(AppError::InvalidInput(format!(
                "ruleset.yaml 第 {} 条规则为空或包含非法控制字符",
                idx + 1
            )));
        }
        let target = extract_rule_target(rule).ok_or_else(|| {
            AppError::InvalidInput(format!(
                "ruleset.yaml 第 {} 条规则格式无效: {rule}",
                idx + 1
            ))
        })?;
        if !ALLOWED_RULE_TARGETS.contains(&target) {
            return Err(AppError::InvalidInput(format!(
                "ruleset.yaml 第 {} 条规则使用了未允许的策略组「{target}」",
                idx + 1
            )));
        }
        let is_match = rule
            .split_once(',')
            .is_some_and(|(kind, _)| kind.trim().eq_ignore_ascii_case("MATCH"));
        if is_match != (idx + 1 == raw_rules.len()) {
            return Err(AppError::InvalidInput(
                "ruleset.yaml 必须且只能在最后一条使用 MATCH,<策略组> 兜底规则".into(),
            ));
        }
        rules.push(rule.to_string());
    }

    Ok(ExternalRuleset {
        version,
        revision,
        rules,
    })
}

// Split only at the current nesting level. Quotes in the decoded rule
// cannot be used to escape separators.
fn rule_fields(rule: &str) -> Option<Vec<&str>> {
    let mut fields = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (i, ch) in rule.char_indices() {
        match ch {
            '"' | '\'' => return None,
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                fields.push(rule[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    fields.push(rule[start..].trim());
    (depth == 0 && fields.iter().all(|p| !p.is_empty())).then_some(fields)
}

fn ungroup(value: &str) -> Option<&str> {
    value.strip_prefix('(')?.strip_suffix(')')
}

fn extract_rule_target(rule: &str) -> Option<&str> {
    let parts = rule_fields(rule)?;
    if parts.first()?.eq_ignore_ascii_case("MATCH") {
        return (parts.len() == 2).then(|| parts[1]);
    }
    let [kind, payload, target, options @ ..] = parts.as_slice() else {
        return None;
    };
    validate_condition(kind, payload, options, 0)?;
    Some(target)
}

// Nested conditions have no policy field. Bound recursion for downloaded input.
fn validate_condition(kind: &str, payload: &str, options: &[&str], depth: usize) -> Option<()> {
    if depth >= 32 || payload.contains("()") {
        return None;
    }
    let kind = kind.to_ascii_uppercase();
    if !options.is_empty()
        && !(matches!(kind.as_str(), "GEOIP" | "IP-CIDR" | "IP-CIDR6")
            && matches!(options, [flag] if flag.eq_ignore_ascii_case("no-resolve")))
    {
        return None;
    }
    match kind.as_str() {
        "AND" | "OR" | "NOT" => {
            let children = rule_fields(ungroup(payload)?)?;
            if kind == "NOT" && children.len() != 1 {
                return None;
            }
            for child in children {
                let fields = rule_fields(ungroup(child)?)?;
                let [nested_kind, nested_payload, flags @ ..] = fields.as_slice() else {
                    return None;
                };
                validate_condition(nested_kind, nested_payload, flags, depth + 1)?;
            }
            Some(())
        }
        "DOMAIN-REGEX" => (!payload.contains(',')).then_some(()),
        "DOMAIN" | "DOMAIN-SUFFIX" | "DOMAIN-KEYWORD" | "GEOSITE" | "GEOIP" | "IP-CIDR"
        | "IP-CIDR6" | "SRC-IP-CIDR" | "DST-PORT" | "SRC-PORT" | "PROCESS-NAME"
        | "PROCESS-PATH" | "NETWORK" | "IN-TYPE" => {
            (!payload.contains(['(', ')', ','])).then_some(())
        }
        _ => None,
    }
}

/// Returns the compile-time embedded default ruleset.
pub fn builtin_ruleset() -> ExternalRuleset {
    parse_and_validate_ruleset_bytes(BUILTIN_RULESET_YAML.as_bytes())
        .expect("embedded rules/ruleset.yaml must always be valid")
}

/// Loads and validates `data/concord-home/ruleset.yaml`, falling back to the
/// embedded default ruleset if missing or invalid.
pub fn load_effective_ruleset(path: &Path) -> ExternalRuleset {
    match fs::read(path) {
        Ok(bytes) => match parse_and_validate_ruleset_bytes(&bytes) {
            Ok(rs) => rs,
            Err(err) => {
                tracing::warn!(%err, path = %path.display(), "invalid local ruleset.yaml; falling back to embedded default");
                builtin_ruleset()
            }
        },
        Err(_) => builtin_ruleset(),
    }
}

/// Reads metadata `(revision, rule_count)` from a local `ruleset.yaml` if valid.
pub fn inspect_ruleset_file(path: &Path) -> Option<(u32, usize)> {
    let bytes = fs::read(path).ok()?;
    let parsed = parse_and_validate_ruleset_bytes(&bytes).ok()?;
    Some((parsed.revision, parsed.rules.len()))
}

/// Synchronizes `data/concord-home/ruleset.yaml` on startup:
/// writes the embedded default when the local file is missing/corrupt or when
/// the embedded `revision` is strictly newer; preserves locally hot-updated
/// files with equal or higher `revision`.
pub fn sync_builtin_ruleset(path: &Path) -> AppResult<bool> {
    let embedded = builtin_ruleset();
    let should_write = match fs::read(path) {
        Ok(bytes) => match parse_and_validate_ruleset_bytes(&bytes) {
            Ok(local) => embedded.revision > local.revision,
            Err(err) => {
                tracing::warn!(%err, path = %path.display(), "repairing corrupt local ruleset.yaml from embedded default");
                true
            }
        },
        Err(_) => true,
    };
    if !should_write {
        return Ok(false);
    }
    write_bytes_atomic(path, BUILTIN_RULESET_YAML.as_bytes())?;
    Ok(true)
}

/// Host-managed connection enhancements, IPv6 toggle, and personal routing overrides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetPlatform {
    #[default]
    WindowsSystemProxy,
    AndroidTun,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkTuning {
    pub ipv6_enabled: bool,
    pub direct_rules: Vec<String>,
    pub proxy_rules: Vec<String>,
    pub always_proxy_apps: Vec<String>,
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
    compose_pool_yaml_with_ruleset(sources, preferred_base_profile_id, preset, None, tuning)
}

/// Pure YAML AST composer aggregating all enabled subscriptions into Tide07's
/// global node pool with standardized `[SubName] XX NN` naming + restrained
/// `PROXY` / `AI` / `STEAM` / `AUTO (smart)` groups + external/hot-updatable
/// routing ruleset + silent connection enhancements and personal routing whitelist.
pub fn compose_pool_yaml_with_ruleset(
    sources: &[PoolSource],
    preferred_base_profile_id: Option<&str>,
    preset: RulesetPreset,
    base_rules: Option<&[String]>,
    tuning: &NetworkTuning,
) -> AppResult<ComposedPool> {
    compose_pool_yaml_for_platform(
        sources,
        preferred_base_profile_id,
        preset,
        base_rules,
        tuning,
        TargetPlatform::WindowsSystemProxy,
    )
}

/// Build a pool using the target platform’s DNS policy.
///
/// On `TargetPlatform::AndroidTun`, filters out Windows `PROCESS-NAME` rules (including
/// compound `AND`/`OR`/`NOT` rules referencing `.exe` process names) and compiles DNS for
/// Android userspace TUN (`fake-ip` + domestic DoH + `proxy-server-nameserver`).
pub fn compose_pool_yaml_for_platform(
    sources: &[PoolSource],
    preferred_base_profile_id: Option<&str>,
    preset: RulesetPreset,
    base_rules: Option<&[String]>,
    tuning: &NetworkTuning,
    platform: TargetPlatform,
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
            Some(Yaml::Hash(dns_map)) => {
                sanitize_unified_dns(dns_map, tuning.ipv6_enabled, platform)
            }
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
        build_preset_rules(
            preset,
            base_rules,
            &tuning.direct_rules,
            &tuning.proxy_rules,
            &tuning.always_proxy_apps,
        ),
    );

    if platform == TargetPlatform::AndroidTun {
        configure_android_tun(&mut out, tuning.ipv6_enabled);
    }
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

pub fn sanitize_prefix(name: &str) -> String {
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

    if !dns.contains_key(&Yaml::String("proxy-server-nameserver".to_string())) {
        dns.insert(
            Yaml::String("proxy-server-nameserver".to_string()),
            Yaml::Array(vec![
                Yaml::String("https://dns.alidns.com/dns-query".to_string()),
                Yaml::String("https://doh.pub/dns-query".to_string()),
                Yaml::String("223.5.5.5".to_string()),
            ]),
        );
    }
}

fn sanitize_unified_dns(src_dns: &Hash, ipv6_enabled: bool, platform: TargetPlatform) -> Yaml {
    let mut dns = src_dns.clone();
    for stripped in [
        "listen",
        "nameserver-policy",
        "respect-rules",
        "proxy-server-nameserver",
        "fake-ip-range",
    ] {
        dns.remove(&Yaml::String(stripped.to_string()));
    }
    if platform == TargetPlatform::AndroidTun {
        return Yaml::Hash(dns);
    }
    dns.remove(&Yaml::String("fake-ip-filter".to_string()));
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
    // Use reliable domestic encrypted DoH only — never inject blocked direct overseas
    // `fallback` servers (e.g. 1.1.1.1 / dns.google), which stall non-CN node dials
    // for minutes on mainland networks.
    dns.insert(
        Yaml::String("nameserver".to_string()),
        Yaml::Array(vec![
            Yaml::String("https://dns.alidns.com/dns-query".to_string()),
            Yaml::String("https://doh.pub/dns-query".to_string()),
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

/// Validates, deduplicates, and sorts Android package names for always-PROXY
/// `PROCESS-NAME,<pkg>,PROXY` rules.
pub fn sanitize_always_proxy_apps(raw: &[String]) -> AppResult<Vec<String>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in raw {
        let pkg = entry.trim();
        if pkg.is_empty() {
            continue;
        }
        if pkg.len() > 128
            || !pkg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(AppError::InvalidInput(format!("无效的应用包名: {pkg}")));
        }
        if seen.insert(pkg.to_string()) {
            out.push(pkg.to_string());
        }
    }
    if out.len() > MAX_PERSONAL_RULES_PER_LIST {
        return Err(AppError::InvalidInput(format!(
            "始终代理应用最多支持 {MAX_PERSONAL_RULES_PER_LIST} 个"
        )));
    }
    out.sort();
    Ok(out)
}

fn compile_always_proxy_app_rules(apps: &[String], proxy_target: Option<&str>) -> Vec<String> {
    let Some(target) = proxy_target else {
        return Vec::new();
    };
    let Ok(clean) = sanitize_always_proxy_apps(apps) else {
        return Vec::new();
    };
    clean
        .into_iter()
        .map(|pkg| format!("PROCESS-NAME,{pkg},{target}"))
        .collect()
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
/// Platform-aware wrapper over `apply_single_profile_tuning`.
pub fn apply_single_profile_tuning_for_platform(
    raw_yaml: &str,
    tuning: &NetworkTuning,
    platform: TargetPlatform,
) -> AppResult<String> {
    let tuned = apply_single_profile_tuning(raw_yaml, tuning)?;
    if platform == TargetPlatform::AndroidTun {
        adapt_yaml_for_android_tun(&tuned, tuning.ipv6_enabled)
    } else {
        Ok(tuned)
    }
}

fn rule_contains_windows_process_condition(rule: &str) -> bool {
    let upper = rule.to_ascii_uppercase();
    let mut rest = upper.as_str();
    while let Some(idx) = rest.find("PROCESS-NAME,") {
        let after = &rest[idx + "PROCESS-NAME,".len()..];
        let payload = after
            .split([',', ')'])
            .next()
            .unwrap_or_default()
            .trim();
        if payload.ends_with(".EXE") {
            return true;
        }
        rest = after;
    }
    false
}

/// Adapts a compiled Clash/Concord YAML document for Android TUN execution:
/// 1. Drops rules referencing Windows `.exe` process names (including compound `AND` rules).
/// 2. Configures DNS with `fake-ip` (`198.18.0.1/16`) + domestic DoH + `proxy-server-nameserver`.
pub fn adapt_yaml_for_android_tun(raw_yaml: &str, ipv6_enabled: bool) -> AppResult<String> {
    let mut docs = YamlLoader::load_from_str(raw_yaml)
        .map_err(|err| AppError::InvalidInput(format!("解析 Android 规则配置失败: {err}")))?;
    let Some(mut doc) = docs.drain(..).next() else {
        return Err(AppError::InvalidInput("配置 YAML 内容为空".to_string()));
    };
    let Yaml::Hash(map) = &mut doc else {
        return Err(AppError::InvalidInput(
            "配置顶层必须是 YAML 映射对象".to_string(),
        ));
    };

    configure_android_tun(map, ipv6_enabled);

    let mut out = String::new();
    let mut emitter = YamlEmitter::new(&mut out);
    emitter
        .dump(&doc)
        .map_err(|err| AppError::Internal(format!("序列化 Android 配置失败: {err}")))?;
    Ok(out)
}

fn configure_android_tun(map: &mut Hash, ipv6_enabled: bool) {
    // 0. Enable process/UID attribution so Android connection views resolve requesting apps.
    map.insert(
        Yaml::String("find-process-mode".to_string()),
        Yaml::String("always".to_string()),
    );

    // 1. Filter out Windows-specific PROCESS-NAME (*.exe) rules.
    if let Some(Yaml::Array(rules)) = map.get_mut(&Yaml::String("rules".to_string())) {
        rules.retain(|item| match item.as_str() {
            Some(r) => !rule_contains_windows_process_condition(r),
            None => true,
        });
    }

    // 2. Configure Android TUN-compatible DNS (`fake-ip` + domestic DoH).
    let mut dns = match map.get(&Yaml::String("dns".to_string())) {
        Some(Yaml::Hash(existing)) => existing.clone(),
        _ => Hash::new(),
    };
    dns.insert(Yaml::String("enable".to_string()), Yaml::Boolean(true));
    dns.insert(
        Yaml::String("ipv6".to_string()),
        Yaml::Boolean(ipv6_enabled),
    );
    dns.insert(
        Yaml::String("listen".to_string()),
        Yaml::String("127.0.0.1:0".to_string()),
    );
    dns.insert(
        Yaml::String("enhanced-mode".to_string()),
        Yaml::String("fake-ip".to_string()),
    );
    dns.insert(
        Yaml::String("fake-ip-range".to_string()),
        Yaml::String("198.18.0.1/16".to_string()),
    );
    let mut filters = Vec::new();
    let mut seen = HashSet::new();
    for entry in get_key(&dns, "fake-ip-filter")
        .and_then(Yaml::as_vec)
        .into_iter()
        .flatten()
        .filter_map(Yaml::as_str)
        .map(str::trim)
        .chain(["localhost", "*.lan", "*.local", "localhost.ptlogin2.qq.com"])
    {
        if !entry.is_empty() && seen.insert(entry.to_ascii_lowercase()) {
            filters.push(Yaml::String(entry.to_owned()));
        }
    }
    dns.insert(Yaml::String("fake-ip-filter".into()), Yaml::Array(filters));
    // Reuse the domestic bootstrap and DoH defaults even for malformed subscriptions.
    dns.remove(&Yaml::String("default-nameserver".into()));
    dns.remove(&Yaml::String("nameserver".into()));
    ensure_dns_enhancements(&mut dns, ipv6_enabled);
    map.insert(Yaml::String("dns".to_string()), Yaml::Hash(dns));
}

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

    if !tuning.direct_rules.is_empty()
        || !tuning.proxy_rules.is_empty()
        || !tuning.always_proxy_apps.is_empty()
    {
        let primary_proxy_group = find_primary_proxy_group(map);
        let mut compiled = compile_ordered_personal_rules(
            &tuning.direct_rules,
            &tuning.proxy_rules,
            primary_proxy_group.as_deref(),
        );
        compiled.extend(compile_always_proxy_app_rules(
            &tuning.always_proxy_apps,
            primary_proxy_group.as_deref(),
        ));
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
    base_rules: Option<&[String]>,
    direct_rules: &[String],
    proxy_rules: &[String],
    always_proxy_apps: &[String],
) -> Yaml {
    match preset {
        RulesetPreset::BuiltinV1 => {
            let owned_default;
            let effective_rules: &[String] = match base_rules {
                Some(rules) if !rules.is_empty() => rules,
                _ => {
                    owned_default = builtin_ruleset().rules;
                    &owned_default
                }
            };
            let mut personal = compile_ordered_personal_rules(
                direct_rules,
                proxy_rules,
                Some(UNIFIED_PROXY_GROUP),
            );
            personal.extend(compile_always_proxy_app_rules(
                always_proxy_apps,
                Some(UNIFIED_PROXY_GROUP),
            ));
            let mut combined = Vec::with_capacity(personal.len() + effective_rules.len());
            // Personal routing overrides always take highest precedence at the very top.
            for rule in personal {
                combined.push(Yaml::String(rule));
            }
            for r in effective_rules {
                combined.push(Yaml::String(r.clone()));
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
        assert!(pos("GEOSITE,gfw,PROXY") < pos("GEOSITE,cn,DIRECT"));
        assert!(pos("GEOSITE,cn,DIRECT") < pos("GEOSITE,geolocation-!cn,PROXY"));
        assert!(pos("GEOSITE,geolocation-!cn,PROXY") < pos("GEOIP,CN,DIRECT"));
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
                always_proxy_apps: vec![],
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
        // Must NOT force-inject fallback-filter (prevents mainland blackhole stalls on blocked fallbacks),
        // and must provide domestic `proxy-server-nameserver` for fast proxy node hostname resolution.
        assert!(get_key(dns, "fallback-filter").is_none());
        assert!(get_key(dns, "proxy-server-nameserver")
            .and_then(|v| v.as_vec())
            .is_some_and(|v| v
                .iter()
                .any(|x| x.as_str() == Some("https://dns.alidns.com/dns-query"))));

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
                always_proxy_apps: vec![],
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
        assert!(get_key(dns2, "fallback").is_none());
        assert!(get_key(dns2, "fallback-filter").is_none());
        assert!(get_key(dns2, "proxy-server-nameserver").is_some());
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
            always_proxy_apps: vec!["com.example.alwaysproxy".into()],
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
        assert!(pos("DOMAIN,sso.example.com,DIRECT") < pos("GEOSITE,private,DIRECT"));
        assert!(pos("DOMAIN-SUFFIX,internal.corp,DIRECT") < pos("GEOSITE,private,DIRECT"));
        assert!(pos("IP-CIDR,192.168.50.10/32,DIRECT,no-resolve") < pos("GEOSITE,private,DIRECT"));
        assert!(pos("IP-CIDR,10.20.0.0/16,DIRECT,no-resolve") < pos("GEOSITE,private,DIRECT"));
        assert!(pos("DOMAIN-SUFFIX,example.org,PROXY") < pos("GEOSITE,private,DIRECT"));
        assert!(pos("IP-CIDR6,2001:db8::/32,PROXY,no-resolve") < pos("GEOSITE,private,DIRECT"));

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

    #[test]
    fn builtin_rules_order_domestic_microsoft_and_ocsp_before_geolocation_not_cn() {
        let rules_yaml = build_preset_rules(RulesetPreset::BuiltinV1, None, &[], &[], &[]);
        let rules: Vec<&str> = rules_yaml
            .as_vec()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        let pos = |needle: &str| rules.iter().position(|r| *r == needle).expect(needle);

        // Explicit overseas/GFW/Google/exit-IP probes stay ahead of CN/domestic rules
        assert!(pos("GEOSITE,google,PROXY") < pos("GEOSITE,cn,DIRECT"));
        assert!(pos("GEOSITE,gfw,PROXY") < pos("DOMAIN,cn.bing.com,DIRECT"));
        assert!(pos("DOMAIN,api.ipapi.is,PROXY") < pos("GEOSITE,geolocation-!cn,PROXY"));
        assert!(pos("DOMAIN,ip-api.com,PROXY") < pos("GEOSITE,geolocation-!cn,PROXY"));
        assert!(pos("DOMAIN,ipwho.is,PROXY") < pos("GEOSITE,geolocation-!cn,PROXY"));

        // Domestic Microsoft/Bing/updates/telemetry/OCSP/Apple-CN/CN beat geolocation-!cn
        let geo_not_cn = pos("GEOSITE,geolocation-!cn,PROXY");
        assert!(pos("DOMAIN,cn.bing.com,DIRECT") < geo_not_cn);
        assert!(pos("DOMAIN-SUFFIX,delivery.mp.microsoft.com,DIRECT") < geo_not_cn);
        assert!(pos("DOMAIN-SUFFIX,windowsupdate.com,DIRECT") < geo_not_cn);
        assert!(pos("DOMAIN-SUFFIX,events.data.microsoft.com,DIRECT") < geo_not_cn);
        assert!(pos("DOMAIN-SUFFIX,lencr.org,DIRECT") < geo_not_cn);
        assert!(pos("DOMAIN,ocsp.digicert.com,DIRECT") < geo_not_cn);
        assert!(pos("GEOSITE,apple-cn,DIRECT") < geo_not_cn);
        assert!(pos("GEOSITE,microsoft@cn,DIRECT") < geo_not_cn);
        assert!(pos("GEOSITE,cn,DIRECT") < geo_not_cn);
        assert!(geo_not_cn < pos("GEOIP,CN,DIRECT"));
    }

    fn parse_rules(lines: &[&str]) -> AppResult<ExternalRuleset> {
        let yaml = serde_json::json!({"version":1,"revision":1,"rules":lines});
        parse_and_validate_ruleset_bytes(yaml.to_string().as_bytes())
    }

    #[test]
    fn accepts_known_rule_shapes_and_nested_conditions() {
        parse_and_validate_ruleset_bytes(BUILTIN_RULESET_YAML.as_bytes()).unwrap();
        parse_rules(&[
            "DOMAIN,a.com,DIRECT",
            "DOMAIN-SUFFIX,test,PROXY",
            "DOMAIN-KEYWORD,abc,AI",
            "DOMAIN-REGEX,^(a|b)$,REJECT",
            "GEOSITE,cn,DIRECT",
            "GEOIP,CN,DIRECT,no-resolve",
            "IP-CIDR,10.0.0.0/8,DIRECT,no-resolve",
            "IP-CIDR6,::1/128,DIRECT,no-resolve",
            "SRC-IP-CIDR,10.0.0.0/8,PROXY",
            "DST-PORT,443,AI",
            "SRC-PORT,1234,DIRECT",
            "PROCESS-NAME,steam.exe,STEAM",
            "PROCESS-PATH,/bin/tool,PROXY",
            "NETWORK,tcp,DIRECT",
            "IN-TYPE,HTTP,PROXY",
            "OR,((NOT,((DOMAIN,a.com))),(AND,((NETWORK,tcp),(GEOIP,CN,no-resolve)))),DIRECT",
            "MaTcH,PROXY",
        ])
        .unwrap();
    }

    #[test]
    fn rejects_invalid_fields_conditions_and_early_match() {
        for rule in [
            "UNKNOWN,a,DIRECT",
            "DOMAIN,\"a,b\",DIRECT",
            "DOMAIN,'a',DIRECT",
            "DOMAIN,a.com,UNKNOWN,DIRECT",
            "DOMAIN,,DIRECT",
            "DOMAIN,a.com,DIRECT,",
            "DOMAIN,(a,b),DIRECT",
            "DOMAIN,a.com,DIRECT,no-resolve",
            "IP-CIDR,10.0.0.0/8,DIRECT,extra",
            "GEOIP,CN,DIRECT,no-resolve,no-resolve",
            "GEOIP,CN,no-resolve,DIRECT",
            "AND,(),DIRECT",
            "OR,(()),DIRECT",
            "AND,((DOMAIN,a),),DIRECT",
            "OR,((XYZ,a),(NETWORK,tcp)),DIRECT",
            "NOT,((DOMAIN,a),(DOMAIN,b)),DIRECT",
            "AND,((DOMAIN,a,DIRECT)),DIRECT",
            "NOT,((MATCH,DIRECT)),DIRECT",
            "AND,((DOMAIN,a),(NOT,())),DIRECT",
            "AND,((DOMAIN,a),NETWORK,tcp),DIRECT",
            "AND,((DOMAIN,a),DIRECT",
            "MaTcH,DIRECT",
            "MATCH,PROXY",
            "MATCH,PROXY,no-resolve",
        ] {
            assert!(parse_rules(&[rule, "MATCH,PROXY"]).is_err(), "{rule}");
        }
        assert!(parse_rules(&["match,DIRECT", "DOMAIN,a.com,DIRECT"]).is_err());
        let nested = format!("{}DOMAIN,a{},DIRECT", "NOT,((".repeat(64), "))".repeat(64));
        assert!(parse_rules(&[&nested, "MATCH,PROXY"]).is_err());
    }

    #[test]
    fn validates_external_ruleset_and_syncs_by_revision() {
        let embedded = builtin_ruleset();
        assert_eq!(embedded.version, RULESET_SCHEMA_VERSION);
        assert!(embedded.revision >= 1);
        assert!(!embedded.rules.is_empty());

        // Reject unsupported version, unknown policy group, and missing final MATCH
        assert!(parse_and_validate_ruleset_bytes(
            b"version: 99\nrevision: 1\nrules:\n  - MATCH,PROXY\n"
        )
        .is_err());
        assert!(parse_and_validate_ruleset_bytes(
            b"version: 1\nrevision: 1\nrules:\n  - DOMAIN,a.com,UNKNOWN_GROUP\n  - MATCH,PROXY\n"
        )
        .is_err());
        assert!(parse_and_validate_ruleset_bytes(
            b"version: 1\nrevision: 1\nrules:\n  - DOMAIN,a.com,DIRECT\n"
        )
        .is_err());

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("ruleset.yaml");
        // Missing -> seeds embedded
        assert!(sync_builtin_ruleset(&path).unwrap());
        assert_eq!(
            inspect_ruleset_file(&path),
            Some((embedded.revision, embedded.rules.len()))
        );
        // Same revision -> no-op
        assert!(!sync_builtin_ruleset(&path).unwrap());

        // Locally hot-updated higher revision -> preserved on startup
        let higher = format!(
            "version: 1\nrevision: {}\nrules:\n  - \"DOMAIN,custom.example,DIRECT\"\n  - \"MATCH,PROXY\"\n",
            embedded.revision + 5
        );
        fs::write(&path, &higher).unwrap();
        assert!(!sync_builtin_ruleset(&path).unwrap());
        let loaded = load_effective_ruleset(&path);
        assert_eq!(loaded.revision, embedded.revision + 5);
        assert_eq!(loaded.rules[0], "DOMAIN,custom.example,DIRECT");

        // Corrupt local file -> repaired from embedded
        fs::write(&path, b"not: [valid").unwrap();
        assert!(sync_builtin_ruleset(&path).unwrap());
        assert_eq!(load_effective_ruleset(&path).revision, embedded.revision);
    }

    #[test]
    fn platform_dns_keeps_subscription_exclusions_only_on_android() {
        let sources = [PoolSource {
            id: "p1".into(), name: "Demo".into(),
            admitted_yaml: r#"
dns:
  fake-ip-filter: ["*.example.org", "*.lan", null, 42, " "]
  nameserver: [8.8.8.8]
  default-nameserver: []
proxies:
  - { name: "🇭🇰 HK 01", type: ss, server: 1.2.3.4, port: 443, cipher: aes-128-gcm, password: secret }
"#.into(),
        }];
        let compose = |platform| {
            let pool = compose_pool_yaml_for_platform(
                &sources,
                Some("p1"),
                RulesetPreset::BuiltinV1,
                None,
                &NetworkTuning::default(),
                platform,
            )
            .unwrap();
            YamlLoader::load_from_str(&pool.yaml).unwrap()[0]["dns"].clone()
        };
        let android = compose(TargetPlatform::AndroidTun);
        assert_eq!(android["enhanced-mode"].as_str(), Some("fake-ip"));
        assert_eq!(android["fake-ip-range"].as_str(), Some("198.18.0.1/16"));
        assert_eq!(
            android["fake-ip-filter"]
                .as_vec()
                .unwrap()
                .iter()
                .filter_map(Yaml::as_str)
                .collect::<Vec<_>>(),
            [
                "*.example.org",
                "*.lan",
                "localhost",
                "*.local",
                "localhost.ptlogin2.qq.com"
            ]
        );
        assert_eq!(android["default-nameserver"][0].as_str(), Some("223.5.5.5"));
        assert_eq!(
            android["nameserver"][0].as_str(),
            Some("https://dns.alidns.com/dns-query")
        );
        let windows = compose(TargetPlatform::WindowsSystemProxy);
        assert_eq!(windows["enhanced-mode"].as_str(), Some("redir-host"));
        assert!(windows["fake-ip-filter"].is_badvalue());
        assert_eq!(windows["nameserver"][0].as_str(), Some("8.8.8.8"));
    }

    #[test]
    fn android_tun_platform_drops_windows_process_rules_and_enables_fake_ip_dns() {
        let sample_sub = r#"
proxies:
  - name: "🇭🇰 HK 01"
    type: ss
    server: 1.2.3.4
    port: 443
    cipher: aes-128-gcm
    password: secret
"#;
        let composed = compose_pool_yaml_for_platform(
            &[PoolSource {
                id: "p1".to_string(),
                name: "Demo".to_string(),
                admitted_yaml: sample_sub.to_string(),
            }],
            Some("p1"),
            RulesetPreset::BuiltinV1,
            None,
            &NetworkTuning::default(),
            TargetPlatform::AndroidTun,
        )
        .unwrap();

        assert!(!composed.yaml.contains("steam.exe"));
        assert!(!composed.yaml.contains("steamwebhelper.exe"));
        assert!(!rule_contains_windows_process_condition(
            "PROCESS-NAME,com.executor.client,PROXY"
        ));
        assert!(rule_contains_windows_process_condition(
            "PROCESS-NAME,steam.exe,STEAM"
        ));
        assert!(rule_contains_windows_process_condition(
            "AND,((PROCESS-NAME,steamwebhelper.exe),(DOMAIN,store.steampowered.com)),STEAM"
        ));
        assert!(composed.yaml.contains("find-process-mode: always"));
        assert!(composed.yaml.contains("enhanced-mode: fake-ip"));
        assert!(composed.yaml.contains("198.18.0.1/16"));
        assert!(composed.yaml.contains("MATCH,PROXY"));
    }
}
