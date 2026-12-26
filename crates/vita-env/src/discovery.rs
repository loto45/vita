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
        let mut resolved: Vec<PathBuf> = meta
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
        let scripts_dir = version_dir.join("Scripts");
        if resolved.iter().any(|dir| dir == version_dir)
            && scripts_dir.is_dir()
            && !resolved.iter().any(|dir| dir == &scripts_dir)
        {
            resolved.push(scripts_dir);
        }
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

    let mut fallback = vec![version_dir.to_path_buf()];
    let scripts_dir = version_dir.join("Scripts");
    if scripts_dir.is_dir() {
        fallback.push(scripts_dir);
    }
    fallback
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
                #[cfg(unix)]
                {
                    names.insert(file_name.to_string());
                }

                #[cfg(not(unix))]
                if let Some(shim_name) = normalize_windows_shim_name(file_name) {
                    names.insert(shim_name);
                }
            }
        }
    }
    names
}

pub fn find_executable_in_dir(dir: &Path, binary_name: &str) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        let candidate = dir.join(binary_name);
        is_executable_file(&candidate).then_some(candidate)
    }

    #[cfg(not(unix))]
    {
        for candidate_name in windows_executable_candidates(binary_name) {
            let candidate = dir.join(candidate_name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
        None
    }
}

pub fn resolve_executable(paths: &VitaPaths, binary_name: &str) -> Option<PathBuf> {
    for bin_dir in installed_tool_bin_dirs(paths) {
        if let Some(candidate) = find_executable_in_dir(&bin_dir, binary_name) {
            return Some(candidate);
        }
    }

    let path_var = env::var_os("PATH")?;
    let shims_canonical = canonical_or_owned(&paths.shims_dir());
    for entry in env::split_paths(&path_var) {
        if canonical_or_owned(&entry) == shims_canonical {
            continue;
        }
        if let Some(candidate) = find_executable_in_dir(&entry, binary_name) {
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
        path.file_name()
            .and_then(|value| value.to_str())
            .is_some_and(is_windows_executable_name)
    }
}

pub fn is_windows_executable_name(file_name: &str) -> bool {
    Path::new(file_name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("exe")
                || ext.eq_ignore_ascii_case("cmd")
                || ext.eq_ignore_ascii_case("bat")
                || ext.eq_ignore_ascii_case("com")
        })
}

pub fn normalize_windows_shim_name(file_name: &str) -> Option<String> {
    if !is_windows_executable_name(file_name) {
        return None;
    }
    let stem = Path::new(file_name).file_stem()?.to_str()?;
    if stem.is_empty() || stem.starts_with('.') {
        return None;
    }
    Some(format!("{stem}.exe"))
}

pub fn windows_executable_candidates(binary_name: &str) -> Vec<String> {
    let mut candidates = Vec::with_capacity(5);
    let trimmed = binary_name.trim();
    if trimmed.is_empty() {
        return candidates;
    }

    if is_windows_executable_name(trimmed) {
        candidates.push(trimmed.to_string());
    }

    let stem = if is_windows_executable_name(trimmed) {
        Path::new(trimmed)
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or(trimmed)
    } else {
        trimmed
    };

    for ext in ["exe", "cmd", "bat", "com"] {
        let candidate = format!("{stem}.{ext}");
        if !candidates
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&candidate))
        {
            candidates.push(candidate);
        }
    }

    candidates
}

fn canonical_or_owned(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_windows_executables_and_excludes_dlls_and_docs() {
        assert!(is_windows_executable_name("python.exe"));
        assert!(is_windows_executable_name("PYTHON.EXE"));
        assert!(is_windows_executable_name("npm.cmd"));
        assert!(is_windows_executable_name("tool.bat"));
        assert!(!is_windows_executable_name("vcruntime140.dll"));
        assert!(!is_windows_executable_name("python313.dll"));
        assert!(!is_windows_executable_name("LICENSE.txt"));
        assert!(!is_windows_executable_name("python"));
    }

    #[test]
    fn normalizes_windows_shims_to_exe_and_expands_candidates() {
        assert_eq!(
            normalize_windows_shim_name("python.exe").as_deref(),
            Some("python.exe")
        );
        assert_eq!(
            normalize_windows_shim_name("npm.cmd").as_deref(),
            Some("npm.exe")
        );
        assert_eq!(normalize_windows_shim_name("vcruntime140.dll"), None);
        assert_eq!(
            windows_executable_candidates("python"),
            vec!["python.exe", "python.cmd", "python.bat", "python.com"]
        );
        assert_eq!(
            windows_executable_candidates("npm.exe"),
            vec!["npm.exe", "npm.cmd", "npm.bat", "npm.com"]
        );
    }
}
