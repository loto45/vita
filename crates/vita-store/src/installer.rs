use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use serde::Serialize;
use vita_env::VitaPaths;
use vita_plugins::{ArtifactSpec, compare_version_strings};

use crate::archive::{compute_file_sha256, extract_artifact, verify_file_sha256};
use crate::cache::downloads_cache_dir;
use crate::error::StoreError;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(80);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressPhase {
    Downloading,
    Extracting,
    Done,
}

#[derive(Debug, Clone)]
pub struct ProgressEvent {
    pub label: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub phase: ProgressPhase,
}

pub type ProgressCallback<'a> = dyn Fn(&ProgressEvent) + Send + Sync + 'a;

#[derive(Debug, Clone)]
pub struct InstallPlanItem {
    pub tool: String,
    pub requested: String,
    pub resolved: String,
    pub artifact: ArtifactSpec,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallOutcome {
    pub tool: String,
    pub version: String,
    pub install_dir: PathBuf,
    pub sha256: String,
    pub from_cache: bool,
    pub already_installed: bool,
}

pub fn version_install_dir(paths: &VitaPaths, tool: &str, version: &str) -> PathBuf {
    paths
        .installs_dir()
        .join(tool.to_ascii_lowercase())
        .join(version)
}

pub fn is_version_installed(paths: &VitaPaths, tool: &str, version: &str) -> bool {
    version_install_dir(paths, tool, version).is_dir()
}

pub fn tool_bin_dirs_for(paths: &VitaPaths, tool: &str, version: &str) -> Vec<PathBuf> {
    let root = version_install_dir(paths, tool, version);
    if !root.is_dir() {
        return Vec::new();
    }
    vita_env::bin_dirs_for_install_root(&root)
}

pub fn list_installed(paths: &VitaPaths) -> BTreeMap<String, Vec<String>> {
    let mut installed = BTreeMap::new();
    let Ok(tools) = fs::read_dir(paths.installs_dir()) else {
        return installed;
    };

    for tool_entry in tools.filter_map(Result::ok) {
        let tool_path = tool_entry.path();
        if !tool_path.is_dir() {
            continue;
        }
        let Some(tool_name) = tool_path.file_name().and_then(|v| v.to_str()) else {
            continue;
        };
        let Ok(ver_entries) = fs::read_dir(&tool_path) else {
            continue;
        };
        let mut versions: Vec<String> = ver_entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| {
                let name = entry.file_name().to_str()?.to_string();
                (!name.starts_with('.')).then_some(name)
            })
            .collect();
        versions.sort_by(|a, b| compare_version_strings(a, b));
        if !versions.is_empty() {
            installed.insert(tool_name.to_string(), versions);
        }
    }

    installed
}

pub fn install_parallel(
    paths: &VitaPaths,
    client: &Client,
    items: &[InstallPlanItem],
    offline: bool,
) -> Result<Vec<InstallOutcome>, StoreError> {
    install_parallel_with_progress(paths, client, items, offline, None)
}

pub fn install_parallel_with_progress(
    paths: &VitaPaths,
    client: &Client,
    items: &[InstallPlanItem],
    offline: bool,
    progress: Option<&ProgressCallback<'_>>,
) -> Result<Vec<InstallOutcome>, StoreError> {
    if items.is_empty() {
        return Ok(Vec::new());
    }

    let results: Vec<Result<InstallOutcome, StoreError>> = std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .iter()
            .map(|item| {
                scope.spawn(move || {
                    install_single_with_progress(paths, client, item, offline, progress)
                })
            })
            .collect();

        handles
            .into_iter()
            .map(|handle| {
                handle.join().unwrap_or_else(|_| {
                    Err(StoreError::Archive("installer worker panicked".to_string()))
                })
            })
            .collect()
    });

    let mut outcomes = Vec::with_capacity(results.len());
    for res in results {
        outcomes.push(res?);
    }
    Ok(outcomes)
}

pub fn install_single(
    paths: &VitaPaths,
    client: &Client,
    item: &InstallPlanItem,
    offline: bool,
) -> Result<InstallOutcome, StoreError> {
    install_single_with_progress(paths, client, item, offline, None)
}

pub fn install_single_with_progress(
    paths: &VitaPaths,
    client: &Client,
    item: &InstallPlanItem,
    offline: bool,
    progress: Option<&ProgressCallback<'_>>,
) -> Result<InstallOutcome, StoreError> {
    let label = format!("{}@{}", item.tool, item.resolved);
    let final_dir = version_install_dir(paths, &item.tool, &item.resolved);
    if final_dir.is_dir() {
        emit_progress(progress, &label, 0, None, ProgressPhase::Done);
        return Ok(InstallOutcome {
            tool: item.tool.clone(),
            version: item.resolved.clone(),
            install_dir: final_dir,
            sha256: item.artifact.sha256.clone().unwrap_or_default(),
            from_cache: true,
            already_installed: true,
        });
    }

    let (cached_archive, from_cache) =
        prepare_cached_archive(paths, client, item, offline, &label, progress)?;

    emit_progress(progress, &label, 0, None, ProgressPhase::Extracting);

    let verified_sha256 = match &item.artifact.sha256 {
        Some(expected) => verify_file_sha256(&cached_archive, expected, &item.artifact.filename)?,
        None => compute_file_sha256(&cached_archive)?,
    };

    let tool_root = paths.installs_dir().join(item.tool.to_ascii_lowercase());
    fs::create_dir_all(&tool_root).map_err(|source| StoreError::Io {
        path: tool_root.clone(),
        source,
    })?;

    let staging = tempfile::Builder::new()
        .prefix(".vita-staging-")
        .tempdir_in(&tool_root)
        .map_err(|source| StoreError::Io {
            path: tool_root.clone(),
            source,
        })?;

    extract_artifact(
        &cached_archive,
        staging.path(),
        item.artifact.format,
        item.artifact.strip_components,
        item.artifact.binary_name.as_deref(),
    )?;

    if item.tool.eq_ignore_ascii_case("rust") {
        assemble_rust_sysroot(staging.path())?;
    }

    if !item.artifact.bin_paths.is_empty() {
        let meta = vita_env::InstallMetadata {
            bin_paths: item.artifact.bin_paths.clone(),
        };
        if let Ok(serialized) = serde_json::to_string(&meta) {
            let meta_path = staging.path().join(vita_env::INSTALL_META_FILE);
            let _ = fs::write(meta_path, serialized);
        }
    }

    let staged_path = staging.keep();
    if let Err(source) = fs::rename(&staged_path, &final_dir) {
        let _ = fs::remove_dir_all(&staged_path);
        if final_dir.is_dir() {
            emit_progress(progress, &label, 0, None, ProgressPhase::Done);
            return Ok(InstallOutcome {
                tool: item.tool.clone(),
                version: item.resolved.clone(),
                install_dir: final_dir,
                sha256: verified_sha256,
                from_cache,
                already_installed: true,
            });
        }
        return Err(StoreError::Io {
            path: final_dir,
            source,
        });
    }

    emit_progress(progress, &label, 0, None, ProgressPhase::Done);

    Ok(InstallOutcome {
        tool: item.tool.clone(),
        version: item.resolved.clone(),
        install_dir: final_dir,
        sha256: verified_sha256,
        from_cache,
        already_installed: false,
    })
}

fn prepare_cached_archive(
    paths: &VitaPaths,
    client: &Client,
    item: &InstallPlanItem,
    offline: bool,
    label: &str,
    progress: Option<&ProgressCallback<'_>>,
) -> Result<(PathBuf, bool), StoreError> {
    let cache_dir = downloads_cache_dir(paths);
    fs::create_dir_all(&cache_dir).map_err(|source| StoreError::Io {
        path: cache_dir.clone(),
        source,
    })?;

    let cached_archive = cache_dir.join(format!(
        "{}-{}-{}",
        item.tool, item.resolved, item.artifact.filename
    ));
    let mut from_cache = false;

    if cached_archive.is_file() {
        if let Some(expected) = &item.artifact.sha256 {
            if verify_file_sha256(&cached_archive, expected, &item.artifact.filename).is_ok() {
                from_cache = true;
            } else {
                let _ = fs::remove_file(&cached_archive);
            }
        } else {
            from_cache = true;
        }
    }

    if !from_cache {
        if offline {
            return Err(StoreError::OfflineUnavailable(label.to_string()));
        }
        download_to_path(client, &item.artifact.url, &cached_archive, label, progress)?;
    }

    Ok((cached_archive, from_cache))
}

pub fn uninstall_version(
    paths: &VitaPaths,
    tool: &str,
    version: &str,
) -> Result<PathBuf, StoreError> {
    let target = version_install_dir(paths, tool, version);
    if !target.is_dir() {
        return Err(StoreError::NotInstalled {
            tool: tool.to_string(),
            version: version.to_string(),
        });
    }
    fs::remove_dir_all(&target).map_err(|source| StoreError::Io {
        path: target.clone(),
        source,
    })?;
    Ok(target)
}

fn download_to_path(
    client: &Client,
    url: &str,
    dest: &Path,
    label: &str,
    progress: Option<&ProgressCallback<'_>>,
) -> Result<(), StoreError> {
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|source| StoreError::Io {
        path: parent.to_path_buf(),
        source,
    })?;

    let mut response = client.get(url).send()?.error_for_status()?;
    let total = response.content_length();
    emit_progress(progress, label, 0, total, ProgressPhase::Downloading);

    if progress.is_none() {
        io::copy(&mut response, &mut temp).map_err(|source| StoreError::Io {
            path: dest.to_path_buf(),
            source,
        })?;
    } else {
        let mut buffer = [0u8; 16_384];
        let mut downloaded = 0u64;
        let mut last_tick = Instant::now();
        loop {
            let count = response
                .read(&mut buffer)
                .map_err(|source| StoreError::Io {
                    path: dest.to_path_buf(),
                    source,
                })?;
            if count == 0 {
                break;
            }
            temp.write_all(&buffer[..count])
                .map_err(|source| StoreError::Io {
                    path: dest.to_path_buf(),
                    source,
                })?;
            downloaded += count as u64;
            if last_tick.elapsed() >= PROGRESS_INTERVAL {
                emit_progress(
                    progress,
                    label,
                    downloaded,
                    total,
                    ProgressPhase::Downloading,
                );
                last_tick = Instant::now();
            }
        }
        emit_progress(
            progress,
            label,
            downloaded,
            total,
            ProgressPhase::Downloading,
        );
    }

    temp.persist(dest).map_err(|err| StoreError::Io {
        path: dest.to_path_buf(),
        source: err.error,
    })?;

    Ok(())
}

fn assemble_rust_sysroot(root: &Path) -> Result<(), StoreError> {
    let rustc_dir = root.join("rustc");
    if !rustc_dir.is_dir() {
        return Ok(());
    }

    let entries = fs::read_dir(root).map_err(|source| StoreError::Io {
        path: root.to_path_buf(),
        source,
    })?;

    for entry in entries.filter_map(Result::ok) {
        let component_dir = entry.path();
        if !component_dir.is_dir() {
            continue;
        }
        let Some(name) = component_dir.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        let is_component = name.starts_with("rust-std-")
            || matches!(name, "cargo" | "clippy-preview" | "rustfmt-preview");
        if !is_component {
            continue;
        }

        for subdir in ["lib", "bin"] {
            let src = component_dir.join(subdir);
            if src.is_dir() {
                merge_directory_contents(&src, &rustc_dir.join(subdir))?;
            }
        }
    }

    Ok(())
}

fn merge_directory_contents(src: &Path, dst: &Path) -> Result<(), StoreError> {
    fs::create_dir_all(dst).map_err(|source| StoreError::Io {
        path: dst.to_path_buf(),
        source,
    })?;

    let entries = fs::read_dir(src).map_err(|source| StoreError::Io {
        path: src.to_path_buf(),
        source,
    })?;

    for entry in entries.filter_map(Result::ok) {
        let src_path = entry.path();
        let Some(file_name) = src_path.file_name() else {
            continue;
        };
        if file_name == "manifest.in" {
            continue;
        }
        let dst_path = dst.join(file_name);
        if src_path.is_dir() {
            merge_directory_contents(&src_path, &dst_path)?;
        } else if !dst_path.exists() {
            fs::copy(&src_path, &dst_path).map_err(|source| StoreError::Io {
                path: dst_path,
                source,
            })?;
        }
    }

    Ok(())
}

fn emit_progress(
    progress: Option<&ProgressCallback<'_>>,
    label: &str,
    downloaded: u64,
    total: Option<u64>,
    phase: ProgressPhase,
) {
    if let Some(callback) = progress {
        callback(&ProgressEvent {
            label: label.to_string(),
            downloaded,
            total,
            phase,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use tempfile::tempdir;
    use vita_plugins::ArchiveFormat;

    use super::*;

    fn test_paths(root: &Path) -> VitaPaths {
        let root_str = root.to_string_lossy().to_string();
        let map = HashMap::from([
            ("HOME", root_str.as_str()),
            ("VITA_HOME", root_str.as_str()),
            ("VITA_INSTALL_DIR", root_str.as_str()),
        ]);
        VitaPaths::from_lookup(|k| map.get(k).map(|v| (*v).to_string())).expect("paths")
    }

    #[test]
    fn installs_from_local_cache_in_offline_mode_and_uninstalls() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        paths.ensure_directories().expect("dirs");

        let cache_dir = downloads_cache_dir(&paths);
        fs::create_dir_all(&cache_dir).expect("mkdir cache");
        let cached = cache_dir.join("demo-1.0.0-demo-bin");
        fs::write(&cached, b"#!/bin/sh\necho demo\n").expect("write cached");
        let expected_sha = compute_file_sha256(&cached).expect("sha256");

        let item = InstallPlanItem {
            tool: "demo".to_string(),
            requested: "1.0.0".to_string(),
            resolved: "1.0.0".to_string(),
            artifact: ArtifactSpec {
                url: "https://example.invalid/demo-bin".to_string(),
                filename: "demo-bin".to_string(),
                sha256: Some(expected_sha.clone()),
                format: ArchiveFormat::RawBinary,
                strip_components: 0,
                bin_paths: vec!["bin".to_string()],
                binary_name: Some("demo".to_string()),
            },
        };

        let client = Client::new();
        let outcome = install_single(&paths, &client, &item, true).expect("offline install");
        assert!(outcome.from_cache);
        assert!(!outcome.already_installed);
        assert_eq!(outcome.sha256, expected_sha);
        assert!(is_version_installed(&paths, "demo", "1.0.0"));

        let listed = list_installed(&paths);
        assert_eq!(listed.get("demo"), Some(&vec!["1.0.0".to_string()]));

        uninstall_version(&paths, "demo", "1.0.0").expect("uninstall");
        assert!(!is_version_installed(&paths, "demo", "1.0.0"));
    }

    #[test]
    fn assembles_standalone_rust_sysroot_components() {
        let temp = tempdir().expect("tempdir");
        let root = temp.path();

        fs::create_dir_all(root.join("rustc/bin")).expect("mkdir rustc");
        fs::write(root.join("rustc/bin/rustc"), b"rustc").expect("write rustc");

        let std_lib =
            root.join("rust-std-x86_64-pc-windows-msvc/lib/rustlib/x86_64-pc-windows-msvc/lib");
        fs::create_dir_all(&std_lib).expect("mkdir std");
        fs::write(std_lib.join("libstd.rlib"), b"std").expect("write std");
        fs::write(
            root.join("rust-std-x86_64-pc-windows-msvc/lib/manifest.in"),
            b"meta",
        )
        .expect("write manifest");

        fs::create_dir_all(root.join("cargo/bin")).expect("mkdir cargo");
        fs::write(root.join("cargo/bin/cargo"), b"cargo").expect("write cargo");

        assemble_rust_sysroot(root).expect("assemble sysroot");

        assert!(
            root.join("rustc/lib/rustlib/x86_64-pc-windows-msvc/lib/libstd.rlib")
                .is_file()
        );
        assert!(root.join("rustc/bin/cargo").is_file());
        assert!(!root.join("rustc/lib/manifest.in").exists());
    }
}
