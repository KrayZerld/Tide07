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
    // Same boot clock across UI and Concord restarts. Reset only with the Engine.
    delay_issued: Option<u64>,
    delay_results: Vec<(String, i64)>,
    service_issued: Option<u64>,
    service_id: u64,
    service: Option<CancellationToken>,
    service_route: BTreeMap<String, String>,
    traffic: Value,
    status: Value,
    connections: Connections,
    logs: VecDeque<Value>,
    seq: u64,
    traffic_demand: bool,
    connections_demand: bool,
    demand_seq: u64,
    traffic_watch: Option<CancellationToken>,
    connections_watch: Option<CancellationToken>,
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
            self.traffic_watch = None;
            self.connections_watch = None;
            self.delay = None;
            self.delay_results.clear();
            self.cancel_service(None);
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
    pub fn set_service_route(&mut self, id: u64, groups: &Value, primary: &str) {
        if self.service_id != id || self.service.is_none() {
            return;
        }
        let Some(groups) = groups["groups"].as_array() else {
            return;
        };
        let mut current = primary;
        while let Some(group) = groups.iter().find(|g| g["name"] == current) {
            let next = group["now"].as_str().unwrap_or_default();
            if self
                .service_route
                .insert(current.to_string(), next.to_string())
                .is_some()
            {
                break;
            }
            current = next;
        }
    }

    pub fn selection_changed(&mut self, group: &str, node: &str) {
        if self.service_route.get(group).is_some_and(|old| old != node) {
            self.cancel_service(None);
        }
    }

    pub fn begin_service(&mut self, issued: Option<u64>) -> AppResult<(u64, CancellationToken)> {
        // Android elapsedRealtimeNanos shares a boot clock across UI process restarts.
        if self.service_issued.is_some() && issued <= self.service_issued {
            return Err(AppError::Conflict("stale service request".into()));
        }
        self.service_issued = issued;
        self.cancel_service(None);
        self.service_route.clear();
        self.service_id += 1;
        let token = self.token.child_token();
        self.service = Some(token.clone());
        Ok((self.service_id, token))
    }
    pub fn cancel_service(&mut self, id: Option<u64>) -> bool {
        if id.is_some_and(|i| i != self.service_id) {
            return false;
        }
        self.service.take().is_some_and(|t| {
            t.cancel();
            true
        })
    }
    pub fn finish_service(&mut self, id: u64) {
        if id == self.service_id {
            self.service_route.clear();
            self.service = None;
        }
    }
    fn begin_delay(&mut self, issued: Option<u64>) -> AppResult<(u64, CancellationToken)> {
        if !self.live() {
            return Err(AppError::Conflict("engine inactive".into()));
        }
        if self.delay_issued.is_some() && issued <= self.delay_issued {
            return Err(AppError::Conflict("stale delay request".into()));
        }
        self.delay_issued = issued;
        self.cancel_delay(None);
        self.run_id += 1;
        self.delay_results.clear();
        let token = self.token.child_token();
        self.delay = Some(token.clone());
        Ok((self.run_id, token))
    }

    pub fn delay_page(&self, id: u64, offset: usize) -> AppResult<Value> {
        if id != self.run_id || offset >= self.delay_results.len() {
            return Err(AppError::Conflict("delay results expired".into()));
        }
        let mut items = Vec::new();
        let mut budget = bridge::MAX_JSON - 1024;
        for (name, ms) in self.delay_results.iter().skip(offset).take(256) {
            let row = json!({"name":name,"delayMs":ms});
            let size = row.to_string().len() + 1;
            if size > budget {
                break;
            }
            budget -= size;
            items.push(row);
        }
        if items.is_empty() {
            return Err(AppError::InvalidInput("delay result too large".into()));
        }
        Ok(json!({"runId":id,"offset":offset,"items":items,"total":self.delay_results.len()}))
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
            runtime().spawn(watch(
                client.clone(),
                "engine.state",
                json!({}),
                e.token.child_token(),
            ));
            if tun {
                runtime().spawn(watch(
                    client.clone(),
                    "log.watch",
                    json!({"credit":4,"level":"info","ignoreLogLevel":true}),
                    e.token.child_token(),
                ));
                if e.traffic_demand {
                    let tok = e.token.child_token();
                    e.traffic_watch = Some(tok.clone());
                    runtime().spawn(watch(
                        client.clone(),
                        "traffic.watch",
                        json!({"intervalMs":1000,"credit":4,"onlyProxy":false,"changesOnly":false}),
                        tok,
                    ));
                }
                if e.connections_demand {
                    let tok = e.token.child_token();
                    e.connections_watch = Some(tok.clone());
                    runtime().spawn(watch(
                        client.clone(),
                        "connection.watch",
                        json!({"intervalMs":1000,"credit":4}),
                        tok,
                    ));
                }
            }
            Ok(v)
        }
    }
}

pub fn set_stream_demand(traffic: bool, connections: bool, seq: Option<u64>) {
    // Acquire RPC client BEFORE locking `ENGINE` to preserve strict SESSION -> ENGINE
    // lock ordering and prevent AB-BA deadlocks with `session::close_matching`.
    let client = rpc_client().ok();
    let mut e = engine();
    if let Some(s) = seq {
        if s <= e.demand_seq {
            return;
        }
        e.demand_seq = s;
    }
    e.traffic_demand = traffic;
    e.connections_demand = connections;
    if !traffic {
        if let Some(tok) = e.traffic_watch.take() {
            tok.cancel();
        }
    }
    if !connections {
        if let Some(tok) = e.connections_watch.take() {
            tok.cancel();
        }
        e.connections = Connections::default();
    }
    if e.phase != Running {
        return;
    }
    let need_traffic = traffic && e.traffic_watch.is_none();
    let need_connections = connections && e.connections_watch.is_none();
    if !need_traffic && !need_connections {
        return;
    }
    let Some(client) = client else {
        return;
    };
    if need_traffic {
        let tok = e.token.child_token();
        e.traffic_watch = Some(tok.clone());
        runtime().spawn(watch(
            client.clone(),
            "traffic.watch",
            json!({"intervalMs":1000,"credit":4,"onlyProxy":false,"changesOnly":false}),
            tok,
        ));
    }
    if need_connections {
        let tok = e.token.child_token();
        e.connections_watch = Some(tok.clone());
        runtime().spawn(watch(
            client,
            "connection.watch",
            json!({"intervalMs":1000,"credit":4}),
            tok,
        ));
    }
}

fn accept(method: &str, items: Vec<Value>, token: &CancellationToken) {
    if method == "log.watch" && !token.is_cancelled() {
        crate::file_sink::trace_concord_entries(&items);
    }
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

pub fn delay(
    request_id: Option<String>,
    issued_at_nanos: Option<u64>,
    group: Option<String>,
    url: Option<String>,
    timeout: Option<u64>,
) -> AppResult<Value> {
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
    if request_id.as_ref().is_some_and(|s| s.len() > 128)
        || proxies.is_empty()
        || url
            .as_ref()
            .is_some_and(|u| !u.starts_with("http://") && !u.starts_with("https://"))
    {
        return Err(AppError::InvalidInput("invalid delay target".into()));
    }
    let test_url = url.unwrap_or_else(|| "https://www.gstatic.com/generate_204".into());
    let timeout_ms = timeout.unwrap_or(2500).clamp(100, 30000);
    let (id, token) = engine().begin_delay(issued_at_nanos)?;
    let reply = json!({"runId":id,"requestId":request_id,"total":proxies.len()});
    runtime().spawn(async move {
        let budget = Duration::from_millis(timeout_ms) + Duration::from_secs(3);
        run_delays(id, request_id, proxies, token, |proxy| {
            let client = client.clone();
            let params = json!({"proxy":proxy,"url":test_url,"timeout":timeout_ms});
            async move {
                match tokio::time::timeout(budget, client.call::<_, Value>("delay.test", &params))
                    .await
                {
                    Ok(Ok(val)) => val["value"].as_i64().unwrap_or(-2),
                    Ok(Err(_)) => -2,
                    Err(_) => -1,
                }
            }
        })
        .await;
        let mut e = engine();
        if e.run_id == id {
            e.delay = None;
        }
    });
    Ok(reply)
}

async fn run_delays<F: std::future::Future<Output = i64> + Send + 'static>(
    id: u64,
    request_id: Option<String>,
    proxies: Vec<String>,
    token: CancellationToken,
    probe: impl Fn(String) -> F,
) -> usize {
    let total = proxies.len();
    let mut results = Vec::with_capacity(total);
    let mut queue = proxies.into_iter();
    let mut jobs = tokio::task::JoinSet::new();
    let mut active = BTreeSet::new();
    let mut pending = Vec::new();
    let (mut seq, mut completed) = (0u64, 0usize);
    let mut flush = tokio::time::interval(Duration::from_millis(100));
    flush.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut publish = true;
    loop {
        while !token.is_cancelled() && jobs.len() < 3 {
            let Some(name) = queue.next() else { break };
            active.insert(name.clone());
            let future = probe(name.clone());
            jobs.spawn(async move { (name, future.await) });
        }
        let done = token.is_cancelled() || jobs.is_empty();
        if done || publish {
            if done {
                active.clear();
                jobs.abort_all();
                // Publish the complete run before the terminal callback can trigger reads.
                if !token.is_cancelled() {
                    let mut state = engine();
                    if state.run_id == id && !token.is_cancelled() {
                        state.delay_results = std::mem::take(&mut results);
                    }
                }
            }
            seq += 1;
            bridge::delay_batch(json!({"runId":id,"requestId":request_id,"seq":seq,"total":total,
                "completed":completed,"active":active,"items":pending,"done":done,"cancelled":token.is_cancelled()}), &token).await;
            if done {
                return completed;
            }
            publish = false;
            pending.clear();
            flush.reset();
        }
        tokio::select! {
            biased;
            _ = token.cancelled() => {},
            _ = flush.tick(), if !pending.is_empty() => publish = true,
            result = jobs.join_next() => {
                let Some(Ok((name, ms))) = result else { token.cancel(); continue };
                active.remove(&name);
                pending.push(json!({"name":name,"delayMs":ms}));
                results.push((name,ms));
                completed += 1;
                publish = completed == 1 || pending.len() >= 16;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_cancel_tracks_only_effective_selection() {
        let mut state = Engine::default();
        let (id, token) = state.begin_service(Some(12)).unwrap();
        assert!(state.begin_service(Some(11)).is_err());
        assert!(state.begin_service(Some(12)).is_err());
        assert!(!token.is_cancelled());
        state.set_service_route(
            id,
            &json!({"groups":[{"name":"PROXY","now":"g"},{"name":"g","now":"a"}]}),
            "PROXY",
        );
        state.selection_changed("other", "b");
        state.selection_changed("g", "a");
        assert!(!token.is_cancelled());
        state.selection_changed("g", "b");
        assert!(token.is_cancelled());
        let (_, next) = state.begin_service(Some(13)).unwrap();
        assert!(!state.cancel_service(Some(id)));
        assert!(!next.is_cancelled());
    }

    #[test]
    fn late_delay_start_cannot_cancel_newer_run() {
        let mut e = Engine {
            phase: Standby,
            ..Default::default()
        };
        let (id, b) = e.begin_delay(Some(20)).unwrap();
        for late in [Some(10), Some(20), None] {
            assert!(e.begin_delay(late).is_err());
            assert!(!b.is_cancelled());
            assert_eq!(e.run_id, id);
        }
        e.transition(CoreReady);
        assert!(b.is_cancelled());
        e.transition(Standby);
        assert!(e.begin_delay(Some(10)).is_err());
        assert!(e.begin_delay(Some(21)).is_ok());
    }

    #[test]
    fn delay_pages_are_bounded_and_run_scoped() {
        let mut state = Engine {
            run_id: 7,
            delay_results: (0..300).map(|i| (format!("node-{i}"), i)).collect(),
            ..Default::default()
        };
        assert!(state.delay_page(6, 0).is_err());
        assert_eq!(
            state.delay_page(7, 0).unwrap()["items"]
                .as_array()
                .unwrap()
                .len(),
            256
        );
        assert_eq!(
            state.delay_page(7, 256).unwrap()["items"][43]["delayMs"],
            299
        );
        state.delay_results = vec![("a".repeat(100_000), 1); 3];
        assert_eq!(
            state.delay_page(7, 0).unwrap()["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        state.transition(Stopping);
        assert!(state.delay_page(7, 0).is_err());
    }

    #[test]
    fn delay_queue_completes_and_cancels() {
        runtime().block_on(async {
            for size in [1, 64, 68, 200] {
                for cancel in [false, true] {
                    let token = CancellationToken::new();
                    let names = (0..size).map(|i| i.to_string()).collect();
                    let run = run_delays(1, None, names, token.clone(), |_| {
                        let token = token.clone();
                        async move {
                            if cancel {
                                token.cancel();
                                std::future::pending::<()>().await;
                            }
                            42
                        }
                    });
                    assert_eq!(
                        tokio::time::timeout(Duration::from_secs(3), run)
                            .await
                            .unwrap(),
                        if cancel { 0 } else { size }
                    );
                }
            }
        })
    }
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

    #[test]
    fn stream_demand_cancels_active_tokens_and_clears_connections() {
        {
            let mut e = engine();
            e.connections
                .ingest(&json!({"opened":[{"id":1,"host":"example.com"}]}));
            let t_tok = e.token.child_token();
            let c_tok = e.token.child_token();
            e.traffic_watch = Some(t_tok.clone());
            e.connections_watch = Some(c_tok.clone());
            drop(e);

            set_stream_demand(false, false, Some(10));

            assert!(t_tok.is_cancelled());
            assert!(c_tok.is_cancelled());
            // Stale sequence numbers must be ignored.
            set_stream_demand(true, true, Some(9));
            set_stream_demand(true, true, Some(10));
            let e = engine();
            assert!(!e.traffic_demand);
            assert!(!e.connections_demand);
            assert!(e.traffic_watch.is_none());
            assert!(e.connections_watch.is_none());
            assert_eq!(e.page(0, 10, "")["total"], 0);
        }
    }
}
