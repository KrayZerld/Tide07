use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::ipc::frame::{
    read_frame, write_frame, FrameError, DEFAULT_HOST_MAX_REPLY_BYTES, MAX_HOST_REQUEST_BYTES,
};
use crate::ipc::protocol::{
    CancelParams, RpcErrorObject, StreamCreditParams, StreamEventBatch, StreamOpenResult,
};

#[derive(Debug, thiserror::Error)]
pub enum RpcClientError {
    #[error("IPC session closed")]
    Closed,
    #[error("IPC frame error: {0}")]
    Frame(#[from] FrameError),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Concord RPC error ({code}): {message}")]
    Remote {
        code: i32,
        message: String,
        data: Option<Value>,
    },
}

impl From<RpcErrorObject> for RpcClientError {
    fn from(err: RpcErrorObject) -> Self {
        Self::Remote {
            code: err.code,
            message: err.message,
            data: err.data,
        }
    }
}

#[derive(Deserialize)]
struct IncomingMessage {
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    params: Option<Value>,
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<RpcErrorObject>,
}

type PendingReply = Box<dyn FnOnce(Result<Value, RpcClientError>) + Send>;
type PendingMap = Arc<Mutex<HashMap<u64, PendingReply>>>;
type StreamMap = Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<StreamEventBatch>>>>;

/// Handle to an active Concord RPC stream (`traffic.watch`, `events.watch`,
/// `engine.state`, `delay.run`).
pub struct StreamSubscription {
    pub request_id: u64,
    pub sub: u64,
    pub snapshot: Option<Value>,
    rx: mpsc::UnboundedReceiver<StreamEventBatch>,
    client: ConcordRpcClient,
}

impl StreamSubscription {
    /// Receives the next event batch (or `None` when the stream ends or closes).
    pub async fn next_batch(&mut self) -> Option<StreamEventBatch> {
        self.rx.recv().await
    }

    /// Replenishes `n` batch credits via `$/credit`.
    pub async fn grant_credit(&self, n: u64) -> Result<(), RpcClientError> {
        self.client.grant_credit(self.sub, n).await
    }

    /// Cancels the stream via `$/cancel` using its original request id.
    pub async fn cancel(&self) -> Result<(), RpcClientError> {
        self.client.cancel(self.request_id).await
    }
}

impl Drop for StreamSubscription {
    fn drop(&mut self) {
        self.client
            .streams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.sub);
    }
}

/// Decoupled single-writer / independent-reader JSON-RPC 2.0 client over an
/// authenticated Concord IPC connection.
#[derive(Clone)]
pub struct ConcordRpcClient {
    writer_tx: mpsc::Sender<Vec<u8>>,
    next_id: Arc<AtomicU64>,
    pending: PendingMap,
    streams: StreamMap,
    closed: CancellationToken,
}

impl ConcordRpcClient {
    /// Returns `true` once the underlying IPC reader or writer has terminated.
    pub fn is_closed(&self) -> bool {
        self.closed.is_cancelled() || self.writer_tx.is_closed()
    }
    pub fn close_signal(&self) -> CancellationToken {
        self.closed.child_token()
    }
    /// Spawns dedicated reader and writer tasks over an already-authenticated
    /// IPC stream. Any framing error or EOF tears down the session and fails
    /// all in-flight calls cleanly.
    pub fn spawn<IO>(io: IO) -> Self
    where
        IO: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    {
        Self::spawn_with_limit(io, DEFAULT_HOST_MAX_REPLY_BYTES)
    }

    /// Spawns a JSON-RPC 2.0 client over an in-process message channel (no length-prefixed framing),
    /// matching Android `libconcord.so`'s `concord_open_callback` + `concord_send` C ABI.
    pub fn from_message_channel<F>(send_fn: F, mut incoming_rx: mpsc::Receiver<Vec<u8>>) -> Self
    where
        F: Fn(&[u8]) -> bool + Send + Sync + 'static,
    {
        let (writer_tx, mut writer_rx) = mpsc::channel::<Vec<u8>>(64);
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let streams: StreamMap = Arc::new(Mutex::new(HashMap::new()));
        let closed = CancellationToken::new();

        let pending_for_writer = pending.clone();
        let streams_for_writer = streams.clone();
        let closed_for_writer = closed.clone();
        tokio::spawn(async move {
            loop {
                let frame = tokio::select! {
                    biased;
                    _ = closed_for_writer.cancelled() => break,
                    frame = writer_rx.recv() => match frame { Some(frame) => frame, None => break },
                };
                if frame.len() > MAX_HOST_REQUEST_BYTES || !send_fn(&frame) {
                    break;
                }
            }
            closed_for_writer.cancel();
            fail_all_waiters(&pending_for_writer, &streams_for_writer);
        });

        let pending_for_reader = pending.clone();
        let streams_for_reader = streams.clone();
        let closed_for_reader = closed.clone();
        tokio::spawn(async move {
            loop {
                let bytes = tokio::select! {
                    biased;
                    _ = closed_for_reader.cancelled() => break,
                    bytes = incoming_rx.recv() => match bytes {
                        Some(bytes) if bytes.len() <= DEFAULT_HOST_MAX_REPLY_BYTES => bytes,
                        _ => break,
                    },
                };
                dispatch_incoming_message(&bytes, &pending_for_reader, &streams_for_reader);
            }
            closed_for_reader.cancel();
            fail_all_waiters(&pending_for_reader, &streams_for_reader);
        });

        Self {
            writer_tx,
            next_id: Arc::new(AtomicU64::new(1)),
            pending,
            streams,
            closed,
        }
    }

    pub fn spawn_with_limit<IO>(io: IO, max_reply_bytes: usize) -> Self
    where
        IO: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    {
        let (mut reader, mut writer) = tokio::io::split(io);
        let (writer_tx, mut writer_rx) = mpsc::channel::<Vec<u8>>(64);
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let streams: StreamMap = Arc::new(Mutex::new(HashMap::new()));
        let closed = CancellationToken::new();

        let pending_for_writer = pending.clone();
        let streams_for_writer = streams.clone();
        let closed_for_writer = closed.clone();
        tokio::spawn(async move {
            while let Some(frame) = writer_rx.recv().await {
                if write_frame(&mut writer, &frame, MAX_HOST_REQUEST_BYTES)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            closed_for_writer.cancel();
            fail_all_waiters(&pending_for_writer, &streams_for_writer);
        });

        let pending_for_reader = pending.clone();
        let streams_for_reader = streams.clone();
        let closed_for_reader = closed.clone();
        tokio::spawn(async move {
            loop {
                let bytes = match read_frame(&mut reader, max_reply_bytes).await {
                    Ok(Some(bytes)) => bytes,
                    Ok(None) | Err(_) => break,
                };
                dispatch_incoming_message(&bytes, &pending_for_reader, &streams_for_reader);
            }
            closed_for_reader.cancel();
            fail_all_waiters(&pending_for_reader, &streams_for_reader);
        });

        Self {
            writer_tx,
            next_id: Arc::new(AtomicU64::new(1)),
            pending,
            streams,
            closed,
        }
    }

    /// Sends a unary JSON-RPC request and decodes its typed result.
    pub async fn call<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
    ) -> Result<R, RpcClientError> {
        let value = self.call_raw(method, params, false, |_, v| Ok(v)).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Opens a Concord stream subscription and returns its handle.
    pub async fn subscribe<P: Serialize>(
        &self,
        method: &str,
        params: &P,
    ) -> Result<StreamSubscription, RpcClientError> {
        // Register in the reader task before waking the caller or reading another frame.
        let client = self.clone();
        self.call_raw(method, params, true, move |request_id, value| {
            let opened: StreamOpenResult = serde_json::from_value(value)?;
            let (tx, rx) = mpsc::unbounded_channel();
            {
                let mut streams = client.streams.lock().unwrap_or_else(|e| e.into_inner());
                if client.is_closed() {
                    return Err(RpcClientError::Closed);
                }
                streams.insert(opened.sub, tx);
            }
            Ok(StreamSubscription {
                request_id,
                sub: opened.sub,
                snapshot: opened.snapshot,
                rx,
                client,
            })
        })
        .await
    }

    /// Sends `$/credit` notification for `sub`.
    pub async fn grant_credit(&self, sub: u64, n: u64) -> Result<(), RpcClientError> {
        self.notify("$/credit", &StreamCreditParams { sub, n })
            .await
    }

    /// Sends `$/cancel` notification for an in-flight request or stream `id`.
    pub async fn cancel(&self, id: u64) -> Result<(), RpcClientError> {
        self.notify("$/cancel", &CancelParams { id }).await
    }

    async fn call_raw<P: Serialize, T: Send + 'static>(
        &self,
        method: &str,
        params: &P,
        subscription: bool,
        decode: impl FnOnce(u64, Value) -> Result<T, RpcClientError> + Send + 'static,
    ) -> Result<T, RpcClientError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let payload = serde_json::to_vec(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))?;

        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                id,
                Box::new(move |reply| {
                    let _ = tx.send(reply.and_then(|value| decode(id, value)));
                }),
            );

        struct PendingGuard<'a> {
            client: &'a ConcordRpcClient,
            cancel_on_drop: bool,
            id: u64,
            armed: bool,
        }
        impl Drop for PendingGuard<'_> {
            fn drop(&mut self) {
                if self.armed {
                    self.client
                        .pending
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&self.id);
                    if self.cancel_on_drop {
                        self.client.cancel_pending_subscription(self.id);
                    }
                }
            }
        }
        let mut guard = PendingGuard {
            client: self,
            cancel_on_drop: false,
            id,
            armed: true,
        };

        if self.is_closed() || self.writer_tx.send(payload).await.is_err() {
            return Err(RpcClientError::Closed);
        }

        guard.cancel_on_drop = subscription;
        let reply = rx.await.map_err(|_| RpcClientError::Closed)?;
        guard.armed = false;
        reply
    }

    // Drop runs on timeout or task cancellation. Queue before retry without waiting
    // on the writer, even if the reader already took the pending callback.
    fn cancel_pending_subscription(&self, id: u64) {
        let payload = serde_json::json!({
            "jsonrpc": "2.0", "method": "$/cancel", "params": CancelParams { id }
        })
        .to_string()
        .into_bytes();
        if let Err(mpsc::error::TrySendError::Full(payload)) = self.writer_tx.try_send(payload) {
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                let writer = self.writer_tx.clone();
                runtime.spawn(async move {
                    let _ = tokio::time::timeout(
                        std::time::Duration::from_millis(250),
                        writer.send(payload),
                    )
                    .await;
                });
            }
        }
    }

    async fn notify<P: Serialize>(&self, method: &str, params: &P) -> Result<(), RpcClientError> {
        if self.is_closed() {
            return Err(RpcClientError::Closed);
        }
        let payload = serde_json::to_vec(&serde_json::json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }))?;
        tokio::select! {
            biased;
            _ = self.closed.cancelled() => Err(RpcClientError::Closed),
            sent = self.writer_tx.send(payload) => sent.map_err(|_| RpcClientError::Closed),
        }
    }
}

fn dispatch_incoming_message(bytes: &[u8], pending: &PendingMap, streams: &StreamMap) {
    let Ok(msg) = serde_json::from_slice::<IncomingMessage>(bytes) else {
        return;
    };

    if msg.method.as_deref() == Some("$/event") {
        if let Some(params) = msg.params {
            if let Ok(batch) = serde_json::from_value::<StreamEventBatch>(params) {
                let is_resync = batch.resync;
                let sub = batch.sub;
                let tx = {
                    let guard = streams.lock().unwrap_or_else(|e| e.into_inner());
                    guard.get(&sub).cloned()
                };
                if let Some(tx) = tx {
                    let _ = tx.send(batch);
                }
                if is_resync {
                    streams
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&sub);
                }
            }
        }
        return;
    }

    if let Some(id_val) = msg.id.and_then(|v| v.as_u64()) {
        let waiter = pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id_val);
        if let Some(tx) = waiter {
            let outcome = if let Some(err) = msg.error {
                Err(RpcClientError::from(err))
            } else {
                Ok(msg.result.unwrap_or(Value::Null))
            };
            tx(outcome);
        }
    }
}

fn fail_all_waiters(pending: &PendingMap, streams: &StreamMap) {
    let waiters: Vec<_> = pending
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain()
        .collect();
    for (_, tx) in waiters {
        tx(Err(RpcClientError::Closed));
    }
    streams.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::auth::{initiate_handshake, respond_handshake, SessionToken};
    use crate::ipc::protocol::{
        ApplySource, ClientInfo, ConfigApplyParams, EventsWatchParams, HelloParams, PlatformInput,
        ProtocolRange, CONCORD_PROTOCOL_VERSION,
    };

    use tokio::time::{timeout, Duration};

    #[tokio::test]
    async fn message_eof_closes_writer() {
        let (tx, rx) = mpsc::channel(1);
        let client = ConcordRpcClient::from_message_channel(|_| true, rx);
        drop(tx);
        timeout(Duration::from_secs(2), client.writer_tx.closed())
            .await
            .unwrap();
        assert!(matches!(
            client.cancel(1).await,
            Err(RpcClientError::Closed)
        ));
    }

    #[tokio::test]
    async fn notify_wakes_on_close_while_queue_is_full() {
        let (_tx, rx) = mpsc::channel(1);
        let mut client = ConcordRpcClient::from_message_channel(|_| true, rx);
        // Keep the real writer alive and use a stalled queue to isolate notify.
        let (stalled, _receiver) = mpsc::channel(1);
        stalled.try_send(Vec::new()).unwrap();
        let _writer = std::mem::replace(&mut client.writer_tx, stalled);
        let notification = client.cancel(1);
        tokio::pin!(notification);
        assert!(futures_util::poll!(&mut notification).is_pending());
        client.closed.cancel();
        assert!(matches!(
            futures_util::poll!(&mut notification),
            std::task::Poll::Ready(Err(RpcClientError::Closed))
        ));
    }

    #[tokio::test]
    async fn message_send_failure_closes_reader() {
        let (tx, rx) = mpsc::channel(1);
        let client = ConcordRpcClient::from_message_channel(|_| false, rx);
        client.cancel(1).await.unwrap();
        timeout(Duration::from_secs(2), tx.closed()).await.unwrap();
        assert!(client.is_closed());
    }

    #[tokio::test]
    async fn oversized_message_closes_session_and_fails_pending_call() {
        let (tx, rx) = mpsc::channel(1);
        let client = ConcordRpcClient::from_message_channel(
            move |_| {
                tx.try_send(vec![0; DEFAULT_HOST_MAX_REPLY_BYTES + 1])
                    .is_ok()
            },
            rx,
        );
        timeout(Duration::from_secs(2), async {
            assert!(matches!(
                client.call::<_, Value>("core.hello", &()).await,
                Err(RpcClientError::Closed)
            ));
            client.writer_tx.closed().await;
            assert!(client.is_closed());
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn message_channel_handles_unary_and_stream_without_framing() {
        let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>(4);
        let responder_tx = in_tx.clone();
        let client = ConcordRpcClient::from_message_channel(
            move |bytes| {
                let req: Value = serde_json::from_slice(bytes).unwrap();
                if let Some(id) = req.get("id").and_then(Value::as_u64) {
                    let method = req["method"].as_str().unwrap_or("");
                    if method == "core.hello" {
                        let _ = responder_tx.try_send(
                            serde_json::to_vec(&serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "protocol": 1 }
                            }))
                            .unwrap(),
                        );
                    } else if method == "traffic.watch" {
                        let _ = responder_tx.try_send(
                            serde_json::to_vec(&serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "sub": 9 }
                            }))
                            .unwrap(),
                        );
                        let _ = responder_tx.try_send(
                            serde_json::to_vec(&serde_json::json!({
                                "method": "$/event",
                                "params": { "sub": 9, "seq": 1, "data": [{ "up": 100 }] }
                            }))
                            .unwrap(),
                        );
                    }
                }
                true
            },
            in_rx,
        );

        let hello: Value = client
            .call("core.hello", &serde_json::json!({}))
            .await
            .unwrap();
        assert_eq!(hello["protocol"], 1);

        let mut sub = client
            .subscribe("traffic.watch", &serde_json::json!({}))
            .await
            .unwrap();
        let batch = sub.next_batch().await.unwrap();
        assert_eq!(batch.sub, 9);
        assert_eq!(batch.data[0]["up"], 100);
        drop(in_tx);
    }

    #[tokio::test]
    async fn timed_out_subscription_cancels_original_request() {
        let (host, mut peer) = tokio::io::duplex(4096);
        let client = ConcordRpcClient::spawn(host);
        let timeout = tokio::time::timeout(
            std::time::Duration::from_millis(50),
            client.subscribe("log.watch", &()),
        )
        .await;
        assert!(timeout.is_err());
        assert!(client.pending.lock().unwrap().is_empty());
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            let request: Value =
                serde_json::from_slice(&read_frame(&mut peer, 4096).await.unwrap().unwrap())
                    .unwrap();
            let cancel: Value =
                serde_json::from_slice(&read_frame(&mut peer, 4096).await.unwrap().unwrap())
                    .unwrap();
            assert_eq!(request["method"], "log.watch");
            assert_eq!(cancel["method"], "$/cancel");
            assert_eq!(cancel["params"]["id"], request["id"]);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn subscription_receives_back_to_back_first_and_done_events() {
        let (host, mut peer) = tokio::io::duplex(4096);
        let client = ConcordRpcClient::spawn(host);
        let closed = client.close_signal();
        let server = tokio::spawn(async move {
            read_frame(&mut peer, 4096).await.unwrap().unwrap();
            for frame in [
                r#"{"id":1,"result":{"sub":7}}"#,
                r#"{"method":"$/event","params":{"sub":7,"seq":1,"data":[{"type":"result"}]}}"#,
                r#"{"method":"$/event","params":{"sub":7,"seq":2,"data":[{"type":"done"}]}}"#,
            ] {
                write_frame(&mut peer, frame.as_bytes(), 4096)
                    .await
                    .unwrap();
            }
        });
        let mut sub = client.subscribe("delay.run", &()).await.unwrap();
        server.await.unwrap();
        closed.cancelled().await;
        for kind in ["result", "done"] {
            assert_eq!(sub.next_batch().await.unwrap().data[0]["type"], kind);
        }
        assert!(sub.next_batch().await.is_none());
    }

    #[tokio::test]
    async fn end_to_end_handshake_unary_call_stream_credit_and_cancel() {
        let token = SessionToken::generate();
        let (mut host_io, mut mock_core_io) = tokio::io::duplex(8192);

        let core_token = token.clone();
        let mock_core = tokio::spawn(async move {
            initiate_handshake(&mut mock_core_io, &core_token)
                .await
                .expect("core handshake");

            // 1. Expect core.hello
            let req1 = read_frame(&mut mock_core_io, 4096).await.unwrap().unwrap();
            let req1_json: Value = serde_json::from_slice(&req1).unwrap();
            assert_eq!(req1_json["method"], "core.hello");
            let id1 = req1_json["id"].as_u64().unwrap();
            write_frame(
                &mut mock_core_io,
                &serde_json::to_vec(&serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id1,
                    "result": { "protocol": 1 }
                }))
                .unwrap(),
                4096,
            )
            .await
            .unwrap();

            // 2. Expect config.apply with externally tagged replay
            let req2 = read_frame(&mut mock_core_io, 4096).await.unwrap().unwrap();
            let req2_json: Value = serde_json::from_slice(&req2).unwrap();
            assert_eq!(req2_json["method"], "config.apply");
            assert_eq!(
                req2_json["params"]["source"]["replay"]["platform"],
                serde_json::json!({})
            );
            let id2 = req2_json["id"].as_u64().unwrap();
            write_frame(
                &mut mock_core_io,
                &serde_json::to_vec(&serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id2,
                    "result": { "applied": true }
                }))
                .unwrap(),
                4096,
            )
            .await
            .unwrap();

            // 3. Expect events.watch stream open
            let req3 = read_frame(&mut mock_core_io, 4096).await.unwrap().unwrap();
            let req3_json: Value = serde_json::from_slice(&req3).unwrap();
            assert_eq!(req3_json["method"], "events.watch");
            let id3 = req3_json["id"].as_u64().unwrap();
            write_frame(
                &mut mock_core_io,
                &serde_json::to_vec(&serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id3,
                    "result": { "sub": 42 }
                }))
                .unwrap(),
                4096,
            )
            .await
            .unwrap();

            // Wait for host to register subscription, then send $/credit -> push $/event -> expect $/cancel
            let credit_frame = read_frame(&mut mock_core_io, 4096).await.unwrap().unwrap();
            let credit_json: Value = serde_json::from_slice(&credit_frame).unwrap();
            assert_eq!(credit_json["method"], "$/credit");
            assert_eq!(
                credit_json["params"],
                serde_json::json!({ "sub": 42, "n": 2 })
            );

            write_frame(
                &mut mock_core_io,
                &serde_json::to_vec(&serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "$/event",
                    "params": { "sub": 42, "seq": 1, "data": [{ "kind": "stateChanged", "seq": 3 }] }
                }))
                .unwrap(),
                4096,
            )
            .await
            .unwrap();

            let cancel_frame = read_frame(&mut mock_core_io, 4096).await.unwrap().unwrap();
            let cancel_json: Value = serde_json::from_slice(&cancel_frame).unwrap();
            assert_eq!(cancel_json["method"], "$/cancel");
            assert_eq!(cancel_json["params"], serde_json::json!({ "id": id3 }));
        });

        respond_handshake(&mut host_io, &token)
            .await
            .expect("host handshake");
        let client = ConcordRpcClient::spawn(host_io);

        let hello_res: Value = client
            .call(
                "core.hello",
                &HelloParams {
                    protocol: ProtocolRange {
                        min: CONCORD_PROTOCOL_VERSION,
                        max: CONCORD_PROTOCOL_VERSION,
                    },
                    client: ClientInfo {
                        name: "Tide07".to_string(),
                        version: "0.1.0".to_string(),
                    },
                    capabilities: vec![],
                },
            )
            .await
            .expect("hello");
        assert_eq!(hello_res["protocol"], 1);

        let apply_res: Value = client
            .call(
                "config.apply",
                &ConfigApplyParams {
                    source: ApplySource::Replay {
                        platform: PlatformInput::default(),
                    },
                },
            )
            .await
            .expect("apply");
        assert_eq!(apply_res["applied"], true);

        let mut sub = client
            .subscribe(
                "events.watch",
                &EventsWatchParams {
                    state: true,
                    delays: false,
                    credit: Some(4),
                },
            )
            .await
            .expect("subscribe");
        assert_eq!(sub.sub, 42);

        sub.grant_credit(2).await.expect("grant credit");
        let batch = sub.next_batch().await.expect("event batch");
        assert_eq!(batch.seq, 1);
        assert_eq!(batch.data[0]["kind"], "stateChanged");

        sub.cancel().await.expect("cancel");
        drop(sub);
        assert!(client.streams.lock().unwrap().is_empty());
        mock_core.await.unwrap();
    }
}
