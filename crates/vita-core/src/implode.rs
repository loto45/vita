use std::fs;
use std::path::PathBuf;

use serde::Serialize;
use vita_env::{ShellKind, VitaPaths};

use crate::error::CoreError;
use crate::setup::profile_has_vita_activation;

#[derive(Debug, Clone, Default)]
pub struct ImplodeOptions {
    pub remove_config: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImplodeReport {
    pub removed_paths: Vec<PathBuf>,
    pub profile_cleanup_paths: Vec<PathBuf>,
    pub dry_run: bool,
}

pub fn run_implode(
    paths: &VitaPaths,
    options: &ImplodeOptions,
) -> Result<ImplodeReport, CoreError> {
    let mut candidates = vec![
        paths.vita_binary(),
        paths.shim_binary(),
        paths.data_dir.clone(),
        paths.cache_dir.clone(),
    ];
    if options.remove_config {
        candidates.push(paths.config_dir.clone());
    }

    let mut removed_paths = Vec::new();
    for target in candidates {
        if !target.exists() && target.symlink_metadata().is_err() {
            continue;
        }
        if !options.dry_run {
            if target.is_dir() {
                fs::remove_dir_all(&target).map_err(|source| CoreError::Io {
                    path: target.clone(),
                    source,
                })?;
            } else {
                fs::remove_file(&target).map_err(|source| CoreError::Io {
                    path: target.clone(),
                    source,
                })?;
            }
        }
        removed_paths.push(target);
    }

    let profile_cleanup_paths = ShellKind::all()
        .into_iter()
        .filter_map(|shell| {
            let profile = shell.profile_path(&paths.home_dir);
            let content = fs::read_to_string(&profile).ok()?;
            profile_has_vita_activation(&content).then_some(profile)
        })
        .collect();

    Ok(ImplodeReport {
        removed_paths,
        profile_cleanup_paths,
        dry_run: options.dry_run,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;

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
    fn implode_removes_binaries_and_data_respecting_config_flag() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        paths.ensure_directories().expect("dirs");
        fs::write(paths.vita_binary(), b"vita").expect("write vita");
        fs::write(paths.shim_binary(), b"shim").expect("write shim");

        let report = run_implode(
            &paths,
            &ImplodeOptions {
                remove_config: false,
                dry_run: false,
            },
        )
        .expect("implode");

        assert!(!paths.vita_binary().exists());
        assert!(!paths.data_dir.exists());
        assert!(paths.config_dir.exists());
        assert!(report.removed_paths.len() >= 3);
    }
}
