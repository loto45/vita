use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::ConfigError;
use crate::schema::is_valid_tool_name;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "path", rename_all = "snake_case")]
pub enum ConfigSource {
    VitaToml(PathBuf),
    MiseToml(PathBuf),
    ToolVersions(PathBuf),
    LegacyFile(PathBuf),
    FileDirective(PathBuf),
    GlobalConfig(PathBuf),
    CliOverride,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyToolEntry {
    pub name: String,
    pub version: String,
    pub source: ConfigSource,
}

const SINGLE_VERSION_FILES: [(&str, &str); 13] = [
    (".nvmrc", "node"),
    (".node-version", "node"),
    (".go-version", "go"),
    (".python-version", "python"),
    (".ruby-version", "ruby"),
    (".java-version", "java"),
    (".bun-version", "bun"),
    (".deno-version", "deno"),
    (".zig-version", "zig"),
    (".php-version", "php"),
    (".elixir-version", "elixir"),
    (".erlang-version", "erlang"),
    (".dart-version", "dart"),
];

pub fn discover_legacy_tools(dir: &Path) -> Result<Vec<LegacyToolEntry>, ConfigError> {
    let mut entries = Vec::new();

    collect_package_json_node(dir, &mut entries)?;
    collect_go_mod(dir, &mut entries)?;
    collect_rust_toolchain(dir, &mut entries)?;
    collect_dotnet_global_json(dir, &mut entries)?;
    collect_sdkmanrc(dir, &mut entries)?;

    for (filename, tool) in SINGLE_VERSION_FILES {
        collect_single_version_file(dir, filename, tool, &mut entries)?;
    }

    collect_tool_versions(dir, &mut entries)?;
    collect_mise_toml(dir, ".mise.toml", &mut entries)?;
    collect_mise_toml(dir, "mise.toml", &mut entries)?;

    Ok(entries)
}

fn collect_single_version_file(
    dir: &Path,
    filename: &str,
    tool: &str,
    entries: &mut Vec<LegacyToolEntry>,
) -> Result<(), ConfigError> {
    let path = dir.join(filename);
    if !path.is_file() {
        return Ok(());
    }
    let content = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;
    if let Some(version) = first_meaningful_line(&content) {
        entries.push(LegacyToolEntry {
            name: tool.to_string(),
            version: normalize_legacy_version(&version),
            source: ConfigSource::LegacyFile(path),
        });
    }
    Ok(())
}

fn collect_rust_toolchain(
    dir: &Path,
    entries: &mut Vec<LegacyToolEntry>,
) -> Result<(), ConfigError> {
    let toml_path = dir.join("rust-toolchain.toml");
    if toml_path.is_file() {
        let content = fs::read_to_string(&toml_path).map_err(|source| ConfigError::Io {
            path: toml_path.clone(),
            source,
        })?;
        let parsed: toml::Value =
            toml::from_str(&content).map_err(|source| ConfigError::TomlParse {
                path: toml_path.clone(),
                source: Box::new(source),
            })?;
        if let Some(channel) = parsed
            .get("toolchain")
            .and_then(|v| v.get("channel"))
            .and_then(toml::Value::as_str)
            && !channel.trim().is_empty()
        {
            entries.push(LegacyToolEntry {
                name: "rust".to_string(),
                version: normalize_rust_channel(channel),
                source: ConfigSource::LegacyFile(toml_path),
            });
            return Ok(());
        }
    }

    let plain_path = dir.join("rust-toolchain");
    if plain_path.is_file() {
        let content = fs::read_to_string(&plain_path).map_err(|source| ConfigError::Io {
            path: plain_path.clone(),
            source,
        })?;
        if let Some(channel) = first_meaningful_line(&content) {
            entries.push(LegacyToolEntry {
                name: "rust".to_string(),
                version: normalize_rust_channel(&channel),
                source: ConfigSource::LegacyFile(plain_path),
            });
        }
    }
    Ok(())
}

fn collect_dotnet_global_json(
    dir: &Path,
    entries: &mut Vec<LegacyToolEntry>,
) -> Result<(), ConfigError> {
    let path = dir.join("global.json");
    if !path.is_file() {
        return Ok(());
    }
    let content = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&content) else {
        return Ok(());
    };
    if let Some(version) = parsed
        .pointer("/sdk/version")
        .and_then(serde_json::Value::as_str)
        && !version.trim().is_empty()
    {
        entries.push(LegacyToolEntry {
            name: "dotnet".to_string(),
            version: version.trim().to_string(),
            source: ConfigSource::LegacyFile(path),
        });
    }
    Ok(())
}

fn collect_sdkmanrc(dir: &Path, entries: &mut Vec<LegacyToolEntry>) -> Result<(), ConfigError> {
    let path = dir.join(".sdkmanrc");
    if !path.is_file() {
        return Ok(());
    }
    let content = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((raw_tool, raw_ver)) = trimmed.split_once('=') else {
            continue;
        };
        let tool = canonical_tool_alias(raw_tool);
        let ver = raw_ver.trim().split('-').next().unwrap_or(raw_ver.trim());
        if is_valid_tool_name(&tool) && !ver.is_empty() {
            entries.push(LegacyToolEntry {
                name: tool,
                version: ver.to_string(),
                source: ConfigSource::LegacyFile(path.clone()),
            });
        }
    }
    Ok(())
}

fn collect_tool_versions(
    dir: &Path,
    entries: &mut Vec<LegacyToolEntry>,
) -> Result<(), ConfigError> {
    let path = dir.join(".tool-versions");
    if !path.is_file() {
        return Ok(());
    }
    let content = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;

    for raw_line in content.lines() {
        let stripped = raw_line.split('#').next().unwrap_or("").trim();
        if stripped.is_empty() {
            continue;
        }
        let mut parts = stripped.split_whitespace();
        let Some(raw_tool) = parts.next() else {
            continue;
        };
        let Some(raw_version) = parts.next() else {
            continue;
        };
        let tool = canonical_tool_alias(raw_tool);
        if is_valid_tool_name(&tool) {
            entries.push(LegacyToolEntry {
                name: tool,
                version: normalize_legacy_version(raw_version),
                source: ConfigSource::ToolVersions(path.clone()),
            });
        }
    }

    Ok(())
}

fn collect_mise_toml(
    dir: &Path,
    filename: &str,
    entries: &mut Vec<LegacyToolEntry>,
) -> Result<(), ConfigError> {
    let path = dir.join(filename);
    if !path.is_file() {
        return Ok(());
    }
    let content = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;
    let parsed: toml::Value =
        toml::from_str(&content).map_err(|source| ConfigError::TomlParse {
            path: path.clone(),
            source: Box::new(source),
        })?;

    let Some(tools) = parsed.get("tools").and_then(toml::Value::as_table) else {
        return Ok(());
    };

    for (raw_tool, value) in tools {
        let version = match value {
            toml::Value::String(ver) => Some(ver.clone()),
            toml::Value::Array(items) => items
                .first()
                .and_then(toml::Value::as_str)
                .map(str::to_string),
            toml::Value::Table(table) => table
                .get("version")
                .and_then(toml::Value::as_str)
                .map(str::to_string),
            _ => None,
        };
        let tool = canonical_tool_alias(raw_tool);
        if let Some(version) = version
            && is_valid_tool_name(&tool)
            && !version.trim().is_empty()
        {
            entries.push(LegacyToolEntry {
                name: tool,
                version: normalize_legacy_version(&version),
                source: ConfigSource::MiseToml(path.clone()),
            });
        }
    }

    Ok(())
}

fn collect_go_mod(dir: &Path, entries: &mut Vec<LegacyToolEntry>) -> Result<(), ConfigError> {
    let path = dir.join("go.mod");
    if !path.is_file() {
        return Ok(());
    }
    let content = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("toolchain ")
            && let Some(ver) = rest.trim().strip_prefix("go")
        {
            entries.push(LegacyToolEntry {
                name: "go".to_string(),
                version: ver.trim().to_string(),
                source: ConfigSource::LegacyFile(path),
            });
            return Ok(());
        }
        if let Some(rest) = trimmed.strip_prefix("go ") {
            let ver = rest.trim();
            if !ver.is_empty() {
                entries.push(LegacyToolEntry {
                    name: "go".to_string(),
                    version: ver.to_string(),
                    source: ConfigSource::LegacyFile(path),
                });
                return Ok(());
            }
        }
    }

    Ok(())
}

fn collect_package_json_node(
    dir: &Path,
    entries: &mut Vec<LegacyToolEntry>,
) -> Result<(), ConfigError> {
    let path = dir.join("package.json");
    if !path.is_file() {
        return Ok(());
    }
    let content = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;
    let parsed: serde_json::Value =
        serde_json::from_str(&content).map_err(|source| ConfigError::JsonParse {
            path: path.clone(),
            source,
        })?;

    let version = parsed
        .pointer("/volta/node")
        .and_then(serde_json::Value::as_str)
        .or_else(|| {
            parsed
                .pointer("/engines/node")
                .and_then(serde_json::Value::as_str)
        });

    if let Some(version) = version
        && !version.trim().is_empty()
    {
        entries.push(LegacyToolEntry {
            name: "node".to_string(),
            version: normalize_legacy_version(version),
            source: ConfigSource::LegacyFile(path),
        });
    }

    Ok(())
}

fn first_meaningful_line(content: &str) -> Option<String> {
    content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
}

fn normalize_rust_channel(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("stable") {
        "latest".to_string()
    } else {
        trimmed.to_string()
    }
}

fn normalize_legacy_version(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(stripped) = trimmed.strip_prefix("lts/") {
        return if stripped == "*" {
            "lts".to_string()
        } else {
            stripped.to_ascii_lowercase()
        };
    }
    trimmed.strip_prefix('v').unwrap_or(trimmed).to_string()
}

fn canonical_tool_alias(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "nodejs" => "node".to_string(),
        "golang" => "go".to_string(),
        "python3" => "python".to_string(),
        "jdk" | "openjdk" => "java".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn discovers_multi_language_legacy_files() {
        let temp = tempdir().expect("tempdir");
        fs::write(temp.path().join(".nvmrc"), "v22.11.0\n").expect("write nvmrc");
        fs::write(temp.path().join("go.mod"), "module demo\n\ngo 1.23.4\n").expect("write go.mod");
        fs::write(
            temp.path().join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.85.0\"\n",
        )
        .expect("write rust-toolchain");
        fs::write(temp.path().join(".ruby-version"), "3.3.6\n").expect("write ruby");
        fs::write(temp.path().join(".zig-version"), "0.14.0\n").expect("write zig");
        fs::write(
            temp.path().join("global.json"),
            "{\"sdk\": {\"version\": \"9.0.100\"}}\n",
        )
        .expect("write global.json");
        fs::write(temp.path().join(".sdkmanrc"), "java=21.0.5-tem\n").expect("write sdkmanrc");
        fs::write(
            temp.path().join(".tool-versions"),
            "nodejs 20.18.0\npython 3.12.7\n",
        )
        .expect("write tool-versions");

        let entries = discover_legacy_tools(temp.path()).expect("discover legacy");
        assert!(
            entries
                .iter()
                .any(|e| e.name == "rust" && e.version == "1.85.0")
        );
        assert!(
            entries
                .iter()
                .any(|e| e.name == "ruby" && e.version == "3.3.6")
        );
        assert!(
            entries
                .iter()
                .any(|e| e.name == "zig" && e.version == "0.14.0")
        );
        assert!(
            entries
                .iter()
                .any(|e| e.name == "dotnet" && e.version == "9.0.100")
        );
        assert!(
            entries
                .iter()
                .any(|e| e.name == "java" && e.version == "21.0.5")
        );
    }
}
