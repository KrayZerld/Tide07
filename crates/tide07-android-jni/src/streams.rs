use crate::{android_core::runtime, bridge, rpc_client, session::RPC_TIMEOUT};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{LazyLock, Mutex, MutexGuard},
    time::Duration,
};
use tide07_core::{
    error::{AppError, AppResult},
    ipc::client::ConcordRpcClient,
    platform::ActiveInterception,
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, serde::Serialize)]
pub enum CorePhase {
    #[default]
    Uninitialized,
    CoreReady,
    Standby,
    Starting,
    Running,
    Stopping,
    Faulted,
}
use CorePhase::*;

#[derive(Default)]
pub struct Engine {
    pub phase: CorePhase,
    pub revision: u64,
    pub last_error: Option<String>,
    pub interception: Option<ActiveInterception>,
    generation: u64,
    token: CancellationToken,
    run_id: u64,
    delay: Option<CancellationToken>,
    traffic: Value,
    status: Value,
    connections: Connections,
    logs: VecDeque<Value>,
    seq: u64,
}
static ENGINE: LazyLock<Mutex<Engine>> = LazyLock::new(Default::default);
pub fn engine() -> MutexGuard<'static, Engine> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn session_lost() {
    let mut e = engine();
    match e.phase {
        Uninitialized => {}
        CoreReady => {
            e.transition(CoreReady);
            bridge::error("Concord session closed");
        }
        _ => e.fault("Concord session closed"),
    }
}
impl Engine {
    pub fn live(&self) -> bool {
        matches!(self.phase, Standby | Running)
    }
    pub fn changed(&mut self) {
        self.revision += 1;
        bridge::state()
    }
    pub fn transition(&mut self, next: CorePhase) {
        if matches!(next, CoreReady | Stopping | Faulted | Starting) {
            self.token.cancel();
            self.token = CancellationToken::new();
            self.delay = None;
            self.connections = Connections::default();
            self.traffic = Value::Null;
            self.interception = None;
            if next != Faulted {
                self.status = Value::Null
            }
        }
        if next == Running {
            self.generation += 1;
            self.interception = Some(ActiveInterception::AndroidTun {
                generation: self.generation,
            });
        }
        self.phase = next;
        if next != Faulted {
            self.last_error = None
        }
        self.changed()
    }
    pub fn fault(&mut self, msg: &str) {
        self.last_error = Some(msg.chars().take(512).collect());
        self.transition(Faulted);
        bridge::error(self.last_error.as_deref().unwrap_or_default())
    }
    pub fn snapshot(&self) -> Value {
        json!({"phase":self.phase,"revision":self.revision,"lastError":self.last_error,
        "activeInterception":self.interception,"traffic":self.traffic,"engineStatus":self.status})
    }
    pub fn cancel_delay(&mut self, id: Option<u64>) -> bool {
        if id.is_some_and(|id| id != self.run_id) {
            return false;
        }
        if let Some(t) = self.delay.take() {
            t.cancel();
            true
        } else {
            false
        }
    }
    pub fn page(&self, offset: usize, limit: usize, query: &str) -> Value {
        self.connections.page(offset, limit, query)
    }
    pub fn logs(&self, limit: usize, after: Option<u64>) -> Value {
        let mut items = Vec::new();
        let mut budget = bridge::MAX_JSON - 1024;
        let mut add = |row: &Value| {
            let size = row.to_string().len() + 1;
            if size > budget || items.len() >= limit.min(300) {
                return false;
            }
            budget -= size;
            items.push(row.clone());
            true
        };
        if let Some(seq) = after {
            for row in self
                .logs
                .iter()
                .filter(|r| r["seq"].as_u64().unwrap_or_default() > seq)
            {
                if !add(row) {
                    break;
                }
            }
        } else {
            for row in self.logs.iter().rev() {
                if !add(row) {
                    break;
                }
            }
            items.reverse();
        }
        json!({"items":items,"latestSeq":self.seq})
    }
}

#[derive(Default)]
struct Connections {
    rows: BTreeMap<String, Value>,
    total: usize,
}
fn key(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
}
impl Connections {
    fn ingest(&mut self, v: &Value) {
        if v["connections"].is_array() {
            *self = Self::default()
        }
        for field in ["connections", "opened"] {
            for row in v[field].as_array().into_iter().flatten() {
                let Some(id) = key(&row["id"]) else { continue };
                let known = self.rows.contains_key(&id);
                if !known {
                    self.total += 1
                }
                if (known || self.rows.len() < 2000) && row.to_string().len() <= 8192 {
                    self.rows.insert(id, row.clone());
                }
            }
        }
        for row in v["counters"].as_array().into_iter().flatten() {
            if let Some(old) = key(&row["id"]).and_then(|id| self.rows.get_mut(&id)) {
                for field in ["upload", "download"] {
                    if row[field].is_number() {
                        old[field] = row[field].clone()
                    }
                }
            }
        }
        for id in v["closed"].as_array().into_iter().flatten().filter_map(key) {
            if self.rows.remove(&id).is_some() || self.total > self.rows.len() {
                self.total = self.total.saturating_sub(1)
            }
        }
    }
    fn page(&self, offset: usize, limit: usize, query: &str) -> Value {
        let query = query.to_lowercase();
        let mut items = Vec::new();
        let mut total = 0;
        let mut budget = bridge::MAX_JSON - 1024;
        for row in self.rows.values() {
            let raw = row.to_string();
            if !query.is_empty() && !raw.to_lowercase().contains(&query) {
                continue;
            }
            if total >= offset && items.len() < limit.clamp(1, 200) {
                if raw.len() < budget {
                    budget -= raw.len() + 1;
                    items.push(row)
                } else {
                    budget = 0
                }
            }
            total += 1;
        }
        json!({"items":items,"offset":offset,"total":total,"totalCount":self.total,"truncated":self.total>self.rows.len()})
    }
}

pub fn start(
    tun: bool,
    operation: impl FnOnce(bool) -> Result<Value, String>,
) -> Result<Value, String> {
    let standby = {
        let mut e = engine();
        if !matches!(e.phase, CoreReady | Standby) {
            return Err(format!("cannot start from {:?}", e.phase));
        }
        let standby = e.phase == Standby;
        e.transition(Starting);
        standby
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| operation(standby)))
        .unwrap_or_else(|_| Err("start panic".into()))
        .and_then(|v| rpc_client().map(|c| (v, c)));
    let mut e = engine();
    if e.phase != Starting {
        return Err("start interrupted".into());
    }
    match result {
        Err(err) => {
            e.fault(&err);
            Err(err)
        }
        Ok((v, client)) => {
            e.transition(if tun { Running } else { Standby });
            for (method, params) in [
                ("engine.state", json!({})),
                (
                    "traffic.watch",
                    json!({"intervalMs":1000,"credit":4,"onlyProxy":false,"changesOnly":false}),
                ),
                ("connection.watch", json!({"intervalMs":1000,"credit":4})),
                (
                    "log.watch",
                    json!({"credit":4,"level":"info","ignoreLogLevel":true}),
                ),
            ] {
                if tun || method == "engine.state" {
                    runtime().spawn(watch(client.clone(), method, params, e.token.child_token()));
                }
            }
            Ok(v)
        }
    }
}

fn accept(method: &str, items: Vec<Value>, token: &CancellationToken) {
    let mut e = engine();
    if token.is_cancelled() {
        return;
    }
    for v in items {
        match method {
            "engine.state" => {
                if e.status == v {
                    continue;
                }
                let state = v["state"].as_str().unwrap_or_default();
                let fault = v["faults"].as_array().is_some_and(|a| !a.is_empty());
                e.status = if v.to_string().len() < 8192 {
                    v.clone()
                } else {
                    json!({"state":state.chars().take(64).collect::<String>(),"truncated":true})
                };
                if fault || matches!(state, "stopped" | "failed" | "error" | "faulted") {
                    e.fault(&format!("engine.state: {state}, faults={fault}"));
                    break;
                }
                e.changed();
            }
            "connection.watch" => e.connections.ingest(&v),
            "log.watch" => {
                if v.to_string().len() > 8192 {
                    continue;
                }
                if e.logs.len() == 300 {
                    e.logs.pop_front();
                }
                e.seq += 1;
                let seq = e.seq;
                e.logs.push_back(json!({"seq":seq,"entry":v}));
            }
            _ => {}
        }
    }
}

async fn watch(
    client: ConcordRpcClient,
    method: &'static str,
    params: Value,
    token: CancellationToken,
) {
    let mut failures = 0;
    let mut latest = None;
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let result = tokio::select! {
            biased;
            _=token.cancelled()=>return,
            r=tokio::time::timeout(RPC_TIMEOUT,client.subscribe(method,&params))=>r,
        };
        if let Ok(Ok(mut sub)) = result {
            if let Some(snapshot) = sub.snapshot.take() {
                if method == "traffic.watch" {
                    latest = Some(snapshot)
                } else {
                    accept(method, vec![snapshot], &token)
                }
            }
            loop {
                let batch = tokio::select! {
                    biased;
                    _=token.cancelled()=>break,
                    _=tick.tick(),if method=="traffic.watch"=>{
                        if let Some(sample)=latest.take().filter(|v|v.to_string().len()<4096){
                            let mut e=engine();
                            if token.is_cancelled(){break}
                            e.traffic=sample.clone();
                            bridge::emit("traffic",sample,Some(token.clone()));
                        }
                        continue
                    }
                    batch=sub.next_batch()=>batch,
                };
                let Some(batch) = batch else { break };
                if batch.resync || batch.dropped > 0 {
                    break;
                }
                failures = 0;
                if method == "traffic.watch" {
                    if let Some(sample) = batch.data.into_iter().last() {
                        latest = Some(sample)
                    }
                } else {
                    accept(method, batch.data, &token)
                }
                if !matches!(
                    tokio::time::timeout(Duration::from_secs(1), sub.grant_credit(1)).await,
                    Ok(Ok(()))
                ) {
                    break;
                }
            }
            let _ = tokio::time::timeout(Duration::from_secs(1), sub.cancel()).await;
        }
        if token.is_cancelled() || client.is_closed() {
            return;
        }
        failures += 1;
        if failures >= 3 {
            let mut e = engine();
            if token.is_cancelled() {
                return;
            }
            let msg = format!("{method} unavailable");
            if method == "engine.state" {
                e.fault(&msg);
                return;
            }
            bridge::error(&msg);
        }
        tokio::select! {_=token.cancelled()=>return,_=tokio::time::sleep(Duration::from_millis(300*failures.min(10)))=>{}}
    }
}

pub fn delay(group: Option<String>, url: Option<String>, timeout: Option<u64>) -> AppResult<Value> {
    let client = rpc_client().map_err(AppError::Internal)?;
    let groups = crate::call_rpc("proxy.groups", json!({})).map_err(AppError::Internal)?;
    let groups = groups["groups"]
        .as_array()
        .ok_or_else(|| AppError::Internal("missing groups".into()))?;
    let names: BTreeSet<_> = groups.iter().filter_map(|g| g["name"].as_str()).collect();
    let proxies: Vec<String> = groups
        .iter()
        .filter(|g| group.as_ref().is_none_or(|n| g["name"] == *n))
        .flat_map(|g| g["all"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .filter(|n| !names.contains(n) && !matches!(*n, "DIRECT" | "REJECT"))
        .map(str::to_string)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if proxies.is_empty()
        || url
            .as_ref()
            .is_some_and(|u| !u.starts_with("http://") && !u.starts_with("https://"))
    {
        return Err(AppError::InvalidInput("invalid delay target".into()));
    }
    let test_url = url.unwrap_or_else(|| "https://www.gstatic.com/generate_204".into());
    let timeout_ms = timeout.unwrap_or(2500).clamp(100, 30000);
    let (id, token) = {
        let mut e = engine();
        if !e.live() {
            return Err(AppError::Conflict("engine inactive".into()));
        }
        e.cancel_delay(None);
        e.run_id += 1;
        let t = e.token.child_token();
        e.delay = Some(t.clone());
        (e.run_id, t)
    };
    runtime().spawn(async move {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Value>(64);
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(3));
        let rpc_budget = Duration::from_millis(timeout_ms).saturating_add(Duration::from_secs(3));
        for proxy in proxies {
            let permit = tokio::select! {
                _ = token.cancelled() => break,
                p = sem.clone().acquire_owned() => match p { Ok(p) => p, Err(_) => break },
            };
            let client = client.clone();
            let token = token.clone();
            let tx = tx.clone();
            let test_url = test_url.clone();
            tokio::spawn(async move {
                let _permit = permit;
                if token.is_cancelled() {
                    return;
                }
                let params = json!({
                    "proxy": proxy,
                    "url": test_url,
                    "timeout": timeout_ms,
                });
                let res = tokio::select! {
                    _ = token.cancelled() => return,
                    r = tokio::time::timeout(rpc_budget, client.call::<_, Value>("delay.test", &params)) => r,
                };
                let item = match res {
                    Ok(Ok(val)) => {
                        let name = val["name"].as_str().unwrap_or(&proxy);
                        let value = val["value"].as_i64().unwrap_or(-2);
                        json!({"name": name, "delayMs": value})
                    }
                    Ok(Err(err)) => {
                        json!({"name": proxy, "delayMs": -2, "error": err.to_string().chars().take(120).collect::<String>()})
                    }
                    Err(_) => json!({"name": proxy, "delayMs": -1}),
                };
                let _ = tx.send(item).await;
            });
        }
        drop(tx);

        let mut pending = Vec::new();
        let mut flush = tokio::time::interval(Duration::from_millis(200));
        flush.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = token.cancelled() => break,
                _ = flush.tick(), if !pending.is_empty() => {
                    bridge::delay_batch(json!({"runId": id, "items": pending, "done": false}), &token).await;
                    pending.clear();
                }
                next = rx.recv() => match next {
                    Some(row) => {
                        pending.push(row);
                        if pending.len() >= 32 {
                            bridge::delay_batch(json!({"runId": id, "items": pending, "done": false}), &token).await;
                            pending.clear();
                        }
                    }
                    None => break,
                }
            }
        }
        if !token.is_cancelled() {
            bridge::delay_batch(
                json!({"runId": id, "items": pending, "done": true}),
                &token,
            )
            .await;
        }
        let mut e = engine();
        if e.run_id == id {
            e.delay = None;
        }
    });
    Ok(json!({"runId": id}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn log_stream_credits_cancellation_and_incremental_reads() {
        runtime().block_on(async {
            let (incoming, rx) = tokio::sync::mpsc::channel(4);
            let (outgoing, mut requests) = tokio::sync::mpsc::channel(4);
            let client = ConcordRpcClient::from_message_channel(
                move |buf| {
                    outgoing
                        .try_send(serde_json::from_slice::<Value>(buf).unwrap())
                        .is_ok()
                },
                rx,
            );
            let token = CancellationToken::new();
            let task = tokio::spawn(watch(client, "log.watch", json!({}), token.clone()));
            tokio::time::timeout(Duration::from_secs(3), async {
                let req = requests.recv().await.unwrap();
                let id = req["id"].clone();
                incoming
                    .send(json!({"id":id,"result":{"sub":7}}).to_string().into_bytes())
                    .await
                    .unwrap();
                let rows: Vec<_> = (0..305).map(|n| json!({"message":n})).collect();
                incoming
                    .send(
                        json!({"method":"$/event","params":{"seq":1,"sub":7,"data":rows}})
                            .to_string()
                            .into_bytes(),
                    )
                    .await
                    .unwrap();
                assert_eq!(requests.recv().await.unwrap()["method"], "$/credit");
                assert_eq!(
                    engine().logs(500, None)["items"].as_array().unwrap().len(),
                    300
                );
                assert_eq!(
                    engine().logs(1, Some(302))["items"][0]["entry"]["message"],
                    302
                );
                token.cancel();
                let cancel = requests.recv().await.unwrap();
                assert_eq!(cancel["method"], "$/cancel");
                assert_eq!(cancel["params"]["id"], id);
                task.await.unwrap();
            })
            .await
            .unwrap()
        })
    }
    #[test]
    fn lifecycle_and_generation() {
        let mut e = Engine::default();
        for n in 1..=2 {
            for phase in [CoreReady, Starting, Standby, Starting, Running] {
                e.transition(phase)
            }
            assert_eq!(
                e.interception,
                Some(ActiveInterception::AndroidTun { generation: n })
            );
            let old = e.token.clone();
            e.transition(Stopping);
            assert!(old.is_cancelled() && e.interception.is_none());
            e.transition(CoreReady);
        }
        assert_eq!(e.revision, 14);
        e.fault("stop failed");
        assert_eq!(e.phase, Faulted);
    }
    #[test]
    fn bounded_connection_deltas_and_paging() {
        let mut c = Connections::default();
        for i in 0..2003 {
            c.ingest(&json!({"opened":[{"id":i,"host":"Example"}]}))
        }
        c.ingest(&json!({"closed":[1],"counters":[{"id":0,"upload":12}]}));
        let page = c.page(0, 2, "EXAMPLE");
        assert_eq!(page["total"], 1999);
        assert_eq!(page["items"][0]["upload"], 12);
        assert_eq!(page["truncated"], true);
        assert_eq!(c.page(1998, 50, "")["items"].as_array().unwrap().len(), 1);
    }
}
