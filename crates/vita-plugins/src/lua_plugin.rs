use std::fs;
use std::path::{Path, PathBuf};

use mlua::{Function, Lua, LuaSerdeExt, MultiValue, Table, Value};
use reqwest::blocking::Client;

use crate::backend::{
    ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo, infer_archive_format,
};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

#[derive(Debug, Clone)]
pub struct LuaPlugin {
    pub name: String,
    pub description: String,
    pub plugin_dir: PathBuf,
}

impl LuaPlugin {
    pub fn load(plugin_dir: &Path) -> Result<Self, PluginError> {
        let metadata_path = plugin_dir.join("metadata.lua");
        if !metadata_path.is_file() {
            return Err(PluginError::InvalidManifest {
                path: metadata_path,
                message: "missing metadata.lua in Lua plugin directory".to_string(),
            });
        }

        let fallback_name = plugin_dir
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("lua-plugin")
            .to_ascii_lowercase();

        let platform = Platform::current(&fallback_name).unwrap_or(Platform {
            os: OsKind::Linux,
            arch: ArchKind::X64,
        });
        let client = Client::new();
        let lua = build_lua_vm(plugin_dir, platform, &client, &fallback_name)?;
        load_plugin_file(&lua, &metadata_path, &fallback_name)?;

        let plugin_table: Table =
            lua.globals()
                .get("PLUGIN")
                .map_err(|err| PluginError::LuaRuntime {
                    plugin: fallback_name.clone(),
                    message: err.to_string(),
                })?;

        let name = plugin_table
            .get::<String>("name")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(fallback_name)
            .to_ascii_lowercase();

        let description = plugin_table
            .get::<String>("description")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| format!("vfox-compatible Lua plugin for {name}"));

        Ok(Self {
            name,
            description,
            plugin_dir: plugin_dir.to_path_buf(),
        })
    }

    fn boot_vm_with_hooks(&self, platform: Platform, client: &Client) -> Result<Lua, PluginError> {
        let lua = build_lua_vm(&self.plugin_dir, platform, client, &self.name)?;
        load_plugin_file(&lua, &self.plugin_dir.join("metadata.lua"), &self.name)?;

        let hooks_dir = self.plugin_dir.join("hooks");
        for hook_name in ["available.lua", "pre_install.lua", "env_keys.lua"] {
            let hook_path = hooks_dir.join(hook_name);
            if hook_path.is_file() {
                load_plugin_file(&lua, &hook_path, &self.name)?;
            }
        }
        Ok(lua)
    }
}

impl ToolBackend for LuaPlugin {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: self.name.clone(),
            description: self.description.clone(),
            source: BackendSource::LuaVfox(self.plugin_dir.clone()),
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let platform = Platform::current(&self.name)?;
        let lua = self.boot_vm_with_hooks(platform, client)?;

        let plugin_table: Table =
            lua.globals()
                .get("PLUGIN")
                .map_err(|err| PluginError::LuaRuntime {
                    plugin: self.name.clone(),
                    message: err.to_string(),
                })?;
        let available_fn: Function =
            plugin_table
                .get("Available")
                .map_err(|err| PluginError::LuaRuntime {
                    plugin: self.name.clone(),
                    message: format!("PLUGIN:Available missing: {err}"),
                })?;

        let ctx = lua.create_table().map_err(|err| PluginError::LuaRuntime {
            plugin: self.name.clone(),
            message: err.to_string(),
        })?;
        let args_tbl = lua.create_table().map_err(|err| PluginError::LuaRuntime {
            plugin: self.name.clone(),
            message: err.to_string(),
        })?;
        let _ = ctx.set("args", args_tbl);

        let result: Table =
            available_fn
                .call((plugin_table, ctx))
                .map_err(|err| PluginError::LuaRuntime {
                    plugin: self.name.clone(),
                    message: err.to_string(),
                })?;

        let mut versions = Vec::new();
        for pair in result.sequence_values::<Table>() {
            let entry = pair.map_err(|err| PluginError::LuaRuntime {
                plugin: self.name.clone(),
                message: err.to_string(),
            })?;
            let Ok(version) = entry.get::<String>("version") else {
                continue;
            };
            let cleaned = version
                .trim()
                .strip_prefix('v')
                .unwrap_or(version.trim())
                .to_string();
            if cleaned.is_empty() {
                continue;
            }
            let note = entry
                .get::<String>("note")
                .ok()
                .filter(|n| !n.trim().is_empty());
            let lts = note
                .as_deref()
                .is_some_and(|n| n.to_ascii_lowercase().contains("lts"))
                .then_some(note)
                .flatten();
            let prerelease = cleaned.contains('-')
                || cleaned.contains("alpha")
                || cleaned.contains("beta")
                || cleaned.contains("rc");
            versions.push(RemoteVersion {
                version: cleaned,
                lts,
                prerelease,
            });
        }

        versions.sort_by(|a, b| compare_version_strings(&a.version, &b.version));
        Ok(versions)
    }

    fn resolve_artifact(
        &self,
        client: &Client,
        version: &str,
        platform: Platform,
    ) -> Result<ArtifactSpec, PluginError> {
        let lua = self.boot_vm_with_hooks(platform, client)?;
        let plugin_table: Table =
            lua.globals()
                .get("PLUGIN")
                .map_err(|err| PluginError::LuaRuntime {
                    plugin: self.name.clone(),
                    message: err.to_string(),
                })?;
        let pre_install_fn: Function =
            plugin_table
                .get("PreInstall")
                .map_err(|err| PluginError::LuaRuntime {
                    plugin: self.name.clone(),
                    message: format!("PLUGIN:PreInstall missing: {err}"),
                })?;

        let ctx = lua.create_table().map_err(|err| PluginError::LuaRuntime {
            plugin: self.name.clone(),
            message: err.to_string(),
        })?;
        ctx.set("version", version)
            .map_err(|err| PluginError::LuaRuntime {
                plugin: self.name.clone(),
                message: err.to_string(),
            })?;

        let result: Table =
            pre_install_fn
                .call((plugin_table, ctx))
                .map_err(|err| PluginError::LuaRuntime {
                    plugin: self.name.clone(),
                    message: err.to_string(),
                })?;

        let url: String = result.get("url").map_err(|err| PluginError::LuaRuntime {
            plugin: self.name.clone(),
            message: format!("PreInstall did not return 'url': {err}"),
        })?;
        let sha256 = result
            .get::<String>("sha256")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| v.to_ascii_lowercase());

        let filename = url
            .split('?')
            .next()
            .unwrap_or(&url)
            .rsplit('/')
            .next()
            .filter(|part| !part.is_empty())
            .unwrap_or(&self.name)
            .to_string();

        let format = infer_archive_format(&filename);
        let strip_components = usize::from(format != ArchiveFormat::RawBinary);
        let binary_name = (format == ArchiveFormat::RawBinary).then(|| self.name.clone());

        Ok(ArtifactSpec {
            url,
            filename,
            sha256,
            format,
            strip_components,
            bin_paths: vec!["bin".to_string(), ".".to_string()],
            binary_name,
        })
    }
}

fn build_lua_vm(
    plugin_dir: &Path,
    platform: Platform,
    client: &Client,
    plugin_name: &str,
) -> Result<Lua, PluginError> {
    let lua = Lua::new();
    let map_err = |err: mlua::Error| PluginError::LuaRuntime {
        plugin: plugin_name.to_string(),
        message: err.to_string(),
    };

    configure_package_path(&lua, plugin_dir).map_err(map_err)?;
    register_runtime_globals(&lua, plugin_dir, platform).map_err(map_err)?;
    register_http_module(&lua, client.clone()).map_err(map_err)?;
    register_json_module(&lua).map_err(map_err)?;
    register_strings_module(&lua).map_err(map_err)?;
    register_file_module(&lua).map_err(map_err)?;

    Ok(lua)
}

fn load_plugin_file(lua: &Lua, path: &Path, plugin_name: &str) -> Result<(), PluginError> {
    let code = fs::read_to_string(path).map_err(|source| PluginError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    lua.load(&code)
        .set_name(path.to_string_lossy().as_ref())
        .exec()
        .map_err(|err| PluginError::LuaRuntime {
            plugin: plugin_name.to_string(),
            message: err.to_string(),
        })
}

fn configure_package_path(lua: &Lua, plugin_dir: &Path) -> mlua::Result<()> {
    let package: Table = lua.globals().get("package")?;
    let current: String = package.get("path")?;
    let root = plugin_dir.to_string_lossy();
    let extra = format!("{root}/?.lua;{root}/lib/?.lua;{root}/hooks/?.lua;{current}");
    package.set("path", extra)
}

fn register_runtime_globals(lua: &Lua, plugin_dir: &Path, platform: Platform) -> mlua::Result<()> {
    let os_type = match platform.os {
        OsKind::Linux => "linux",
        OsKind::Macos => "darwin",
        OsKind::Windows => "windows",
    };
    let arch_type = match platform.arch {
        ArchKind::X64 => "amd64",
        ArchKind::Arm64 => "arm64",
    };

    let runtime = lua.create_table()?;
    runtime.set("osType", os_type)?;
    runtime.set("archType", arch_type)?;
    runtime.set("version", "0.6.0")?;
    runtime.set("pluginDirPath", plugin_dir.to_string_lossy().as_ref())?;

    let globals = lua.globals();
    globals.set("RUNTIME", runtime)?;
    globals.set("OS_TYPE", os_type)?;
    globals.set("ARCH_TYPE", arch_type)?;
    globals.set("PLUGIN", lua.create_table()?)?;
    Ok(())
}

fn register_http_module(lua: &Lua, client: Client) -> mlua::Result<()> {
    let http_tbl = lua.create_table()?;
    let get_client = client.clone();
    let get_fn = lua.create_function(move |lua_ctx, req: Table| {
        execute_lua_http(lua_ctx, &get_client, &req, false)
    })?;
    let head_fn = lua.create_function(move |lua_ctx, req: Table| {
        execute_lua_http(lua_ctx, &client, &req, true)
    })?;

    http_tbl.set("get", get_fn)?;
    http_tbl.set("head", head_fn)?;

    let loaded: Table = lua.globals().get::<Table>("package")?.get("loaded")?;
    loaded.set("http", http_tbl)?;
    Ok(())
}

fn execute_lua_http(
    lua: &Lua,
    client: &Client,
    req: &Table,
    is_head: bool,
) -> mlua::Result<(Value, Value)> {
    let url: String = req.get("url")?;
    let mut builder = if is_head {
        client.head(&url)
    } else {
        client.get(&url)
    };

    if let Ok(headers) = req.get::<Table>("headers") {
        for (key, value) in headers.pairs::<String, String>().flatten() {
            builder = builder.header(key, value);
        }
    }

    let response = match builder.send() {
        Ok(resp) => resp,
        Err(err) => {
            return Ok((
                Value::Nil,
                Value::String(lua.create_string(err.to_string())?),
            ));
        }
    };

    let status_code = response.status().as_u16();
    let headers_tbl = lua.create_table()?;
    for (name, value) in response.headers() {
        if let Ok(text) = value.to_str() {
            headers_tbl.set(name.as_str(), text)?;
        }
    }

    let body = if is_head {
        String::new()
    } else {
        response.text().unwrap_or_default()
    };

    let resp_tbl = lua.create_table()?;
    resp_tbl.set("status_code", status_code)?;
    resp_tbl.set("headers", headers_tbl)?;
    resp_tbl.set("body", body)?;

    Ok((Value::Table(resp_tbl), Value::Nil))
}

fn register_json_module(lua: &Lua) -> mlua::Result<()> {
    let json_tbl = lua.create_table()?;

    let decode_fn = lua.create_function(|lua_ctx, raw: String| {
        let parsed: serde_json::Value =
            serde_json::from_str(&raw).map_err(mlua::Error::external)?;
        lua_ctx.to_value(&parsed)
    })?;

    let encode_fn = lua.create_function(|lua_ctx, value: Value| {
        let json_val: serde_json::Value = lua_ctx.from_value(value)?;
        serde_json::to_string(&json_val).map_err(mlua::Error::external)
    })?;

    json_tbl.set("decode", decode_fn)?;
    json_tbl.set("encode", encode_fn)?;

    let loaded: Table = lua.globals().get::<Table>("package")?.get("loaded")?;
    loaded.set("json", json_tbl)?;
    Ok(())
}

fn register_strings_module(lua: &Lua) -> mlua::Result<()> {
    let strings_tbl = lua.create_table()?;

    strings_tbl.set(
        "split",
        lua.create_function(|lua_ctx, (input, sep): (String, String)| {
            let tbl = lua_ctx.create_table()?;
            for (idx, part) in input.split(&sep).enumerate() {
                tbl.set(idx + 1, part)?;
            }
            Ok(tbl)
        })?,
    )?;

    strings_tbl.set(
        "trim",
        lua.create_function(|_, (input, cutset): (String, String)| {
            let chars: Vec<char> = cutset.chars().collect();
            Ok(input.trim_matches(chars.as_slice()).to_string())
        })?,
    )?;

    strings_tbl.set(
        "trim_space",
        lua.create_function(|_, input: String| Ok(input.trim().to_string()))?,
    )?;

    strings_tbl.set(
        "has_prefix",
        lua.create_function(|_, (input, prefix): (String, String)| Ok(input.starts_with(&prefix)))?,
    )?;

    strings_tbl.set(
        "has_suffix",
        lua.create_function(|_, (input, suffix): (String, String)| Ok(input.ends_with(&suffix)))?,
    )?;

    strings_tbl.set(
        "contains",
        lua.create_function(|_, (input, sub): (String, String)| Ok(input.contains(&sub)))?,
    )?;

    strings_tbl.set(
        "join",
        lua.create_function(|_, (tbl, sep): (Table, String)| {
            let items: Vec<String> = tbl
                .sequence_values::<String>()
                .filter_map(Result::ok)
                .collect();
            Ok(items.join(&sep))
        })?,
    )?;

    let loaded: Table = lua.globals().get::<Table>("package")?.get("loaded")?;
    loaded.set("strings", strings_tbl)?;
    Ok(())
}

fn register_file_module(lua: &Lua) -> mlua::Result<()> {
    let file_tbl = lua.create_table()?;

    file_tbl.set(
        "exists",
        lua.create_function(|_, path: String| Ok(Path::new(&path).exists()))?,
    )?;

    file_tbl.set(
        "read",
        lua.create_function(|_, path: String| Ok(fs::read_to_string(&path).ok()))?,
    )?;

    file_tbl.set(
        "join_path",
        lua.create_function(|_, parts: MultiValue| {
            let mut path = PathBuf::new();
            for item in parts {
                if let Value::String(text) = item {
                    path.push(text.to_str()?.as_ref());
                }
            }
            Ok(path.to_string_lossy().to_string())
        })?,
    )?;

    let loaded: Table = lua.globals().get::<Table>("package")?.get("loaded")?;
    loaded.set("file", file_tbl)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn executes_vfox_compatible_lua_plugin_hooks() {
        let temp = tempdir().expect("tempdir");
        let plugin_dir = temp.path().join("sample-lang");
        let hooks_dir = plugin_dir.join("hooks");
        fs::create_dir_all(&hooks_dir).expect("mkdir hooks");

        fs::write(
            plugin_dir.join("metadata.lua"),
            r#"
PLUGIN = {
    name = "samplelang",
    version = "0.1.0",
    description = "Sample Lua vfox plugin"
}
"#,
        )
        .expect("write metadata");

        fs::write(
            hooks_dir.join("available.lua"),
            r#"
local json = require("json")
local strings = require("strings")
function PLUGIN:Available(ctx)
    local data = json.decode('["1.0.0", "2.1.0"]')
    local res = {}
    for _, v in ipairs(data) do
        table.insert(res, { version = strings.trim_space(v), note = "LTS" })
    end
    return res
end
"#,
        )
        .expect("write available");

        fs::write(
            hooks_dir.join("pre_install.lua"),
            r#"
function PLUGIN:PreInstall(ctx)
    return {
        version = ctx.version,
        url = "https://example.invalid/samplelang-" .. ctx.version .. "-" .. RUNTIME.osType .. "-" .. RUNTIME.archType .. ".tar.gz",
        sha256 = "abcdef123456"
    }
end
"#,
        )
        .expect("write pre_install");

        let plugin = LuaPlugin::load(&plugin_dir).expect("load lua plugin");
        assert_eq!(plugin.name, "samplelang");

        let client = Client::new();
        let versions = plugin.list_remote_versions(&client).expect("list versions");
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[1].version, "2.1.0");
        assert_eq!(versions[1].lts.as_deref(), Some("LTS"));

        let artifact = plugin
            .resolve_artifact(
                &client,
                "2.1.0",
                Platform {
                    os: OsKind::Linux,
                    arch: ArchKind::X64,
                },
            )
            .expect("pre_install");
        assert_eq!(
            artifact.url,
            "https://example.invalid/samplelang-2.1.0-linux-amd64.tar.gz"
        );
        assert_eq!(artifact.sha256.as_deref(), Some("abcdef123456"));
    }
}
