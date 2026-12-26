use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::directive::parse_file_directives;
use crate::error::ConfigError;
use crate::legacy::{ConfigSource, discover_legacy_tools};
use crate::schema::{CONFIG_FILE_NAME, TaskConfig, ToolSpec, VitaConfig};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedTool {
    pub name: String,
    pub version: String,
    pub source: ConfigSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EffectiveSettings {
    pub auto_install: bool,
    pub legacy_files: bool,
    pub offline: bool,
}

impl Default for EffectiveSettings {
    fn default() -> Self {
        Self {
            auto_install: false,
            legacy_files: true,
            offline: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ResolveOptions {
    pub global_config: Option<PathBuf>,
    pub profile: Option<String>,
    pub target_file: Option<PathBuf>,
    pub cli_overrides: Vec<ToolSpec>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedConfig {
    pub project_root: Option<PathBuf>,
    pub config_files: Vec<PathBuf>,
    pub tools: BTreeMap<String, ResolvedTool>,
    pub env: BTreeMap<String, String>,
    pub env_files: Vec<PathBuf>,
    pub tasks: BTreeMap<String, TaskConfig>,
    pub settings: EffectiveSettings,
}

pub fn resolve_config(
    start_dir: &Path,
    options: &ResolveOptions,
) -> Result<ResolvedConfig, ConfigError> {
    let mut resolved = ResolvedConfig {
        project_root: None,
        config_files: Vec::new(),
        tools: BTreeMap::new(),
        env: BTreeMap::new(),
        env_files: Vec::new(),
        tasks: BTreeMap::new(),
        settings: EffectiveSettings::default(),
    };

    if let Some(global_path) = &options.global_config
        && global_path.is_file()
    {
        let global_cfg = VitaConfig::load(global_path)?;
        apply_vita_config(
            &mut resolved,
            &global_cfg,
            global_path,
            &ConfigSource::GlobalConfig(global_path.clone()),
            options.profile.as_deref(),
        );
    }

    let chain = ancestor_directories(start_dir);
    for dir in &chain {
        let vita_path = dir.join(CONFIG_FILE_NAME);
        let dir_vita = if vita_path.is_file() {
            Some(VitaConfig::load(&vita_path)?)
        } else {
            None
        };

        let legacy_enabled = dir_vita
            .as_ref()
            .and_then(|cfg| cfg.settings.legacy_files)
            .unwrap_or(resolved.settings.legacy_files);

        if legacy_enabled {
            for entry in discover_legacy_tools(dir)? {
                resolved.project_root = Some(dir.clone());
                resolved.tools.insert(
                    entry.name.clone(),
                    ResolvedTool {
                        name: entry.name,
                        version: entry.version,
                        source: entry.source,
                    },
                );
            }
        }

        if let Some(cfg) = dir_vita {
            resolved.project_root = Some(dir.clone());
            apply_vita_config(
                &mut resolved,
                &cfg,
                &vita_path,
                &ConfigSource::VitaToml(vita_path.clone()),
                options.profile.as_deref(),
            );
        }
    }

    if let Some(target_file) = &options.target_file
        && target_file.is_file()
    {
        for spec in parse_file_directives(target_file)? {
            resolved.tools.insert(
                spec.name.clone(),
                ResolvedTool {
                    name: spec.name,
                    version: spec.version,
                    source: ConfigSource::FileDirective(target_file.clone()),
                },
            );
        }
    }

    for spec in &options.cli_overrides {
        resolved.tools.insert(
            spec.name.clone(),
            ResolvedTool {
                name: spec.name.clone(),
                version: spec.version.clone(),
                source: ConfigSource::CliOverride,
            },
        );
    }

    Ok(resolved)
}

pub fn detect_directory_tools(dir: &Path) -> Result<BTreeMap<String, String>, ConfigError> {
    let mut detected = BTreeMap::new();
    for entry in discover_legacy_tools(dir)? {
        detected.insert(entry.name, entry.version);
    }
    Ok(detected)
}

fn ancestor_directories(start_dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = start_dir.ancestors().map(Path::to_path_buf).collect();
    dirs.reverse();
    dirs
}

fn apply_vita_config(
    resolved: &mut ResolvedConfig,
    cfg: &VitaConfig,
    config_path: &Path,
    source: &ConfigSource,
    profile: Option<&str>,
) {
    resolved.config_files.push(config_path.to_path_buf());

    if let Some(auto_install) = cfg.settings.auto_install {
        resolved.settings.auto_install = auto_install;
    }
    if let Some(legacy_files) = cfg.settings.legacy_files {
        resolved.settings.legacy_files = legacy_files;
    }
    if let Some(offline) = cfg.settings.offline {
        resolved.settings.offline = offline;
    }

    for (name, value) in &cfg.tools {
        let normalized = name.to_ascii_lowercase();
        resolved.tools.insert(
            normalized.clone(),
            ResolvedTool {
                name: normalized,
                version: value.version().to_string(),
                source: source.clone(),
            },
        );
    }

    let base_dir = config_path.parent().unwrap_or_else(|| Path::new("."));
    apply_env_table(
        &cfg.env,
        base_dir,
        &mut resolved.env,
        &mut resolved.env_files,
    );

    for (task_name, task_cfg) in &cfg.tasks {
        resolved.tasks.insert(task_name.clone(), task_cfg.clone());
    }

    if let Some(profile_name) = profile
        && let Some(profile_cfg) = cfg.profiles.get(profile_name)
    {
        for (name, value) in &profile_cfg.tools {
            let normalized = name.to_ascii_lowercase();
            resolved.tools.insert(
                normalized.clone(),
                ResolvedTool {
                    name: normalized,
                    version: value.version().to_string(),
                    source: source.clone(),
                },
            );
        }
        apply_env_table(
            &profile_cfg.env,
            base_dir,
            &mut resolved.env,
            &mut resolved.env_files,
        );
    }
}

fn apply_env_table(
    table: &BTreeMap<String, toml::Value>,
    base_dir: &Path,
    env_out: &mut BTreeMap<String, String>,
    env_files_out: &mut Vec<PathBuf>,
) {
    for (key, value) in table {
        if key == "_"
            && let Some(meta) = value.as_table()
            && let Some(file_val) = meta.get("file")
        {
            match file_val {
                toml::Value::String(single) => env_files_out.push(base_dir.join(single)),
                toml::Value::Array(items) => {
                    for item in items.iter().filter_map(toml::Value::as_str) {
                        env_files_out.push(base_dir.join(item));
                    }
                }
                _ => {}
            }
            continue;
        }

        if let Some(text) = value.as_str() {
            env_out.insert(key.clone(), text.to_string());
        } else if let Some(flag) = value.as_bool() {
            env_out.insert(key.clone(), flag.to_string());
        } else if let Some(num) = value.as_integer() {
            env_out.insert(key.clone(), num.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn resolves_strict_precedence_hierarchy() {
        let temp = tempdir().expect("tempdir");
        let global = temp.path().join("global.toml");
        let workspace = temp.path().join("workspace");
        let project = workspace.join("app");
        fs::create_dir_all(&project).expect("mkdir");

        fs::write(&global, "[tools]\nnode = \"18\"\ngo = \"1.21.0\"\n").expect("write global");
        fs::write(workspace.join("vita.toml"), "[tools]\nnode = \"20\"\n")
            .expect("write workspace");
        fs::write(project.join(".nvmrc"), "21.0.0\n").expect("write nvmrc");
        fs::write(
            project.join("vita.toml"),
            "[tools]\nnode = \"22\"\n\n[env]\nNODE_ENV = \"dev\"\n_.file = \".env\"\n\n[profiles.ci.env]\nNODE_ENV = \"test\"\n",
        )
        .expect("write project");
        let script = project.join("run.js");
        fs::write(&script, "// @vita node=20.18.0\n").expect("write script");

        let resolved = resolve_config(
            &project,
            &ResolveOptions {
                global_config: Some(global),
                profile: Some("ci".to_string()),
                target_file: Some(script.clone()),
                cli_overrides: vec![ToolSpec::new("go", "1.23.4")],
            },
        )
        .expect("resolve");

        assert_eq!(resolved.tools["node"].version, "20.18.0");
        assert_eq!(
            resolved.tools["node"].source,
            ConfigSource::FileDirective(script)
        );
        assert_eq!(resolved.tools["go"].version, "1.23.4");
        assert_eq!(resolved.tools["go"].source, ConfigSource::CliOverride);
        assert_eq!(resolved.env["NODE_ENV"], "test");
        assert_eq!(resolved.env_files, vec![project.join(".env")]);
    }
}
