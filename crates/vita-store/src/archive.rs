use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tar::Archive;
use vita_plugins::ArchiveFormat;
use xz2::read::XzDecoder;
use zip::ZipArchive;

use crate::error::StoreError;

pub fn compute_file_sha256(path: &Path) -> Result<String, StoreError> {
    let mut file = File::open(path).map_err(|source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 16_384];
    loop {
        let count = file.read(&mut buffer).map_err(|source| StoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn verify_file_sha256(
    path: &Path,
    expected_hex: &str,
    asset_name: &str,
) -> Result<String, StoreError> {
    let actual = compute_file_sha256(path)?;
    let expected = expected_hex.trim().to_ascii_lowercase();
    if actual == expected {
        Ok(actual)
    } else {
        Err(StoreError::ChecksumMismatch {
            asset: asset_name.to_string(),
            expected,
            actual,
        })
    }
}

pub fn extract_artifact(
    archive_path: &Path,
    dest_dir: &Path,
    format: ArchiveFormat,
    strip_components: usize,
    binary_name: Option<&str>,
) -> Result<(), StoreError> {
    fs::create_dir_all(dest_dir).map_err(|source| StoreError::Io {
        path: dest_dir.to_path_buf(),
        source,
    })?;

    match format {
        ArchiveFormat::TarGz => {
            let file = File::open(archive_path).map_err(|source| StoreError::Io {
                path: archive_path.to_path_buf(),
                source,
            })?;
            extract_tar(GzDecoder::new(file), dest_dir, strip_components)
        }
        ArchiveFormat::TarXz => {
            let file = File::open(archive_path).map_err(|source| StoreError::Io {
                path: archive_path.to_path_buf(),
                source,
            })?;
            extract_tar(XzDecoder::new(file), dest_dir, strip_components)
        }
        ArchiveFormat::Zip => extract_zip(archive_path, dest_dir, strip_components),
        ArchiveFormat::RawBinary => extract_raw_binary(archive_path, dest_dir, binary_name),
    }
}

fn extract_tar<R: Read>(
    reader: R,
    dest_dir: &Path,
    strip_components: usize,
) -> Result<(), StoreError> {
    let mut archive = Archive::new(reader);
    let entries = archive
        .entries()
        .map_err(|err| StoreError::Archive(err.to_string()))?;

    for entry in entries {
        let mut entry = entry.map_err(|err| StoreError::Archive(err.to_string()))?;
        let raw_path = entry
            .path()
            .map_err(|err| StoreError::Archive(err.to_string()))?
            .into_owned();

        let Some(relative) = strip_and_sanitize(&raw_path, strip_components)? else {
            continue;
        };

        let target = dest_dir.join(&relative);
        let entry_type = entry.header().entry_type();

        if entry_type.is_dir() {
            fs::create_dir_all(&target).map_err(|source| StoreError::Io {
                path: target,
                source,
            })?;
            continue;
        }

        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|source| StoreError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        if entry_type.is_symlink() {
            #[cfg(unix)]
            if let Ok(Some(link_target)) = entry.link_name() {
                if target.exists() || target.symlink_metadata().is_ok() {
                    let _ = fs::remove_file(&target);
                }
                std::os::unix::fs::symlink(link_target, &target).map_err(|source| {
                    StoreError::Io {
                        path: target,
                        source,
                    }
                })?;
            }
            continue;
        }

        if entry_type.is_file() {
            let mut out = File::create(&target).map_err(|source| StoreError::Io {
                path: target.clone(),
                source,
            })?;
            io::copy(&mut entry, &mut out).map_err(|source| StoreError::Io {
                path: target.clone(),
                source,
            })?;

            #[cfg(unix)]
            if let Ok(mode) = entry.header().mode() {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode));
            }
        }
    }

    Ok(())
}

fn extract_zip(
    archive_path: &Path,
    dest_dir: &Path,
    strip_components: usize,
) -> Result<(), StoreError> {
    let file = File::open(archive_path).map_err(|source| StoreError::Io {
        path: archive_path.to_path_buf(),
        source,
    })?;
    let mut archive = ZipArchive::new(file).map_err(|err| StoreError::Archive(err.to_string()))?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|err| StoreError::Archive(err.to_string()))?;
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(StoreError::Archive(format!(
                "unsafe path in zip entry '{}'",
                entry.name()
            )));
        };

        let Some(relative) = strip_and_sanitize(&enclosed, strip_components)? else {
            continue;
        };

        let target = dest_dir.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|source| StoreError::Io {
                path: target,
                source,
            })?;
            continue;
        }

        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|source| StoreError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let mut out = File::create(&target).map_err(|source| StoreError::Io {
            path: target.clone(),
            source,
        })?;
        io::copy(&mut entry, &mut out).map_err(|source| StoreError::Io {
            path: target.clone(),
            source,
        })?;

        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode));
        }
    }

    Ok(())
}

fn extract_raw_binary(
    archive_path: &Path,
    dest_dir: &Path,
    binary_name: Option<&str>,
) -> Result<(), StoreError> {
    let bin_dir = dest_dir.join("bin");
    fs::create_dir_all(&bin_dir).map_err(|source| StoreError::Io {
        path: bin_dir.clone(),
        source,
    })?;

    let fallback = archive_path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("tool");
    let final_name = binary_name.unwrap_or(fallback);
    let target = bin_dir.join(final_name);

    fs::copy(archive_path, &target).map_err(|source| StoreError::Io {
        path: target.clone(),
        source,
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).map_err(|source| {
            StoreError::Io {
                path: target,
                source,
            }
        })?;
    }

    Ok(())
}

fn strip_and_sanitize(path: &Path, strip_components: usize) -> Result<Option<PathBuf>, StoreError> {
    let mut clean_parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean_parts.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(StoreError::Archive(format!(
                    "path traversal rejected: '{}'",
                    path.display()
                )));
            }
        }
    }

    if clean_parts.len() <= strip_components {
        return Ok(None);
    }

    let mut result = PathBuf::new();
    for part in clean_parts.into_iter().skip(strip_components) {
        result.push(part);
    }
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn extracts_tar_gz_stripping_top_directory_and_verifies_sha256() {
        let temp = tempdir().expect("tempdir");
        let tar_path = temp.path().join("tool.tar.gz");
        let file = File::create(&tar_path).expect("create tar");
        let encoder = GzEncoder::new(file, Compression::default());
        let mut builder = tar::Builder::new(encoder);

        let payload = b"#!/bin/sh\necho ok\n";
        let mut header = tar::Header::new_gnu();
        header.set_size(payload.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder
            .append_data(&mut header, "tool-1.0.0/bin/demo", &payload[..])
            .expect("append");
        builder
            .into_inner()
            .expect("inner encoder")
            .finish()
            .expect("finish gzip");

        let digest = compute_file_sha256(&tar_path).expect("sha256");
        assert!(verify_file_sha256(&tar_path, &digest, "tool.tar.gz").is_ok());

        let out_dir = temp.path().join("extracted");
        extract_artifact(&tar_path, &out_dir, ArchiveFormat::TarGz, 1, None).expect("extract");
        assert!(out_dir.join("bin").join("demo").is_file());
    }

    #[test]
    fn rejects_path_traversal() {
        let bad = Path::new("../escape/file");
        assert!(strip_and_sanitize(bad, 0).is_err());
    }
}
