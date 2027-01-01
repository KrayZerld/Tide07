use super::*;
use tide07_core::diagnostics::{probe_service_connectivity_stream, ServiceTargets};
use tokio::time::timeout;

const LIVE: &[&str] = &[
    "google",
    "github",
    "youtube",
    "chatgpt",
    "claude",
    "gemini",
    "netflix",
    "disney-plus",
];

pub(super) fn start(request_id: Option<String>, issued_at_nanos: Option<u64>) -> AppResult<Value> {
    if request_id.as_ref().is_some_and(|s| s.len() > 128) {
        return Err(invalid("invalid requestId"));
    }
    let direct = ServiceTargets::new(&require_core()?.settings.get().service_check_ids);
    let (live, tunnel, id, token) = {
        let mut state = engine();
        if !state.live() && state.phase != CorePhase::CoreReady {
            return Err(invalid("route changing"));
        }
        let (id, token) = state.begin_service(issued_at_nanos)?;
        (state.live(), state.phase == CorePhase::Running, id, token)
    };
    let targets = if live { LIVE.to_vec() } else { direct.ids() };
    let reply = json!({"runId":id,"requestId":request_id,"targets":targets,"total":targets.len()});
    runtime().spawn(async move {
        let mut rows = Vec::new();
        let batch = |items: &[Value], completed: usize, done: bool| {
            json!({
                "runId":id,"requestId":request_id,"targets":targets,"total":targets.len(),
                "seq":completed + usize::from(done),"completed":completed,"viaProxy":live,
                "viaTunnel":tunnel,"items":items,"done":done,"cancelled":token.is_cancelled()
            })
        };
        let mut emit = |row: Value| {
            rows.push(row);
            bridge::service_probe_batch(batch(&rows[rows.len() - 1..], rows.len(), false), &token);
        };
        let work = async {
            if live {
                probe_live(id, tunnel, &mut emit).await;
            } else {
                let identity = ProbeIdentity {
                    session_epoch: 1,
                    route_generation: 0,
                    via_proxy: false,
                    run_id: id,
                };
                let _ = probe_service_connectivity_stream(None, identity, direct, |item| {
                    emit(json!(item))
                })
                .await;
            }
        };
        tokio::select! {
            _=token.cancelled()=>{},
            _=timeout(Duration::from_secs(24),work)=>{},
        }
        if !token.is_cancelled() {
            for name in &targets {
                if !rows.iter().any(|row| row["id"] == *name) {
                    rows.push(unknown(name, tunnel));
                    bridge::service_probe_batch(
                        batch(&rows[rows.len() - 1..], rows.len(), false),
                        &token,
                    );
                }
            }
        }
        bridge::service_probe_done(batch(&rows, rows.len(), true)).await;
        engine().finish_service(id);
    });
    Ok(reply)
}

fn unknown(id: &str, tunnel: bool) -> Value {
    json!({"id":id,"name":concord_service_display_name(id),"ok":false,
        "viaTunnel":tunnel,"status":"unreachable","error":"unreachable"})
}

fn service_item(data: &Value, id: &str, tunnel: bool) -> Value {
    parse_concord_services(data, tunnel)
        .ok()
        .and_then(|items| items.into_iter().find(|row| row["id"] == id))
        .unwrap_or_else(|| unknown(id, tunnel))
}

#[cfg(test)]
#[test]
fn empty_response_still_completes_target() {
    let row = service_item(&json!({"items":[]}), "github", true);
    assert_eq!(row["id"], "github");
    assert_eq!(row["ok"], false);
    assert_eq!(row["viaTunnel"], true);
}

async fn probe_live(run_id: u64, tunnel: bool, emit: &mut impl FnMut(Value)) {
    let Ok(client) = crate::rpc_client() else {
        return;
    };
    let Ok(Ok(groups)) = timeout(
        Duration::from_secs(4),
        client.call::<_, Value>("proxy.groups", &json!({})),
    )
    .await
    else {
        return;
    };
    let Ok(proxy) = primary_group(&groups) else {
        return;
    };
    engine().set_service_route(run_id, &groups, &proxy);
    let mut jobs = tokio::task::JoinSet::new();
    let mut queue = LIVE.iter().copied();
    loop {
        while jobs.len() < 3 {
            let Some(id) = queue.next() else { break };
            let client = client.clone();
            let params = json!({"proxy":proxy,"names":[id],"timeout":5000});
            jobs.spawn(async move {
                let reply = timeout(
                    Duration::from_secs(6),
                    client.call::<_, Value>("probe.services", &params),
                )
                .await;
                let data = reply.ok().and_then(Result::ok).unwrap_or_default();
                service_item(&data, id, tunnel)
            });
        }
        match jobs.join_next().await {
            Some(Ok(row)) => emit(row),
            Some(Err(_)) => continue,
            None => break,
        }
    }
}
