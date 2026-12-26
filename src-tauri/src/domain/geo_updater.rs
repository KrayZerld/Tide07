mod format;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};

use crate::domain::portable::PortablePaths;
use crate::domain::subscription::write_bytes_atomic;
use crate::shell::error::{AppError, AppResult};

const MMDB_DOWNLOAD_URL: &str =
    "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/country.mmdb";
const GEOSITE_DOWNLOAD_URL: &str =
    "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geosite.dat";

const MAX_GEO_FILE_BYTES: usize = 32 * 1024 * 1024;
const MIN_MMDB_BYTES: usize = 256 * 1024;
const MIN_GEOSITE_BYTES: usize = 128 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(45);

/// MaxMind DB metadata separator marker (`\xAB\xCD\xEFMaxMind.com`).
const MMDB_METADATA_MARKER: &[u8] = b"\xab\xcd\xefMaxMind.com";

static GEO_UPDATE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct UpdateInFlightGuard;
impl Drop for UpdateInFlightGuard {
    fn drop(&mut self) {
        GEO_UPDATE_IN_FLIGHT.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeoAssetInfo {
    pub exists: bool,
    pub size_bytes: u64,
    pub updated_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeoAssetsStatus {
    pub mmdb: GeoAssetInfo,
    pub geosite: GeoAssetInfo,
    pub pending_restart: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeoUpdateResult {
    pub applied_immediately: bool,
    pub pending_restart: bool,
    pub used_proxy: bool,
    pub message: String,
    pub status: GeoAssetsStatus,
}

const NAMES: [&str; 2] = ["Country.mmdb", "GeoSite.dat"];

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Stamp {
    len: usize,
    sha256: [u8; 32],
}
impl Stamp {
    fn of(data: &[u8]) -> Self {
        Self {
            len: data.len(),
            sha256: Sha256::digest(data).into(),
        }
    }
    fn read(&self, path: &Path) -> AppResult<Vec<u8>> {
        if self.len > MAX_GEO_FILE_BYTES || fs::metadata(path)?.len() != self.len as u64 {
            return Err(AppError::InvalidInput("Geo 事务文件长度不符".into()));
        }
        let bytes = fs::read(path)?;
        if Self::of(&bytes) != *self {
            return Err(AppError::InvalidInput("Geo 事务文件摘要不符".into()));
        }
        Ok(bytes)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GeoTransaction {
    version: u32,
    // Until Concord confirms the new pair, a crash must undo both writes.
    deferred: bool,
    staged: [Stamp; 2],
    original: [Option<Stamp>; 2],
}

pub(super) struct Download {
    bytes: [Vec<u8>; 2],
    _guard: UpdateInFlightGuard,
}

fn staging_dir(paths: &PortablePaths) -> PathBuf {
    paths.concord_home.join(".geo-staging")
}

fn backup_dir(paths: &PortablePaths) -> PathBuf {
    paths.concord_home.join(".geo-backup")
}

fn pending_manifest_path(paths: &PortablePaths) -> PathBuf {
    paths.concord_home.join(".geo-pending.json")
}

fn inspect_file(path: &Path) -> GeoAssetInfo {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => {
            let updated_at_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64);
            GeoAssetInfo {
                exists: true,
                size_bytes: meta.len(),
                updated_at_ms,
            }
        }
        _ => GeoAssetInfo {
            exists: false,
            size_bytes: 0,
            updated_at_ms: None,
        },
    }
}

pub fn get_geo_assets_status(paths: &PortablePaths) -> GeoAssetsStatus {
    GeoAssetsStatus {
        mmdb: inspect_file(&paths.concord_mmdb),
        geosite: inspect_file(&paths.concord_geosite),
        pending_restart: pending_manifest_path(paths).is_file(),
    }
}

pub fn validate_mmdb_bytes(bytes: &[u8]) -> AppResult<()> {
    if bytes.len() < MIN_MMDB_BYTES {
        return Err(AppError::InvalidInput(format!(
            "Country.mmdb 体积异常过小（{} 字节）",
            bytes.len()
        )));
    }
    if bytes.len() > MAX_GEO_FILE_BYTES {
        return Err(AppError::InvalidInput(
            "Country.mmdb 超过体积上限".to_string(),
        ));
    }
    if format::mmdb(bytes).is_none() {
        return Err(AppError::InvalidInput(
            "Country.mmdb 元数据或索引结构无效".into(),
        ));
    }
    Ok(())
}

pub fn validate_geosite_bytes(bytes: &[u8]) -> AppResult<()> {
    if bytes.len() < MIN_GEOSITE_BYTES {
        return Err(AppError::InvalidInput(format!(
            "GeoSite.dat 体积异常过小（{} 字节）",
            bytes.len()
        )));
    }
    if bytes.len() > MAX_GEO_FILE_BYTES {
        return Err(AppError::InvalidInput(
            "GeoSite.dat 超过体积上限".to_string(),
        ));
    }
    if format::geosite(bytes).is_none() {
        return Err(AppError::InvalidInput(
            "GeoSite.dat 分类或域名结构无效".into(),
        ));
    }
    Ok(())
}

fn is_allowed_geo_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    lower == "github.com"
        || lower.ends_with(".github.com")
        || lower == "githubusercontent.com"
        || lower.ends_with(".githubusercontent.com")
}

fn build_geo_client(proxy_port: Option<u16>) -> AppResult<reqwest::Client> {
    let redirect = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Geo 下载重定向次数过多");
        }
        if attempt.url().scheme() != "https" {
            return attempt.error("安全策略拦截：Geo 资源仅允许 HTTPS 下载");
        }
        let host_ok = attempt.url().host_str().is_some_and(is_allowed_geo_host);
        if !host_ok {
            return attempt.error("安全策略拦截：重定向至非白名单域名");
        }
        attempt.follow()
    });

    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(redirect)
        .timeout(DOWNLOAD_TIMEOUT)
        .user_agent(concat!("Tide07/", env!("CARGO_PKG_VERSION")));
    if let Some(port) = proxy_port {
        let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}"))
            .map_err(|err| AppError::Internal(format!("构造 Geo 代理客户端失败: {err}")))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|err| AppError::Internal(format!("初始化 Geo HTTP 客户端失败: {err}")))
}

async fn download_geo_asset(
    client: &reqwest::Client,
    url: &str,
    label: &str,
) -> AppResult<Vec<u8>> {
    let resp = client.get(url).send().await.map_err(|err| {
        let sanitized = err.without_url();
        AppError::Portable(format!("下载 {label} 失败: {sanitized}"))
    })?;
    if !resp.status().is_success() {
        return Err(AppError::Portable(format!(
            "下载 {label} 返回异常状态码: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| {
            let sanitized = err.without_url();
            AppError::Portable(format!("读取 {label} 响应流失败: {sanitized}"))
        })?;
        if out.len().saturating_add(chunk.len()) > MAX_GEO_FILE_BYTES {
            return Err(AppError::InvalidInput(format!(
                "{label} 超过最大允许体积（{} MiB）",
                MAX_GEO_FILE_BYTES / (1024 * 1024)
            )));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn is_sharing_or_lock_error(err: &AppError) -> bool {
    if let AppError::Io(io_err) = err {
        if io_err.kind() == std::io::ErrorKind::PermissionDenied {
            return true;
        }
        #[cfg(windows)]
        {
            if let Some(code) = io_err.raw_os_error() {
                // ERROR_ACCESS_DENIED (5), ERROR_SHARING_VIOLATION (32), ERROR_LOCK_VIOLATION (33)
                return matches!(code, 5 | 32 | 33);
            }
        }
    }
    false
}

fn write_atomic_with_retry(target: &Path, bytes: &[u8]) -> AppResult<()> {
    let mut last_err = None;
    for attempt in 0..3 {
        match write_bytes_atomic(target, bytes) {
            Ok(()) => return Ok(()),
            Err(err) => {
                let retryable = is_sharing_or_lock_error(&err);
                last_err = Some(err);
                if !retryable || attempt == 2 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        }
    }
    Err(last_err.unwrap_or_else(|| AppError::Internal("写入资源文件失败".to_string())))
}

fn read_existing_file_strict(path: &Path) -> AppResult<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(AppError::Io(err)),
    }
}

pub(super) async fn download_geo_assets(active_mixed_port: Option<u16>) -> AppResult<Download> {
    if GEO_UPDATE_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(AppError::Conflict(
            "离线路由资源正在更新中，请稍候".to_string(),
        ));
    }
    let _guard = UpdateInFlightGuard;

    let client = build_geo_client(active_mixed_port)?;

    let (mmdb_bytes, geosite_bytes) = tokio::try_join!(
        download_geo_asset(&client, MMDB_DOWNLOAD_URL, "Country.mmdb"),
        download_geo_asset(&client, GEOSITE_DOWNLOAD_URL, "GeoSite.dat"),
    )?;

    validate_mmdb_bytes(&mmdb_bytes)?;
    validate_geosite_bytes(&geosite_bytes)?;

    Ok(Download {
        bytes: [mmdb_bytes, geosite_bytes],
        _guard,
    })
}

fn targets(paths: &PortablePaths) -> [&Path; 2] {
    [&paths.concord_mmdb, &paths.concord_geosite]
}

impl GeoTransaction {
    pub(super) fn prepare(paths: &PortablePaths, download: &Download) -> AppResult<Self> {
        if pending_manifest_path(paths).try_exists()? {
            return Err(AppError::Conflict("已有待恢复的 Geo 更新，请先重启".into()));
        }
        for (name, data) in NAMES.iter().zip(&download.bytes) {
            write_bytes_atomic(&staging_dir(paths).join(name), data)?;
        }
        let mut original = [None, None];
        for (i, path) in targets(paths).iter().enumerate() {
            if let Some(bytes) = read_existing_file_strict(path)? {
                if bytes.len() > MAX_GEO_FILE_BYTES {
                    return Err(AppError::InvalidInput(
                        "旧 Geo 资源过大，无法安全备份".into(),
                    ));
                }
                write_bytes_atomic(&backup_dir(paths).join(NAMES[i]), &bytes)?;
                original[i] = Some(Stamp::of(&bytes));
            }
        }
        let tx = Self {
            version: 2,
            deferred: false,
            staged: download.bytes.each_ref().map(|b| Stamp::of(b)),
            original,
        };
        tx.persist(paths)?;
        Ok(tx)
    }

    fn persist(&self, paths: &PortablePaths) -> AppResult<()> {
        write_bytes_atomic(&pending_manifest_path(paths), &serde_json::to_vec(self)?)
    }

    fn install(paths: &PortablePaths, bytes: &[Vec<u8>; 2]) -> AppResult<()> {
        for (path, data) in targets(paths).iter().zip(bytes) {
            write_atomic_with_retry(path, data)?;
        }
        Ok(())
    }

    pub(super) fn replace(
        &mut self,
        paths: &PortablePaths,
        download: &Download,
    ) -> AppResult<bool> {
        if let Err(err) = Self::install(paths, &download.bytes) {
            self.restore(paths).map_err(|rb| {
                AppError::Internal(format!(
                    "Geo 替换失败 ({err})，回滚失败 ({rb})，已保留恢复记录"
                ))
            })?;
            if is_sharing_or_lock_error(&err) {
                self.deferred = true;
                self.persist(paths)?;
                return Ok(false);
            }
            self.finish(paths)?;
            return Err(err);
        }
        Ok(true)
    }

    pub(super) async fn confirm<F: std::future::Future<Output = AppResult<()>>>(
        &self,
        paths: &PortablePaths,
        mut reload: impl FnMut() -> F,
    ) -> AppResult<()> {
        if let Err(err) = reload().await {
            let recovery = async {
                self.restore(paths)?;
                reload().await?;
                self.finish(paths)
            }
            .await;
            if let Err(rb) = recovery {
                return Err(AppError::Internal(format!(
                    "Geo 热重载失败 ({err})，恢复旧资源或配置失败 ({rb})，已保留事务记录"
                )));
            }
            return Err(AppError::Portable(format!(
                "Geo 热重载失败，已恢复旧资源和配置: {err}"
            )));
        }
        self.finish(paths)
    }

    fn restore(&self, paths: &PortablePaths) -> AppResult<()> {
        // Verify both backups before modifying either target. None means the file
        // did not exist, even if an older transaction left a stale backup behind.
        let mut old = [None, None];
        for (i, stamp) in self.original.iter().enumerate() {
            if let Some(stamp) = stamp {
                old[i] = Some(stamp.read(&backup_dir(paths).join(NAMES[i]))?);
            }
        }
        for (i, path) in targets(paths).iter().enumerate() {
            let current = read_existing_file_strict(path)?;
            if current == old[i] {
                continue;
            }
            if let Some(bytes) = &old[i] {
                write_atomic_with_retry(path, bytes)?;
            } else if current.as_deref().map(Stamp::of).as_ref() == Some(&self.staged[i]) {
                fs::remove_file(path)?;
            } else {
                return Err(AppError::Conflict(
                    "Geo 文件已被外部修改，保留事务记录".into(),
                ));
            }
        }
        Ok(())
    }

    fn finish(&self, paths: &PortablePaths) -> AppResult<()> {
        fs::remove_file(pending_manifest_path(paths))?;
        for dir in [staging_dir(paths), backup_dir(paths)] {
            for name in NAMES {
                let _ = fs::remove_file(dir.join(name));
            }
            let _ = fs::remove_dir(dir);
        }
        Ok(())
    }
}

pub(super) fn ensure_consistent(paths: &PortablePaths) -> AppResult<()> {
    if load_transaction(paths)?.is_some_and(|tx| !tx.deferred) {
        return Err(AppError::Conflict("Geo 事务未完成，请重启后恢复".into()));
    }
    Ok(())
}

fn load_transaction(paths: &PortablePaths) -> AppResult<Option<GeoTransaction>> {
    let path = pending_manifest_path(paths);
    if !path.try_exists()? {
        return Ok(None);
    }
    if fs::metadata(&path)?.len() > 16384 {
        return Err(AppError::InvalidInput("Geo 事务清单过大".into()));
    }
    let tx: GeoTransaction = serde_json::from_slice(&fs::read(path)?)?;
    if tx.version != 2 {
        return Err(AppError::InvalidInput("未知 Geo 事务版本".into()));
    }
    Ok(Some(tx))
}

pub fn apply_pending_geo_update(paths: &PortablePaths) -> AppResult<bool> {
    let Some(tx) = load_transaction(paths)? else {
        return Ok(false);
    };
    let staged = (|| -> AppResult<_> {
        let stage = staging_dir(paths);
        let mmdb = tx.staged[0].read(&stage.join(NAMES[0]))?;
        let geosite = tx.staged[1].read(&stage.join(NAMES[1]))?;
        validate_mmdb_bytes(&mmdb)?;
        validate_geosite_bytes(&geosite)?;
        Ok([mmdb, geosite])
    })();
    // Undo a partial swap first, including an interrupted previous cold retry.
    tx.restore(paths)?;
    let bytes = match staged {
        Ok(bytes) => bytes,
        Err(err) => {
            tx.finish(paths)?;
            return Err(err);
        }
    };
    if tx.deferred {
        if let Err(err) = GeoTransaction::install(paths, &bytes) {
            tx.restore(paths)?;
            if is_sharing_or_lock_error(&err) {
                return Ok(false);
            }
            return Err(err);
        }
    }
    tx.finish(paths)?;
    Ok(tx.deferred)
}

#[cfg(test)]
mod tests;
