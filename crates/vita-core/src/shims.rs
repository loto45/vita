use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use vita_env::{SHIM_BINARY_NAME, VitaPaths, discover_installed_executables};

use crate::error::CoreError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShimReport {
    pub shims_dir: PathBuf,
    pub created: Vec<String>,
    pub removed: Vec<String>,
    pub total: usize,
}

pub fn locate_shim_binary(paths: &VitaPaths) -> Option<PathBuf> {
    let installed = paths.shim_binary();
    if installed.is_file() {
        return Some(installed);
    }

    env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|parent| parent.join(SHIM_BINARY_NAME)))
        .filter(|candidate| candidate.is_file())
}

pub fn rebuild_shims(paths: &VitaPaths) -> Result<ShimReport, CoreError> {
    let shim_binary = locate_shim_binary(paths)
        .ok_or_else(|| CoreError::MissingShimBinary(paths.shim_binary()))?;

    let shims_dir = paths.shims_dir();
    fs::create_dir_all(&shims_dir).map_err(|source| CoreError::Io {
        path: shims_dir.clone(),
        source,
    })?;

    let desired = discover_installed_executables(paths);
    let existing = list_existing_shims(&shims_dir)?;

    let mut removed = Vec::new();
    for stale in existing.difference(&desired) {
        let target = shims_dir.join(stale);
        fs::remove_file(&target).map_err(|source| CoreError::Io {
            path: target,
            source,
        })?;
        removed.push(stale.clone());
    }

    let mut created = Vec::new();
    for binary in &desired {
        let link_path = shims_dir.join(binary);
        if needs_shim_refresh(&link_path, &shim_binary) {
            if link_path.exists() || link_path.symlink_metadata().is_ok() {
                fs::remove_file(&link_path).map_err(|source| CoreError::Io {
                    path: link_path.clone(),
                    source,
                })?;
            }
            install_shim_entry(&shim_binary, &link_path)?;
            created.push(binary.clone());
        }
    }

    Ok(ShimReport {
        shims_dir,
        created,
        removed,
        total: desired.len(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShimHealthSummary {
    pub total_desired: usize,
    pub stale: usize,
    pub outdated: usize,
}

pub fn inspect_shims_health(paths: &VitaPaths) -> ShimHealthSummary {
    let desired = discover_installed_executables(paths);
    let shims_dir = paths.shims_dir();
    let existing = list_existing_shims(&shims_dir).unwrap_or_default();
    let stale = existing.difference(&desired).count();

    let outdated = locate_shim_binary(paths).map_or(0, |shim_binary| {
        desired
            .iter()
            .filter(|binary| needs_shim_refresh(&shims_dir.join(binary), &shim_binary))
            .count()
    });

    ShimHealthSummary {
        total_desired: desired.len(),
        stale,
        outdated,
    }
}

fn list_existing_shims(shims_dir: &Path) -> Result<BTreeSet<String>, CoreError> {
    let mut names = BTreeSet::new();
    let entries = fs::read_dir(shims_dir).map_err(|source| CoreError::Io {
        path: shims_dir.to_path_buf(),
        source,
    })?;
    for entry in entries.filter_map(Result::ok) {
        if let Some(name) = entry.file_name().to_str() {
            names.insert(name.to_string());
        }
    }
    Ok(names)
}

fn needs_shim_refresh(link_path: &Path, shim_binary: &Path) -> bool {
    #[cfg(unix)]
    {
        fs::read_link(link_path).ok().as_deref() != Some(shim_binary)
    }

    #[cfg(not(unix))]
    {
        !files_identical(link_path, shim_binary)
    }
}

#[cfg(not(unix))]
fn files_identical(left: &Path, right: &Path) -> bool {
    let (Ok(left_meta), Ok(right_meta)) = (fs::metadata(left), fs::metadata(right)) else {
        return false;
    };
    if !left_meta.is_file() || !right_meta.is_file() || left_meta.len() != right_meta.len() {
        return false;
    }

    let (Ok(left_bytes), Ok(right_bytes)) = (fs::read(left), fs::read(right)) else {
        return false;
    };
    left_bytes == right_bytes
}

fn install_shim_entry(shim_binary: &Path, link_path: &Path) -> Result<(), CoreError> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(shim_binary, link_path).map_err(|source| CoreError::Io {
            path: link_path.to_path_buf(),
            source,
        })
    }

    #[cfg(not(unix))]
    {
        fs::hard_link(shim_binary, link_path)
            .or_else(|_| fs::copy(shim_binary, link_path).map(|_| ()))
            .map_err(|source| CoreError::Io {
                path: link_path.to_path_buf(),
                source,
            })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use tempfile::tempdir;

    use super::*;

    fn test_paths(root: &Path) -> VitaPaths {
        let root_str = root.to_string_lossy().to_string();
        let bin_dir = root.join("bin").to_string_lossy().to_string();
        let map = HashMap::from([
            ("HOME", root_str.as_str()),
            ("VITA_HOME", root_str.as_str()),
            ("VITA_INSTALL_DIR", bin_dir.as_str()),
        ]);
        VitaPaths::from_lookup(|k| map.get(k).map(|v| (*v).to_string())).expect("paths")
    }

    #[test]
    fn creates_and_prunes_shims() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        paths.ensure_directories().expect("dirs");

        fs::write(paths.shim_binary(), b"shim").expect("write shim");
        let tool_bin = paths.installs_dir().join("node").join("22.0.0").join("bin");
        fs::create_dir_all(&tool_bin).expect("create tool bin");
        let bin_name = if cfg!(windows) { "node.exe" } else { "node" };
        let node_bin = tool_bin.join(bin_name);
        fs::write(&node_bin, b"node").expect("write node");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&node_bin, fs::Permissions::from_mode(0o755)).expect("chmod");
        }

        let first = rebuild_shims(&paths).expect("first rebuild");
        assert_eq!(first.created, vec![bin_name]);
        assert_eq!(first.removed, Vec::<String>::new());
        assert_eq!(first.total, 1);

        fs::remove_file(&node_bin).expect("remove node");
        let second = rebuild_shims(&paths).expect("second rebuild");
        assert_eq!(second.created, Vec::<String>::new());
        assert_eq!(second.removed, vec![bin_name]);
        assert_eq!(second.total, 0);
    }
}
