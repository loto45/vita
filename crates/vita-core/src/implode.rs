use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use vita_env::{ShellKind, VitaPaths};

use crate::error::CoreError;
use crate::setup::profile_has_vita_activation;

#[derive(Debug, Clone, Default)]
pub struct ImplodeOptions {
    pub remove_config: bool,
    pub clean_profiles: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImplodeReport {
    pub removed_paths: Vec<PathBuf>,
    pub cleaned_profiles: Vec<PathBuf>,
    pub profile_cleanup_paths: Vec<PathBuf>,
    pub deferred_self_delete: bool,
    pub dry_run: bool,
}

pub fn run_implode(
    paths: &VitaPaths,
    options: &ImplodeOptions,
) -> Result<ImplodeReport, CoreError> {
    let mut candidates = vec![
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
            remove_path(&target)?;
        }
        removed_paths.push(target);
    }

    let mut deferred_self_delete = false;
    let vita_bin = paths.vita_binary();
    if vita_bin.exists() || vita_bin.symlink_metadata().is_ok() {
        if !options.dry_run {
            deferred_self_delete = remove_vita_binary(&vita_bin)?;
        }
        removed_paths.push(vita_bin);
    }

    let matching_profiles: Vec<PathBuf> = ShellKind::all()
        .into_iter()
        .filter_map(|shell| {
            let profile = shell.profile_path(&paths.home_dir);
            let content = fs::read_to_string(&profile).ok()?;
            profile_has_vita_activation(&content).then_some(profile)
        })
        .collect();

    let mut cleaned_profiles = Vec::new();
    let mut profile_cleanup_paths = Vec::new();

    if options.clean_profiles {
        for profile in matching_profiles {
            if !options.dry_run {
                strip_vita_activation_lines(&profile)?;
            }
            cleaned_profiles.push(profile);
        }
    } else {
        profile_cleanup_paths = matching_profiles;
    }

    Ok(ImplodeReport {
        removed_paths,
        cleaned_profiles,
        profile_cleanup_paths,
        deferred_self_delete,
        dry_run: options.dry_run,
    })
}

fn remove_path(target: &Path) -> Result<(), CoreError> {
    if target.is_dir() {
        fs::remove_dir_all(target).map_err(|source| CoreError::Io {
            path: target.to_path_buf(),
            source,
        })
    } else {
        fs::remove_file(target).map_err(|source| CoreError::Io {
            path: target.to_path_buf(),
            source,
        })
    }
}

fn remove_vita_binary(vita_bin: &Path) -> Result<bool, CoreError> {
    match fs::remove_file(vita_bin) {
        Ok(()) => Ok(false),
        Err(err) => {
            #[cfg(windows)]
            {
                let _ = err;
                schedule_windows_self_delete(vita_bin)?;
                Ok(true)
            }
            #[cfg(not(windows))]
            {
                Err(CoreError::Io {
                    path: vita_bin.to_path_buf(),
                    source: err,
                })
            }
        }
    }
}

#[cfg(windows)]
fn schedule_windows_self_delete(vita_bin: &Path) -> Result<(), CoreError> {
    use std::process::Command;

    let path_str = vita_bin.to_string_lossy().replace('"', "");
    let script = format!("ping 127.0.0.1 -n 2 > nul & del /F /Q \"{path_str}\"");
    Command::new("cmd")
        .args(["/C", &script])
        .spawn()
        .map_err(|source| CoreError::Io {
            path: vita_bin.to_path_buf(),
            source,
        })?;
    Ok(())
}

fn strip_vita_activation_lines(profile_path: &Path) -> Result<(), CoreError> {
    let contents = fs::read_to_string(profile_path).map_err(|source| CoreError::Io {
        path: profile_path.to_path_buf(),
        source,
    })?;
    let filtered: Vec<&str> = contents
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            trimmed.starts_with('#') || !trimmed.contains("vita activate")
        })
        .collect();
    let mut output = filtered.join("\n");
    if !output.is_empty() {
        output.push('\n');
    }
    fs::write(profile_path, output).map_err(|source| CoreError::Io {
        path: profile_path.to_path_buf(),
        source,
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
    fn implode_removes_binaries_data_and_cleans_shell_profile() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        paths.ensure_directories().expect("dirs");
        fs::write(paths.vita_binary(), b"vita").expect("write vita");
        fs::write(paths.shim_binary(), b"shim").expect("write shim");

        let bashrc = paths.home_dir.join(".bashrc");
        fs::write(&bashrc, "export FOO=bar\neval \"$(vita activate bash)\"\n")
            .expect("write bashrc");

        let report = run_implode(
            &paths,
            &ImplodeOptions {
                remove_config: false,
                clean_profiles: true,
                dry_run: false,
            },
        )
        .expect("implode");

        assert!(!paths.vita_binary().exists());
        assert!(!paths.data_dir.exists());
        assert!(paths.config_dir.exists());
        assert_eq!(report.cleaned_profiles, vec![bashrc.clone()]);

        let updated = fs::read_to_string(&bashrc).expect("read bashrc");
        assert_eq!(updated, "export FOO=bar\n");
    }
}
