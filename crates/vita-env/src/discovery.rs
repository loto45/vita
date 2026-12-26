use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::VitaPaths;

pub const INSTALL_META_FILE: &str = ".vita-meta.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstallMetadata {
    pub bin_paths: Vec<String>,
}

pub fn bin_dirs_for_install_root(version_dir: &Path) -> Vec<PathBuf> {
    let meta_path = version_dir.join(INSTALL_META_FILE);
    if let Ok(raw) = fs::read_to_string(&meta_path)
        && let Ok(meta) = serde_json::from_str::<InstallMetadata>(&raw)
        && !meta.bin_paths.is_empty()
    {
        let resolved: Vec<PathBuf> = meta
            .bin_paths
            .into_iter()
            .map(|rel| {
                if rel == "." || rel.is_empty() {
                    version_dir.to_path_buf()
                } else {
                    version_dir.join(rel)
                }
            })
            .filter(|dir| dir.is_dir())
            .collect();
        if !resolved.is_empty() {
            return resolved;
        }
    }

    let candidate_bin = version_dir.join("bin");
    if candidate_bin.is_dir() {
        return vec![candidate_bin];
    }

    let macos_jdk_bin = version_dir.join("Contents").join("Home").join("bin");
    if macos_jdk_bin.is_dir() {
        return vec![macos_jdk_bin];
    }

    vec![version_dir.to_path_buf()]
}

pub fn installed_tool_bin_dirs(paths: &VitaPaths) -> Vec<PathBuf> {
    let installs_root = paths.installs_dir();
    let Ok(tool_entries) = fs::read_dir(&installs_root) else {
        return Vec::new();
    };

    let mut tools: Vec<PathBuf> = tool_entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    tools.sort();

    let mut bin_dirs = Vec::new();
    for tool_dir in tools {
        let Ok(version_entries) = fs::read_dir(&tool_dir) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = version_entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        versions.sort();
        versions.reverse();

        for version_dir in versions {
            bin_dirs.extend(bin_dirs_for_install_root(&version_dir));
        }
    }

    bin_dirs
}

pub fn discover_installed_executables(paths: &VitaPaths) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for bin_dir in installed_tool_bin_dirs(paths) {
        let Ok(entries) = fs::read_dir(&bin_dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let entry_path = entry.path();
            if is_executable_file(&entry_path)
                && let Some(file_name) = entry_path.file_name().and_then(|value| value.to_str())
                && !file_name.starts_with('.')
            {
                names.insert(file_name.to_string());
            }
        }
    }
    names
}

pub fn resolve_executable(paths: &VitaPaths, binary_name: &str) -> Option<PathBuf> {
    for bin_dir in installed_tool_bin_dirs(paths) {
        let candidate = bin_dir.join(binary_name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }

    let path_var = env::var_os("PATH")?;
    let shims_canonical = canonical_or_owned(&paths.shims_dir());
    for entry in env::split_paths(&path_var) {
        if canonical_or_owned(&entry) == shims_canonical {
            continue;
        }
        let candidate = entry.join(binary_name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }

    None
}

pub fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }

    #[cfg(not(unix))]
    {
        true
    }
}

fn canonical_or_owned(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
