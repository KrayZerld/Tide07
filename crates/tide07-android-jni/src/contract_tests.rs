use super::*;

#[test]
fn delay_issue_time_survives_command_decoding() {
    let cmd: AndroidCommand = serde_json::from_value(json!({
        "cmd":"startDelayTest", "requestId":"new", "issuedAtNanos":9_876_543_210u64
    }))
    .unwrap();
    assert!(matches!(
        cmd,
        AndroidCommand::StartDelayTest {
            issued_at_nanos: Some(9_876_543_210),
            ..
        }
    ));
}

#[test]
fn primary_group_matches_probe_priority() {
    for (names, expected) in [
        (vec!["Proxy", "PROXY"], Some("PROXY")),
        (vec!["other", "proxy"], Some("proxy")),
        (vec!["global", "pRoXy"], Some("pRoXy")),
        (vec!["other", "global"], Some("global")),
        (vec!["proxy", "GLOBAL"], Some("GLOBAL")),
        (vec!["pRoXy", "Proxy"], Some("Proxy")),
        (vec!["GLOBAL", "节点选择"], Some("节点选择")),
        (vec!["DIRECT", "REJECT", "custom"], Some("custom")),
        (vec!["DIRECT"], None),
    ] {
        let groups: Vec<_> = names.iter().map(|n| json!({"name":n})).collect();
        assert_eq!(
            primary_group(&json!({"groups":groups})).ok().as_deref(),
            expected
        );
    }
}

#[test]
fn candidate_validation_promotion_and_rollback() {
    let tmp = tempfile::tempdir().unwrap();
    let active = tmp.path().join("active.yaml");
    let candidate = tmp.path().join("candidate.yaml");
    fs::write(&candidate, "new").unwrap();
    for scenario in ["reject", "recover", "fault", "success"] {
        fs::write(&active, "old").unwrap();
        let mut fault = false;
        let mut paths = Vec::new();
        let result = transaction(
            &candidate,
            &active,
            |method, p| match method {
                "config.validate" => Ok(
                    json!({"issues":[{"severity":if scenario=="reject"{"error"}else{"warning"}}]}),
                ),
                "config.apply" => {
                    let path = p["source"]["whole"]["path"].clone();
                    paths.push(path.clone());
                    if scenario == "fault" || (scenario == "recover" && path == json!(candidate)) {
                        Err(invalid("apply failed"))
                    } else {
                        Ok(json!({}))
                    }
                }
                "config.patch" => Ok(json!({})),
                _ => panic!(),
            },
            &BTreeMap::new(),
            TunnelMode::Rule,
            TunnelMode::Global,
            |_| fault = true,
        );
        assert_eq!(fault, scenario == "fault");
        assert_eq!(result.is_ok(), scenario == "success");
        assert_eq!(
            fs::read_to_string(&active).unwrap(),
            if scenario == "success" { "new" } else { "old" }
        );
        match scenario {
            "reject" => assert!(paths.is_empty()),
            "success" => assert_eq!(paths, vec![json!(candidate)]),
            _ => assert_eq!(paths, vec![json!(candidate), json!(active)]),
        }
    }
}

#[derive(Default)]
struct MockStore(Mutex<BTreeMap<String, String>>);
impl SecretStore for MockStore {
    fn get_secret(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn set_secret(&self, key: &str, url: &str) -> AppResult<()> {
        self.0.lock().unwrap().insert(key.into(), url.into());
        Ok(())
    }
    fn delete_secret(&self, key: &str) -> AppResult<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}
#[test]
fn secret_reference_survives_restart_without_plaintext() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("data");
    let core = AndroidTideCore::bootstrap(dir.clone(), 35).unwrap();
    let url = "https://example.org/a?token=private";
    let mut rec: ProfileRecord =
        serde_json::from_value(json!({"id":new_profile_id(),"name":"test","host":"example.org"}))
            .unwrap();
    let store = MockStore::default();
    secure_url(&store, &mut rec, url).unwrap();
    core.profiles.update(|i| i.profiles.push(rec)).unwrap();
    let disk = fs::read_to_string(&core.paths.profiles_index_file).unwrap();
    assert!(!disk.contains("private") && !disk.contains("https://"));
    let reloaded = AndroidTideCore::bootstrap(dir, 35)
        .unwrap()
        .profiles
        .snapshot();
    assert!(reloaded.summaries()[0].has_url);
    assert_eq!(get_url(Some(&store), &reloaded.profiles[0]).unwrap(), url);
    assert!(get_url(None, &reloaded.profiles[0]).is_err());
}

#[test]
fn import_refresh_and_delete_keep_secrets_out_of_index() {
    let _test = TEST_ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/sub?token=private",
        listener.local_addr().unwrap()
    );
    let server = std::thread::spawn(move || {
        for i in 0..2 {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = [0; 2048];
            let n = socket.read(&mut buf).unwrap();
            assert!(String::from_utf8_lossy(&buf[..n]).contains("token=private"));
            let body=format!("proxies:\n  - {{name: 日本-Node{i}, type: ss, server: 1.2.3.4, port: 443, cipher: aes-128-gcm, password: test}}\nproxy-groups:\n  - {{name: Proxy, type: select, proxies: [日本-Node{i}]}}\nrules:\n  - MATCH,Proxy\n");
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let tmp = tempfile::tempdir().unwrap();
    let core = AndroidTideCore::bootstrap(tmp.path().join("data"), 35).unwrap();
    let store = MockStore::default();
    let snapshot = core.import(url, None, None, Some(&store)).unwrap();
    assert_eq!(snapshot["profiles"][0]["hasUrl"], true);
    assert!(!snapshot.to_string().contains("private"));
    let id = snapshot["activeProfileId"].as_str().unwrap();
    let rec = core.record(id).unwrap();
    let saved = get_url(Some(&store), &rec).unwrap();
    core.import(saved, None, Some(rec), Some(&store)).unwrap();
    server.join().unwrap();
    assert_eq!(core.profiles.snapshot().profiles.len(), 1);
    assert!(!fs::read_to_string(&core.paths.profiles_index_file)
        .unwrap()
        .contains("private"));
    assert!(core.compile_candidate_yaml().unwrap().exists());
    core.profiles.update(|idx| idx.pool_mode = false).unwrap();
    let candidate = core.compile_candidate_yaml().unwrap();
    assert!(fs::read_to_string(candidate).unwrap().contains("Node1"));
    assert!(!core.paths.active_effective_file.exists());
    core.delete(id, Some(&store)).unwrap();
    assert!(store.get_secret(&profile_key(id)).unwrap().is_none());
    assert!(!core.profiles.yaml_path(id).unwrap().exists());
}

#[test]
fn sanitize_profile_name_rejects_urls_and_tokens() {
    let url = "https://sub.example.com/s/abcdef1234567890/v1?token=secret123";
    assert_eq!(sanitize_profile_name(Some(url), url), None);
    assert_eq!(sanitize_profile_name(Some("my-sub?token=abc"), url), None);
    assert_eq!(
        sanitize_profile_name(Some("https://other.example/x"), url),
        None
    );
    assert_eq!(sanitize_profile_name(Some("secret123.yaml"), url), None);
    assert_eq!(sanitize_profile_name(Some("abcdef1234567890"), url), None);
    assert_eq!(
        sanitize_profile_name(Some("  Tokyo Node  "), url).as_deref(),
        Some("Tokyo Node")
    );
    // Verify the M3 verification shell's test direct rule passes shared domain validation.
    let (direct, proxy) =
        sanitize_personal_rules_pair(&["tide07-m3-test.example.cn".to_string()], &[]).unwrap();
    assert_eq!(direct, vec!["tide07-m3-test.example.cn"]);
    assert!(proxy.is_empty());
}

#[test]
fn failed_delete_while_live_preserves_secret_and_yaml() {
    let _test = TEST_ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let core = AndroidTideCore::bootstrap(tmp.path().join("data"), 35).unwrap();
    let store = MockStore::default();
    let id = "p_live";
    let key = profile_key(id);
    let url = "https://example.com/sub?token=keepme";
    store.set_secret(&key, url).unwrap();
    write_bytes_atomic(
        &core.profiles.yaml_path(id).unwrap(),
        b"proxies: []\nrules:\n  - MATCH,DIRECT\n",
    )
    .unwrap();
    core.profiles
        .update(|idx| {
            idx.active_id = Some(id.into());
            idx.pool_base_profile_id = Some(id.into());
            idx.profiles.push(ProfileRecord {
                id: id.into(),
                name: "LiveSub".into(),
                host: Some("example.com".into()),
                url: Some(key.clone()),
                updated_at: None,
                warning_count: 0,
                user_info: None,
                last_refresh_error: None,
                enabled_in_pool: true,
            });
        })
        .unwrap();
    engine().transition(CorePhase::Standby);
    let err = core.delete(id, Some(&store));
    engine().transition(CorePhase::CoreReady);
    assert!(err.is_err());
    assert_eq!(store.get_secret(&key).unwrap().as_deref(), Some(url));
    assert!(core.profiles.yaml_path(id).unwrap().exists());
}
