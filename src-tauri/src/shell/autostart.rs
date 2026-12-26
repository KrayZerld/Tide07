use std::ffi::OsStr;
#[cfg(windows)]
use std::sync::Mutex;

use serde::Serialize;

use crate::shell::error::{AppError, AppResult};

#[cfg(any(windows, test))]
const MAX_RUN_CMD_UTF16_UNITS: usize = 260;

#[cfg(windows)]
const TIDE07_RUN_VALUE_NAME: &str = "Tide07";

#[cfg(windows)]
static AUTOSTART_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AutostartStatus {
    /// True when the current executable is registered in HKCU Run with `--silent`.
    pub enabled: bool,
    /// True when an entry exists under `Tide07`, but points to another directory/copy or foreign value.
    pub path_mismatch: bool,
    /// Platform supports user-level silent autostart.
    pub supported: bool,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunEntryKind {
    Missing,
    Owned,
    PathMismatch,
    Foreign,
}

#[cfg(any(windows, test))]
fn os_str_to_wide(s: &OsStr) -> Vec<u16> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        s.encode_wide().collect()
    }
    #[cfg(not(windows))]
    {
        s.to_string_lossy().encode_utf16().collect()
    }
}

#[cfg(any(windows, test))]
fn format_run_command_wide(exe_path: &OsStr) -> AppResult<Vec<u16>> {
    let exe_wide = os_str_to_wide(exe_path);
    let trimmed_empty = exe_wide
        .iter()
        .all(|&u| u == b' ' as u16 || u == b'\t' as u16);
    if exe_wide.is_empty() || trimmed_empty || exe_wide.contains(&0) {
        return Err(AppError::InvalidInput("可执行文件路径无效".to_string()));
    }

    let suffix: Vec<u16> = "\" --silent".encode_utf16().collect();
    let mut cmd = Vec::with_capacity(1 + exe_wide.len() + suffix.len());
    cmd.push(b'"' as u16);
    cmd.extend_from_slice(&exe_wide);
    cmd.extend_from_slice(&suffix);

    if cmd.len() > MAX_RUN_CMD_UTF16_UNITS {
        return Err(AppError::InvalidInput(format!(
            "当前路径过长，开机启动命令超出 Windows 260 字符限制（当前 {} UTF-16 单元），请将 Tide07 移至较短目录。",
            cmd.len()
        )));
    }
    Ok(cmd)
}

#[cfg(any(windows, test))]
fn normalize_windows_path(raw: &str) -> String {
    let stripped = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(unc) = raw.strip_prefix(r"\\?\unc\") {
        format!(r"\\{unc}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.to_string()
    };
    stripped.replace('/', r"\").to_lowercase()
}

#[cfg(any(windows, test))]
fn extract_filename_lower(norm_path: &str) -> Option<&str> {
    norm_path
        .rsplit('\\')
        .next()
        .filter(|name| !name.is_empty())
}

#[cfg(any(windows, test))]
fn classify_run_entry_wide(raw_wide: &[u16], current_exe: &OsStr) -> RunEntryKind {
    let without_trailing_nul = match raw_wide.last() {
        Some(&0) => &raw_wide[..raw_wide.len() - 1],
        _ => raw_wide,
    };
    if without_trailing_nul.contains(&0) {
        return RunEntryKind::Foreign;
    }

    let Ok(decoded) = String::from_utf16(without_trailing_nul) else {
        return RunEntryKind::Foreign;
    };
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        return RunEntryKind::Missing;
    }

    let Some(after_open) = trimmed.strip_prefix('"') else {
        return RunEntryKind::Foreign;
    };
    let Some((entry_exe_raw, rest)) = after_open.split_once('"') else {
        return RunEntryKind::Foreign;
    };
    let rest_trimmed = rest.trim();
    let entry_silent = match rest_trimmed {
        "" => false,
        "--silent" => true,
        _ => return RunEntryKind::Foreign,
    };

    let Ok(current_str) = String::from_utf16(&os_str_to_wide(current_exe)) else {
        return RunEntryKind::Foreign;
    };
    let current_norm = normalize_windows_path(current_str.trim());
    let entry_norm = normalize_windows_path(entry_exe_raw.trim());

    if entry_norm == current_norm && entry_silent {
        return RunEntryKind::Owned;
    }

    if let (Some(cur_name), Some(ent_name)) = (
        extract_filename_lower(&current_norm),
        extract_filename_lower(&entry_norm),
    ) {
        if cur_name == ent_name {
            return RunEntryKind::PathMismatch;
        }
    }

    RunEntryKind::Foreign
}

#[cfg(windows)]
fn read_run_entry_kind(
    hkey: windows_sys::Win32::System::Registry::HKEY,
    val_name: &[u16],
    current_exe: &OsStr,
) -> AppResult<RunEntryKind> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{RegQueryValueExW, REG_SZ};

    let mut ty: u32 = 0;
    let mut size: u32 = 0;
    let st = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null(),
            &mut ty,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if st == ERROR_FILE_NOT_FOUND {
        return Ok(RunEntryKind::Missing);
    }
    if st != ERROR_SUCCESS || ty != REG_SZ || !size.is_multiple_of(2) {
        return Ok(RunEntryKind::Foreign);
    }
    if size == 0 {
        return Ok(RunEntryKind::Missing);
    }

    let mut buf = vec![0u16; (size as usize) / 2];
    let mut actual = size;
    let st2 = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null(),
            &mut ty,
            buf.as_mut_ptr().cast(),
            &mut actual,
        )
    };
    if st2 != ERROR_SUCCESS || ty != REG_SZ || !actual.is_multiple_of(2) {
        return Err(AppError::Internal(format!(
            "读取开机启动项失败 (code={st2})"
        )));
    }
    let words = ((actual as usize) / 2).min(buf.len());
    Ok(classify_run_entry_wide(&buf[..words], current_exe))
}

#[cfg(any(windows, test))]
fn status_from_kind(kind: RunEntryKind) -> AutostartStatus {
    match kind {
        RunEntryKind::Missing => AutostartStatus {
            enabled: false,
            path_mismatch: false,
            supported: true,
        },
        RunEntryKind::Owned => AutostartStatus {
            enabled: true,
            path_mismatch: false,
            supported: true,
        },
        RunEntryKind::PathMismatch | RunEntryKind::Foreign => AutostartStatus {
            enabled: false,
            path_mismatch: true,
            supported: true,
        },
    }
}

#[cfg(windows)]
pub fn get_autostart_status() -> AppResult<AutostartStatus> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
    };

    let _guard = AUTOSTART_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let exe = std::env::current_exe()
        .map_err(|err| AppError::Portable(format!("无法获取当前可执行文件路径: {err}")))?;

    let subkey: Vec<u16> = OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(status_from_kind(RunEntryKind::Missing));
    }
    if status != ERROR_SUCCESS {
        return Err(AppError::Internal(format!(
            "无法读取开机启动注册表键 (code={status})"
        )));
    }

    let val_name: Vec<u16> = OsStr::new(TIDE07_RUN_VALUE_NAME)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let kind_res = read_run_entry_kind(hkey, &val_name, exe.as_os_str());
    unsafe {
        RegCloseKey(hkey);
    }
    kind_res.map(status_from_kind)
}

#[cfg(not(windows))]
pub fn get_autostart_status() -> AppResult<AutostartStatus> {
    Ok(AutostartStatus {
        enabled: false,
        path_mismatch: false,
        supported: false,
    })
}

#[cfg(windows)]
pub fn set_autostart_enabled(enabled: bool) -> AppResult<AutostartStatus> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let _guard = AUTOSTART_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let exe = std::env::current_exe()
        .map_err(|err| AppError::Portable(format!("无法获取当前可执行文件路径: {err}")))?;
    let cmd_wide = if enabled {
        let mut wide = format_run_command_wide(exe.as_os_str())?;
        wide.push(0);
        Some(wide)
    } else {
        None
    };

    let subkey: Vec<u16> = OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(AppError::Internal(format!(
            "无法以读写权限打开开机启动注册表键 (code={status})"
        )));
    }

    let val_name: Vec<u16> = OsStr::new(TIDE07_RUN_VALUE_NAME)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let op_res = (|| -> AppResult<AutostartStatus> {
        let existing = read_run_entry_kind(hkey, &val_name, exe.as_os_str())?;

        if existing == RunEntryKind::Foreign {
            return Err(AppError::InvalidInput(format!(
                "注册表启动项 \"{TIDE07_RUN_VALUE_NAME}\" 属于其他程序或未知格式，已拒绝覆盖或删除。"
            )));
        }

        if let Some(data) = cmd_wide {
            let st = unsafe {
                RegSetValueExW(
                    hkey,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                )
            };
            if st != ERROR_SUCCESS {
                return Err(AppError::Internal(format!(
                    "写入开机静默启动项失败 (code={st})"
                )));
            }
        } else {
            if existing == RunEntryKind::PathMismatch {
                return Err(AppError::InvalidInput(
                    "当前开机启动项指向另一个 Tide07 便携目录副本，已拒绝误删；请在对应目录中关闭或重新启用迁移。"
                        .to_string(),
                ));
            }
            let st = unsafe { RegDeleteValueW(hkey, val_name.as_ptr()) };
            if st != ERROR_SUCCESS && st != ERROR_FILE_NOT_FOUND {
                return Err(AppError::Internal(format!(
                    "移除开机静默启动项失败 (code={st})"
                )));
            }
        }

        let after = read_run_entry_kind(hkey, &val_name, exe.as_os_str())?;
        Ok(status_from_kind(after))
    })();

    unsafe {
        RegCloseKey(hkey);
    }
    op_res
}

#[cfg(not(windows))]
pub fn set_autostart_enabled(_enabled: bool) -> AppResult<AutostartStatus> {
    Err(AppError::InvalidInput(
        "当前平台不支持 Windows 用户级开机静默启动".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[test]
    fn formats_and_validates_run_command_length() {
        let p259 = "a".repeat(259 - 11);
        let p260 = "a".repeat(260 - 11);
        let p261 = "a".repeat(261 - 11);

        assert_eq!(
            format_run_command_wide(OsStr::new(&p259)).unwrap().len(),
            259
        );
        assert_eq!(
            format_run_command_wide(OsStr::new(&p260)).unwrap().len(),
            260
        );
        assert!(format_run_command_wide(OsStr::new(&p261)).is_err());

        // Non-BMP emoji occupies 2 UTF-16 code units per char on Windows.
        let emoji_path = format!("C:\\{}\\", "🌊".repeat(126));
        assert!(format_run_command_wide(OsStr::new(&emoji_path)).is_err());
    }

    #[test]
    fn classifies_owned_portable_mismatch_extended_unc_and_foreign_entries() {
        let exe = OsStr::new(r"C:\Apps\Tide07\Tide07.exe");
        assert_eq!(
            classify_run_entry_wide(&to_wide_nul(r#""c:\apps\tide07\tide07.exe" --silent"#), exe),
            RunEntryKind::Owned
        );
        assert_eq!(
            classify_run_entry_wide(
                &to_wide_nul(r#""\\?\C:\Apps\Tide07\Tide07.exe" --silent"#),
                exe
            ),
            RunEntryKind::Owned
        );
        assert_eq!(
            classify_run_entry_wide(&to_wide_nul(r#""D:\Other\Tide07.exe" --silent"#), exe),
            RunEntryKind::PathMismatch
        );
        assert_eq!(
            classify_run_entry_wide(&to_wide_nul(r#""C:\OtherApp\Other.exe" --silent"#), exe),
            RunEntryKind::Foreign
        );
        assert_eq!(
            classify_run_entry_wide(&to_wide_nul(""), exe),
            RunEntryKind::Missing
        );
    }
}
