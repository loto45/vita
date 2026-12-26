use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use reqwest::blocking::Client;

use crate::backend::{BackendSource, ToolBackend, ToolInfo};
use crate::builtin_catalog::load_builtin_catalog;
use crate::bun::BunBackend;
use crate::community::{find_community_plugin, install_github_lua_plugin, parse_github_repo_slug};
use crate::declarative::{DeclarativePlugin, render_plugin_template};
use crate::deno::DenoBackend;
use crate::error::PluginError;
use crate::golang::GoBackend;
use crate::java::JavaBackend;
use crate::lua_plugin::LuaPlugin;
use crate::node::NodeBackend;
use crate::python::PythonBackend;
use crate::rust_lang::RustBackend;
use crate::zig::ZigBackend;

pub struct PluginRegistry {
    plugins_dir: PathBuf,
    backends: BTreeMap<String, Arc<dyn ToolBackend>>,
}

impl PluginRegistry {
    pub fn load(plugins_dir: &Path) -> Result<Self, PluginError> {
        let mut backends: BTreeMap<String, Arc<dyn ToolBackend>> = BTreeMap::new();

        for (name, plugin) in load_builtin_catalog() {
            backends.insert(name, Arc::new(plugin));
        }

        backends.insert("bun".to_string(), Arc::new(BunBackend));
        backends.insert("deno".to_string(), Arc::new(DenoBackend));
        backends.insert("go".to_string(), Arc::new(GoBackend));
        backends.insert("java".to_string(), Arc::new(JavaBackend));
        backends.insert("node".to_string(), Arc::new(NodeBackend));
        backends.insert("python".to_string(), Arc::new(PythonBackend));
        backends.insert("rust".to_string(), Arc::new(RustBackend));
        backends.insert("zig".to_string(), Arc::new(ZigBackend));

        if plugins_dir.is_dir() {
            let entries = fs::read_dir(plugins_dir).map_err(|source| PluginError::Io {
                path: plugins_dir.to_path_buf(),
                source,
            })?;
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if path.is_file()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
                {
                    let plugin = DeclarativePlugin::load(&path)?;
                    let key = plugin.manifest.name.to_ascii_lowercase();
                    backends.insert(key, Arc::new(plugin));
                } else if path.is_dir() && path.join("metadata.lua").is_file() {
                    let plugin = LuaPlugin::load(&path)?;
                    let key = plugin.name.to_ascii_lowercase();
                    backends.insert(key, Arc::new(plugin));
                }
            }
        }

        Ok(Self {
            plugins_dir: plugins_dir.to_path_buf(),
            backends,
        })
    }

    pub fn get(&self, name: &str) -> Result<Arc<dyn ToolBackend>, PluginError> {
        let normalized = canonical_name(name);
        self.backends
            .get(&normalized)
            .cloned()
            .ok_or_else(|| PluginError::UnknownTool(name.to_string()))
    }

    pub fn get_or_install_community(
        &mut self,
        name: &str,
        client: &Client,
        offline: bool,
    ) -> Result<Arc<dyn ToolBackend>, PluginError> {
        if let Ok(existing) = self.get(name) {
            return Ok(existing);
        }
        if offline {
            return Err(PluginError::UnknownTool(name.to_string()));
        }

        let normalized = canonical_name(name);
        let entry = find_community_plugin(client, &normalized)?;
        let (owner, repo) = parse_github_repo_slug(&entry.homepage).ok_or_else(|| {
            PluginError::InvalidManifest {
                path: PathBuf::from(&entry.homepage),
                message: format!(
                    "community plugin '{}' homepage is not a GitHub repository",
                    entry.name
                ),
            }
        })?;

        let lua_plugin =
            install_github_lua_plugin(client, &self.plugins_dir, &entry.name, &owner, &repo)?;
        let key = lua_plugin.name.to_ascii_lowercase();
        let arc: Arc<dyn ToolBackend> = Arc::new(lua_plugin);
        self.backends.insert(key, Arc::clone(&arc));
        Ok(arc)
    }

    pub fn list(&self) -> Vec<ToolInfo> {
        self.backends
            .values()
            .map(|backend| backend.info())
            .collect()
    }

    pub fn add_from_source(
        &mut self,
        source: &str,
        client: &Client,
    ) -> Result<ToolInfo, PluginError> {
        let local_path = Path::new(source);
        if local_path.is_dir() && local_path.join("metadata.lua").is_file() {
            return self.install_local_lua_dir(local_path);
        }

        if local_path.is_file()
            || (source.starts_with("http://") || source.starts_with("https://"))
                && Path::new(source)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
        {
            return self.install_toml_source(source, client);
        }

        if let Some((owner, repo)) = parse_github_repo_slug(source) {
            let inferred_name = repo
                .strip_prefix("vfox-")
                .or_else(|| repo.strip_prefix("vita-"))
                .unwrap_or(&repo)
                .to_ascii_lowercase();
            let plugin = install_github_lua_plugin(
                client,
                &self.plugins_dir,
                &inferred_name,
                &owner,
                &repo,
            )?;
            let info = plugin.info();
            self.backends
                .insert(plugin.name.to_ascii_lowercase(), Arc::new(plugin));
            return Ok(info);
        }

        let entry = find_community_plugin(client, &canonical_name(source))?;
        let (owner, repo) = parse_github_repo_slug(&entry.homepage).ok_or_else(|| {
            PluginError::InvalidManifest {
                path: PathBuf::from(&entry.homepage),
                message: format!("unsupported homepage '{}'", entry.homepage),
            }
        })?;
        let plugin =
            install_github_lua_plugin(client, &self.plugins_dir, &entry.name, &owner, &repo)?;
        let info = plugin.info();
        self.backends
            .insert(plugin.name.to_ascii_lowercase(), Arc::new(plugin));
        Ok(info)
    }

    pub fn remove(&mut self, name: &str) -> Result<PathBuf, PluginError> {
        let normalized = canonical_name(name);
        let backend = self
            .backends
            .get(&normalized)
            .ok_or_else(|| PluginError::UnknownTool(name.to_string()))?;

        match backend.info().source {
            BackendSource::Native | BackendSource::BuiltinCatalog => {
                Err(PluginError::CannotRemoveBuiltin(normalized))
            }
            BackendSource::DeclarativeToml(path) => {
                if path.exists() {
                    fs::remove_file(&path).map_err(|source| PluginError::Io {
                        path: path.clone(),
                        source,
                    })?;
                }
                self.backends.remove(&normalized);
                Ok(path)
            }
            BackendSource::LuaVfox(dir) => {
                if dir.exists() {
                    fs::remove_dir_all(&dir).map_err(|source| PluginError::Io {
                        path: dir.clone(),
                        source,
                    })?;
                }
                self.backends.remove(&normalized);
                Ok(dir)
            }
        }
    }

    pub fn scaffold_plugin(
        &self,
        name: &str,
        output_dir: Option<&Path>,
    ) -> Result<PathBuf, PluginError> {
        let clean = name.trim().to_ascii_lowercase();
        let dir = output_dir.unwrap_or(&self.plugins_dir);
        fs::create_dir_all(dir).map_err(|source| PluginError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let dest = dir.join(format!("{clean}.toml"));
        let content = render_plugin_template(&clean);
        fs::write(&dest, content).map_err(|source| PluginError::Io {
            path: dest.clone(),
            source,
        })?;
        Ok(dest)
    }

    fn install_toml_source(
        &mut self,
        source: &str,
        client: &Client,
    ) -> Result<ToolInfo, PluginError> {
        let raw_manifest = if source.starts_with("http://") || source.starts_with("https://") {
            client.get(source).send()?.error_for_status()?.text()?
        } else {
            let path = Path::new(source);
            fs::read_to_string(path).map_err(|io_err| PluginError::Io {
                path: path.to_path_buf(),
                source: io_err,
            })?
        };

        let preview = DeclarativePlugin::from_str_with_path(&raw_manifest, PathBuf::from(source))?;
        let name = preview.manifest.name.to_ascii_lowercase();

        fs::create_dir_all(&self.plugins_dir).map_err(|io_err| PluginError::Io {
            path: self.plugins_dir.clone(),
            source: io_err,
        })?;

        let dest = self.plugins_dir.join(format!("{name}.toml"));
        fs::write(&dest, &raw_manifest).map_err(|io_err| PluginError::Io {
            path: dest.clone(),
            source: io_err,
        })?;

        let loaded = DeclarativePlugin::load(&dest)?;
        let info = loaded.info();
        self.backends.insert(name, Arc::new(loaded));
        Ok(info)
    }

    fn install_local_lua_dir(&mut self, source_dir: &Path) -> Result<ToolInfo, PluginError> {
        let preview = LuaPlugin::load(source_dir)?;
        let dest_dir = self.plugins_dir.join(&preview.name);
        if dest_dir.exists() {
            fs::remove_dir_all(&dest_dir).map_err(|source| PluginError::Io {
                path: dest_dir.clone(),
                source,
            })?;
        }
        copy_dir_recursive(source_dir, &dest_dir)?;
        let loaded = LuaPlugin::load(&dest_dir)?;
        let info = loaded.info();
        self.backends
            .insert(loaded.name.to_ascii_lowercase(), Arc::new(loaded));
        Ok(info)
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), PluginError> {
    fs::create_dir_all(dst).map_err(|source| PluginError::Io {
        path: dst.to_path_buf(),
        source,
    })?;
    let entries = fs::read_dir(src).map_err(|source| PluginError::Io {
        path: src.to_path_buf(),
        source,
    })?;
    for entry in entries.filter_map(Result::ok) {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            fs::copy(&from, &to).map_err(|source| PluginError::Io { path: to, source })?;
        }
    }
    Ok(())
}

pub fn canonical_name(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "nodejs" => "node".to_string(),
        "golang" => "go".to_string(),
        "python3" | "py" => "python".to_string(),
        "jdk" | "openjdk" | "temurin" => "java".to_string(),
        "rustc" => "rust".to_string(),
        "csharp" => "dotnet".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn loads_all_native_catalog_toml_and_lua_plugins() {
        let temp = tempdir().expect("tempdir");
        let plugins_dir = temp.path().join("plugins");
        let mut registry = PluginRegistry::load(&plugins_dir).expect("load registry");

        for tool in [
            "node", "go", "python", "bun", "deno", "java", "zig", "rust", "kotlin", "gleam", "uv",
            "jq", "just",
        ] {
            assert!(registry.get(tool).is_ok(), "missing {tool}");
        }
        assert!(registry.remove("python").is_err());

        let scaffolded = registry
            .scaffold_plugin("demo", Some(temp.path()))
            .expect("scaffold");
        let client = Client::new();
        let added = registry
            .add_from_source(&scaffolded.to_string_lossy(), &client)
            .expect("add toml plugin");
        assert_eq!(added.name, "demo");

        let removed = registry.remove("demo").expect("remove plugin");
        assert!(!removed.exists());

        let lua_src = temp.path().join("my-lua-lang");
        fs::create_dir_all(&lua_src).expect("mkdir lua");
        fs::write(
            lua_src.join("metadata.lua"),
            "PLUGIN = { name = \"mylang\", description = \"Test\" }\n",
        )
        .expect("write metadata");
        let added_lua = registry
            .add_from_source(&lua_src.to_string_lossy(), &client)
            .expect("add lua dir");
        assert_eq!(added_lua.name, "mylang");
        assert!(registry.remove("mylang").is_ok());
    }
}
