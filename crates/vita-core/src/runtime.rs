use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};

use reqwest::blocking::Client;
use serde::Serialize;
use vita_config::{
    CONFIG_FILE_NAME, ConfigSource, ResolveOptions, ResolvedConfig, ToolSpec, ToolVersionValue,
    VitaConfig, detect_directory_tools, resolve_config,
};
use vita_env::VitaPaths;
use vita_plugins::{Platform, PluginError, PluginRegistry, RemoteVersion, select_matching_version};
use vita_store::{
    InstallOutcome, InstallPlanItem, LOCKFILE_NAME, LOCKFILE_VERSION, LockedArtifact, LockedTool,
    ProgressCallback, StoreError, VitaLockfile, install_parallel_with_progress, list_installed,
    read_cached_versions, tool_bin_dirs_for, write_cached_versions,
};

use crate::error::CoreError;
use crate::shims::{locate_shim_binary, rebuild_shims};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActiveToolStatus {
    pub name: String,
    pub requested: String,
    pub resolved: Option<String>,
    pub installed: bool,
    pub source: ConfigSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InitReport {
    pub config_path: PathBuf,
    pub detected_tools: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LockReport {
    pub lockfile_path: PathBuf,
    pub tools_locked: usize,
    pub artifacts_locked: usize,
}

pub fn build_http_client(version: &str) -> Result<Client, CoreError> {
    Ok(Client::builder()
        .user_agent(format!("vita/{version}"))
        .build()?)
}

pub fn resolve_project_config(
    paths: &VitaPaths,
    cwd: &Path,
    profile: Option<String>,
    target_file: Option<PathBuf>,
    cli_overrides: Vec<ToolSpec>,
) -> Result<ResolvedConfig, CoreError> {
    let options = ResolveOptions {
        global_config: Some(paths.global_config_file()),
        profile,
        target_file,
        cli_overrides,
    };
    Ok(resolve_config(cwd, &options)?)
}

pub fn resolve_installed_version(paths: &VitaPaths, tool: &str, requested: &str) -> Option<String> {
    let installed = list_installed(paths);
    let versions = installed.get(&tool.to_ascii_lowercase())?;
    let remote_like: Vec<RemoteVersion> = versions
        .iter()
        .map(|ver| RemoteVersion {
            version: ver.clone(),
            lts: None,
            prerelease: ver.contains('-'),
        })
        .collect();
    select_matching_version(requested, &remote_like).map(|matched| matched.version)
}

pub fn resolve_active_bin_dirs(paths: &VitaPaths, resolved: &ResolvedConfig) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for tool in resolved.tools.values() {
        if let Some(version) = resolve_installed_version(paths, &tool.name, &tool.version) {
            dirs.extend(tool_bin_dirs_for(paths, &tool.name, &version));
        }
    }
    dirs
}

pub fn current_tools_status(
    paths: &VitaPaths,
    cwd: &Path,
    profile: Option<String>,
) -> Result<Vec<ActiveToolStatus>, CoreError> {
    let resolved = resolve_project_config(paths, cwd, profile, None, Vec::new())?;
    let mut statuses = Vec::with_capacity(resolved.tools.len());

    for tool in resolved.tools.values() {
        let matched = resolve_installed_version(paths, &tool.name, &tool.version);
        statuses.push(ActiveToolStatus {
            name: tool.name.clone(),
            requested: tool.version.clone(),
            installed: matched.is_some(),
            resolved: matched,
            source: tool.source.clone(),
        });
    }

    Ok(statuses)
}

pub fn which_binary(
    paths: &VitaPaths,
    cwd: &Path,
    binary_name: &str,
    cli_overrides: Vec<ToolSpec>,
) -> Result<PathBuf, CoreError> {
    let resolved = resolve_project_config(paths, cwd, None, None, cli_overrides)?;
    for dir in resolve_active_bin_dirs(paths, &resolved) {
        if let Some(candidate) = vita_env::find_executable_in_dir(&dir, binary_name) {
            return Ok(candidate);
        }
    }

    for dir in vita_env::installed_tool_bin_dirs(paths) {
        if let Some(candidate) = vita_env::find_executable_in_dir(&dir, binary_name) {
            return Ok(candidate);
        }
    }

    if let Some(path_var) = env::var_os("PATH") {
        let shims_dir = paths.shims_dir();
        for dir in env::split_paths(&path_var) {
            if dir == shims_dir {
                continue;
            }
            if let Some(candidate) = vita_env::find_executable_in_dir(&dir, binary_name) {
                return Ok(candidate);
            }
        }
    }

    Err(CoreError::BinaryNotFound(binary_name.to_string()))
}

pub fn fetch_remote_versions(
    paths: &VitaPaths,
    registry: &mut PluginRegistry,
    client: &Client,
    tool: &str,
    offline: bool,
) -> Result<Vec<RemoteVersion>, CoreError> {
    let backend = registry.get_or_install_community(tool, client, offline)?;
    let tool_name = backend.info().name;

    if let Some(cached) = read_cached_versions(paths, &tool_name, offline) {
        return Ok(cached);
    }

    if offline {
        return Err(StoreError::OfflineUnavailable(format!("remote index for {tool_name}")).into());
    }

    let versions = backend.list_remote_versions(client)?;
    let _ = write_cached_versions(paths, &tool_name, &versions);
    Ok(versions)
}

pub fn install_tool_specs(
    paths: &VitaPaths,
    registry: &mut PluginRegistry,
    client: &Client,
    cwd: &Path,
    explicit_specs: &[ToolSpec],
    offline: bool,
) -> Result<Vec<InstallOutcome>, CoreError> {
    install_tool_specs_with_progress(paths, registry, client, cwd, explicit_specs, offline, None)
}

pub fn install_tool_specs_with_progress(
    paths: &VitaPaths,
    registry: &mut PluginRegistry,
    client: &Client,
    cwd: &Path,
    explicit_specs: &[ToolSpec],
    offline: bool,
    progress: Option<&ProgressCallback<'_>>,
) -> Result<Vec<InstallOutcome>, CoreError> {
    let resolved_cfg = resolve_project_config(paths, cwd, None, None, Vec::new())?;
    let effective_offline = offline || resolved_cfg.settings.offline;

    let specs: Vec<ToolSpec> = if explicit_specs.is_empty() {
        resolved_cfg
            .tools
            .values()
            .map(|tool| ToolSpec::new(tool.name.clone(), tool.version.clone()))
            .collect()
    } else {
        explicit_specs.to_vec()
    };

    if specs.is_empty() {
        return Err(CoreError::NoToolsConfigured);
    }

    let lockfile = resolved_cfg
        .project_root
        .as_deref()
        .map(|root| root.join(LOCKFILE_NAME))
        .filter(|path| path.is_file())
        .and_then(|path| VitaLockfile::load(&path).ok());

    let mut plan = Vec::with_capacity(specs.len());
    for spec in specs {
        let platform = Platform::current(&spec.name)?;
        if let Some(lock) = &lockfile
            && let Some((locked_ver, locked_artifact)) =
                lock.artifact_for(&spec.name, &spec.version, platform)
        {
            plan.push(InstallPlanItem {
                tool: spec.name,
                requested: spec.version,
                resolved: locked_ver.to_string(),
                artifact: locked_artifact.to_artifact_spec(),
            });
            continue;
        }

        let backend = registry.get_or_install_community(&spec.name, client, effective_offline)?;
        let versions =
            fetch_remote_versions(paths, registry, client, &spec.name, effective_offline)?;
        let matched = select_matching_version(&spec.version, &versions).ok_or_else(|| {
            PluginError::VersionNotFound {
                tool: spec.name.clone(),
                requested: spec.version.clone(),
            }
        })?;

        let artifact = backend.resolve_artifact(client, &matched.version, platform)?;
        plan.push(InstallPlanItem {
            tool: backend.info().name,
            requested: spec.version,
            resolved: matched.version,
            artifact,
        });
    }

    let outcomes =
        install_parallel_with_progress(paths, client, &plan, effective_offline, progress)?;
    if locate_shim_binary(paths).is_some() {
        let _ = rebuild_shims(paths);
    }
    Ok(outcomes)
}

pub fn init_project(cwd: &Path, force: bool) -> Result<InitReport, CoreError> {
    let config_path = cwd.join(CONFIG_FILE_NAME);
    if config_path.exists() && !force {
        return Err(CoreError::AlreadyExists(config_path));
    }

    let detected_tools = detect_directory_tools(cwd)?;
    let mut cfg = VitaConfig::default();
    for (name, version) in &detected_tools {
        cfg.tools
            .insert(name.clone(), ToolVersionValue::Simple(version.clone()));
    }
    cfg.settings.legacy_files = Some(true);
    cfg.save(&config_path)?;

    Ok(InitReport {
        config_path,
        detected_tools,
    })
}

pub fn lock_project(
    paths: &VitaPaths,
    registry: &mut PluginRegistry,
    client: &Client,
    cwd: &Path,
    all_platforms: bool,
) -> Result<LockReport, CoreError> {
    let resolved_cfg = resolve_project_config(paths, cwd, None, None, Vec::new())?;
    if resolved_cfg.tools.is_empty() {
        return Err(CoreError::NoToolsConfigured);
    }

    let root = resolved_cfg
        .project_root
        .unwrap_or_else(|| cwd.to_path_buf());
    let lockfile_path = root.join(LOCKFILE_NAME);

    let mut locked_tools = Vec::new();
    let mut artifacts_locked = 0usize;

    for tool in resolved_cfg.tools.values() {
        let backend = registry.get_or_install_community(&tool.name, client, false)?;
        let versions = fetch_remote_versions(paths, registry, client, &tool.name, false)?;
        let matched = select_matching_version(&tool.version, &versions).ok_or_else(|| {
            PluginError::VersionNotFound {
                tool: tool.name.clone(),
                requested: tool.version.clone(),
            }
        })?;

        let target_platforms: Vec<Platform> = if all_platforms {
            Platform::all().to_vec()
        } else {
            vec![Platform::current(&tool.name)?]
        };

        let mut artifacts = BTreeMap::new();
        for platform in target_platforms {
            let Ok(spec) = backend.resolve_artifact(client, &matched.version, platform) else {
                continue;
            };
            let Some(sha256) = spec.sha256 else {
                continue;
            };
            artifacts.insert(
                platform.key().to_string(),
                LockedArtifact {
                    url: spec.url,
                    filename: spec.filename,
                    sha256,
                    format: spec.format,
                    strip_components: spec.strip_components,
                    bin_paths: spec.bin_paths,
                    binary_name: spec.binary_name,
                },
            );
            artifacts_locked += 1;
        }

        locked_tools.push(LockedTool {
            name: backend.info().name,
            requested: tool.version.clone(),
            resolved: matched.version,
            artifacts,
        });
    }

    let lockfile = VitaLockfile {
        version: LOCKFILE_VERSION,
        tools: locked_tools,
    };
    lockfile.save(&lockfile_path)?;

    Ok(LockReport {
        lockfile_path,
        tools_locked: lockfile.tools.len(),
        artifacts_locked,
    })
}

pub fn build_exec_path(
    paths: &VitaPaths,
    extra_bin_dirs: &[PathBuf],
) -> Result<std::ffi::OsString, CoreError> {
    let mut entries: Vec<PathBuf> = extra_bin_dirs.to_vec();
    if let Some(current_path) = env::var_os("PATH") {
        let shims_dir = paths.shims_dir();
        for entry in env::split_paths(&current_path) {
            if entry != shims_dir {
                entries.push(entry);
            }
        }
    }
    env::join_paths(entries).map_err(|err| CoreError::Archive(err.to_string()))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;

    use tempfile::tempdir;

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
    fn resolves_project_installed_version_and_which_binary() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        paths.ensure_directories().expect("dirs");

        let bin_dir = paths
            .installs_dir()
            .join("node")
            .join("22.12.0")
            .join("bin");
        fs::create_dir_all(&bin_dir).expect("mkdir");
        let fake_node = bin_dir.join(if cfg!(windows) { "node.exe" } else { "node" });
        fs::write(&fake_node, b"#!/bin/sh\necho v22.12.0\n").expect("write node");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&fake_node, fs::Permissions::from_mode(0o755)).expect("chmod");
        }

        let project = temp.path().join("project");
        fs::create_dir_all(&project).expect("mkdir project");
        fs::write(project.join("vita.toml"), "[tools]\nnode = \"22\"\n").expect("write toml");

        let statuses = current_tools_status(&paths, &project, None).expect("statuses");
        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].resolved.as_deref(), Some("22.12.0"));
        assert!(statuses[0].installed);

        let found = which_binary(&paths, &project, "node", Vec::new()).expect("which node");
        assert_eq!(found, fake_node);
    }

    #[test]
    fn init_detects_legacy_files_and_writes_vita_toml() {
        let temp = tempdir().expect("tempdir");
        fs::write(temp.path().join(".nvmrc"), "22.11.0\n").expect("write nvmrc");
        fs::write(temp.path().join("go.mod"), "module app\n\ngo 1.23.4\n").expect("write go.mod");

        let report = init_project(temp.path(), false).expect("init");
        assert_eq!(
            report.detected_tools.get("node").map(String::as_str),
            Some("22.11.0")
        );
        assert_eq!(
            report.detected_tools.get("go").map(String::as_str),
            Some("1.23.4")
        );
        assert!(report.config_path.is_file());
    }
}
