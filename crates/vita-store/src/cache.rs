use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vita_env::VitaPaths;
use vita_plugins::RemoteVersion;

use crate::error::StoreError;

const DEFAULT_INDEX_TTL_SECS: u64 = 900;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedIndex {
    fetched_at_secs: u64,
    versions: Vec<RemoteVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CacheStatus {
    pub cache_dir: PathBuf,
    pub downloads_bytes: u64,
    pub index_bytes: u64,
    pub installs_bytes: u64,
    pub total_cache_bytes: u64,
    pub installed_versions: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CacheCleanReport {
    pub removed_bytes: u64,
    pub removed_files: usize,
}

pub fn downloads_cache_dir(paths: &VitaPaths) -> PathBuf {
    paths.cache_dir.join("downloads")
}

pub fn index_cache_dir(paths: &VitaPaths) -> PathBuf {
    paths.cache_dir.join("index")
}

pub fn read_cached_versions(
    paths: &VitaPaths,
    tool: &str,
    allow_stale: bool,
) -> Option<Vec<RemoteVersion>> {
    let path = index_cache_dir(paths).join(format!("{}.json", tool.to_ascii_lowercase()));
    let raw = fs::read_to_string(&path).ok()?;
    let cached: CachedIndex = serde_json::from_str(&raw).ok()?;

    if allow_stale {
        return Some(cached.versions);
    }

    let now = current_epoch_secs();
    if now.saturating_sub(cached.fetched_at_secs) <= DEFAULT_INDEX_TTL_SECS {
        Some(cached.versions)
    } else {
        None
    }
}

pub fn write_cached_versions(
    paths: &VitaPaths,
    tool: &str,
    versions: &[RemoteVersion],
) -> Result<(), StoreError> {
    let dir = index_cache_dir(paths);
    fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
        path: dir.clone(),
        source,
    })?;

    let payload = CachedIndex {
        fetched_at_secs: current_epoch_secs(),
        versions: versions.to_vec(),
    };
    let path = dir.join(format!("{}.json", tool.to_ascii_lowercase()));
    let rendered =
        serde_json::to_string(&payload).map_err(|err| StoreError::Archive(err.to_string()))?;
    fs::write(&path, rendered).map_err(|source| StoreError::Io { path, source })
}

pub fn cache_status(paths: &VitaPaths) -> CacheStatus {
    let downloads_bytes = directory_size(&downloads_cache_dir(paths));
    let index_bytes = directory_size(&index_cache_dir(paths));
    let installs_bytes = directory_size(&paths.installs_dir());
    let installed_versions = count_installed_versions(&paths.installs_dir());

    CacheStatus {
        cache_dir: paths.cache_dir.clone(),
        downloads_bytes,
        index_bytes,
        installs_bytes,
        total_cache_bytes: downloads_bytes + index_bytes,
        installed_versions,
    }
}

pub fn clean_cache(paths: &VitaPaths) -> Result<CacheCleanReport, StoreError> {
    let mut removed_bytes = 0u64;
    let mut removed_files = 0usize;

    for target in [downloads_cache_dir(paths), index_cache_dir(paths)] {
        if !target.exists() {
            continue;
        }
        removed_bytes += directory_size(&target);
        removed_files += count_files(&target);
        fs::remove_dir_all(&target).map_err(|source| StoreError::Io {
            path: target,
            source,
        })?;
    }

    Ok(CacheCleanReport {
        removed_bytes,
        removed_files,
    })
}

fn current_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn directory_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            total += directory_size(&path);
        } else if let Ok(meta) = entry.metadata() {
            total += meta.len();
        }
    }
    total
}

fn count_files(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            count += count_files(&path);
        } else {
            count += 1;
        }
    }
    count
}

fn count_installed_versions(installs_dir: &Path) -> usize {
    let Ok(tools) = fs::read_dir(installs_dir) else {
        return 0;
    };
    let mut count = 0usize;
    for tool in tools.filter_map(Result::ok) {
        if let Ok(versions) = fs::read_dir(tool.path()) {
            count += versions
                .filter_map(Result::ok)
                .filter(|v| v.path().is_dir())
                .count();
        }
    }
    count
}
