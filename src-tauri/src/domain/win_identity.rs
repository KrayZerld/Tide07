use crate::shell::error::{AppError, AppResult};

/// Returns the current Windows user's SID string (e.g. `S-1-5-21-...`).
pub fn current_user_sid() -> AppResult<String> {
    #[cfg(windows)]
    {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
        use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
        use windows_sys::Win32::Security::{
            GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: `GetCurrentProcess()` returns a pseudo-handle; `token` receives
        // an owned token handle on success.
        let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if ok == 0 || token.is_null() {
            return Err(AppError::Internal(
                "无法打开当前进程令牌以获取用户 SID".to_string(),
            ));
        }

        let mut needed: u32 = 0;
        // SAFETY: First call queries required buffer size.
        unsafe {
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed);
        }
        if needed == 0 {
            // SAFETY: `token` is a valid handle opened above.
            unsafe {
                CloseHandle(token);
            }
            return Err(AppError::Internal("查询当前用户令牌大小失败".to_string()));
        }

        let mut buf = vec![0u8; needed as usize];
        // SAFETY: `buf` has at least `needed` bytes for `TOKEN_USER`.
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        };
        // SAFETY: `token` is no longer needed after reading `TOKEN_USER`.
        unsafe {
            CloseHandle(token);
        }
        if ok == 0 {
            return Err(AppError::Internal("读取当前用户 SID 失败".to_string()));
        }

        // SAFETY: `buf` was populated by `GetTokenInformation(TokenUser)` and is
        // aligned enough for reading the `PSID` pointer via `read_unaligned`.
        let sid_ptr = unsafe {
            std::ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_USER>())
                .User
                .Sid
        };
        let mut wide_ptr: *mut u16 = std::ptr::null_mut();
        // SAFETY: `sid_ptr` points into `buf` which stays alive for this call.
        let ok = unsafe { ConvertSidToStringSidW(sid_ptr, &mut wide_ptr) };
        if ok == 0 || wide_ptr.is_null() {
            return Err(AppError::Internal("格式化用户 SID 字符串失败".to_string()));
        }

        // SAFETY: `wide_ptr` is a NUL-terminated UTF-16 string allocated by Windows.
        let sid = unsafe {
            let mut len = 0usize;
            while *wide_ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(wide_ptr, len);
            let s = OsString::from_wide(slice).to_string_lossy().into_owned();
            LocalFree(wide_ptr.cast());
            s
        };
        Ok(sid)
    }

    #[cfg(not(windows))]
    {
        Ok("non-windows-user".to_string())
    }
}

/// Returns the machine's persistent Windows `MachineGuid` (used to prevent
/// stale `proxy_backup.json` files copied across machines from mutating a
/// foreign host's system proxy).
pub fn current_machine_id() -> AppResult<String> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
            REG_SZ,
        };

        let subkey: Vec<u16> = OsStr::new(r"SOFTWARE\Microsoft\Cryptography")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let value_name: Vec<u16> = OsStr::new("MachineGuid")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut hkey: HKEY = std::ptr::null_mut();
        // SAFETY: `subkey` is NUL-terminated UTF-16; `hkey` receives the opened key.
        let status =
            unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if status != ERROR_SUCCESS {
            return Err(AppError::Internal(format!(
                "无法读取 MachineGuid 注册表键 (code={status})"
            )));
        }

        let mut reg_type: u32 = 0;
        let mut size_bytes: u32 = 0;
        // SAFETY: Query required byte length for `MachineGuid`.
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                std::ptr::null(),
                &mut reg_type,
                std::ptr::null_mut(),
                &mut size_bytes,
            )
        };
        if status != ERROR_SUCCESS || reg_type != REG_SZ || size_bytes == 0 {
            // SAFETY: `hkey` was opened above.
            unsafe {
                RegCloseKey(hkey);
            }
            return Err(AppError::Internal(
                "MachineGuid 不存在或类型异常".to_string(),
            ));
        }

        let mut buf = vec![0u16; (size_bytes as usize).div_ceil(2)];
        // SAFETY: `buf` has at least `size_bytes` bytes.
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                std::ptr::null(),
                &mut reg_type,
                buf.as_mut_ptr().cast(),
                &mut size_bytes,
            )
        };
        // SAFETY: `hkey` is no longer needed.
        unsafe {
            RegCloseKey(hkey);
        }
        if status != ERROR_SUCCESS {
            return Err(AppError::Internal(format!(
                "读取 MachineGuid 值失败 (code={status})"
            )));
        }

        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let guid = std::ffi::OsString::from_wide(&buf[..end])
            .to_string_lossy()
            .into_owned();
        Ok(guid)
    }

    #[cfg(not(windows))]
    {
        Ok("non-windows-machine".to_string())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn reads_current_user_sid_and_machine_guid() {
        let sid = current_user_sid().expect("user sid");
        assert!(sid.starts_with("S-1-"), "unexpected sid: {sid}");
        let guid = current_machine_id().expect("machine guid");
        assert!(!guid.trim().is_empty());
    }
}
