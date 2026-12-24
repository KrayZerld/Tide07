#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use std::thread::JoinHandle;

    type Hkey = isize;
    type Handle = isize;

    const HKEY_CURRENT_USER: Hkey = 0x8000_0001u32 as i32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_NOTIFY: u32 = 0x0010;
    const REG_DWORD: u32 = 4;
    const REG_NOTIFY_CHANGE_LAST_SET: u32 = 0x0000_0004;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const WAIT_OBJECT_0: u32 = 0;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut Hkey,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: Hkey,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegNotifyChangeKeyValue(
            hkey: Hkey,
            b_watch_subtree: i32,
            dw_notify_filter: u32,
            h_event: Handle,
            f_asynchronous: i32,
        ) -> i32;
        fn RegCloseKey(hkey: Hkey) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateEventW(
            lp_event_attributes: *const c_void,
            b_manual_reset: i32,
            b_initial_state: i32,
            lp_name: *const u16,
        ) -> Handle;
        fn SetEvent(h_event: Handle) -> i32;
        fn WaitForMultipleObjects(
            n_count: u32,
            lp_handles: *const Handle,
            b_wait_all: i32,
            dw_milliseconds: u32,
        ) -> u32;
        fn CloseHandle(h_object: Handle) -> i32;
    }

    pub struct TaskbarThemeWatcher {
        exit_event: Handle,
        handle: Option<JoinHandle<()>>,
    }

    impl TaskbarThemeWatcher {
        pub fn stop(&mut self) {
            if self.exit_event != 0 {
                unsafe {
                    let _ = SetEvent(self.exit_event);
                }
            }
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
            if self.exit_event != 0 {
                unsafe {
                    let _ = CloseHandle(self.exit_event);
                }
                self.exit_event = 0;
            }
        }
    }

    impl Drop for TaskbarThemeWatcher {
        fn drop(&mut self) {
            self.stop();
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    const SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    const VALUE_NAME: &str = "SystemUsesLightTheme";

    fn query_from_hkey(hkey: Hkey) -> Option<bool> {
        let value_name = to_wide(VALUE_NAME);
        let mut reg_type: u32 = 0;
        let mut data: u32 = 0;
        let mut data_len: u32 = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                ptr::null_mut(),
                &mut reg_type,
                &mut data as *mut u32 as *mut u8,
                &mut data_len,
            )
        };
        if status == 0 && reg_type == REG_DWORD && data_len == std::mem::size_of::<u32>() as u32 {
            Some(data != 0)
        } else {
            None
        }
    }

    pub fn is_light_taskbar() -> bool {
        let subkey = to_wide(SUBKEY);
        let mut hkey: Hkey = 0;
        let open_status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if open_status != 0 {
            return false;
        }
        let result = query_from_hkey(hkey).unwrap_or(false);
        unsafe {
            RegCloseKey(hkey);
        }
        result
    }

    struct WatchGuards {
        hkey: Hkey,
        reg_event: Handle,
    }

    impl Drop for WatchGuards {
        fn drop(&mut self) {
            unsafe {
                // Close the registry key before closing the notification event handle.
                RegCloseKey(self.hkey);
                CloseHandle(self.reg_event);
            }
        }
    }

    pub fn watch_taskbar_theme<F>(
        thread_name: &'static str,
        initial_light: bool,
        mut on_change: F,
    ) -> TaskbarThemeWatcher
    where
        F: FnMut(bool) + Send + 'static,
    {
        let exit_event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if exit_event == 0 {
            return TaskbarThemeWatcher {
                exit_event: 0,
                handle: None,
            };
        }

        let handle = std::thread::Builder::new()
            .name(thread_name.to_string())
            .spawn(move || {
                let subkey = to_wide(SUBKEY);
                let mut hkey: Hkey = 0;
                let open_status = unsafe {
                    RegOpenKeyExW(
                        HKEY_CURRENT_USER,
                        subkey.as_ptr(),
                        0,
                        KEY_READ | KEY_NOTIFY,
                        &mut hkey,
                    )
                };
                if open_status != 0 {
                    return;
                }

                let reg_event = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
                if reg_event == 0 {
                    unsafe {
                        RegCloseKey(hkey);
                    }
                    return;
                }

                let _guards = WatchGuards { hkey, reg_event };
                let handles = [exit_event, reg_event];
                let mut last = initial_light;
                loop {
                    let reg_status = unsafe {
                        RegNotifyChangeKeyValue(hkey, 0, REG_NOTIFY_CHANGE_LAST_SET, reg_event, 1)
                    };
                    if reg_status != 0 {
                        break;
                    }
                    if let Some(current) = query_from_hkey(hkey) {
                        if current != last {
                            last = current;
                            on_change(current);
                        }
                    }
                    let wait_result =
                        unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
                    if wait_result == WAIT_OBJECT_0 {
                        break;
                    }
                    if wait_result != WAIT_OBJECT_0 + 1 {
                        break;
                    }
                }
            })
            .ok();

        if handle.is_none() {
            unsafe {
                let _ = CloseHandle(exit_event);
            }
            return TaskbarThemeWatcher {
                exit_event: 0,
                handle: None,
            };
        }

        TaskbarThemeWatcher { exit_event, handle }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub struct TaskbarThemeWatcher;

    impl TaskbarThemeWatcher {
        pub fn stop(&mut self) {}
    }

    pub fn is_light_taskbar() -> bool {
        false
    }

    pub fn watch_taskbar_theme<F>(
        _thread_name: &'static str,
        _initial_light: bool,
        _on_change: F,
    ) -> TaskbarThemeWatcher
    where
        F: FnMut(bool) + Send + 'static,
    {
        TaskbarThemeWatcher
    }
}

pub use imp::{is_light_taskbar, watch_taskbar_theme, TaskbarThemeWatcher};

#[cfg(test)]
mod tests {
    use super::watch_taskbar_theme;

    #[test]
    fn taskbar_theme_watcher_stops_cleanly() {
        let mut watcher = watch_taskbar_theme("demo00-tray-test-watch", false, |_| {});
        watcher.stop();
        // Idempotent second stop should be a safe no-op.
        watcher.stop();
    }
}
