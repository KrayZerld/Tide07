use serde::Serialize;

use crate::shell::error::{AppError, AppResult};

#[cfg(any(windows, test))]
const MAX_RUN_CMD_CHARS: usize = 260;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AutostartStatus {
    /// True when the current executable is registered in HKCU Run with `--silent`.
    pub enabled: bool,
    /// True when an entry exists under `Tide07`, but points to another directory/copy.
    pub path_mismatch: bool,
    /// Platform supports user-level silent autostart.
    pub supported: bool,
}

#[cfg(any(windows, test))]
fn format_run_command(exe_path: &str) -> AppResult<String> {
    let trimmed = exe_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("可执行文件路径为空".to_string()));
    }
    let cmd = format!("\"{trimmed}\" --silent");
    let utf16_len = cmd.encode_utf16().count();
    if utf16_len > MAX_RUN_CMD_CHARS {
        return Err(AppError::InvalidInput(format!(
            "当前路径过长，开机启动命令超出 Windows 260 字符限制（当前 {} UTF-16 单元），请将 Tide07 移至较短目录。",
            utf16_len
        )));
    }
    Ok(cmd)
}

#[cfg(any(windows, test))]
fn parse_run_entry(raw_value: &str, current_exe: &str) -> (bool, bool) {
    let expected = format!("\"{}\" --silent", current_exe.trim());
    if raw_value.trim().eq_ignore_ascii_case(&expected) {
        return (true, false);
    }
    // Any other non-empty value under our `Tide07` key belongs to another portable copy.
    if !raw_value.trim().is_empty() {
        return (false, true);
    }
    (false, false)
}

#[cfg(windows)]
pub fn get_autostart_status() -> AppResult<AutostartStatus> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };

    let exe = std::env::current_exe()
        .map_err(|err| AppError::Portable(format!("无法获取当前可执行文件路径: {err}")))?;
    let exe_str = exe.to_string_lossy();

    let subkey: Vec<u16> = OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(AutostartStatus {
            enabled: false,
            path_mismatch: false,
            supported: true,
        });
    }
    if status != ERROR_SUCCESS {
        return Err(AppError::Internal(format!(
            "无法读取开机启动注册表键 (code={status})"
        )));
    }

    let val_name: Vec<u16> = OsStr::new("Tide07")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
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
    let result = if st == ERROR_FILE_NOT_FOUND {
        Ok(AutostartStatus {
            enabled: false,
            path_mismatch: false,
            supported: true,
        })
    } else if st != ERROR_SUCCESS || ty != REG_SZ || !size.is_multiple_of(2) {
        Ok(AutostartStatus {
            enabled: false,
            path_mismatch: true,
            supported: true,
        })
    } else if size == 0 {
        Ok(AutostartStatus {
            enabled: false,
            path_mismatch: false,
            supported: true,
        })
    } else {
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
            Err(AppError::Internal(format!(
                "读取开机启动项失败 (code={st2})"
            )))
        } else {
            let words = ((actual as usize) / 2).min(buf.len());
            let slice = &buf[..words];
            let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
            let raw = std::ffi::OsString::from_wide(&slice[..end])
                .to_string_lossy()
                .into_owned();
            let (enabled, path_mismatch) = parse_run_entry(&raw, &exe_str);
            Ok(AutostartStatus {
                enabled,
                path_mismatch,
                supported: true,
            })
        }
    };

    unsafe {
        RegCloseKey(hkey);
    }
    result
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
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let exe = std::env::current_exe()
        .map_err(|err| AppError::Portable(format!("无法获取当前可执行文件路径: {err}")))?;
    let exe_str = exe.to_string_lossy().into_owned();
    let cmd = if enabled {
        Some(format_run_command(&exe_str)?)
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
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(AppError::Internal(format!(
            "无法以写权限打开开机启动注册表键 (code={status})"
        )));
    }

    let val_name: Vec<u16> = OsStr::new("Tide07")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let write_res = if let Some(cmd_str) = cmd {
        let data: Vec<u16> = OsStr::new(&cmd_str)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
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
            Err(AppError::Internal(format!(
                "写入开机静默启动项失败 (code={st})"
            )))
        } else {
            Ok(())
        }
    } else {
        let st = unsafe { RegDeleteValueW(hkey, val_name.as_ptr()) };
        if st != ERROR_SUCCESS && st != ERROR_FILE_NOT_FOUND {
            Err(AppError::Internal(format!(
                "移除开机静默启动项失败 (code={st})"
            )))
        } else {
            Ok(())
        }
    };

    unsafe {
        RegCloseKey(hkey);
    }
    write_res?;
    get_autostart_status()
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

    #[test]
    fn formats_and_validates_run_command_length() {
        let cmd = format_run_command(r"C:\Apps\Tide07\Tide07.exe").unwrap();
        assert_eq!(cmd, r#""C:\Apps\Tide07\Tide07.exe" --silent"#);

        let too_long = format!("C:\\{}\\Tide07.exe", "a".repeat(260));
        assert!(format_run_command(&too_long).is_err());

        // Non-BMP emoji occupies 2 UTF-16 code units per char on Windows.
        // 126 emojis = 252 UTF-16 units + quotes/prefix/suffix > 260, even though char count < 260.
        let emoji_path = format!("C:\\{}\\", "🌊".repeat(126));
        assert!(emoji_path.chars().count() + 11 <= MAX_RUN_CMD_CHARS);
        assert!(format_run_command(&emoji_path).is_err());
    }

    #[test]
    fn detects_exact_match_and_portable_path_mismatch() {
        let exe = r"C:\Apps\Tide07\Tide07.exe";
        assert_eq!(
            parse_run_entry(r#""c:\apps\tide07\tide07.exe" --silent"#, exe),
            (true, false)
        );
        assert_eq!(
            parse_run_entry(r#""D:\Other\Tide07\Tide07.exe" --silent"#, exe),
            (false, true)
        );
        assert_eq!(parse_run_entry("", exe), (false, false));
    }
}
