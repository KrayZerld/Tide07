use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// Cross-platform alias for application storage layout (`PortablePaths` on Windows,
/// `from_data_dir(noBackupFilesDir)` on Android).
pub type AppPaths = PortablePaths;

/// Portable directory layout rooted beside the Tide07 executable (`<AppDir>`).
///
/// All runtime artifacts — host config, WebView2 user data, proxy recovery
/// snapshots, and Concord's home directory (including `profiles/` and
/// `staging/`) — stay strictly inside `<AppDir>/data`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortablePaths {
    pub app_dir: PathBuf,
    pub concord_bin: PathBuf,
    pub mmdb_seed: PathBuf,
    pub geosite_seed: PathBuf,
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub log_file: PathBuf,
    pub profiles_index_file: PathBuf,
    pub webview2_dir: PathBuf,
    pub recovery_dir: PathBuf,
    pub proxy_backup_file: PathBuf,
    pub concord_home: PathBuf,
    pub concord_mmdb: PathBuf,
    pub concord_geosite: PathBuf,
    pub concord_ruleset: PathBuf,
    pub profiles_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub active_effective_file: PathBuf,
    pub candidate_effective_file: PathBuf,
}

impl PortablePaths {
    /// Resolves the portable layout from the current executable's parent directory.
    pub fn resolve_from_exe() -> AppResult<Self> {
        let exe = std::env::current_exe()
            .map_err(|err| AppError::Portable(format!("无法获取当前可执行文件路径: {err}")))?;
        let app_dir = exe
            .parent()
            .ok_or_else(|| AppError::Portable("无法解析当前可执行文件所在目录".to_string()))?;
        Ok(Self::from_root(app_dir))
    }

    /// Builds the storage layout rooted at an explicit `data_dir` (used on Android
    /// `context.noBackupFilesDir/data`, where no sibling `exe` directory exists).
    pub fn from_data_dir(data_dir: impl AsRef<Path>) -> Self {
        let data_dir = data_dir.as_ref().to_path_buf();
        let app_dir = data_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| data_dir.clone());
        let bin_dir = app_dir.join("bin");
        let concord_bin = bin_dir.join("concord");
        let mmdb_seed = bin_dir.join("Country.mmdb");
        let geosite_seed = bin_dir.join("GeoSite.dat");
        let logs_dir = data_dir.join("logs");
        let log_file = logs_dir.join("tide07.log");
        let profiles_index_file = data_dir.join("profiles.json");
        let webview2_dir = data_dir.join("webview2");
        let recovery_dir = data_dir.join("recovery");
        let proxy_backup_file = recovery_dir.join("proxy_backup.json");
        let concord_home = data_dir.join("concord-home");
        let concord_mmdb = concord_home.join("Country.mmdb");
        let concord_geosite = concord_home.join("GeoSite.dat");
        let concord_ruleset = concord_home.join("ruleset.yaml");
        let profiles_dir = concord_home.join("profiles");
        let staging_dir = concord_home.join("staging");
        let active_effective_file = staging_dir.join("active.yaml");
        let candidate_effective_file = staging_dir.join("candidate.yaml");

        Self {
            app_dir,
            concord_bin,
            mmdb_seed,
            geosite_seed,
            data_dir,
            logs_dir,
            log_file,
            profiles_index_file,
            webview2_dir,
            recovery_dir,
            proxy_backup_file,
            concord_home,
            concord_mmdb,
            concord_geosite,
            concord_ruleset,
            profiles_dir,
            staging_dir,
            active_effective_file,
            candidate_effective_file,
        }
    }

    /// Builds the portable layout from an explicit root directory (also used by tests).
    pub fn from_root(app_dir: impl AsRef<Path>) -> Self {
        let app_dir = app_dir.as_ref().to_path_buf();
        let bin_name = if cfg!(windows) {
            "concord.exe"
        } else {
            "concord"
        };
        let bin_dir = app_dir.join("bin");
        let concord_bin = bin_dir.join(bin_name);
        let mmdb_seed = bin_dir.join("Country.mmdb");
        let geosite_seed = bin_dir.join("GeoSite.dat");
        let data_dir = app_dir.join("data");
        let logs_dir = data_dir.join("logs");
        let log_file = logs_dir.join("tide07.log");
        let profiles_index_file = data_dir.join("profiles.json");
        let webview2_dir = data_dir.join("webview2");
        let recovery_dir = data_dir.join("recovery");
        let proxy_backup_file = recovery_dir.join("proxy_backup.json");
        let concord_home = data_dir.join("concord-home");
        let concord_mmdb = concord_home.join("Country.mmdb");
        let concord_geosite = concord_home.join("GeoSite.dat");
        let concord_ruleset = concord_home.join("ruleset.yaml");
        let profiles_dir = concord_home.join("profiles");
        let staging_dir = concord_home.join("staging");
        let active_effective_file = staging_dir.join("active.yaml");
        let candidate_effective_file = staging_dir.join("candidate.yaml");

        Self {
            app_dir,
            concord_bin,
            mmdb_seed,
            geosite_seed,
            data_dir,
            logs_dir,
            log_file,
            profiles_index_file,
            webview2_dir,
            recovery_dir,
            proxy_backup_file,
            concord_home,
            concord_mmdb,
            concord_geosite,
            concord_ruleset,
            profiles_dir,
            staging_dir,
            active_effective_file,
            candidate_effective_file,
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

    /// Seeds `<AppDir>/data/concord-home/{Country.mmdb,GeoSite.dat}` from `<AppDir>/bin/`
    /// when missing or zero-length so offline/firewalled cold starts never stall.
    pub fn seed_geo_assets(&self) -> AppResult<usize> {
        let mut seeded = 0usize;
        for (seed, target, label) in [
            (&self.mmdb_seed, &self.concord_mmdb, "Country.mmdb"),
            (&self.geosite_seed, &self.concord_geosite, "GeoSite.dat"),
        ] {
            if is_non_empty_file(target) || !is_non_empty_file(seed) {
                continue;
            }
            let tmp = target.with_extension(format!("tmp-{}", std::process::id()));
            fs::copy(seed, &tmp).map_err(|err| {
                let _ = fs::remove_file(&tmp);
                AppError::Portable(format!("拷贝离线 {label} 失败: {err}"))
            })?;
            if target.exists() {
                let _ = fs::remove_file(target);
            }
            if let Err(err) = fs::rename(&tmp, target) {
                let _ = fs::remove_file(&tmp);
                return Err(AppError::Portable(format!("写入离线 {label} 失败: {err}")));
            }
            seeded += 1;
        }
        Ok(seeded)
    }

    pub fn has_valid_mmdb(&self) -> bool {
        is_non_empty_file(&self.concord_mmdb)
    }

    pub fn has_valid_geosite(&self) -> bool {
        is_non_empty_file(&self.concord_geosite)
    }
}

fn is_non_empty_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occupied_logs_path_does_not_block_startup() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = PortablePaths::from_root(tmp.path());
        fs::create_dir_all(&paths.data_dir).unwrap();
        fs::write(&paths.logs_dir, b"occupied").unwrap();
        paths.ensure_writable_dirs().unwrap();
        assert!(crate::file_log::RotatingFileWriter::open(&paths.log_file, 1024, 3).is_err());
        assert_eq!(fs::read(&paths.logs_dir).unwrap(), b"occupied");
    }

    #[test]
    fn builds_portable_tree_with_profiles_and_staging_inside_concord_home() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().join("Tide07 中文 路径");
        let paths = PortablePaths::from_root(&root);

        paths.ensure_writable_dirs().expect("writable dirs");

        assert!(paths.data_dir.is_dir());
        assert!(!paths.logs_dir.exists());
        assert_eq!(paths.log_file, paths.logs_dir.join("tide07.log"));
        assert!(paths.webview2_dir.is_dir());
        assert!(paths.recovery_dir.is_dir());
        assert!(paths.concord_home.is_dir());
        assert!(paths.profiles_dir.starts_with(&paths.concord_home));
        assert!(paths.staging_dir.starts_with(&paths.concord_home));
        assert_eq!(
            paths.proxy_backup_file,
            paths.recovery_dir.join("proxy_backup.json")
        );

        fs::create_dir_all(paths.mmdb_seed.parent().unwrap()).unwrap();
        fs::write(&paths.mmdb_seed, b"mmdb-seed").unwrap();
        fs::write(&paths.geosite_seed, b"geosite-seed").unwrap();
        assert_eq!(paths.seed_geo_assets().unwrap(), 2);
        assert_eq!(fs::read(&paths.concord_mmdb).unwrap(), b"mmdb-seed");
        assert_eq!(fs::read(&paths.concord_geosite).unwrap(), b"geosite-seed");
        // Idempotent: second call is a no-op once targets exist and are non-empty.
        assert_eq!(paths.seed_geo_assets().unwrap(), 0);
        // Zero-length corrupted target is repaired automatically from seed.
        fs::write(&paths.concord_geosite, b"").unwrap();
        assert_eq!(paths.seed_geo_assets().unwrap(), 1);
        assert_eq!(fs::read(&paths.concord_geosite).unwrap(), b"geosite-seed");
    }
}
