use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::domain::subscription::write_bytes_atomic;
use crate::domain::win_identity::{current_machine_id, current_user_sid};
use crate::shell::error::{AppError, AppResult};

pub const DEFAULT_PROXY_OVERRIDE: &str = "localhost;*.localhost;127.*;[::1];10.*;100.64.*;169.254.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;*.local;*.lan;*.home.arpa;*.internal;*.ts.net;*.msftconnecttest.com;*.msftncsi.com;captive.apple.com;<local>";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProxySnapshot {
    pub proxy_enable: u32,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
    pub auto_config_url: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RecoveryPhase {
    Applying,
    Applied,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProxyRecoveryRecord {
    pub version: u32,
    pub owner_sid: String,
    pub machine_id: String,
    pub session_id: String,
    pub phase: RecoveryPhase,
    pub before: ProxySnapshot,
    pub applied: ProxySnapshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreOutcome {
    /// No recovery file existed; nothing to restore.
    NoRecord,
    /// Restored original settings and deleted the recovery file.
    Restored,
    /// Recovery file belonged to a different user or machine; left untouched.
    ForeignRecordSkipped,
    /// External software modified the system proxy; did not overwrite user state.
    OwnershipLost,
}

/// Evaluates whether the current system proxy state is still owned by `record`
/// (including exact intermediate write prefixes when `phase == Applying`).
///
/// Write order is strictly: `ProxyEnable` -> `ProxyServer` -> `ProxyOverride`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveryDecision {
    AlreadyAtBefore,
    RestoreToBefore,
    OwnershipLost,
}

fn evaluate_recovery_decision(
    record: &ProxyRecoveryRecord,
    current: &ProxySnapshot,
) -> RecoveryDecision {
    // If external software configured PAC, we immediately yield ownership.
    if current.auto_config_url != record.before.auto_config_url {
        return RecoveryDecision::OwnershipLost;
    }

    if current == &record.before {
        return RecoveryDecision::AlreadyAtBefore;
    }

    let matches_applied = current.proxy_enable == record.applied.proxy_enable
        && current.proxy_server == record.applied.proxy_server
        && current.proxy_override == record.applied.proxy_override;
    if matches_applied {
        return RecoveryDecision::RestoreToBefore;
    }

    if record.phase == RecoveryPhase::Applying {
        // Prefix 1: only ProxyEnable was written.
        let prefix_enable_only = current.proxy_enable == record.applied.proxy_enable
            && current.proxy_server == record.before.proxy_server
            && current.proxy_override == record.before.proxy_override;
        // Prefix 2: ProxyEnable and ProxyServer were written, ProxyOverride still at before.
        let prefix_enable_and_server = current.proxy_enable == record.applied.proxy_enable
            && current.proxy_server == record.applied.proxy_server
            && current.proxy_override == record.before.proxy_override;
        if prefix_enable_only || prefix_enable_and_server {
            return RecoveryDecision::RestoreToBefore;
        }
    }

    RecoveryDecision::OwnershipLost
}

/// Verifies via Win32 `GetExtendedTcpTable` that `127.0.0.1:<port>` (or
/// `0.0.0.0:<port>`) is actively in `LISTEN` state and owned by `expected_pid`.
pub fn verify_loopback_port_owner(port: u16, expected_pid: u32) -> AppResult<bool> {
    loopback_listener_matches(port, Some(expected_pid))
}
fn loopback_listener_matches(port: u16, expected_pid: Option<u32>) -> AppResult<bool> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
            MIB_TCP_STATE_LISTEN, TCP_TABLE_OWNER_PID_LISTENER,
        };
        use windows_sys::Win32::Networking::WinSock::AF_INET;

        let mut size: u32 = 0;
        let mut buf: Vec<u8> = Vec::new();
        for attempt in 0..3 {
            // SAFETY: Queries required buffer size or fills `buf`.
            let status = unsafe {
                GetExtendedTcpTable(
                    if buf.is_empty() {
                        std::ptr::null_mut()
                    } else {
                        buf.as_mut_ptr().cast()
                    },
                    &mut size,
                    0,
                    AF_INET as u32,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if status == NO_ERROR && !buf.is_empty() {
                break;
            }
            if status == ERROR_INSUFFICIENT_BUFFER && size > 0 && attempt < 2 {
                buf.resize(size as usize, 0);
                continue;
            }
            if size == 0 && status == NO_ERROR {
                return Ok(false);
            }
            return Err(AppError::Internal(format!(
                "查询 TCP 监听表失败 (code={status})"
            )));
        }

        if buf.len() < std::mem::size_of::<u32>() {
            return Ok(false);
        }

        // Read only the leading `dwNumEntries` u32 (not the full struct with inline row).
        // SAFETY: `buf.len() >= 4`.
        let count = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<u32>()) } as usize;
        let rows_offset = std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table);
        let row_size = std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
        if buf.len() < rows_offset {
            return Ok(false);
        }
        let max_rows = (buf.len() - rows_offset) / row_size;
        let bounded_count = count.min(max_rows);

        let loopback_nbo = u32::from_ne_bytes([127, 0, 0, 1]);
        for i in 0..bounded_count {
            let offset = rows_offset + i * row_size;
            // SAFETY: `offset + row_size <= buf.len()` guaranteed by `bounded_count`.
            let row = unsafe {
                std::ptr::read_unaligned(buf.as_ptr().add(offset).cast::<MIB_TCPROW_OWNER_PID>())
            };
            let local_port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
            let is_loopback_or_any = row.dwLocalAddr == loopback_nbo || row.dwLocalAddr == 0;
            if row.dwState == MIB_TCP_STATE_LISTEN as u32
                && is_loopback_or_any
                && local_port == port
                && expected_pid.is_none_or(|pid| row.dwOwningPid == pid)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    #[cfg(not(windows))]
    {
        let _ = (port, expected_pid);
        Ok(false)
    }
}

#[derive(Debug)]
pub(crate) enum ProxyGuard {
    Manual,
    Strict,
    Silent(ProxySnapshot),
    SilentDeadLoopback {
        initial: ProxySnapshot,
        ports: Vec<u16>,
    },
    Resume(Box<ProxyRecoveryRecord>, u16),
}

#[derive(Debug)]
pub(crate) enum SilentBootCheck {
    Allow(ProxyGuard),
    Skip(String),
}

fn manual_server(snapshot: &ProxySnapshot) -> Option<&str> {
    snapshot
        .proxy_server
        .as_deref()
        .filter(|s| snapshot.proxy_enable != 0 && !s.trim().is_empty())
}

/// Extracts unique IPv4 loopback proxy ports when `server` points strictly to
/// explicit `127.0.0.1:<port>` entries (including WinINet per-scheme lists such
/// as `http=127.0.0.1:7890;https=127.0.0.1:7890`).
///
/// Intentionally excludes `localhost` because Windows `GetExtendedTcpTable(AF_INET)`
/// cannot observe IPv6-only `[::1]` listeners, and restricts scheme keys/prefixes to
/// known WinINet proxy protocols so unknown syntax fails closed.
fn parse_loopback_proxy_ports(server: &str) -> Option<Vec<u16>> {
    let mut ports = Vec::new();
    for raw_entry in server.split(';') {
        let entry = raw_entry.trim();
        if entry.is_empty() {
            continue;
        }
        let endpoint = match entry.split_once('=') {
            Some((proto, rhs)) => {
                let p = proto.trim();
                if !matches!(
                    p.to_ascii_lowercase().as_str(),
                    "http" | "https" | "socks" | "socks5" | "ftp"
                ) {
                    return None;
                }
                rhs.trim()
            }
            None => entry,
        };
        let without_scheme = match endpoint.split_once("://") {
            Some((scheme, rest)) => {
                if !matches!(
                    scheme.trim().to_ascii_lowercase().as_str(),
                    "http" | "https" | "socks" | "socks5"
                ) {
                    return None;
                }
                rest
            }
            None => endpoint,
        }
        .trim_end_matches('/');
        let (host, port_str) = without_scheme.rsplit_once(':')?;
        if host != "127.0.0.1" {
            return None;
        }
        let port = port_str.parse::<u16>().ok()?;
        if port == 0 {
            return None;
        }
        if !ports.contains(&port) {
            ports.push(port);
        }
    }
    if ports.is_empty() {
        None
    } else {
        Some(ports)
    }
}

pub(crate) fn silent_boot_guard(
    backup_path: &Path,
    ports: std::ops::RangeInclusive<u16>,
) -> AppResult<SilentBootCheck> {
    let current = read_current_proxy()?;
    let record = if manual_server(&current).is_some() {
        fs::read(backup_path)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
    } else {
        None
    };
    silent_candidate(
        current,
        ports,
        record,
        || Ok((current_user_sid()?, current_machine_id()?)),
        |port| loopback_listener_matches(port, None),
    )
}

fn silent_candidate(
    current: ProxySnapshot,
    ports: std::ops::RangeInclusive<u16>,
    record: Option<ProxyRecoveryRecord>,
    identity: impl FnOnce() -> AppResult<(String, String)>,
    mut listening: impl FnMut(u16) -> AppResult<bool>,
) -> AppResult<SilentBootCheck> {
    if current
        .auto_config_url
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        return Ok(SilentBootCheck::Skip(
            "静默启动未自动连接：检测到系统已配置 PAC 自动代理脚本。".to_string(),
        ));
    }
    if let Some(server) = manual_server(&current) {
        if let Some(record) = record {
            let (sid, machine) = identity()?;
            let valid_resume = record.version == 1
                && !record.session_id.trim().is_empty()
                && record.owner_sid == sid
                && record.machine_id == machine
                && matches!(
                    record.phase,
                    RecoveryPhase::Applying | RecoveryPhase::Applied
                )
                && record.applied == current
                && evaluate_recovery_decision(&record, &current)
                    == RecoveryDecision::RestoreToBefore;
            if valid_resume {
                if let Some(port) = ports
                    .into_iter()
                    .find(|p| server == format!("127.0.0.1:{p}"))
                {
                    if listening(port)? {
                        return Ok(SilentBootCheck::Skip(format!(
                            "静默启动未自动连接：本机代理端口 {port} 已被其他程序占用。"
                        )));
                    }
                    return Ok(SilentBootCheck::Allow(ProxyGuard::Resume(
                        Box::new(record),
                        port,
                    )));
                }
            }
            return Ok(SilentBootCheck::Skip(
                "静默启动未自动连接：检测到残留的系统代理恢复记录与当前状态不一致。".to_string(),
            ));
        }

        // No active Tide07 recovery record: allow taking over dead loopback proxy
        // entries (e.g. stale `127.0.0.1:7890` left by a previous proxy tool)
        // only when none of the referenced loopback ports has an active listener.
        if let Some(loopback_ports) = parse_loopback_proxy_ports(server) {
            for &port in &loopback_ports {
                if listening(port)? {
                    return Ok(SilentBootCheck::Skip(format!(
                        "静默启动未自动连接：检测到本机代理端口 {port} 正在运行。"
                    )));
                }
            }
            tracing::info!(
                ports = ?loopback_ports,
                "taking over dead loopback system proxy on silent boot (no active listener)"
            );
            return Ok(SilentBootCheck::Allow(ProxyGuard::SilentDeadLoopback {
                initial: current,
                ports: loopback_ports,
            }));
        }

        return Ok(SilentBootCheck::Skip(
            "静默启动未自动连接：检测到外部系统代理已启用。".to_string(),
        ));
    }
    Ok(SilentBootCheck::Allow(ProxyGuard::Silent(current)))
}

impl ProxyGuard {
    // The caller has verified the sidecar PID for `port`.
    fn allows(&self, current: &ProxySnapshot, port: u16) -> bool {
        match self {
            Self::Manual => true,
            Self::Strict => manual_server(current).is_none(),
            Self::Silent(initial) => current == initial,
            Self::SilentDeadLoopback { initial, .. } => current == initial,
            Self::Resume(record, required) => current == &record.applied && *required == port,
        }
    }

    fn verify_dead_ports_before_commit(
        &self,
        owned_port: u16,
        mut listening: impl FnMut(u16) -> AppResult<bool>,
    ) -> AppResult<()> {
        if let Self::SilentDeadLoopback { ports, .. } = self {
            for &p in ports {
                // `owned_port` is already verified by the caller to belong to our Concord sidecar.
                if p == owned_port {
                    continue;
                }
                if listening(p)? {
                    return Err(AppError::Conflict(format!(
                        "检测到外部代理已在端口 {p} 启动，已取消静默接管。"
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Applies the Windows system proxy for `127.0.0.1:<port>` with full recovery
/// record persistence, duplicate-overwrite protection, and complex-PAC guard.
pub fn apply_system_proxy(
    backup_path: &Path,
    port: u16,
    session_id: &str,
) -> AppResult<ProxyRecoveryRecord> {
    apply_system_proxy_with_guard(backup_path, port, session_id, false)
}

/// Applies the Windows system proxy; when `reject_external_manual_proxy` is true
/// (used by silent autostart resume), aborts cleanly if another proxy client
/// enabled a manual system proxy before commit time.
pub fn apply_system_proxy_with_guard(
    backup_path: &Path,
    port: u16,
    session_id: &str,
    reject_external_manual_proxy: bool,
) -> AppResult<ProxyRecoveryRecord> {
    apply_system_proxy_before_write(
        backup_path,
        port,
        session_id,
        &if reject_external_manual_proxy {
            ProxyGuard::Strict
        } else {
            ProxyGuard::Manual
        },
        || {},
    )
}

pub(crate) fn apply_system_proxy_before_write(
    backup_path: &Path,
    port: u16,
    session_id: &str,
    guard: &ProxyGuard,
    before_write: impl FnOnce(),
) -> AppResult<ProxyRecoveryRecord> {
    let owner_sid = current_user_sid()?;
    let machine_id = current_machine_id()?;

    // Resume only the exact record inspected before starting the sidecar. Preserve
    // its original rollback snapshot, since the proxy is already applied.
    if let ProxyGuard::Resume(expected, _) = guard {
        let mut existing: ProxyRecoveryRecord = serde_json::from_slice(&fs::read(backup_path)?)?;
        if &existing != expected.as_ref()
            || existing.owner_sid != owner_sid
            || existing.machine_id != machine_id
            || !guard.allows(&read_current_proxy()?, port)
        {
            return Err(AppError::Conflict("系统代理恢复记录或配置已变化".into()));
        }
        existing.session_id = session_id.to_string();
        existing.phase = RecoveryPhase::Applied;
        before_write();
        write_bytes_atomic(backup_path, &serde_json::to_vec_pretty(&existing)?)?;
        return Ok(existing);
    }

    // Never overwrite an unresolved recovery record belonging to this user/machine.
    if backup_path.is_file() {
        let raw = fs::read(backup_path)?;
        if let Ok(existing) = serde_json::from_slice::<ProxyRecoveryRecord>(&raw) {
            if existing.owner_sid == owner_sid && existing.machine_id == machine_id {
                return Err(AppError::Conflict(
                    "检测到尚未清理的系统代理恢复记录，请先恢复或断开当前代理后再重新连接。"
                        .to_string(),
                ));
            }
        }
    }

    let before = read_current_proxy()?;
    if before
        .auto_config_url
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        return Err(AppError::Conflict(
            "检测到系统当前配置了 PAC 自动代理脚本（AutoConfigURL），Tide07 极简模式拒绝静默覆盖，请先关闭系统 PAC 设置。"
                .to_string(),
        ));
    }
    if !guard.allows(&before, port) {
        return Err(AppError::Conflict(
            "检测到外部系统代理已启用，已取消开机静默自动连接。".to_string(),
        ));
    }

    let applied = ProxySnapshot {
        proxy_enable: 1,
        proxy_server: Some(format!("127.0.0.1:{port}")),
        proxy_override: Some(DEFAULT_PROXY_OVERRIDE.to_string()),
        auto_config_url: None,
    };

    let mut record = ProxyRecoveryRecord {
        version: 1,
        owner_sid,
        machine_id,
        session_id: session_id.to_string(),
        phase: RecoveryPhase::Applying,
        before,
        applied: applied.clone(),
    };

    // Persist `before` + planned `applied` *before* mutating the registry.
    let bytes = serde_json::to_vec_pretty(&record)?;
    write_bytes_atomic(backup_path, &bytes)?;

    // Narrow cross-process TOCTOU window (e.g. concurrent FlClash startup): re-check
    // current proxy snapshot AND verify dead loopback ports are still idle before writing.
    if !matches!(guard, ProxyGuard::Manual) {
        let recheck = read_current_proxy()?;
        if recheck != record.before {
            let _ = fs::remove_file(backup_path);
            return Err(AppError::Conflict(
                "检测到外部系统代理在提交前发生变化，已取消开机静默自动连接。".to_string(),
            ));
        }
        if let Err(err) =
            guard.verify_dead_ports_before_commit(port, |p| loopback_listener_matches(p, None))
        {
            let _ = fs::remove_file(backup_path);
            return Err(err);
        }
    }

    before_write();
    write_system_proxy(&applied)?;

    record.phase = RecoveryPhase::Applied;
    let bytes = serde_json::to_vec_pretty(&record)?;
    write_bytes_atomic(backup_path, &bytes)?;

    Ok(record)
}

/// Idempotently restores the Windows system proxy from `backup_path` if and
/// only if the record matches the current user/machine and external software
/// has not overwritten the managed fields.
///
/// If restoring the registry fails, `backup_path` is intentionally preserved.
pub fn restore_system_proxy(backup_path: &Path) -> AppResult<RestoreOutcome> {
    if !backup_path.is_file() {
        return Ok(RestoreOutcome::NoRecord);
    }

    let raw = fs::read(backup_path)?;
    let record: ProxyRecoveryRecord = serde_json::from_slice(&raw)?;

    let sid = current_user_sid()?;
    let machine = current_machine_id()?;
    if record.owner_sid != sid || record.machine_id != machine {
        tracing::warn!(
            record_sid = %record.owner_sid,
            record_machine = %record.machine_id,
            "skipping foreign proxy_backup.json from another user or machine"
        );
        return Ok(RestoreOutcome::ForeignRecordSkipped);
    }

    let current = read_current_proxy()?;
    match evaluate_recovery_decision(&record, &current) {
        RecoveryDecision::AlreadyAtBefore => {
            let _ = fs::remove_file(backup_path);
            Ok(RestoreOutcome::Restored)
        }
        RecoveryDecision::OwnershipLost => {
            tracing::warn!(
                "system proxy was modified externally; releasing ownership without overwriting"
            );
            let _ = fs::remove_file(backup_path);
            Ok(RestoreOutcome::OwnershipLost)
        }
        RecoveryDecision::RestoreToBefore => {
            write_system_proxy(&record.before)?;
            let _ = fs::remove_file(backup_path);
            Ok(RestoreOutcome::Restored)
        }
    }
}

#[cfg(windows)]
fn read_current_proxy() -> AppResult<ProxySnapshot> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
        REG_SZ,
    };

    let subkey: Vec<u16> =
        OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status != ERROR_SUCCESS {
        return Err(AppError::Internal(format!(
            "无法打开 Internet Settings 注册表键 (code={status})"
        )));
    }

    let read_dword = |name: &str| -> AppResult<u32> {
        let w: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut ty: u32 = 0;
        let mut val: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let st = unsafe {
            RegQueryValueExW(
                hkey,
                w.as_ptr(),
                std::ptr::null(),
                &mut ty,
                (&mut val as *mut u32).cast(),
                &mut size,
            )
        };
        if st == ERROR_FILE_NOT_FOUND {
            return Ok(0);
        }
        if st != ERROR_SUCCESS || ty != REG_DWORD || size != std::mem::size_of::<u32>() as u32 {
            return Err(AppError::Internal(format!(
                "读取系统代理 DWORD `{name}` 失败 (code={st}, type={ty})"
            )));
        }
        Ok(val)
    };

    let read_sz = |name: &str| -> AppResult<Option<String>> {
        let w: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut ty: u32 = 0;
        let mut size: u32 = 0;
        let st = unsafe {
            RegQueryValueExW(
                hkey,
                w.as_ptr(),
                std::ptr::null(),
                &mut ty,
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if st == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if st != ERROR_SUCCESS || ty != REG_SZ {
            return Err(AppError::Internal(format!(
                "查询系统代理字符串 `{name}` 失败 (code={st}, type={ty})"
            )));
        }
        if size == 0 {
            return Ok(Some(String::new()));
        }
        if !size.is_multiple_of(2) {
            return Err(AppError::Internal(format!(
                "系统代理字符串 `{name}` 字节长度非偶数 ({size})"
            )));
        }
        let mut buf = vec![0u16; (size as usize) / 2];
        let mut actual_size = size;
        let st = unsafe {
            RegQueryValueExW(
                hkey,
                w.as_ptr(),
                std::ptr::null(),
                &mut ty,
                buf.as_mut_ptr().cast(),
                &mut actual_size,
            )
        };
        if st != ERROR_SUCCESS || ty != REG_SZ || !actual_size.is_multiple_of(2) {
            return Err(AppError::Internal(format!(
                "读取系统代理字符串 `{name}` 失败 (code={st}, type={ty})"
            )));
        }
        let words = ((actual_size as usize) / 2).min(buf.len());
        let slice = &buf[..words];
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        Ok(Some(
            std::ffi::OsString::from_wide(&slice[..end])
                .to_string_lossy()
                .into_owned(),
        ))
    };

    let result = (|| {
        Ok(ProxySnapshot {
            proxy_enable: read_dword("ProxyEnable")?,
            proxy_server: read_sz("ProxyServer")?,
            proxy_override: read_sz("ProxyOverride")?,
            auto_config_url: read_sz("AutoConfigURL")?,
        })
    })();

    unsafe {
        RegCloseKey(hkey);
    }
    result
}

#[cfg(not(windows))]
fn read_current_proxy() -> AppResult<ProxySnapshot> {
    Ok(ProxySnapshot {
        proxy_enable: 0,
        proxy_server: None,
        proxy_override: None,
        auto_config_url: None,
    })
}

#[cfg(windows)]
fn write_system_proxy(snapshot: &ProxySnapshot) -> AppResult<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::Networking::WinInet::{
        InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_DWORD, REG_SZ,
    };

    let subkey: Vec<u16> =
        OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(AppError::Internal(format!(
            "无法以写权限打开 Internet Settings 注册表键 (code={status})"
        )));
    }

    let set_dword = |name: &str, val: u32| -> AppResult<()> {
        let w: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let st = unsafe {
            RegSetValueExW(
                hkey,
                w.as_ptr(),
                0,
                REG_DWORD,
                (&val as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        if st != ERROR_SUCCESS {
            return Err(AppError::Internal(format!(
                "写入系统代理 {name} 失败 (code={st})"
            )));
        }
        Ok(())
    };

    let set_or_delete_sz = |name: &str, val: Option<&str>| -> AppResult<()> {
        let w: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        match val {
            Some(text) => {
                let data: Vec<u16> = OsStr::new(text)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                let st = unsafe {
                    RegSetValueExW(
                        hkey,
                        w.as_ptr(),
                        0,
                        REG_SZ,
                        data.as_ptr().cast(),
                        (data.len() * 2) as u32,
                    )
                };
                if st != ERROR_SUCCESS {
                    return Err(AppError::Internal(format!(
                        "写入系统代理 {name} 失败 (code={st})"
                    )));
                }
            }
            None => {
                let st = unsafe { RegDeleteValueW(hkey, w.as_ptr()) };
                if st != ERROR_SUCCESS && st != ERROR_FILE_NOT_FOUND {
                    return Err(AppError::Internal(format!(
                        "清理系统代理 {name} 失败 (code={st})"
                    )));
                }
            }
        }
        Ok(())
    };

    // Strict write order matching `evaluate_recovery_decision`:
    // ProxyEnable -> ProxyServer -> ProxyOverride.
    let res = set_dword("ProxyEnable", snapshot.proxy_enable)
        .and_then(|()| set_or_delete_sz("ProxyServer", snapshot.proxy_server.as_deref()))
        .and_then(|()| set_or_delete_sz("ProxyOverride", snapshot.proxy_override.as_deref()));

    unsafe {
        RegCloseKey(hkey);
    }
    res?;

    unsafe {
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_SETTINGS_CHANGED,
            std::ptr::null_mut(),
            0,
        );
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_REFRESH,
            std::ptr::null_mut(),
            0,
        );
    }
    Ok(())
}

#[cfg(not(windows))]
fn write_system_proxy(_snapshot: &ProxySnapshot) -> AppResult<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn silent_boot_requires_unused_unchanged_local_endpoint() {
        let mut s = ProxySnapshot {
            proxy_enable: 1,
            proxy_server: Some("127.0.0.1:7890".into()),
            proxy_override: None,
            auto_config_url: None,
        };
        let record = sample_record(RecoveryPhase::Applied);
        let candidate = |s: &ProxySnapshot, history, busy| -> Option<ProxyGuard> {
            match silent_candidate(
                s.clone(),
                7890..=7910,
                history,
                || Ok((record.owner_sid.clone(), record.machine_id.clone())),
                |_| Ok(busy),
            )
            .unwrap()
            {
                SilentBootCheck::Allow(guard) => Some(guard),
                SilentBootCheck::Skip(_) => None,
            }
        };
        // Dead loopback proxy (no active listener, no recovery record) can be taken over safely.
        assert!(candidate(&s, None, true).is_none());
        let dead_guard = candidate(&s, None, false).unwrap();
        assert!(dead_guard.allows(&s, 7890));
        // If another proxy (e.g. FlClash) grabs 7890 before commit while Tide07 picked 7891, abort!
        assert!(dead_guard
            .verify_dead_ports_before_commit(7891, |p| Ok(p == 7890))
            .is_err());
        // If Tide07 itself bound 7890 (owned_port == 7890), commit is allowed.
        assert!(dead_guard
            .verify_dead_ports_before_commit(7890, |p| Ok(p == 7890))
            .is_ok());
        // Per-scheme dead loopback proxy is accepted for explicit 127.0.0.1, rejected for localhost/unknown scheme.
        let per_scheme = ProxySnapshot {
            proxy_server: Some("http=127.0.0.1:7890;https=127.0.0.1:7891".into()),
            ..s.clone()
        };
        assert!(candidate(&per_scheme, None, false).is_some());
        assert!(candidate(&per_scheme, None, true).is_none());
        for rejected in [
            "localhost:7890",
            "unknown=127.0.0.1:7890",
            "garbage://127.0.0.1:7890",
            "192.168.0.1:7890",
        ] {
            let bad_snap = ProxySnapshot {
                proxy_server: Some(rejected.into()),
                ..s.clone()
            };
            assert!(
                candidate(&bad_snap, None, false).is_none(),
                "expected skip for {rejected}"
            );
        }

        s = record.applied.clone();
        for bad in [
            ProxyRecoveryRecord {
                owner_sid: "foreign".into(),
                ..record.clone()
            },
            ProxyRecoveryRecord {
                machine_id: "other".into(),
                ..record.clone()
            },
            ProxyRecoveryRecord {
                applied: ProxySnapshot {
                    proxy_server: Some("127.0.0.1:7891".into()),
                    ..s.clone()
                },
                ..record.clone()
            },
            ProxyRecoveryRecord {
                applied: ProxySnapshot {
                    proxy_override: None,
                    ..s.clone()
                },
                ..record.clone()
            },
            ProxyRecoveryRecord {
                before: s.clone(),
                ..record.clone()
            },
            ProxyRecoveryRecord {
                version: 0,
                ..record.clone()
            },
        ] {
            assert!(candidate(&s, Some(bad), false).is_none());
        }
        let check = |s: &ProxySnapshot, busy| candidate(s, Some(record.clone()), busy);
        assert!(check(&s, true).is_none());
        let guard = check(&s, false).unwrap();
        assert!(guard.allows(&s, 7890));
        assert!(!guard.allows(&s, 7891));
        assert!(!ProxyGuard::Strict.allows(&s, 7890));
        s.proxy_override = Some("changed".into());
        assert!(!guard.allows(&s, 7890));
        for server in ["127.0.0.1:8888", "192.168.0.1:7890", "http=127.0.0.1:7890"] {
            s.proxy_server = Some(server.into());
            assert!(check(&s, false).is_none());
        }
        s.proxy_enable = 0;
        assert!(check(&s, false).is_some());
        s.auto_config_url = Some("http://localhost/test.pac".into());
        assert!(check(&s, false).is_none());
    }
    use super::*;

    fn sample_record(phase: RecoveryPhase) -> ProxyRecoveryRecord {
        ProxyRecoveryRecord {
            version: 1,
            owner_sid: "S-1-5-21-1-2-3-1001".to_string(),
            machine_id: "machine-a".to_string(),
            session_id: "sess-1".to_string(),
            phase,
            before: ProxySnapshot {
                proxy_enable: 0,
                proxy_server: Some("127.0.0.1:1080".to_string()),
                proxy_override: Some("<local>".to_string()),
                auto_config_url: None,
            },
            applied: ProxySnapshot {
                proxy_enable: 1,
                proxy_server: Some("127.0.0.1:7890".to_string()),
                proxy_override: Some(DEFAULT_PROXY_OVERRIDE.to_string()),
                auto_config_url: None,
            },
        }
    }

    #[test]
    fn applying_recovery_only_restores_exact_write_prefixes_and_protects_external_changes() {
        let rec = sample_record(RecoveryPhase::Applying);

        // Crash before any registry write: already at before.
        assert_eq!(
            evaluate_recovery_decision(&rec, &rec.before),
            RecoveryDecision::AlreadyAtBefore
        );

        // Crash after ProxyEnable write only.
        let mut p1 = rec.before.clone();
        p1.proxy_enable = 1;
        assert_eq!(
            evaluate_recovery_decision(&rec, &p1),
            RecoveryDecision::RestoreToBefore
        );

        // Crash after ProxyEnable + ProxyServer writes.
        let mut p2 = p1.clone();
        p2.proxy_server = rec.applied.proxy_server.clone();
        assert_eq!(
            evaluate_recovery_decision(&rec, &p2),
            RecoveryDecision::RestoreToBefore
        );

        // External app (e.g. FlClash) took over on another port: must NOT overwrite!
        let external = ProxySnapshot {
            proxy_enable: 1,
            proxy_server: Some("127.0.0.1:9999".to_string()),
            proxy_override: Some("<local>".to_string()),
            auto_config_url: None,
        };
        assert_eq!(
            evaluate_recovery_decision(&rec, &external),
            RecoveryDecision::OwnershipLost
        );

        // External app configured PAC: must NOT overwrite!
        let mut with_pac = rec.applied.clone();
        with_pac.auto_config_url = Some("http://127.0.0.1/proxy.pac".to_string());
        assert_eq!(
            evaluate_recovery_decision(&rec, &with_pac),
            RecoveryDecision::OwnershipLost
        );
    }

    #[cfg(windows)]
    #[test]
    fn detects_own_loopback_listener_pid_and_rejects_wrong_pid() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral loopback");
        let port = listener.local_addr().unwrap().port();
        let pid = std::process::id();

        assert!(loopback_listener_matches(port, None).unwrap());
        assert!(verify_loopback_port_owner(port, pid).unwrap());
        assert!(!verify_loopback_port_owner(port, pid.wrapping_add(9999)).unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn foreign_recovery_record_is_skipped_without_touching_system_proxy() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("proxy_backup.json");
        let foreign = sample_record(RecoveryPhase::Applied);
        fs::write(&backup, serde_json::to_vec(&foreign).unwrap()).unwrap();

        let outcome = restore_system_proxy(&backup).unwrap();
        assert_eq!(outcome, RestoreOutcome::ForeignRecordSkipped);
        assert!(backup.is_file(), "foreign backup must remain untouched");
    }
}
