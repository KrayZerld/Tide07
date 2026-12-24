use std::fs;
use std::path::{Path, PathBuf};

use crate::shell::error::{AppError, AppResult};

/// Portable directory layout rooted beside the Tide07 executable (`<AppDir>`).
///
/// All runtime artifacts — host config, WebView2 user data, proxy recovery
/// snapshots, and Concord's home directory (including `profiles/` and
/// `staging/`) — stay strictly inside `<AppDir>/data`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortablePaths {
    pub app_dir: PathBuf,
    pub concord_bin: PathBuf,
    pub data_dir: PathBuf,
    pub webview2_dir: PathBuf,
    pub recovery_dir: PathBuf,
    pub proxy_backup_file: PathBuf,
    pub concord_home: PathBuf,
    pub profiles_dir: PathBuf,
    pub staging_dir: PathBuf,
}

impl PortablePaths {
    /// Resolves the portable layout from the current executable's parent directory.
    pub fn resolve_from_exe() -> AppResult<Self> {
        let exe = std::env::current_exe().map_err(|err| {
            AppError::Portable(format!("无法获取当前可执行文件路径: {err}"))
        })?;
        let app_dir = exe.parent().ok_or_else(|| {
            AppError::Portable("无法解析当前可执行文件所在目录".to_string())
        })?;
        Ok(Self::from_root(app_dir))
    }

    /// Builds the portable layout from an explicit root directory (also used by tests).
    pub fn from_root(app_dir: impl AsRef<Path>) -> Self {
        let app_dir = app_dir.as_ref().to_path_buf();
        let bin_name = if cfg!(windows) {
            "concord.exe"
        } else {
            "concord"
        };
        let concord_bin = app_dir.join("bin").join(bin_name);
        let data_dir = app_dir.join("data");
        let webview2_dir = data_dir.join("webview2");
        let recovery_dir = data_dir.join("recovery");
        let proxy_backup_file = recovery_dir.join("proxy_backup.json");
        let concord_home = data_dir.join("concord-home");
        let profiles_dir = concord_home.join("profiles");
        let staging_dir = concord_home.join("staging");

        Self {
            app_dir,
            concord_bin,
            data_dir,
            webview2_dir,
            recovery_dir,
            proxy_backup_file,
            concord_home,
            profiles_dir,
            staging_dir,
        }
    }

    /// Creates all required portable directories and verifies write access.
    ///
    /// Never falls back silently to `%APPDATA%` when the portable directory is
    /// read-only (e.g. under `Program Files`); returns a clear error instead.
    pub fn ensure_writable_dirs(&self) -> AppResult<()> {
        for dir in [
            &self.data_dir,
            &self.webview2_dir,
            &self.recovery_dir,
            &self.concord_home,
            &self.profiles_dir,
            &self.staging_dir,
        ] {
            fs::create_dir_all(dir).map_err(|err| {
                AppError::Portable(format!(
                    "便携数据目录不可创建或无写入权限 ({}): {err}。请将 Tide07 移至可写目录运行。",
                    dir.display()
                ))
            })?;
        }

        let probe = self
            .data_dir
            .join(format!(".write-probe-{}", std::process::id()));
        fs::write(&probe, b"ok").map_err(|err| {
            AppError::Portable(format!(
                "便携数据目录只读或无写入权限 ({}): {err}。请勿将便携版放在 Program Files 等受保护目录。",
                self.data_dir.display()
            ))
        })?;
        let _ = fs::remove_file(&probe);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_portable_tree_with_profiles_and_staging_inside_concord_home() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().join("Tide07 中文 路径");
        let paths = PortablePaths::from_root(&root);

        paths.ensure_writable_dirs().expect("writable dirs");

        assert!(paths.data_dir.is_dir());
        assert!(paths.webview2_dir.is_dir());
        assert!(paths.recovery_dir.is_dir());
        assert!(paths.concord_home.is_dir());
        assert!(paths.profiles_dir.starts_with(&paths.concord_home));
        assert!(paths.staging_dir.starts_with(&paths.concord_home));
        assert_eq!(
            paths.proxy_backup_file,
            paths.recovery_dir.join("proxy_backup.json")
        );
    }
}
