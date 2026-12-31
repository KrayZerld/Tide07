use crate::{
    android_core::runtime,
    concord_ffi::{concord_close, concord_open_callback, concord_send},
};
use serde_json::Value;
use std::{
    ffi::c_void,
    sync::{Arc, Mutex},
    time::Duration,
};
use tide07_core::ipc::{client::ConcordRpcClient, frame::DEFAULT_HOST_MAX_REPLY_BYTES};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub const RPC_TIMEOUT: Duration = Duration::from_secs(10);
struct Inbox {
    incoming: mpsc::Sender<Vec<u8>>,
    failed: CancellationToken,
}

unsafe extern "C" fn deliver_callback(context: *mut c_void, data: *const u8, len: usize) -> bool {
    if context.is_null() {
        return false;
    }
    // SAFETY: Concord retains the raw Arc until every in-flight delivery returns.
    let inbox = unsafe { &*context.cast::<Inbox>() };
    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if data.is_null()
            || len == 0
            || len > DEFAULT_HOST_MAX_REPLY_BYTES
            || inbox.failed.is_cancelled()
        {
            return false;
        }
        // SAFETY: data is valid for this call only.
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        inbox.incoming.try_send(bytes.to_vec()).is_ok()
    }))
    .unwrap_or(false);
    // Never call concord_close or acquire the session lock on a Concord worker.
    if !ok {
        inbox.failed.cancel()
    }
    ok
}
unsafe extern "C" fn release_session_callback(context: *mut c_void) {
    if !context.is_null() {
        let _ = std::panic::catch_unwind(|| {
            // SAFETY: sole owner of the raw reference, including open failure.
            let inbox = unsafe { Arc::from_raw(context.cast::<Inbox>()) };
            inbox.failed.cancel();
        });
    }
}

struct Session {
    handle: u64,
    client: ConcordRpcClient,
    failed: CancellationToken,
    identity: Arc<()>,
}
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

pub fn ensure_session_open() -> Result<u64, String> {
    let mut slot = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = slot.as_ref() {
        return if s.failed.is_cancelled() || s.client.is_closed() {
            Err("session closing".into())
        } else {
            Ok(s.handle)
        };
    }
    let (incoming, rx) = mpsc::channel(256);
    let failed = CancellationToken::new();
    let ctx = Arc::into_raw(Arc::new(Inbox {
        incoming,
        failed: failed.clone(),
    }))
    .cast_mut()
    .cast();
    // SAFETY: Concord owns ctx even when it returns zero.
    let handle =
        unsafe { concord_open_callback(deliver_callback, ctx, Some(release_session_callback)) };
    if handle == 0 {
        return Err("concord_open_callback failed".into());
    }
    let _entered = runtime().enter();
    let client = ConcordRpcClient::from_message_channel(
        move |data| {
            // SAFETY: Concord synchronously copies the request.
            unsafe { concord_send(handle, data.as_ptr(), data.len()) != 0 }
        },
        rx,
    );
    let closed = client.close_signal();
    let identity = Arc::new(());
    *slot = Some(Session {
        handle,
        client,
        failed: failed.clone(),
        identity: identity.clone(),
    });
    runtime().spawn(async move {
        tokio::select! {_=closed.cancelled()=>{},_=failed.cancelled()=>{}}
        tokio::task::spawn_blocking(move || close_matching(Some(&identity)));
    });
    Ok(handle)
}

fn close_matching(expected: Option<&Arc<()>>) {
    let mut slot = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if expected.is_some_and(|id| !slot.as_ref().is_some_and(|s| Arc::ptr_eq(id, &s.identity))) {
        return;
    }
    if let Some(s) = slot.take() {
        s.failed.cancel();
        crate::streams::session_lost();
        drop(slot);
        // SAFETY: only the thread that took this session closes its handle.
        unsafe { concord_close(s.handle) }
    }
}
pub fn close_session() {
    close_matching(None)
}
pub fn rpc_client() -> Result<ConcordRpcClient, String> {
    SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|s| !s.client.is_closed() && !s.failed.is_cancelled())
        .map(|s| s.client.clone())
        .ok_or_else(|| "Concord session closed".into())
}
pub fn call_rpc(method: &str, params: Value) -> Result<Value, String> {
    let client = rpc_client()?;
    runtime().block_on(async {
        tokio::time::timeout(RPC_TIMEOUT, client.call(method, &params))
            .await
            .map_err(|_| format!("{method} timeout"))?
            .map_err(|e| format!("{method}: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_bounds_and_message_channel() {
        let (incoming, rx) = mpsc::channel(1);
        let inbox = Arc::new(Inbox {
            incoming,
            failed: CancellationToken::new(),
        });
        let raw = Arc::into_raw(inbox.clone()).cast_mut().cast();
        let reply = br#"{"id":1,"result":42}"#;
        unsafe {
            assert!(deliver_callback(raw, reply.as_ptr(), reply.len()));
            assert!(!deliver_callback(raw, reply.as_ptr(), reply.len()));
            assert!(inbox.failed.is_cancelled());
            assert!(!deliver_callback(
                raw,
                reply.as_ptr(),
                DEFAULT_HOST_MAX_REPLY_BYTES + 1
            ));
            release_session_callback(raw);
        }
        assert_eq!(Arc::strong_count(&inbox), 1);
        drop(rx);
        runtime().block_on(async {
            let (tx, rx) = mpsc::channel(2);
            let client = ConcordRpcClient::from_message_channel(
                move |buf| {
                    let req: Value = serde_json::from_slice(buf).unwrap();
                    tx.try_send(
                        serde_json::json!({"id":req["id"],"result":42})
                            .to_string()
                            .into_bytes(),
                    )
                    .is_ok()
                },
                rx,
            );
            assert_eq!(client.call::<_, u64>("ping", &()).await.unwrap(), 42);
        });
    }
}
