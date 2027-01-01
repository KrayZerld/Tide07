use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, LazyLock, Mutex,
};
use tide07_core::platform::{EventSink, SecretStore};
use tokio::sync::mpsc;

pub const MAX_JSON: usize = 192 * 1024;
pub static STORE: Mutex<Option<Arc<dyn SecretStore>>> = Mutex::new(None);
static LISTENER: Mutex<Option<Arc<dyn EventSink>>> = Mutex::new(None);
pub fn store() -> Option<Arc<dyn SecretStore>> {
    STORE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// A dedicated thread isolates slow Binder listeners and permits synchronous re-entry.
enum Event {
    Wake,
    Data(&'static str, Value, Cancellation),
}
type Cancellation = Option<tokio_util::sync::CancellationToken>;
static DIRTY: AtomicBool = AtomicBool::new(false);
static EVENTS: LazyLock<mpsc::Sender<Event>> = LazyLock::new(|| {
    let (tx, mut rx) = mpsc::channel(64);
    std::thread::spawn(move || {
        let mut last_traffic = None;
        while let Some(event) = rx.blocking_recv() {
            let dirty = DIRTY.swap(false, Ordering::AcqRel);
            let sink = LISTENER.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let Some(sink) = sink else { continue };
            if dirty {
                sink.emit_json("state", &crate::android_core::snapshot());
            }
            let (topic, payload) = match event {
                Event::Wake => continue,
                Event::Data(topic, data, cancel) => {
                    if cancel.is_some_and(|t| t.is_cancelled()) {
                        continue;
                    }
                    (topic, data)
                }
            };
            if topic == "traffic" {
                if last_traffic.is_some_and(|t: std::time::Instant| {
                    t.elapsed() < std::time::Duration::from_millis(950)
                }) {
                    continue;
                }
                last_traffic = Some(std::time::Instant::now());
            }
            if payload.to_string().len() <= MAX_JSON {
                sink.emit_json(topic, &payload)
            }
        }
    });
    tx
});
pub fn state() {
    if !DIRTY.swap(true, Ordering::AcqRel) {
        let _ = EVENTS.try_send(Event::Wake);
    }
}
pub fn error(msg: &str) {
    emit("error", json!({"error":msg}), None)
}
pub fn emit(topic: &'static str, data: Value, cancel: Cancellation) {
    let _ = EVENTS.try_send(Event::Data(topic, data, cancel));
}

pub async fn delay_batch(data: Value, token: &tokio_util::sync::CancellationToken) {
    if data["done"] == true {
        let _ = EVENTS.send(Event::Data("delay_batch", data, None)).await;
        return;
    }
    tokio::select! {
        _=token.cancelled()=>{},
        _=EVENTS.send(Event::Data("delay_batch",data,Some(token.clone())))=>{},
    }
}

pub fn service_probe_batch(data: Value, token: &tokio_util::sync::CancellationToken) {
    emit("service_probe_batch", data, Some(token.clone()));
}
pub async fn service_probe_done(data: Value) {
    let _ = EVENTS
        .send(Event::Data("service_probe_batch", data, None))
        .await;
}

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use crate::android_jni::JAVA_VM;
    use jni::{
        objects::{GlobalRef, JClass, JObject, JString, JValue},
        sys::jint,
        JNIEnv,
    };
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use tide07_core::error::{AppError, AppResult};

    fn frame<T>(
        env: &mut JNIEnv,
        f: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>,
    ) -> Option<T> {
        // Catch inside the frame so PopLocalFrame also runs on panic.
        let result = env.with_local_frame(16, |env| {
            catch_unwind(AssertUnwindSafe(|| f(env)))
                .unwrap_or(Err(jni::errors::Error::JavaException))
        });
        if result.is_err() || env.exception_check().unwrap_or(true) {
            let _ = env.exception_clear();
            return None;
        }
        result.ok()
    }
    fn callback<T>(f: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>) -> AppResult<T> {
        catch_unwind(AssertUnwindSafe(|| {
            let mut env = JAVA_VM.get()?.attach_current_thread_as_daemon().ok()?;
            frame(&mut env, f)
        }))
        .ok()
        .flatten()
        .ok_or_else(|| AppError::Internal("Android callback failed".into()))
    }
    struct AndroidSecretStore(GlobalRef);
    impl SecretStore for AndroidSecretStore {
        fn get_secret(&self, key: &str) -> AppResult<Option<String>> {
            callback(|env| {
                let key = env.new_string(key)?;
                let o = env
                    .call_method(
                        &self.0,
                        "getSecret",
                        "(Ljava/lang/String;)Ljava/lang/String;",
                        &[JValue::Object(&key)],
                    )?
                    .l()?;
                if o.is_null() {
                    return Ok(None);
                }
                let s = JString::from(o);
                let value = env.get_string(&s)?.into();
                Ok(Some(value))
            })
        }
        fn set_secret(&self, key: &str, value: &str) -> AppResult<()> {
            let ok = callback(|env| {
                let k = env.new_string(key)?;
                let v = env.new_string(value)?;
                env.call_method(
                    &self.0,
                    "setSecret",
                    "(Ljava/lang/String;Ljava/lang/String;)Z",
                    &[JValue::Object(&k), JValue::Object(&v)],
                )?
                .z()
            })?;
            ok.then_some(())
                .ok_or_else(|| AppError::Internal("setSecret failed".into()))
        }
        fn delete_secret(&self, key: &str) -> AppResult<()> {
            let ok = callback(|env| {
                let k = env.new_string(key)?;
                env.call_method(
                    &self.0,
                    "deleteSecret",
                    "(Ljava/lang/String;)Z",
                    &[JValue::Object(&k)],
                )?
                .z()
            })?;
            ok.then_some(())
                .ok_or_else(|| AppError::Internal("deleteSecret failed".into()))
        }
    }
    struct Listener(GlobalRef);
    impl EventSink for Listener {
        fn emit_json(&self, topic: &str, payload: &Value) {
            let _ = callback(|env| {
                let t = env.new_string(topic)?;
                let p = env.new_string(payload.to_string())?;
                env.call_method(
                    &self.0,
                    "onCoreEvent",
                    "(Ljava/lang/String;Ljava/lang/String;)V",
                    &[JValue::Object(&t), JValue::Object(&p)],
                )?
                .v()
            });
        }
    }
    fn install(mut env: JNIEnv, obj: JObject, secret: bool) -> jint {
        catch_unwind(AssertUnwindSafe(|| {
            let Some(reference) = frame(&mut env, |env| {
                let _ = JAVA_VM.set(env.get_java_vm()?);
                if obj.is_null() {
                    Ok(None)
                } else {
                    env.new_global_ref(&obj).map(Some)
                }
            }) else {
                return -1;
            };
            if secret {
                *STORE.lock().unwrap_or_else(|e| e.into_inner()) =
                    reference.map(|r| Arc::new(AndroidSecretStore(r)) as Arc<dyn SecretStore>);
            } else {
                *LISTENER.lock().unwrap_or_else(|e| e.into_inner()) =
                    reference.map(|r| Arc::new(Listener(r)) as Arc<dyn EventSink>);
                state();
            }
            0
        }))
        .unwrap_or(-1)
    }
    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeSetSecretStore(
        env: JNIEnv,
        _: JClass,
        obj: JObject,
    ) -> jint {
        install(env, obj, true)
    }
    #[no_mangle]
    pub extern "system" fn Java_com_kray7erld_tide07_vpn_NativeConcordBridge_nativeSetEventListener(
        env: JNIEnv,
        _: JClass,
        obj: JObject,
    ) -> jint {
        install(env, obj, false)
    }
}
