//! Concurrency-safe atomic JSON file writer (`create_new` + retry on collision + `sync_all` + `rename`).

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

use crate::error::{AppError, AppResult};

static ATOMIC_SEQ: AtomicU64 = AtomicU64::new(1);
const MAX_TEMP_ATTEMPTS: usize = 16;

/// Write `value` as pretty JSON to a unique sibling temp file, fsync, and atomically rename into `path`.
/// Retries with a new sequence number if a stale temp filename collides (`AlreadyExists`), and cleans up
/// the newly created temporary file if write, fsync, or rename fails.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    write_json_atomic_with_seq(path, value, &ATOMIC_SEQ).map(|_| ())
}

/// Atomically writes and fsyncs `bytes` to `target` without ever deleting
/// `target` before replacement succeeds (uses `MoveFileExW` on Windows).
pub fn write_bytes_atomic(target: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
    {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };

        let src: Vec<u16> = tmp
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let dst: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: Both `src` and `dst` are valid NUL-terminated UTF-16 paths.
        // On failure, `target` remains untouched and only `tmp` is removed.
        let ok = unsafe {
            MoveFileExW(
                src.as_ptr(),
                dst.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Io(err));
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        if let Err(err) = fs::rename(&tmp, target) {
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Io(err));
        }
        Ok(())
    }
}

fn write_json_atomic_with_seq<T: Serialize>(
    path: &Path,
    value: &T,
    seq_source: &AtomicU64,
) -> AppResult<usize> {
    let file_name = path
        .file_name()
        .ok_or_else(|| AppError::InvalidInput("无效的 JSON 文件路径".to_string()))?
        .to_string_lossy();

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let payload = serde_json::to_vec_pretty(value)?;
    let pid = std::process::id();

    let mut attempts = 0usize;
    let (tmp_path, mut file) = {
        let mut created = None;
        let mut last_err = None;
        for _ in 0..MAX_TEMP_ATTEMPTS {
            attempts += 1;
            let seq = seq_source.fetch_add(1, Ordering::Relaxed);
            let candidate = path.with_file_name(format!(".{file_name}.{pid}.{seq}.tmp"));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(f) => {
                    created = Some((candidate, f));
                    break;
                }
                Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                    last_err = Some(err);
                    continue;
                }
                Err(err) => return Err(err.into()),
            }
        }
        match created {
            Some(pair) => pair,
            None => {
                return Err(last_err
                    .unwrap_or_else(|| {
                        std::io::Error::new(ErrorKind::AlreadyExists, "temp collision")
                    })
                    .into())
            }
        }
    };

    let write_res = file.write_all(&payload).and_then(|_| file.sync_all());
    drop(file);

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    Ok(attempts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_existing_file_and_cleans_up_temp_on_failure() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("state.json");

        write_json_atomic(&path, &1).expect("first write");
        write_json_atomic(&path, &"中文").expect("overwrite");
        assert_eq!(fs::read_to_string(&path).expect("read"), r#""中文""#);

        // Attempting to rename over a directory must fail and remove the temp file.
        let blocking_dir = dir.path().join("target_dir");
        fs::create_dir(&blocking_dir).expect("create dir");
        assert!(write_json_atomic(&blocking_dir, &42).is_err());

        // Only `state.json` and `target_dir` should exist (no leaked `.tmp` files).
        assert_eq!(fs::read_dir(dir.path()).expect("read_dir").count(), 2);
    }

    #[test]
    fn retries_on_stale_temp_filename_collision_without_deleting_foreign_temp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("collide.json");
        let pid = std::process::id();
        let local_seq = AtomicU64::new(1);
        let stale_tmp = dir.path().join(format!(".collide.json.{pid}.1.tmp"));
        fs::write(&stale_tmp, b"stale").expect("seed stale temp");

        let attempts =
            write_json_atomic_with_seq(&path, &"ok", &local_seq).expect("write succeeds via retry");
        assert_eq!(
            attempts, 2,
            "must collide once on seq=1 and succeed on seq=2"
        );
        assert_eq!(fs::read_to_string(&path).expect("read"), r#""ok""#);
        assert!(
            stale_tmp.exists(),
            "foreign/stale temp file must not be deleted"
        );
    }
}
