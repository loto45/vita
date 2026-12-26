use std::fs;
use std::path::PathBuf;

use serde::Serialize;
use vita_env::{ActivationMode, ShellKind, VitaPaths};

use crate::error::CoreError;
use crate::shims::{locate_shim_binary, rebuild_shims};

#[derive(Debug, Clone)]
pub struct SetupOptions {
    pub shell: Option<ShellKind>,
    pub mode: ActivationMode,
    pub modify_profile: bool,
    pub dry_run: bool,
}

impl Default for SetupOptions {
    fn default() -> Self {
        Self {
            shell: None,
            mode: ActivationMode::Hook,
            modify_profile: true,
            dry_run: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileStatus {
    Added,
    AlreadyConfigured,
    Skipped,
    DryRun,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetupReport {
    pub shell: ShellKind,
    pub mode: ActivationMode,
    pub created_directories: Vec<PathBuf>,
    pub profile_path: PathBuf,
    pub profile_status: ProfileStatus,
    pub activation_line: String,
    pub shims_total: usize,
}

pub fn run_setup(paths: &VitaPaths, options: &SetupOptions) -> Result<SetupReport, CoreError> {
    let shell = match options.shell {
        Some(explicit) => explicit,
        None => ShellKind::detect_from_env()?,
    };

    let created_directories = if options.dry_run {
        paths
            .managed_directories()
            .into_iter()
            .filter(|dir| !dir.exists())
            .collect()
    } else {
        paths.ensure_directories()?
    };

    let profile_path = shell.profile_path(&paths.home_dir);
    let activation_line = shell.activation_line(options.mode);
    let existing_contents = if profile_path.exists() {
        fs::read_to_string(&profile_path).map_err(|source| CoreError::Io {
            path: profile_path.clone(),
            source,
        })?
    } else {
        String::new()
    };

    let already_configured = profile_has_vita_activation(&existing_contents);
    let profile_status = if already_configured {
        ProfileStatus::AlreadyConfigured
    } else if !options.modify_profile {
        ProfileStatus::Skipped
    } else if options.dry_run {
        ProfileStatus::DryRun
    } else {
        append_activation_line(&profile_path, &existing_contents, &activation_line)?;
        ProfileStatus::Added
    };

    let shims_total = if !options.dry_run && locate_shim_binary(paths).is_some() {
        rebuild_shims(paths)?.total
    } else {
        0
    };

    Ok(SetupReport {
        shell,
        mode: options.mode,
        created_directories,
        profile_path,
        profile_status,
        activation_line,
        shims_total,
    })
}

pub fn profile_has_vita_activation(contents: &str) -> bool {
    contents.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.starts_with('#') && trimmed.contains("vita activate")
    })
}

fn append_activation_line(
    profile_path: &PathBuf,
    existing_contents: &str,
    activation_line: &str,
) -> Result<(), CoreError> {
    if let Some(parent) = profile_path.parent() {
        fs::create_dir_all(parent).map_err(|source| CoreError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    let mut updated = existing_contents.to_string();
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(activation_line);
    updated.push('\n');

    fs::write(profile_path, updated).map_err(|source| CoreError::Io {
        path: profile_path.clone(),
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
        let map = HashMap::from([
            ("HOME", root_str.as_str()),
            ("VITA_HOME", root_str.as_str()),
        ]);
        VitaPaths::from_lookup(|k| map.get(k).map(|v| (*v).to_string())).expect("paths")
    }

    #[test]
    fn setup_adds_profile_line_idempotently() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        let options = SetupOptions {
            shell: Some(ShellKind::Bash),
            mode: ActivationMode::Hook,
            modify_profile: true,
            dry_run: false,
        };

        let first = run_setup(&paths, &options).expect("first setup");
        assert_eq!(first.profile_status, ProfileStatus::Added);

        let second = run_setup(&paths, &options).expect("second setup");
        assert_eq!(second.profile_status, ProfileStatus::AlreadyConfigured);

        let content = fs::read_to_string(&first.profile_path).expect("read profile");
        assert_eq!(content.matches("vita activate bash").count(), 1);
    }

    #[test]
    fn dry_run_leaves_filesystem_untouched() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        let options = SetupOptions {
            shell: Some(ShellKind::Fish),
            mode: ActivationMode::Shims,
            modify_profile: true,
            dry_run: true,
        };

        let report = run_setup(&paths, &options).expect("dry run setup");
        assert_eq!(report.profile_status, ProfileStatus::DryRun);
        assert!(!report.profile_path.exists());
    }
}
