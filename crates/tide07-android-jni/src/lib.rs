//! Thin Rust JNI bridge for Tide07 Android M0 probe.
//!
//! Connects Kotlin `TideVpnService` to prebuilt `libconcord.so` via its 6-symbol C ABI.

pub mod android_core;
pub mod concord_ffi;
pub mod rpc;

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use crate::concord_ffi::{concord_close, concord_open_callback, concord_send};
use crate::rpc::build_rpc_request;

const RPC_TIMEOUT: Duration = Duration::from_secs(10);

struct SessionBox {
    pending: Mutex<HashMap<u64, mpsc::Sender<Value>>>,
    events: Mutex<Vec<Value>>,
}

impl SessionBox {
    fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            events: Mutex::new(Vec::new()),
        }
    }

    fn on_message(&self, bytes: &[u8]) {
        let Ok(val) = serde_json::from_slice::<Value>(bytes) else {
            return;
        };
        if let Some(id) = val.get("id").and_then(Value::as_u64) {
            let tx = self
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
            if let Some(tx) = tx {
                let _ = tx.send(val);
            }
            return;
        }
        let mut events = self.events.lock().unwrap_or_else(|e| e.into_inner());
        if events.len() >= 128 {
            events.remove(0);
        }
        events.push(val);
    }
}

struct ActiveSession {
    handle: u64,
    inbox: Arc<SessionBox>,
}

static SESSION: OnceLock<Mutex<Option<ActiveSession>>> = OnceLock::new();
static NEXT_RPC_ID: AtomicU64 = AtomicU64::new(1);
static PROTECT_CALLS: AtomicU64 = AtomicU64::new(0);
static PROTECT_ALLOWED: AtomicU64 = AtomicU64::new(0);
static PROTECT_DENIED: AtomicU64 = AtomicU64::new(0);

fn session_slot() -> &'static Mutex<Option<ActiveSession>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

unsafe extern "C" fn deliver_callback(context: *mut c_void, data: *const u8, len: usize) -> bool {
    if context.is_null() {
        return false;
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `context` is an `Arc::into_raw` pointer of `SessionBox`, alive until `release_callback`.
        let inbox = unsafe { &*context.cast::<SessionBox>() };
        if len > tide07_core::ipc::frame::DEFAULT_HOST_MAX_REPLY_BYTES {
            inbox
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            let _ = session_slot()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            return false;
        }
        let slice = if len == 0 || data.is_null() {
            &[]
        } else {
            // SAFETY: Concord guarantees `data` points to `len` valid bytes during this call.
            unsafe { std::slice::from_raw_parts(data, len) }
        };
        inbox.on_message(slice);
        true
    }));
    result.unwrap_or(false)
}

unsafe extern "C" fn release_session_callback(context: *mut c_void) {
    if context.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: balances `Arc::into_raw` passed to `concord_open_callback`.
        unsafe {
            drop(Arc::from_raw(context.cast::<SessionBox>()));
        }
    }));
}

pub fn ensure_session_open() -> Result<u64, String> {
    let mut guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(active) = guard.as_ref() {
        return Ok(active.handle);
    }

    let inbox = Arc::new(SessionBox::new());
    let raw_ctx = Arc::into_raw(Arc::clone(&inbox))
        .cast_mut()
        .cast::<c_void>();
    // SAFETY: `deliver_callback` and `release_session_callback` are thread-safe C callbacks.
    let handle =
        unsafe { concord_open_callback(deliver_callback, raw_ctx, Some(release_session_callback)) };
    if handle == 0 {
        return Err("concord_open_callback returned 0 (core not started)".to_string());
    }
    *guard = Some(ActiveSession { handle, inbox });
    Ok(handle)
}

pub fn close_session() {
    let active = session_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(active) = active {
        // SAFETY: `active.handle` was returned by `concord_open_callback`.
        unsafe {
            concord_close(active.handle);
        }
    }
}

pub fn call_rpc(method: &str, params: Value) -> Result<Value, String> {
    let (handle, inbox) = {
        let guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
        let active = guard
            .as_ref()
            .ok_or_else(|| "Concord RPC session is not open".to_string())?;
        (active.handle, Arc::clone(&active.inbox))
    };

    let id = NEXT_RPC_ID.fetch_add(1, Ordering::Relaxed);
    let payload = build_rpc_request(id, method, params);
    let (tx, rx) = mpsc::channel::<Value>();
    inbox
        .pending
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, tx);

    // SAFETY: `payload` is a valid readable slice for the duration of `concord_send`.
    let sent = unsafe { concord_send(handle, payload.as_ptr(), payload.len()) };
    if sent == 0 {
        inbox
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        return Err(format!("concord_send failed for method {method}"));
    }

    match rx.recv_timeout(RPC_TIMEOUT) {
        Ok(reply) => {
            if let Some(err) = reply.get("error") {
                Err(format!("RPC {method} error: {err}"))
            } else {
                reply
                    .get("result")
                    .cloned()
                    .ok_or_else(|| format!("RPC {method}: missing result"))
            }
        }
        Err(err) => {
            inbox
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
            Err(format!("RPC {method} timeout/closed: {err}"))
        }
    }
}

pub fn open_fd_count() -> i64 {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        match std::fs::read_dir("/proc/self/fd") {
            Ok(iter) => iter.count() as i64,
            Err(_) => -1,
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        -1
    }
}

pub fn probe_stats_json() -> String {
    let session_active = session_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some();
    json!({
        "openFdCount": open_fd_count(),
        "protectCalls": PROTECT_CALLS.load(Ordering::Relaxed),
        "protectAllowed": PROTECT_ALLOWED.load(Ordering::Relaxed),
        "protectDenied": PROTECT_DENIED.load(Ordering::Relaxed),
        "sessionActive": session_active,
    })
    .to_string()
}

#[cfg(any(target_os = "android", test))]
fn stop_report(
    mut rpc: impl FnMut(&str) -> Result<Value, String>,
    clear_host: impl FnOnce() -> i32,
) -> Value {
    let mut errors = Vec::new();
    let mut stop = |method: &str| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rpc(method)))
            .unwrap_or_else(|_| Err("panic".into()))
            .unwrap_or_else(|err| {
                errors.push(format!("{method}: {err}"));
                Value::Null
            })
    };
    let tun = stop("tun.stop");
    let engine = stop("engine.stop");
    let host = clear_host();
    if host != 0 {
        errors.push(format!("concord_set_platform_host(null): {host}"));
    }
    let mut report = json!({"ok": errors.is_empty(), "data": {
        "tunStop": tun, "engineStop": engine, "hostClear": host
    }});
    if !errors.is_empty() {
        report["error"] = Value::String(errors.join("; "));
    }
    report
}

#[cfg(target_os = "android")]
mod android_jni {
    use std::ffi::{c_char, c_void, CStr};
    use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd};
    use std::sync::OnceLock;

    use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
    use jni::sys::{jint, jstring};
    use jni::{JNIEnv, JavaVM};
    use serde_json::json;

    use crate::concord_ffi::{
        concord_adopt_fd, concord_set_platform_host, concord_start, ConcordPlatformHost,
    };
    use crate::rpc::{
        build_apply_whole_params, build_hello_params, build_init_params, build_tun_start_params,
    };
    use crate::{
        call_rpc, ensure_session_open, probe_stats_json, PROTECT_ALLOWED, PROTECT_CALLS,
        PROTECT_DENIED,
    };

    static JAVA_VM: OnceLock<JavaVM> = OnceLock::new();

    struct VpnHostContext {
        service_ref: GlobalRef,
    }

    unsafe extern "C" fn attach_thread_hook(_context: *mut c_void) {
        let _ = std::panic::catch_unwind(|| {
            if let Some(vm) = JAVA_VM.get() {
                let _ = vm.attach_current_thread_as_daemon();
            }
        });
    }

    // Daemon threads stay attached between callbacks. Pop even on a JNI error,
    // and clear any pending exception before the next callback on this thread.
    fn host_frame<T>(
        env: &mut JNIEnv,
        fallback: T,
        f: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>,
    ) -> T {
        env.with_local_frame(16, f).unwrap_or_else(|_| {
            let _ = env.exception_clear();
            fallback
        })
    }

    unsafe extern "C" fn host_protect(context: *mut c_void, fd: i32) -> bool {
        PROTECT_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if context.is_null() {
            PROTECT_DENIED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return false;
        }
        let allowed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(vm) = JAVA_VM.get() else {
                return false;
            };
            let Ok(mut env) = vm.attach_current_thread_as_daemon() else {
                return false;
            };
            // SAFETY: `context` is an owned `Box<VpnHostContext>` alive until `host_release`.
            let host = unsafe { &*context.cast::<VpnHostContext>() };
            host_frame(&mut env, false, |env| {
                env.call_method(
                    host.service_ref.as_obj(),
                    "protectFromNative",
                    "(I)Z",
                    &[JValue::Int(fd)],
                )?
                .z()
            })
        }))
        .unwrap_or(false);

        if allowed {
            PROTECT_ALLOWED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        } else {
            PROTECT_DENIED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        allowed
    }

    unsafe extern "C" fn host_resolve_uid(
        context: *mut c_void,
        protocol: i32,
        source: *const c_char,
        target: *const c_char,
    ) -> i32 {
        if context.is_null() || source.is_null() || target.is_null() {
            return -1;
        }
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(vm) = JAVA_VM.get() else {
                return -1;
            };
            let Ok(mut env) = vm.attach_current_thread_as_daemon() else {
                return -1;
            };
            // SAFETY: Concord guarantees NUL-terminated UTF-8 strings for the call lifetime.
            let Ok(src_str) = unsafe { CStr::from_ptr(source) }.to_str() else {
                return -1;
            };
            // SAFETY: as above.
            let Ok(dst_str) = unsafe { CStr::from_ptr(target) }.to_str() else {
                return -1;
            };
            host_frame(&mut env, -1, |env| {
                let j_src = env.new_string(src_str)?;
                let j_dst = env.new_string(dst_str)?;
                // SAFETY: context is valid until host_release.
                let host = unsafe { &*context.cast::<VpnHostContext>() };
                env.call_method(
                    host.service_ref.as_obj(),
                    "resolveUidFromNative",
                    "(ILjava/lang/String;Ljava/lang/String;)I",
                    &[
                        JValue::Int(protocol),
                        JValue::Object(&j_src),
                        JValue::Object(&j_dst),
                    ],
                )?
                .i()
            })
        }))
        .unwrap_or(-1)
    }

    unsafe extern "C" fn host_resolve_package(
        context: *mut c_void,
        uid: i32,
        buffer: *mut u8,
        capacity: usize,
    ) -> usize {
        if context.is_null() {
            return 0;
        }
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(vm) = JAVA_VM.get() else {
                return 0;
            };
            let Ok(mut env) = vm.attach_current_thread_as_daemon() else {
                return 0;
            };
            // SAFETY: `context` is valid until `host_release`.
            let host = unsafe { &*context.cast::<VpnHostContext>() };
            host_frame(&mut env, 0, |env| {
                let obj = env
                    .call_method(
                        host.service_ref.as_obj(),
                        "resolvePackageFromNative",
                        "(I)Ljava/lang/String;",
                        &[JValue::Int(uid)],
                    )?
                    .l()?;
                if obj.is_null() {
                    return Ok(0);
                }
                let jstr = JString::from(obj);
                let rust_str = env.get_string(&jstr)?;
                let bytes = rust_str.to_bytes();
                if !buffer.is_null() && bytes.len() <= capacity {
                    // SAFETY: caller provides `capacity` writable bytes in `buffer`.
                    unsafe {
                        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, bytes.len());
                    }
                }
                Ok(bytes.len())
            })
        }))
        .unwrap_or(0)
    }

    unsafe extern "C" fn host_release(context: *mut c_void) {
        if context.is_null() {
            return;
        }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: balances `Box::into_raw` created in `nativeSetVpnHost`.
            unsafe {
                drop(Box::from_raw(context.cast::<VpnHostContext>()));
            }
        }));
    }

    fn return_jstring(env: &mut JNIEnv, text: String) -> jstring {
        env.new_string(text)
            .map(|s| s.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }

    fn ok_json(data: serde_json::Value) -> String {
        json!({ "ok": true, "data": data }).to_string()
    }

    fn err_json(msg: impl ToString) -> String {
        json!({ "ok": false, "error": msg.to_string() }).to_string()
    }

    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeStartCore(
        mut env: JNIEnv,
        _class: JClass,
        home_dir: JString,
        sdk_int: jint,
    ) -> jstring {
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if JAVA_VM.get().is_none() {
                if let Ok(vm) = env.get_java_vm() {
                    let _ = JAVA_VM.set(vm);
                }
            }
            let home: String = env
                .get_string(&home_dir)
                .map_err(|e| format!("invalid homeDir string: {e}"))?
                .into();

            // SAFETY: `attach_thread_hook` is safe to invoke on every Concord worker thread.
            let started = unsafe { concord_start(Some(attach_thread_hook), std::ptr::null_mut()) };
            if started != 0 {
                return Err(format!("concord_start returned {started}"));
            }
            let session = ensure_session_open()?;
            let hello = call_rpc("core.hello", build_hello_params("0.1.0-m0"))?;
            let _ = call_rpc("core.init", build_init_params(&home, sdk_int))?;
            Ok::<_, String>(json!({
                "session": session,
                "hello": hello
            }))
        }))
        .unwrap_or_else(|_| Err("panic inside nativeStartCore".to_string()));

        let text = match out {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e),
        };
        return_jstring(&mut env, text)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeApplyYaml(
        mut env: JNIEnv,
        _class: JClass,
        yaml_path: JString,
    ) -> jstring {
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let path: String = env
                .get_string(&yaml_path)
                .map_err(|e| format!("invalid yamlPath: {e}"))?
                .into();
            let validate = call_rpc("config.validate", json!({ "profile": { "path": path } }))?;
            let apply = call_rpc("config.apply", build_apply_whole_params(&path))?;
            Ok::<_, String>(json!({ "validate": validate, "apply": apply }))
        }))
        .unwrap_or_else(|_| Err("panic inside nativeApplyYaml".to_string()));

        let text = match out {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e),
        };
        return_jstring(&mut env, text)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeStartStandby(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let patch = call_rpc("config.patch", json!({ "mixedPort": 0 }))?;
            let start = call_rpc("engine.start", json!({}))?;
            Ok::<_, String>(json!({ "patch": patch, "engineStart": start }))
        }))
        .unwrap_or_else(|_| Err("panic inside nativeStartStandby".to_string()));

        let text = match out {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e),
        };
        return_jstring(&mut env, text)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeSetVpnHost(
        env: JNIEnv,
        _class: JClass,
        service: JObject,
    ) -> jint {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if service.is_null() {
                // SAFETY: null clears the platform host and releases the previous GlobalRef.
                return unsafe { concord_set_platform_host(std::ptr::null()) };
            }
            let Ok(global) = env.new_global_ref(service) else {
                return -1;
            };
            let ctx = Box::into_raw(Box::new(VpnHostContext {
                service_ref: global,
            }))
            .cast::<c_void>();
            let host = ConcordPlatformHost {
                context: ctx,
                protect: host_protect,
                resolve_uid: host_resolve_uid,
                resolve_package: host_resolve_package,
                release: Some(host_release),
            };
            // SAFETY: `host` is copied by Concord and `host_release` frees `ctx`.
            unsafe { concord_set_platform_host(&host) }
        }))
        .unwrap_or(-1)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeStartTun(
        mut env: JNIEnv,
        _class: JClass,
        tun_fd: jint,
        mtu: jint,
        ipv4_cidr: JString,
        dns_ip: JString,
    ) -> jstring {
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if tun_fd < 0 {
                return Err(format!("invalid TUN fd: {tun_fd}"));
            }
            // SAFETY: Kotlin transfers a unique descriptor via detachFd().
            let owned_fd = unsafe { OwnedFd::from_raw_fd(tun_fd) };
            let cidr: String = env
                .get_string(&ipv4_cidr)
                .map_err(|e| format!("invalid ipv4Cidr: {e}"))?
                .into();
            let dns: String = env
                .get_string(&dns_ip)
                .map_err(|e| format!("invalid dnsIp: {e}"))?
                .into();

            let _ = call_rpc("engine.start", json!({}))?;
            // SAFETY: `tun_fd` was detached from Android `ParcelFileDescriptor`; ownership transfers to Concord.
            let handle = unsafe { concord_adopt_fd(owned_fd.into_raw_fd()) };
            if handle == 0 {
                return Err("concord_adopt_fd returned 0".to_string());
            }
            let tun = call_rpc(
                "tun.start",
                build_tun_start_params(
                    handle,
                    mtu.max(1280) as u32,
                    &[cidr.as_str()],
                    &[dns.as_str()],
                ),
            )?;
            Ok::<_, String>(json!({ "adoptedHandle": handle, "tunStart": tun }))
        }))
        .unwrap_or_else(|_| Err("panic inside nativeStartTun".to_string()));

        let text = match out {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e),
        };
        return_jstring(&mut env, text)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeStopTun(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            super::stop_report(
                |method| call_rpc(method, json!({})),
                // SAFETY: null removes the current host after in-flight callbacks finish.
                || unsafe { concord_set_platform_host(std::ptr::null()) },
            )
            .to_string()
        }))
        .unwrap_or_else(|_| err_json("panic inside nativeStopTun"));
        return_jstring(&mut env, out)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeGetStats(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        return_jstring(&mut env, probe_stats_json())
    }

    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeDispatch(
        mut env: JNIEnv,
        _class: JClass,
        command_json: JString,
    ) -> jstring {
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let raw: String = env
                .get_string(&command_json)
                .map_err(|e| format!("invalid commandJson: {e}"))?
                .into();
            Ok::<_, String>(crate::android_core::dispatch_command(&raw))
        }))
        .unwrap_or_else(|_| Err("panic inside nativeDispatch".to_string()));

        let text = match out {
            Ok(resp) => resp,
            Err(err) => err_json(err),
        };
        return_jstring(&mut env, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_attempts_all_steps_and_reports_each_failure() {
        let report = stop_report(|_| Err("timeout".into()), || -1);
        assert_eq!(report["ok"], false);
        let error = report["error"].as_str().unwrap();
        for step in ["tun.stop", "engine.stop", "concord_set_platform_host"] {
            assert!(error.contains(step));
        }
        let partial = stop_report(|method| Ok(json!(method)), || -1);
        assert_eq!(partial["ok"], false);
        assert_eq!(partial["data"]["engineStop"], "engine.stop");
        assert_eq!(stop_report(|_| Ok(Value::Null), || 0)["ok"], true);
    }

    #[test]
    fn stats_json_is_valid_and_reports_defaults() {
        let v: Value = serde_json::from_str(&probe_stats_json()).unwrap();
        assert_eq!(v["sessionActive"], false);
        assert!(v["openFdCount"].is_i64());
    }
}
