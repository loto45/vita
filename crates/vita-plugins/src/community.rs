use std::fs;
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use tar::Archive;

use crate::error::PluginError;
use crate::lua_plugin::LuaPlugin;

pub const VFOX_COMMUNITY_INDEX_URL: &str = "https://version-fox.github.io/vfox-plugins/index.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunityPluginEntry {
    pub name: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub homepage: String,
}

pub fn fetch_community_index(client: &Client) -> Result<Vec<CommunityPluginEntry>, PluginError> {
    let mut entries: Vec<CommunityPluginEntry> = client
        .get(VFOX_COMMUNITY_INDEX_URL)
        .send()?
        .error_for_status()?
        .json()?;
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

pub fn search_community_plugins(
    client: &Client,
    query: Option<&str>,
) -> Result<Vec<CommunityPluginEntry>, PluginError> {
    let entries = fetch_community_index(client)?;
    let Some(raw_query) = query.map(str::trim).filter(|q| !q.is_empty()) else {
        return Ok(entries);
    };
    let needle = raw_query.to_ascii_lowercase();
    Ok(entries
        .into_iter()
        .filter(|entry| {
            entry.name.to_ascii_lowercase().contains(&needle)
                || entry.desc.to_ascii_lowercase().contains(&needle)
        })
        .collect())
}

pub fn find_community_plugin(
    client: &Client,
    name: &str,
) -> Result<CommunityPluginEntry, PluginError> {
    let needle = name.trim().to_ascii_lowercase();
    let entries = fetch_community_index(client)?;
    entries
        .into_iter()
        .find(|entry| entry.name.eq_ignore_ascii_case(&needle))
        .ok_or_else(|| PluginError::CommunityPluginNotFound(needle))
}

pub fn parse_github_repo_slug(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim().trim_end_matches('/').trim_end_matches(".git");
    let stripped = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .unwrap_or(trimmed);

    let mut parts = stripped.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() || parts.next().is_some() {
        return None;
    }
    if owner.contains('.') && !trimmed.starts_with("http") {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

pub fn install_github_lua_plugin(
    client: &Client,
    plugins_dir: &Path,
    plugin_name: &str,
    owner: &str,
    repo: &str,
) -> Result<LuaPlugin, PluginError> {
    let tarball_url = format!("https://api.github.com/repos/{owner}/{repo}/tarball");
    let bytes = client
        .get(&tarball_url)
        .send()?
        .error_for_status()?
        .bytes()?;

    let clean_name = plugin_name.trim().to_ascii_lowercase();
    let dest_dir = plugins_dir.join(&clean_name);
    if dest_dir.exists() {
        fs::remove_dir_all(&dest_dir).map_err(|source| PluginError::Io {
            path: dest_dir.clone(),
            source,
        })?;
    }
    fs::create_dir_all(&dest_dir).map_err(|source| PluginError::Io {
        path: dest_dir.clone(),
        source,
    })?;

    extract_tarball_strip_root(&bytes, &dest_dir)?;
    LuaPlugin::load(&dest_dir)
}

fn extract_tarball_strip_root(bytes: &[u8], dest_dir: &Path) -> Result<(), PluginError> {
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|err| PluginError::InvalidManifest {
            path: dest_dir.to_path_buf(),
            message: err.to_string(),
        })?;

    for entry in entries {
        let mut entry = entry.map_err(|err| PluginError::InvalidManifest {
            path: dest_dir.to_path_buf(),
            message: err.to_string(),
        })?;
        let raw_path = entry
            .path()
            .map_err(|err| PluginError::InvalidManifest {
                path: dest_dir.to_path_buf(),
                message: err.to_string(),
            })?
            .into_owned();

        let mut parts = Vec::new();
        for comp in raw_path.components() {
            match comp {
                Component::Normal(part) => parts.push(part),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(PluginError::InvalidManifest {
                        path: dest_dir.to_path_buf(),
                        message: format!("unsafe path in plugin archive: {}", raw_path.display()),
                    });
                }
            }
        }
        if parts.len() <= 1 {
            continue;
        }
        let mut relative = PathBuf::new();
        for part in parts.into_iter().skip(1) {
            relative.push(part);
        }

        let target = dest_dir.join(&relative);
        if entry.header().entry_type().is_dir() {
            fs::create_dir_all(&target).map_err(|source| PluginError::Io {
                path: target,
                source,
            })?;
            continue;
        }
        if entry.header().entry_type().is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|source| PluginError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            let mut out = fs::File::create(&target).map_err(|source| PluginError::Io {
                path: target.clone(),
                source,
            })?;
            io::copy(&mut entry, &mut out).map_err(|source| PluginError::Io {
                path: target,
                source,
            })?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_slugs_and_urls() {
        assert_eq!(
            parse_github_repo_slug("https://github.com/version-fox/vfox-elixir"),
            Some(("version-fox".to_string(), "vfox-elixir".to_string()))
        );
        assert_eq!(
            parse_github_repo_slug("yanecc/vfox-ruby"),
            Some(("yanecc".to_string(), "vfox-ruby".to_string()))
        );
        assert_eq!(parse_github_repo_slug("ruby"), None);
    }
}
