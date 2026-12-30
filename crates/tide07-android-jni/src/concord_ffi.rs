//! C ABI bindings matching `concord-net/concord` (`bins/android/src/abi.rs` & `crates/ffi/src/abi.rs`).
//!
//! Ownership at Concord 6c554b4ef528eab5ab246ccfeb2dd3ad6b50b517:
//! - concord_open_callback returning 0 already called release(context).
//! - concord_set_platform_host returning -1 already called release(context).
//!   Never reclaim either context again on failure.
//! - Replacement/clear uses ArcSwapOption<CHost>. Each load_full() retains an Arc
//!   until its callback returns, so release runs after the last in-flight call.
//! - concord_adopt_fd takes OwnedFd on entry, even on failure (0). Never close
//!   the transferred descriptor in the caller.

use std::ffi::{c_char, c_void};

pub type DeliverFn =
    unsafe extern "C" fn(context: *mut c_void, data: *const u8, len: usize) -> bool;
pub type ReleaseFn = unsafe extern "C" fn(context: *mut c_void);
pub type ThreadStartFn = unsafe extern "C" fn(context: *mut c_void);

pub type ProtectFn = unsafe extern "C" fn(context: *mut c_void, fd: i32) -> bool;
pub type ResolveUidFn = unsafe extern "C" fn(
    context: *mut c_void,
    protocol: i32,
    source: *const c_char,
    target: *const c_char,
) -> i32;
pub type ResolvePackageFn =
    unsafe extern "C" fn(context: *mut c_void, uid: i32, buffer: *mut u8, capacity: usize) -> usize;

#[repr(C)]
pub struct ConcordPlatformHost {
    pub context: *mut c_void,
    pub protect: ProtectFn,
    pub resolve_uid: ResolveUidFn,
    pub resolve_package: ResolvePackageFn,
    pub release: Option<ReleaseFn>,
}

#[cfg(target_os = "android")]
extern "C" {
    pub fn concord_start(on_thread_start: Option<ThreadStartFn>, context: *mut c_void) -> i32;
    pub fn concord_set_platform_host(host: *const ConcordPlatformHost) -> i32;
    pub fn concord_open_callback(
        deliver: DeliverFn,
        context: *mut c_void,
        release: Option<ReleaseFn>,
    ) -> u64;
    pub fn concord_send(session: u64, data: *const u8, len: usize) -> i32;
    pub fn concord_close(session: u64);
    pub fn concord_adopt_fd(fd: i32) -> u64;
}

/// Non-Android host stubs so `cargo clippy --workspace` and host unit tests pass cleanly.
///
/// # Safety
/// Stub only; never invoked on Android.
#[cfg(not(target_os = "android"))]
#[allow(dead_code, clippy::missing_safety_doc)]
pub unsafe fn concord_start(_on_thread_start: Option<ThreadStartFn>, _context: *mut c_void) -> i32 {
    -1
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code, clippy::missing_safety_doc)]
pub unsafe fn concord_set_platform_host(_host: *const ConcordPlatformHost) -> i32 {
    -1
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code, clippy::missing_safety_doc)]
pub unsafe fn concord_open_callback(
    _deliver: DeliverFn,
    _context: *mut c_void,
    _release: Option<ReleaseFn>,
) -> u64 {
    0
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code, clippy::missing_safety_doc)]
pub unsafe fn concord_send(_session: u64, _data: *const u8, _len: usize) -> i32 {
    0
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code, clippy::missing_safety_doc)]
pub unsafe fn concord_close(_session: u64) {}

#[cfg(not(target_os = "android"))]
#[allow(dead_code, clippy::missing_safety_doc)]
pub unsafe fn concord_adopt_fd(_fd: i32) -> u64 {
    0
}
