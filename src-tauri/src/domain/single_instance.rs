use crate::shell::error::{AppError, AppResult};

/// Per-user single-instance guard that prevents two portable copies of Tide07
/// (even launched from different folders) from mutating the Windows system
/// proxy simultaneously.
pub struct UserInstanceGuard {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

// SAFETY: A Win32 mutex handle owned by this process is closed on Drop and is
// never mutated concurrently without synchronization.
#[cfg(windows)]
unsafe impl Send for UserInstanceGuard {}
#[cfg(windows)]
unsafe impl Sync for UserInstanceGuard {}

impl UserInstanceGuard {
    /// Acquires the named mutex scoped to the current Windows logon session.
    pub fn acquire(name: &str) -> AppResult<Self> {
        #[cfg(windows)]
        {
            use std::ffi::OsStr;
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Foundation::{
                CloseHandle, GetLastError, ERROR_ALREADY_EXISTS,
            };
            use windows_sys::Win32::System::Threading::CreateMutexW;

            let scoped = format!("Local\\{name}");
            let wide: Vec<u16> = OsStr::new(&scoped)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            // SAFETY: `wide` is a valid NUL-terminated UTF-16 string and
            // `CreateMutexW` returns either NULL or a valid kernel handle.
            let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
            if handle.is_null() {
                return Err(AppError::Portable(
                    "无法创建单实例互斥锁（CreateMutexW 失败）".to_string(),
                ));
            }
            // SAFETY: `GetLastError` reads the calling thread's last-error code.
            let last_err = unsafe { GetLastError() };
            if last_err == ERROR_ALREADY_EXISTS {
                // SAFETY: `handle` is non-null and owned by this call.
                unsafe {
                    CloseHandle(handle);
                }
                return Err(AppError::Conflict(
                    "检测到另一个 Tide07 实例正在运行，已阻止重复启动以保护系统代理状态。"
                        .to_string(),
                ));
            }
            Ok(Self { handle })
        }

        #[cfg(not(windows))]
        {
            let _ = name;
            Ok(Self {})
        }
    }
}

impl Drop for UserInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::CloseHandle;
            if !self.handle.is_null() {
                // SAFETY: `self.handle` is a valid handle acquired in `acquire`.
                unsafe {
                    CloseHandle(self.handle);
                }
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn second_acquisition_with_same_name_is_rejected_until_dropped() {
        let name = format!("Tide07-Test-Mutex-{}", std::process::id());
        let first = UserInstanceGuard::acquire(&name).expect("first lock");
        let second = UserInstanceGuard::acquire(&name);
        assert!(second.is_err(), "duplicate mutex acquisition must fail");
        drop(first);

        let reacquired = UserInstanceGuard::acquire(&name);
        assert!(reacquired.is_ok(), "mutex should be released on drop");
    }
}
