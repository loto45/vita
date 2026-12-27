use std::env;
use std::fs;
use std::path::Path;

use serde::Serialize;
use vita_env::{ShellKind, VitaPaths, is_executable_file};

use crate::self_update::current_target_triple;
use crate::setup::profile_has_vita_activation;
use crate::shims::{inspect_shims_health, locate_shim_binary};

const COMPETING_MANAGERS: [&str; 7] = ["mise", "vfox", "asdf", "nvm", "pyenv", "fnm", "volta"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DoctorCheck {
    pub id: String,
    pub label: String,
    pub status: CheckStatus,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DoctorReport {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub target: Option<String>,
    pub paths: VitaPaths,
    pub checks: Vec<DoctorCheck>,
    pub healthy: bool,
}

pub fn run_doctor(paths: &VitaPaths, version: &str) -> DoctorReport {
    let checks = vec![
        check_vita_binary(paths),
        check_shim_binary(paths),
        check_shims_health(paths),
        check_install_dir_in_path(paths),
        check_shell_activation(paths),
        check_directories(paths),
        check_competing_managers(paths),
    ];

    let healthy = checks.iter().all(|check| check.status != CheckStatus::Fail);

    DoctorReport {
        version: version.to_string(),
        os: env::consts::OS.to_string(),
        arch: env::consts::ARCH.to_string(),
        target: current_target_triple().ok().map(str::to_string),
        paths: paths.clone(),
        checks,
        healthy,
    }
}

fn check_vita_binary(paths: &VitaPaths) -> DoctorCheck {
    let installed = paths.vita_binary();
    if is_executable_file(&installed) {
        return DoctorCheck {
            id: "vita_binary".to_string(),
            label: "Vita binary".to_string(),
            status: CheckStatus::Ok,
            message: format!("installed at {}", installed.display()),
            hint: None,
        };
    }

    if let Ok(current) = env::current_exe() {
        return DoctorCheck {
            id: "vita_binary".to_string(),
            label: "Vita binary".to_string(),
            status: CheckStatus::Warn,
            message: format!(
                "running from {} instead of {}",
                current.display(),
                installed.display()
            ),
            hint: Some(format!(
                "Install vita into {} using install.sh or scripts/install-local.sh",
                paths.install_dir.display()
            )),
        };
    }

    DoctorCheck {
        id: "vita_binary".to_string(),
        label: "Vita binary".to_string(),
        status: CheckStatus::Fail,
        message: format!("not found at {}", installed.display()),
        hint: Some("Reinstall vita using install.sh or install.ps1".to_string()),
    }
}

fn check_shim_binary(paths: &VitaPaths) -> DoctorCheck {
    if let Some(shim) = locate_shim_binary(paths) {
        if is_executable_file(&shim) {
            return DoctorCheck {
                id: "shim_binary".to_string(),
                label: "Vita shim binary".to_string(),
                status: CheckStatus::Ok,
                message: format!("available at {}", shim.display()),
                hint: None,
            };
        }
    }

    DoctorCheck {
        id: "shim_binary".to_string(),
        label: "Vita shim binary".to_string(),
        status: CheckStatus::Warn,
        message: format!("not found at {}", paths.shim_binary().display()),
        hint: Some("Install vita-shim alongside vita to enable shims".to_string()),
    }
}

fn check_install_dir_in_path(paths: &VitaPaths) -> DoctorCheck {
    let path_var = env::var_os("PATH");
    if VitaPaths::contains_in_path(&paths.install_dir, path_var.as_deref()) {
        DoctorCheck {
            id: "install_dir_path".to_string(),
            label: "Install directory in PATH".to_string(),
            status: CheckStatus::Ok,
            message: format!("{} is in PATH", paths.install_dir.display()),
            hint: None,
        }
    } else {
        DoctorCheck {
            id: "install_dir_path".to_string(),
            label: "Install directory in PATH".to_string(),
            status: CheckStatus::Warn,
            message: format!("{} is not in PATH", paths.install_dir.display()),
            hint: Some(format!(
                "Add {} to PATH or run 'vita setup'",
                paths.install_dir.display()
            )),
        }
    }
}

fn check_shell_activation(paths: &VitaPaths) -> DoctorCheck {
    if let Ok(active_shell) = env::var("VITA_SHELL")
        && !active_shell.trim().is_empty()
    {
        return DoctorCheck {
            id: "shell_activation".to_string(),
            label: "Shell activation".to_string(),
            status: CheckStatus::Ok,
            message: format!("active in {active_shell}"),
            hint: None,
        };
    }

    let configured_profiles: Vec<String> = ShellKind::all()
        .into_iter()
        .filter_map(|shell| {
            let profile = shell.profile_path(&paths.home_dir);
            let content = fs::read_to_string(&profile).ok()?;
            profile_has_vita_activation(&content).then(|| profile.display().to_string())
        })
        .collect();

    if !configured_profiles.is_empty() {
        return DoctorCheck {
            id: "shell_activation".to_string(),
            label: "Shell activation".to_string(),
            status: CheckStatus::Warn,
            message: format!(
                "configured in {} but not active in current shell",
                configured_profiles.join(", ")
            ),
            hint: Some("Restart your shell or reload your profile to activate vita".to_string()),
        };
    }

    DoctorCheck {
        id: "shell_activation".to_string(),
        label: "Shell activation".to_string(),
        status: CheckStatus::Warn,
        message: "shell hook is not configured".to_string(),
        hint: Some("Run 'vita setup' to configure automatic activation".to_string()),
    }
}

fn check_directories(paths: &VitaPaths) -> DoctorCheck {
    let missing: Vec<String> = paths
        .managed_directories()
        .into_iter()
        .filter(|dir| !dir.is_dir())
        .map(|dir| dir.display().to_string())
        .collect();

    if !missing.is_empty() {
        return DoctorCheck {
            id: "directories".to_string(),
            label: "Vita directories".to_string(),
            status: CheckStatus::Warn,
            message: format!("missing directories: {}", missing.join(", ")),
            hint: Some("Run 'vita setup' to initialize XDG directories".to_string()),
        };
    }

    if !is_dir_writable(&paths.data_dir) || !is_dir_writable(&paths.cache_dir) {
        return DoctorCheck {
            id: "directories".to_string(),
            label: "Vita directories".to_string(),
            status: CheckStatus::Fail,
            message: "data or cache directory is not writable".to_string(),
            hint: Some(
                "Check filesystem permissions on VITA_DATA_DIR and VITA_CACHE_DIR".to_string(),
            ),
        };
    }

    DoctorCheck {
        id: "directories".to_string(),
        label: "Vita directories".to_string(),
        status: CheckStatus::Ok,
        message: "all XDG directories exist and are writable".to_string(),
        hint: None,
    }
}

fn check_competing_managers(paths: &VitaPaths) -> DoctorCheck {
    let Some(path_var) = env::var_os("PATH") else {
        return DoctorCheck {
            id: "competing_managers".to_string(),
            label: "Competing version managers".to_string(),
            status: CheckStatus::Ok,
            message: "none detected".to_string(),
            hint: None,
        };
    };

    let shims_dir = paths.shims_dir();
    let mut found = Vec::new();
    for manager in COMPETING_MANAGERS {
        let executable = if cfg!(windows) {
            format!("{manager}.exe")
        } else {
            manager.to_string()
        };
        let exists = env::split_paths(&path_var)
            .any(|dir| dir != shims_dir && is_executable_file(&dir.join(&executable)));
        if exists {
            found.push(manager);
        }
    }

    if found.is_empty() {
        DoctorCheck {
            id: "competing_managers".to_string(),
            label: "Competing version managers".to_string(),
            status: CheckStatus::Ok,
            message: "none detected in PATH".to_string(),
            hint: None,
        }
    } else {
        DoctorCheck {
            id: "competing_managers".to_string(),
            label: "Competing version managers".to_string(),
            status: CheckStatus::Warn,
            message: format!("detected in PATH: {}", found.join(", ")),
            hint: Some(
                "Ensure vita appears earlier in PATH or disable hooks from other version managers"
                    .to_string(),
            ),
        }
    }
}

fn check_shims_health(paths: &VitaPaths) -> DoctorCheck {
    let summary = inspect_shims_health(paths);
    if summary.stale == 0 && summary.outdated == 0 {
        let message = if summary.total_desired == 0 {
            "no tool shims yet".to_string()
        } else {
            format!("{} shims healthy", summary.total_desired)
        };
        return DoctorCheck {
            id: "shims_health".to_string(),
            label: "Shims integrity".to_string(),
            status: CheckStatus::Ok,
            message,
            hint: None,
        };
    }

    DoctorCheck {
        id: "shims_health".to_string(),
        label: "Shims integrity".to_string(),
        status: CheckStatus::Warn,
        message: format!(
            "{} stale, {} outdated shim(s) detected",
            summary.stale, summary.outdated
        ),
        hint: Some("Run 'vita shims --rebuild' to repair shims".to_string()),
    }
}

fn is_dir_writable(dir: &Path) -> bool {
    tempfile::NamedTempFile::new_in(dir).is_ok()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn doctor_reports_initialized_directories() {
        let temp = tempdir().expect("tempdir");
        let root = temp.path().to_string_lossy().to_string();
        let map = HashMap::from([
            ("HOME", root.as_str()),
            ("VITA_HOME", root.as_str()),
            ("VITA_INSTALL_DIR", root.as_str()),
        ]);
        let paths =
            VitaPaths::from_lookup(|k| map.get(k).map(|v| (*v).to_string())).expect("paths");
        paths.ensure_directories().expect("dirs");

        let report = run_doctor(&paths, "0.1.0");
        assert!(report.healthy);
        let dir_check = report
            .checks
            .iter()
            .find(|check| check.id == "directories")
            .expect("directories check");
        assert_eq!(dir_check.status, CheckStatus::Ok);
    }

    #[test]
    fn doctor_detects_stale_shims() {
        let temp = tempdir().expect("tempdir");
        let root = temp.path().to_string_lossy().to_string();
        let map = HashMap::from([
            ("HOME", root.as_str()),
            ("VITA_HOME", root.as_str()),
            ("VITA_INSTALL_DIR", root.as_str()),
        ]);
        let paths =
            VitaPaths::from_lookup(|k| map.get(k).map(|v| (*v).to_string())).expect("paths");
        paths.ensure_directories().expect("dirs");
        fs::write(paths.shims_dir().join("vcruntime140.dll"), b"stale").expect("write stale");

        let report = run_doctor(&paths, "0.1.6");
        let shim_check = report
            .checks
            .iter()
            .find(|check| check.id == "shims_health")
            .expect("shims_health check");
        assert_eq!(shim_check.status, CheckStatus::Warn);
        assert!(
            shim_check
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("vita shims --rebuild"))
        );
    }
}
