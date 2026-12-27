use std::env;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tar::Archive;
use vita_env::{SHIM_BINARY_NAME, ShellKind, VITA_BINARY_NAME, VitaPaths};
use zip::ZipArchive;

use crate::error::CoreError;

pub const DEFAULT_RELEASE_REPO: &str = "loto45/vita";
const CHECKSUM_ASSET_NAME: &str = "SHA256SUMS.txt";

#[derive(Debug, Clone)]
pub struct SelfUpdateOptions {
    pub repo: String,
    pub target_version: Option<String>,
    pub check_only: bool,
}

impl Default for SelfUpdateOptions {
    fn default() -> Self {
        let repo = env::var("VITA_REPO")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_RELEASE_REPO.to_string());

        Self {
            repo,
            target_version: None,
            check_only: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelfUpdateReport {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub updated: bool,
    pub asset_name: String,
    pub checksum_verified: bool,
    pub installed_binaries: Vec<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct ReleasePayload {
    tag_name: String,
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

pub fn current_target_triple() -> Result<&'static str, CoreError> {
    match (env::consts::OS, env::consts::ARCH) {
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-musl"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        ("windows", "aarch64") => Ok("aarch64-pc-windows-msvc"),
        (os, arch) => Err(CoreError::UnsupportedPlatform { os, arch }),
    }
}

pub fn release_archive_name(tag: &str, target: &str) -> String {
    let ext = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("vita-{tag}-{target}.{ext}")
}

pub fn run_self_update(
    paths: &VitaPaths,
    current_version: &str,
    options: &SelfUpdateOptions,
) -> Result<SelfUpdateReport, CoreError> {
    let target = current_target_triple()?;
    let client = Client::builder()
        .user_agent(format!("vita/{current_version}"))
        .build()?;

    let release_url = match &options.target_version {
        Some(tag) => {
            let normalized_tag = if tag.starts_with('v') {
                tag.clone()
            } else {
                format!("v{tag}")
            };
            format!(
                "https://api.github.com/repos/{}/releases/tags/{normalized_tag}",
                options.repo
            )
        }
        None => format!(
            "https://api.github.com/repos/{}/releases/latest",
            options.repo
        ),
    };

    let release: ReleasePayload = vita_plugins::github_get(&client, &release_url)?.json()?;

    let latest_version = normalize_version(&release.tag_name).to_string();
    let current_normalized = normalize_version(current_version).to_string();
    let update_available = latest_version != current_normalized;
    let asset_name = release_archive_name(&release.tag_name, target);

    if options.check_only || (!update_available && options.target_version.is_none()) {
        return Ok(SelfUpdateReport {
            current_version: current_normalized,
            latest_version,
            update_available,
            updated: false,
            asset_name,
            checksum_verified: false,
            installed_binaries: Vec::new(),
        });
    }

    let archive_asset = release
        .assets
        .iter()
        .find(|asset| asset.name == asset_name)
        .ok_or_else(|| CoreError::MissingReleaseAsset(asset_name.clone()))?;

    let checksum_asset = release
        .assets
        .iter()
        .find(|asset| asset.name == CHECKSUM_ASSET_NAME)
        .ok_or_else(|| CoreError::MissingReleaseAsset(CHECKSUM_ASSET_NAME.to_string()))?;

    let checksums_body = client
        .get(&checksum_asset.browser_download_url)
        .send()?
        .error_for_status()?
        .text()?;

    let expected_hash = parse_sha256sums(&checksums_body, &asset_name)
        .ok_or_else(|| CoreError::MissingChecksumEntry(asset_name.clone()))?;

    let archive_bytes = client
        .get(&archive_asset.browser_download_url)
        .send()?
        .error_for_status()?
        .bytes()?;

    verify_sha256(&archive_bytes, &expected_hash)?;

    fs::create_dir_all(&paths.install_dir).map_err(|source| CoreError::Io {
        path: paths.install_dir.clone(),
        source,
    })?;

    let extracted = if Path::new(&asset_name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        extract_binaries_from_zip(&archive_bytes)?
    } else {
        extract_binaries_from_tar_gz(&archive_bytes)?
    };

    let installed_binaries = install_extracted_binaries(&paths.install_dir, &extracted)?;
    refresh_shims_with_new_binary(paths);

    Ok(SelfUpdateReport {
        current_version: current_normalized,
        latest_version,
        update_available,
        updated: true,
        asset_name,
        checksum_verified: true,
        installed_binaries,
    })
}

fn refresh_shims_with_new_binary(paths: &VitaPaths) {
    let new_vita = paths.vita_binary();
    if new_vita.is_file() {
        for shell in ShellKind::all() {
            if paths.completion_file(shell).is_file() {
                let _ = std::process::Command::new(&new_vita)
                    .args(["completion", shell.as_str(), "--write"])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        }
        if std::process::Command::new(&new_vita)
            .args(["shims", "--rebuild"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            return;
        }
    }

    if crate::shims::locate_shim_binary(paths).is_some() {
        let _ = crate::shims::rebuild_shims(paths);
    }
}

pub fn normalize_version(raw: &str) -> &str {
    raw.trim().strip_prefix('v').unwrap_or(raw.trim())
}

pub fn parse_sha256sums(contents: &str, filename: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(raw_name) = parts.next() else {
            continue;
        };
        let normalized_name = raw_name.trim_start_matches('*').trim_start_matches("./");
        if normalized_name == filename {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), CoreError> {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    let expected = expected_hex.trim().to_ascii_lowercase();

    if actual == expected {
        Ok(())
    } else {
        Err(CoreError::ChecksumMismatch { expected, actual })
    }
}

fn is_managed_binary(file_name: &str) -> bool {
    file_name == VITA_BINARY_NAME || file_name == SHIM_BINARY_NAME
}

fn extract_binaries_from_tar_gz(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, CoreError> {
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = Archive::new(decoder);
    let mut binaries = Vec::new();

    let entries = archive
        .entries()
        .map_err(|err| CoreError::Archive(err.to_string()))?;

    for entry in entries {
        let mut entry = entry.map_err(|err| CoreError::Archive(err.to_string()))?;
        let path = entry
            .path()
            .map_err(|err| CoreError::Archive(err.to_string()))?;
        let Some(file_name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if !is_managed_binary(file_name) {
            continue;
        }
        let name = file_name.to_string();
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|err| CoreError::Archive(err.to_string()))?;
        binaries.push((name, content));
    }

    if binaries.is_empty() {
        return Err(CoreError::Archive(
            "archive did not contain vita binaries".to_string(),
        ));
    }

    Ok(binaries)
}

fn extract_binaries_from_zip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, CoreError> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|err| CoreError::Archive(err.to_string()))?;
    let mut binaries = Vec::new();

    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|err| CoreError::Archive(err.to_string()))?;
        let Some(enclosed) = file.enclosed_name() else {
            continue;
        };
        let Some(file_name) = enclosed.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if !is_managed_binary(file_name) {
            continue;
        }
        let name = file_name.to_string();
        let mut content = Vec::new();
        file.read_to_end(&mut content)
            .map_err(|err| CoreError::Archive(err.to_string()))?;
        binaries.push((name, content));
    }

    if binaries.is_empty() {
        return Err(CoreError::Archive(
            "zip archive did not contain vita binaries".to_string(),
        ));
    }

    Ok(binaries)
}

fn install_extracted_binaries(
    install_dir: &Path,
    binaries: &[(String, Vec<u8>)],
) -> Result<Vec<PathBuf>, CoreError> {
    let mut installed = Vec::with_capacity(binaries.len());

    for (name, bytes) in binaries {
        let destination = install_dir.join(name);
        let mut staged =
            tempfile::NamedTempFile::new_in(install_dir).map_err(|source| CoreError::Io {
                path: install_dir.to_path_buf(),
                source,
            })?;
        std::io::Write::write_all(&mut staged, bytes).map_err(|source| CoreError::Io {
            path: destination.clone(),
            source,
        })?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(staged.path(), fs::Permissions::from_mode(0o755)).map_err(
                |source| CoreError::Io {
                    path: destination.clone(),
                    source,
                },
            )?;
        }

        #[cfg(windows)]
        {
            replace_binary_windows(install_dir, name, staged, &destination)?;
        }

        #[cfg(not(windows))]
        {
            staged.persist(&destination).map_err(|err| CoreError::Io {
                path: destination.clone(),
                source: err.error,
            })?;
        }
        installed.push(destination);
    }

    Ok(installed)
}

#[cfg(windows)]
fn replace_binary_windows(
    install_dir: &Path,
    name: &str,
    staged: tempfile::NamedTempFile,
    destination: &Path,
) -> Result<(), CoreError> {
    let backup = install_dir.join(format!("{name}.old"));
    if backup.exists() {
        let _ = fs::remove_file(&backup);
    }

    let had_existing = destination.exists();
    if had_existing {
        fs::rename(destination, &backup).map_err(|source| CoreError::Io {
            path: destination.to_path_buf(),
            source,
        })?;
    }

    if let Err(err) = staged.persist(destination) {
        if had_existing {
            let _ = fs::rename(&backup, destination);
        }
        return Err(CoreError::Io {
            path: destination.to_path_buf(),
            source: err.error,
        });
    }

    if had_existing && fs::remove_file(&backup).is_err() {
        let path_str = backup.to_string_lossy().replace('"', "");
        let script = format!("ping 127.0.0.1 -n 2 > nul & del /F /Q \"{path_str}\"");
        let _ = std::process::Command::new("cmd")
            .args(["/C", &script])
            .spawn();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    #[test]
    fn parses_sha256sums_entries() {
        let payload = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  vita-v0.1.0-x86_64-unknown-linux-musl.tar.gz\n\
                       bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *./vita-v0.1.0-aarch64-apple-darwin.tar.gz\n";
        assert_eq!(
            parse_sha256sums(payload, "vita-v0.1.0-x86_64-unknown-linux-musl.tar.gz").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            parse_sha256sums(payload, "vita-v0.1.0-aarch64-apple-darwin.tar.gz").as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(parse_sha256sums(payload, "missing.tar.gz"), None);
    }

    #[test]
    fn verifies_sha256_correctly() {
        let data = b"vita-release-payload";
        let expected = hex::encode(Sha256::digest(data));
        assert!(verify_sha256(data, &expected).is_ok());
        assert!(verify_sha256(data, "0000").is_err());
    }

    #[test]
    fn extracts_vita_binaries_from_tar_gz() {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut builder = tar::Builder::new(&mut encoder);
            let mut header = tar::Header::new_gnu();
            let payload = b"binary-bytes";
            header.set_size(payload.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, format!("bin/{VITA_BINARY_NAME}"), &payload[..])
                .expect("append tar entry");
            builder.finish().expect("finish tar");
        }
        let compressed = encoder.finish().expect("finish gzip");

        let extracted = extract_binaries_from_tar_gz(&compressed).expect("extract");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].0, VITA_BINARY_NAME);
        assert_eq!(extracted[0].1, b"binary-bytes");
    }
}
