use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use reqwest::blocking::Client;
use serde::Serialize;
use vita_config::{ResolvedConfig, ToolSpec};
use vita_env::{TrustStore, VitaPaths, load_dotenv_files};
use vita_plugins::{Platform, PluginError, PluginRegistry, select_matching_version};
use vita_store::{
    InstallPlanItem, LOCKFILE_NAME, ProgressCallback, install_parallel_with_progress,
    list_installed, uninstall_version, write_cached_versions,
};

use crate::error::CoreError;
use crate::runtime::{
    build_http_client, fetch_remote_versions, install_tool_specs, lock_project,
    resolve_active_bin_dirs, resolve_installed_version, resolve_project_config,
};
use crate::shims::{locate_shim_binary, rebuild_shims};

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedEnvironment {
    pub trusted: bool,
    pub env_loaded: bool,
    pub vars: BTreeMap<String, String>,
    pub bin_dirs: Vec<PathBuf>,
    pub config: ResolvedConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpgradeItem {
    pub tool: String,
    pub requested: String,
    pub previous: Option<String>,
    pub resolved: String,
    pub upgraded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PruneEntry {
    pub tool: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PruneReport {
    pub removed: Vec<PruneEntry>,
    pub kept: usize,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRunnerSpec {
    pub program: &'static str,
    pub prefix_args: Vec<&'static str>,
}

pub fn resolve_environment(
    paths: &VitaPaths,
    cwd: &Path,
    profile: Option<String>,
    target_file: Option<PathBuf>,
    cli_overrides: Vec<ToolSpec>,
    allow_untrusted: bool,
) -> Result<ResolvedEnvironment, CoreError> {
    let config = resolve_project_config(paths, cwd, profile, target_file, cli_overrides)?;
    let check_dir = config.project_root.as_deref().unwrap_or(cwd);
    let trust_store = TrustStore::load(paths)?;
    let trusted = trust_store.is_trusted(check_dir);
    let env_loaded = trusted || allow_untrusted;

    let mut vars = toolchain_env_vars(paths, &config);
    let mut bin_dirs = resolve_active_bin_dirs(paths, &config);

    if let Some((venv_root, venv_bin)) = detect_project_venv(check_dir) {
        vars.insert("VIRTUAL_ENV".to_string(), venv_root.display().to_string());
        bin_dirs.insert(0, venv_bin);
    }

    if env_loaded {
        for (key, value) in load_dotenv_files(&config.env_files)? {
            vars.insert(key, value);
        }
        for (key, value) in &config.env {
            vars.insert(key.clone(), value.clone());
        }
    }

    Ok(ResolvedEnvironment {
        trusted,
        env_loaded,
        vars,
        bin_dirs,
        config,
    })
}

fn detect_project_venv(project_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let venv_dir = project_dir.join(".venv");
    if !venv_dir.join("pyvenv.cfg").is_file() {
        return None;
    }

    let primary = if cfg!(windows) { "Scripts" } else { "bin" };
    let fallback = if cfg!(windows) { "bin" } else { "Scripts" };

    let primary_dir = venv_dir.join(primary);
    if primary_dir.is_dir() {
        return Some((venv_dir, primary_dir));
    }

    let fallback_dir = venv_dir.join(fallback);
    if fallback_dir.is_dir() {
        return Some((venv_dir, fallback_dir));
    }

    None
}

fn toolchain_env_vars(paths: &VitaPaths, config: &ResolvedConfig) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    for tool in config.tools.values() {
        let Some(version) = resolve_installed_version(paths, &tool.name, &tool.version) else {
            continue;
        };
        let install_root = vita_store::version_install_dir(paths, &tool.name, &version);
        if !install_root.is_dir() {
            continue;
        }
        match tool.name.as_str() {
            "java" => {
                let macos_home = install_root.join("Contents").join("Home");
                let java_home = if macos_home.is_dir() {
                    macos_home
                } else {
                    install_root
                };
                vars.insert("JAVA_HOME".to_string(), java_home.display().to_string());
            }
            "go" => {
                vars.insert("GOROOT".to_string(), install_root.display().to_string());
            }
            _ => {}
        }
    }
    vars
}

pub fn auto_install_if_trusted(
    paths: &VitaPaths,
    version: &str,
    cwd: &Path,
) -> Result<(), CoreError> {
    let env = resolve_environment(paths, cwd, None, None, Vec::new(), false)?;
    if !env.trusted || !env.config.settings.auto_install || env.config.tools.is_empty() {
        return Ok(());
    }

    let missing: Vec<ToolSpec> = env
        .config
        .tools
        .values()
        .filter(|tool| resolve_installed_version(paths, &tool.name, &tool.version).is_none())
        .map(|tool| ToolSpec::new(tool.name.clone(), tool.version.clone()))
        .collect();

    if missing.is_empty() {
        return Ok(());
    }

    let mut registry = PluginRegistry::load(&paths.plugins_dir())?;
    let client = build_http_client(version)?;
    let _ = install_tool_specs(
        paths,
        &mut registry,
        &client,
        cwd,
        &missing,
        env.config.settings.offline,
    )?;
    Ok(())
}

pub fn upgrade_project_tools(
    paths: &VitaPaths,
    registry: &mut PluginRegistry,
    client: &Client,
    cwd: &Path,
    filter_tools: &[String],
    offline: bool,
) -> Result<Vec<UpgradeItem>, CoreError> {
    upgrade_project_tools_with_progress(paths, registry, client, cwd, filter_tools, offline, None)
}

pub fn upgrade_project_tools_with_progress(
    paths: &VitaPaths,
    registry: &mut PluginRegistry,
    client: &Client,
    cwd: &Path,
    filter_tools: &[String],
    offline: bool,
    progress: Option<&ProgressCallback<'_>>,
) -> Result<Vec<UpgradeItem>, CoreError> {
    let resolved_cfg = resolve_project_config(paths, cwd, None, None, Vec::new())?;
    if resolved_cfg.tools.is_empty() {
        return Err(CoreError::NoToolsConfigured);
    }

    let filter_set: BTreeSet<String> = filter_tools
        .iter()
        .map(|name| name.trim().to_ascii_lowercase())
        .collect();

    let mut plan = Vec::new();
    let mut previous_map = BTreeMap::new();

    for tool in resolved_cfg.tools.values() {
        if !filter_set.is_empty() && !filter_set.contains(&tool.name) {
            continue;
        }

        let backend = registry.get_or_install_community(&tool.name, client, offline)?;
        let canonical = backend.info().name;
        let previous = resolve_installed_version(paths, &canonical, &tool.version);

        let versions = if offline {
            fetch_remote_versions(paths, registry, client, &canonical, true)?
        } else {
            let fresh = backend.list_remote_versions(client)?;
            let _ = write_cached_versions(paths, &canonical, &fresh);
            fresh
        };

        let matched = select_matching_version(&tool.version, &versions).ok_or_else(|| {
            PluginError::VersionNotFound {
                tool: canonical.clone(),
                requested: tool.version.clone(),
            }
        })?;

        let platform = Platform::current(&canonical)?;
        let artifact = backend.resolve_artifact(client, &matched.version, platform)?;
        previous_map.insert(canonical.clone(), previous);

        plan.push(InstallPlanItem {
            tool: canonical,
            requested: tool.version.clone(),
            resolved: matched.version,
            artifact,
        });
    }

    let outcomes = install_parallel_with_progress(paths, client, &plan, offline, progress)?;
    if locate_shim_binary(paths).is_some() {
        let _ = rebuild_shims(paths);
    }

    if let Some(root) = &resolved_cfg.project_root
        && root.join(LOCKFILE_NAME).is_file()
        && !offline
    {
        let _ = lock_project(paths, registry, client, cwd, false);
    }

    let mut report = Vec::with_capacity(outcomes.len());
    for (item, outcome) in plan.iter().zip(outcomes.iter()) {
        let previous = previous_map.remove(&item.tool).flatten();
        let upgraded =
            previous.as_deref() != Some(outcome.version.as_str()) || !outcome.already_installed;
        report.push(UpgradeItem {
            tool: outcome.tool.clone(),
            requested: item.requested.clone(),
            previous,
            resolved: outcome.version.clone(),
            upgraded,
        });
    }

    Ok(report)
}

pub fn prune_unused_versions(
    paths: &VitaPaths,
    cwd: &Path,
    dry_run: bool,
) -> Result<PruneReport, CoreError> {
    let resolved_cfg = resolve_project_config(paths, cwd, None, None, Vec::new())?;
    let mut active: BTreeSet<(String, String)> = BTreeSet::new();

    for tool in resolved_cfg.tools.values() {
        if let Some(matched) = resolve_installed_version(paths, &tool.name, &tool.version) {
            active.insert((tool.name.clone(), matched));
        }
    }

    let installed = list_installed(paths);
    let mut removed = Vec::new();
    let mut kept = 0usize;

    for (tool, versions) in installed {
        for version in versions {
            if active.contains(&(tool.clone(), version.clone())) {
                kept += 1;
                continue;
            }
            if !dry_run {
                uninstall_version(paths, &tool, &version)?;
            }
            removed.push(PruneEntry {
                tool: tool.clone(),
                version,
            });
        }
    }

    if !dry_run && !removed.is_empty() && locate_shim_binary(paths).is_some() {
        let _ = rebuild_shims(paths);
    }

    Ok(PruneReport {
        removed,
        kept,
        dry_run,
    })
}

pub fn infer_file_runner(file_path: &Path) -> Result<FileRunnerSpec, CoreError> {
    let ext = file_path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);

    match ext.as_deref() {
        Some("js" | "mjs" | "cjs" | "ts" | "mts") => Ok(FileRunnerSpec {
            program: "node",
            prefix_args: Vec::new(),
        }),
        Some("go") => Ok(FileRunnerSpec {
            program: "go",
            prefix_args: vec!["run"],
        }),
        Some("py") => Ok(FileRunnerSpec {
            program: if cfg!(windows) { "python" } else { "python3" },
            prefix_args: Vec::new(),
        }),
        Some("rb") => Ok(FileRunnerSpec {
            program: "ruby",
            prefix_args: Vec::new(),
        }),
        Some("php") => Ok(FileRunnerSpec {
            program: "php",
            prefix_args: Vec::new(),
        }),
        Some("zig") => Ok(FileRunnerSpec {
            program: "zig",
            prefix_args: vec!["run"],
        }),
        Some("kt" | "kts") => Ok(FileRunnerSpec {
            program: "kotlin",
            prefix_args: Vec::new(),
        }),
        Some("lua") => Ok(FileRunnerSpec {
            program: "lua",
            prefix_args: Vec::new(),
        }),
        Some("dart") => Ok(FileRunnerSpec {
            program: "dart",
            prefix_args: vec!["run"],
        }),
        Some("exs") => Ok(FileRunnerSpec {
            program: "elixir",
            prefix_args: Vec::new(),
        }),
        Some("jl") => Ok(FileRunnerSpec {
            program: "julia",
            prefix_args: Vec::new(),
        }),
        Some("pl") => Ok(FileRunnerSpec {
            program: "perl",
            prefix_args: Vec::new(),
        }),
        Some("r") => Ok(FileRunnerSpec {
            program: "Rscript",
            prefix_args: Vec::new(),
        }),
        Some("sh") => Ok(FileRunnerSpec {
            program: "sh",
            prefix_args: Vec::new(),
        }),
        _ => Err(CoreError::UnsupportedScriptExtension(
            file_path.to_path_buf(),
        )),
    }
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
    fn enforces_trust_before_loading_dotenv_and_env_vars() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        paths.ensure_directories().expect("dirs");

        let project = temp.path().join("repo");
        fs::create_dir_all(&project).expect("mkdir");
        fs::write(project.join(".env"), "SECRET=from-dotenv\nOVERRIDE=old\n").expect("write .env");
        fs::write(
            project.join("vita.toml"),
            "[env]\n_.file = \".env\"\nOVERRIDE = \"from-toml\"\n",
        )
        .expect("write toml");

        let untrusted = resolve_environment(&paths, &project, None, None, Vec::new(), false)
            .expect("untrusted");
        assert!(!untrusted.trusted);
        assert!(untrusted.vars.is_empty());

        let mut store = TrustStore::load(&paths).expect("load trust");
        store.trust(&project);
        store.save(&paths).expect("save trust");

        let trusted =
            resolve_environment(&paths, &project, None, None, Vec::new(), false).expect("trusted");
        assert!(trusted.trusted);
        assert_eq!(trusted.vars["SECRET"], "from-dotenv");
        assert_eq!(trusted.vars["OVERRIDE"], "from-toml");
    }

    #[test]
    fn prunes_orphaned_installed_versions_while_keeping_active() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        paths.ensure_directories().expect("dirs");

        fs::create_dir_all(paths.installs_dir().join("node/22.12.0/bin")).expect("v22");
        fs::create_dir_all(paths.installs_dir().join("node/18.20.0/bin")).expect("v18");

        let project = temp.path().join("app");
        fs::create_dir_all(&project).expect("mkdir");
        fs::write(project.join("vita.toml"), "[tools]\nnode = \"22\"\n").expect("write toml");

        let report = prune_unused_versions(&paths, &project, false).expect("prune");
        assert_eq!(report.kept, 1);
        assert_eq!(report.removed.len(), 1);
        assert_eq!(report.removed[0].version, "18.20.0");
    }

    #[test]
    fn activates_project_python_venv_when_present() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        paths.ensure_directories().expect("dirs");

        let project = temp.path().join("pyapp");
        let venv = project.join(".venv");
        let venv_bin = venv.join(if cfg!(windows) { "Scripts" } else { "bin" });
        fs::create_dir_all(&venv_bin).expect("mkdir venv");
        fs::write(venv.join("pyvenv.cfg"), "home = /usr/bin\n").expect("write pyvenv.cfg");

        let resolved =
            resolve_environment(&paths, &project, None, None, Vec::new(), false).expect("resolve");
        assert_eq!(
            resolved.vars.get("VIRTUAL_ENV").map(String::as_str),
            Some(venv.to_string_lossy().as_ref())
        );
        assert_eq!(resolved.bin_dirs.first(), Some(&venv_bin));
    }
}
