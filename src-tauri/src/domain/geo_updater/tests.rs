use super::*;

fn assets() -> Download {
    // 24-bit tree with one data value after the zero separator.
    let count = 43691usize;
    let pointer = ((count + 16) as u32).to_be_bytes();
    let mut mmdb = pointer[1..].repeat(count * 2);
    mmdb.extend([0; 16]);
    mmdb.extend(b"\x41X");
    mmdb.extend(MMDB_METADATA_MARKER);
    mmdb.extend(b"\xe5\x5bbinary_format_major_version\xa1\x02\x4ddatabase_type\x47Country\x4aip_version\xa1\x04\x4anode_count\xc2\xaa\xab\x4brecord_size\xa1\x18");
    let mut geosite=b"\x0a\x0c\x0a\x02CN\x12\x06\x08\x02\x12\x02cn\x0a\x11\x0a\x07PRIVATE\x12\x06\x08\x02\x12\x02ip".to_vec();
    while geosite.len() < MIN_GEOSITE_BYTES {
        geosite.extend(b"\x0a\x0c\x0a\x02US\x12\x06\x08\x02\x12\x02us");
    }
    let ruleset = crate::domain::ruleset::BUILTIN_RULESET_YAML
        .as_bytes()
        .to_vec();
    Download {
        bytes: [mmdb, geosite, ruleset],
        _guard: UpdateInFlightGuard,
    }
}

#[test]
fn rejects_markers_without_structure_and_truncated_data() {
    let mut fake = vec![0x11; MIN_MMDB_BYTES + 128];
    fake.extend(MMDB_METADATA_MARKER);
    fake.extend(b"meta");
    assert!(validate_mmdb_bytes(&fake).is_err());
    let mut fake = vec![0x22; MIN_GEOSITE_BYTES + 128];
    fake.extend(b"CN__PRIVATE");
    assert!(validate_geosite_bytes(&fake).is_err());
    let [mut db, mut site, ruleset] = assets().bytes;
    validate_mmdb_bytes(&db).unwrap();
    validate_geosite_bytes(&site).unwrap();
    parse_and_validate_ruleset_bytes(&ruleset).unwrap();
    db[0] = 255;
    site.pop();
    assert!(validate_mmdb_bytes(&db).is_err());
    assert!(validate_geosite_bytes(&site).is_err());
}

fn setup() -> (tempfile::TempDir, PortablePaths, Download, GeoTransaction) {
    let tmp = tempfile::tempdir().unwrap();
    let paths = PortablePaths::from_root(tmp.path());
    paths.ensure_writable_dirs().unwrap();
    fs::write(&paths.concord_mmdb, b"original").unwrap();
    let data = assets();
    let tx = GeoTransaction::prepare(&paths, &data).unwrap();
    (tmp, paths, data, tx)
}

#[test]
fn unconfirmed_swap_rolls_back_both_files_on_boot() {
    let (_tmp, paths, data, mut tx) = setup();
    assert!(pending_manifest_path(&paths).is_file());
    assert!(tx.replace(&paths, &data).unwrap());
    assert!(backup_dir(&paths).join(NAMES[0]).exists());
    assert!(GeoTransaction::prepare(&paths, &data).is_err());
    assert!(!apply_pending_geo_update(&paths).unwrap());
    assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), b"original");
    assert!(!paths.concord_geosite.exists());
    assert!(!pending_manifest_path(&paths).exists());
}

#[test]
fn deferred_swap_retries_from_partial_install() {
    let (_tmp, paths, data, mut tx) = setup();
    tx.deferred = true;
    tx.persist(&paths).unwrap();
    fs::write(&paths.concord_mmdb, &data.bytes[0]).unwrap();
    assert!(apply_pending_geo_update(&paths).unwrap());
    for (path, expected) in targets(&paths).iter().zip(data.bytes) {
        assert_eq!(fs::read(path).unwrap(), expected);
    }
    assert!(!backup_dir(&paths).exists());
}

#[test]
fn invalid_version_length_or_digest_never_installs() {
    for case in 0..3 {
        let (_tmp, paths, _data, mut tx) = setup();
        tx.deferred = true;
        match case {
            0 => tx.version += 1,
            1 => tx.staged[0].len += 1,
            _ => tx.staged[1].sha256[0] ^= 1,
        }
        tx.persist(&paths).unwrap();
        assert!(apply_pending_geo_update(&paths).is_err());
        assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), b"original");
        assert!(!paths.concord_geosite.exists());
    }
}

#[test]
fn corrupt_backup_keeps_recovery_record() {
    let (_tmp, paths, data, mut tx) = setup();
    tx.replace(&paths, &data).unwrap();
    fs::write(backup_dir(&paths).join(NAMES[0]), b"tampered").unwrap();
    assert!(apply_pending_geo_update(&paths).is_err());
    assert!(pending_manifest_path(&paths).exists());
    assert!(paths.concord_geosite.exists());
}

#[tokio::test]
async fn rejected_reload_restores_all_assets_before_rollback() {
    let (_tmp, paths, data, mut tx) = setup();
    tx.replace(&paths, &data).unwrap();
    let mut attempts = 0;
    let result = tx
        .confirm(&paths, |phase| {
            attempts += 1;
            assert!(pending_manifest_path(&paths).is_file());
            assert!(backup_dir(&paths).join(NAMES[0]).is_file());
            std::future::ready(if phase == Reload::Update {
                assert_eq!(attempts, 1);
                assert_eq!(fs::read(&paths.concord_ruleset).unwrap(), data.bytes[2]);
                assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), data.bytes[0]);
                assert!(paths.concord_geosite.exists());
                Err(AppError::Internal("rejected".into()))
            } else {
                assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), b"original");
                assert!(!paths.concord_geosite.exists());
                assert!(!paths.concord_ruleset.exists());
                Ok(())
            })
        })
        .await;
    assert!(result.is_err());
    assert_eq!(attempts, 2);
    assert!(!pending_manifest_path(&paths).exists());
    assert!(!backup_dir(&paths).exists());
}

#[tokio::test]
async fn double_reload_failure_retains_recovery_files() {
    let (_tmp, paths, data, mut tx) = setup();
    tx.replace(&paths, &data).unwrap();
    assert!(tx
        .confirm(&paths, |_| async {
            Err(AppError::Internal("rejected".into()))
        })
        .await
        .is_err());
    assert!(pending_manifest_path(&paths).is_file());
    assert!(backup_dir(&paths).join(NAMES[0]).exists());
    assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), b"original");
}

#[cfg(windows)]
#[test]
fn locked_second_target_rolls_back_first_and_defers_pair() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let paths = PortablePaths::from_root(tmp.path());
    paths.ensure_writable_dirs().unwrap();
    fs::write(&paths.concord_mmdb, b"old db").unwrap();
    fs::write(&paths.concord_geosite, b"old site").unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&paths.concord_geosite)
        .unwrap();
    let data = assets();
    let mut tx = GeoTransaction::prepare(&paths, &data).unwrap();
    assert!(ensure_consistent(&paths).is_err());
    assert!(!tx.replace(&paths, &data).unwrap());
    ensure_consistent(&paths).unwrap();
    assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), b"old db");
    assert_eq!(fs::read(&paths.concord_geosite).unwrap(), b"old site");
    drop(lock);
    assert!(apply_pending_geo_update(&paths).unwrap());
    assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), data.bytes[0]);
    assert_eq!(fs::read(&paths.concord_geosite).unwrap(), data.bytes[1]);
}

fn legacy_setup(deferred: bool) -> (tempfile::TempDir, PortablePaths, Download) {
    let tmp = tempfile::tempdir().unwrap();
    let paths = PortablePaths::from_root(tmp.path());
    paths.ensure_writable_dirs().unwrap();
    let data = assets();
    fs::write(&paths.concord_mmdb, b"old").unwrap();
    fs::write(&paths.concord_ruleset, b"untouched").unwrap();
    write_bytes_atomic(&backup_dir(&paths).join(NAMES[0]), b"old").unwrap();
    for (name, bytes) in NAMES.iter().take(2).zip(&data.bytes) {
        write_bytes_atomic(&staging_dir(&paths).join(name), bytes).unwrap();
    }
    let manifest = serde_json::json!({
        "version": 2, "deferred": deferred,
        "staged": [Stamp::of(&data.bytes[0]), Stamp::of(&data.bytes[1])],
        "original": [Stamp::of(b"old"), null]
    });
    fs::write(pending_manifest_path(&paths), manifest.to_string()).unwrap();
    (tmp, paths, data)
}

#[test]
fn v2_deferred_installs_only_the_pair() {
    let (_tmp, paths, data) = legacy_setup(true);
    ensure_consistent(&paths).unwrap();
    assert!(apply_pending_geo_update(&paths).unwrap());
    assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), data.bytes[0]);
    assert_eq!(fs::read(&paths.concord_geosite).unwrap(), data.bytes[1]);
    assert_eq!(fs::read(&paths.concord_ruleset).unwrap(), b"untouched");
    assert!(!pending_manifest_path(&paths).exists());
}

#[test]
fn v2_unconfirmed_swap_restores_old_and_removes_new() {
    let (_tmp, paths, data) = legacy_setup(false);
    fs::write(&paths.concord_mmdb, &data.bytes[0]).unwrap();
    fs::write(&paths.concord_geosite, &data.bytes[1]).unwrap();
    assert!(ensure_consistent(&paths).is_err());
    assert!(!apply_pending_geo_update(&paths).unwrap());
    assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), b"old");
    assert!(!paths.concord_geosite.exists());
    assert_eq!(fs::read(&paths.concord_ruleset).unwrap(), b"untouched");
    assert!(!pending_manifest_path(&paths).exists());
}

#[test]
fn v2_partial_swap_recovers_before_retry() {
    for deferred in [false, true] {
        let (_tmp, paths, data) = legacy_setup(deferred);
        fs::write(&paths.concord_mmdb, &data.bytes[0]).unwrap();
        assert_eq!(apply_pending_geo_update(&paths).unwrap(), deferred);
        if deferred {
            assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), data.bytes[0]);
            assert_eq!(fs::read(&paths.concord_geosite).unwrap(), data.bytes[1]);
        } else {
            assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), b"old");
            assert!(!paths.concord_geosite.exists());
        }
        assert_eq!(fs::read(&paths.concord_ruleset).unwrap(), b"untouched");
        assert!(!pending_manifest_path(&paths).exists());
    }
}

fn newer_ruleset() -> String {
    format!(
        "version: 1\nrevision: {}\nrules:\n  - MATCH,DIRECT\n",
        builtin_ruleset().revision + 1
    )
}

#[test]
fn online_rejects_older_revision_before_staging_and_accepts_equal() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = PortablePaths::from_root(tmp.path());
    paths.ensure_writable_dirs().unwrap();
    let mut data = assets();
    fs::write(&paths.concord_ruleset, newer_ruleset()).unwrap();
    let err = GeoTransaction::prepare(&paths, &data).unwrap_err();
    assert!(err.to_string().contains("倒退"));
    assert!(!pending_manifest_path(&paths).exists());
    assert!(!staging_dir(&paths).exists());
    data.bytes[2] = newer_ruleset().into_bytes();
    GeoTransaction::prepare(&paths, &data).unwrap();
}

#[test]
fn deferred_rechecks_current_revision_and_restores_partial_geo_swap() {
    for had_local in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let paths = PortablePaths::from_root(tmp.path());
        paths.ensure_writable_dirs().unwrap();
        let data = assets();
        if had_local {
            fs::write(&paths.concord_ruleset, &data.bytes[2]).unwrap();
        }
        let mut tx = GeoTransaction::prepare(&paths, &data).unwrap();
        tx.deferred = true;
        tx.persist(&paths).unwrap();
        fs::write(&paths.concord_mmdb, &data.bytes[0]).unwrap();
        fs::write(&paths.concord_ruleset, newer_ruleset()).unwrap();
        assert!(apply_pending_geo_update(&paths)
            .unwrap_err()
            .to_string()
            .contains("倒退"));
        assert_eq!(
            fs::read_to_string(&paths.concord_ruleset).unwrap(),
            newer_ruleset()
        );
        assert!(!paths.concord_mmdb.exists());
        assert!(!paths.concord_geosite.exists());
        assert!(!pending_manifest_path(&paths).exists());
    }
}
