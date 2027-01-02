use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;
use tide07_core::file_log::{RotatingFileWriter, LOG_MAX_BYTES, LOG_MAX_FILES};

static FILE_LOG: OnceLock<RotatingFileWriter> = OnceLock::new();

/// Initializes the process-wide rotating file logger at `<dataDir>/logs/tide07.log`.
///
/// Matches desktop formatting (`<ISO8601> INFO concord: ...`) so exported Android
/// logs work directly with the `tide07-ruleset-maintenance` analysis pipeline.
/// Errors are ignored so a blocked log path can never prevent VPN bootstrap.
pub fn init_file_log(log_file: &Path) {
    if FILE_LOG.get().is_some() {
        return;
    }
    let Ok(writer) = RotatingFileWriter::open(log_file, LOG_MAX_BYTES, LOG_MAX_FILES) else {
        return;
    };
    if FILE_LOG.set(writer.clone()).is_ok() {
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_ansi(false)
            .with_writer(writer)
            .try_init();
    }
}

/// Flushes any queued log entries to disk with a bounded deadline so VPN stop
/// or slow storage can never deadlock callers.
pub fn flush_file_log_timeout(timeout: Duration) -> bool {
    if let Some(writer) = FILE_LOG.get() {
        writer.flush_timeout(timeout).is_ok()
    } else {
        true
    }
}

/// Forwards Concord `log.watch` entries into the `tracing` subscriber using the
/// exact `concord` target and level mapping used on desktop.
pub fn trace_concord_entries(entries: &[Value]) {
    for entry in entries {
        let level = entry
            .get("level")
            .and_then(Value::as_str)
            .unwrap_or("info")
            .trim()
            .to_ascii_lowercase();
        let text = entry
            .get("text")
            .and_then(Value::as_str)
            .or_else(|| entry.get("message").and_then(Value::as_str))
            .unwrap_or_default();
        if text.is_empty() {
            continue;
        }
        match level.as_str() {
            "error" | "err" => tracing::error!(target: "concord", "{text}"),
            "warning" | "warn" => tracing::warn!(target: "concord", "{text}"),
            "debug" | "trace" => tracing::debug!(target: "concord", "{text}"),
            _ => tracing::info!(target: "concord", "{text}"),
        }
    }
}

/// Lists existing non-empty rotated log files in chronological order (oldest first):
/// `tide07.log.2` -> `tide07.log.1` -> `tide07.log`.
pub fn collect_log_files(log_file: &Path) -> Vec<PathBuf> {
    let mut files = Vec::with_capacity(LOG_MAX_FILES);
    for idx in (1..LOG_MAX_FILES).rev() {
        let mut os = log_file.as_os_str().to_os_string();
        os.push(format!(".{idx}"));
        let candidate = PathBuf::from(os);
        if is_non_empty(&candidate) {
            files.push(candidate);
        }
    }
    if is_non_empty(log_file) {
        files.push(log_file.to_path_buf());
    }
    files
}

fn is_non_empty(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn collects_rotated_logs_oldest_first_and_skips_empty_files() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("tide07.log");
        let b1 = tmp.path().join("tide07.log.1");
        let b2 = tmp.path().join("tide07.log.2");
        fs::write(&b2, b"oldest\n").unwrap();
        fs::write(&b1, b"").unwrap();
        fs::write(&base, b"newest\n").unwrap();

        let files = collect_log_files(&base);
        assert_eq!(files, vec![b2, base]);
    }

    #[test]
    fn trace_concord_entries_formats_matching_desktop_sink() {
        let tmp = tempfile::tempdir().unwrap();
        let log_path = tmp.path().join("tide07.log");
        let writer = RotatingFileWriter::open(&log_path, LOG_MAX_BYTES, LOG_MAX_FILES).unwrap();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_ansi(false)
            .with_writer(writer.clone())
            .finish();

        tracing::subscriber::with_default(subscriber, || {
            trace_concord_entries(&[
                json!({
                    "level": "info",
                    "text": "[TCP] 127.0.0.1:12345(com.example) --> example.com:443 match GeoSite(gfw) using PROXY[HK]"
                }),
                json!({
                    "level": "warn",
                    "text": "[TCP] dial DIRECT error: timed out"
                }),
                json!({
                    "level": "debug",
                    "text": "should be filtered at INFO"
                }),
            ]);
        });
        writer.shutdown().unwrap();

        let content = fs::read_to_string(&log_path).unwrap();
        assert!(content.contains("INFO concord: [TCP] 127.0.0.1:12345(com.example) --> example.com:443 match GeoSite(gfw) using PROXY[HK]"));
        assert!(content.contains("WARN concord: [TCP] dial DIRECT error: timed out"));
        assert!(!content.contains("should be filtered at INFO"));
    }
}
