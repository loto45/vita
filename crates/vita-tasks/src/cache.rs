use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::TaskError;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TaskCacheRecord {
    fingerprint: String,
}

pub fn compute_task_fingerprint(
    task_name: &str,
    command: &str,
    workdir: &Path,
    env_vars: &BTreeMap<String, String>,
    sources: &[String],
) -> Result<Option<String>, TaskError> {
    if sources.is_empty() {
        return Ok(None);
    }

    let matched_files = collect_source_files(workdir, sources)?;
    let mut hasher = Sha256::new();
    hasher.update(task_name.as_bytes());
    hasher.update(b"\0");
    hasher.update(command.as_bytes());
    hasher.update(b"\0");

    for (key, value) in env_vars {
        hasher.update(key.as_bytes());
        hasher.update(b"=");
        hasher.update(value.as_bytes());
        hasher.update(b"\0");
    }

    let mut buffer = [0u8; 16_384];
    for file_path in matched_files {
        let rel = file_path.strip_prefix(workdir).unwrap_or(&file_path);
        hasher.update(rel.to_string_lossy().as_bytes());
        hasher.update(b"\0");

        let mut file = File::open(&file_path).map_err(|source| TaskError::Io {
            path: file_path.clone(),
            source,
        })?;
        loop {
            let count = file.read(&mut buffer).map_err(|source| TaskError::Io {
                path: file_path.clone(),
                source,
            })?;
            if count == 0 {
                break;
            }
            hasher.update(&buffer[..count]);
        }
        hasher.update(b"\0");
    }

    Ok(Some(hex::encode(hasher.finalize())))
}

pub fn is_task_cache_hit(
    cache_dir: &Path,
    workdir: &Path,
    task_name: &str,
    fingerprint: &str,
) -> bool {
    let record_path = cache_record_path(cache_dir, workdir, task_name);
    let Ok(raw) = fs::read_to_string(&record_path) else {
        return false;
    };
    let Ok(record) = serde_json::from_str::<TaskCacheRecord>(&raw) else {
        return false;
    };
    record.fingerprint == fingerprint
}

pub fn save_task_fingerprint(
    cache_dir: &Path,
    workdir: &Path,
    task_name: &str,
    fingerprint: &str,
) -> Result<(), TaskError> {
    let record_path = cache_record_path(cache_dir, workdir, task_name);
    if let Some(parent) = record_path.parent() {
        fs::create_dir_all(parent).map_err(|source| TaskError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let payload = TaskCacheRecord {
        fingerprint: fingerprint.to_string(),
    };
    let rendered = serde_json::to_string(&payload).map_err(|err| TaskError::Execution {
        task: task_name.to_string(),
        message: err.to_string(),
    })?;
    fs::write(&record_path, rendered).map_err(|source| TaskError::Io {
        path: record_path,
        source,
    })
}

fn cache_record_path(cache_dir: &Path, workdir: &Path, task_name: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(workdir.to_string_lossy().as_bytes());
    hasher.update(b"::");
    hasher.update(task_name.as_bytes());
    let key = hex::encode(hasher.finalize());
    cache_dir.join("tasks").join(format!("{key}.json"))
}

fn collect_source_files(workdir: &Path, patterns: &[String]) -> Result<Vec<PathBuf>, TaskError> {
    let mut matched = BTreeSet::new();
    let mut all_files: Option<Vec<PathBuf>> = None;

    for pattern in patterns {
        let normalized = pattern.trim().replace('\\', "/");
        if !contains_glob_meta(&normalized) {
            let direct = workdir.join(&normalized);
            if direct.is_file() {
                matched.insert(direct);
            } else if direct.is_dir() {
                let mut nested = Vec::new();
                walk_files(&direct, &mut nested)?;
                matched.extend(nested);
            }
            continue;
        }

        let files = if let Some(cached) = &all_files {
            cached
        } else {
            let mut discovered = Vec::new();
            walk_files(workdir, &mut discovered)?;
            all_files.insert(discovered)
        };

        for candidate in files {
            let rel = candidate
                .strip_prefix(workdir)
                .unwrap_or(candidate)
                .to_string_lossy()
                .replace('\\', "/");
            if glob_matches(&normalized, &rel) {
                matched.insert(candidate.clone());
            }
        }
    }

    Ok(matched.into_iter().collect())
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), TaskError> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if let Some(name) = path.file_name().and_then(|v| v.to_str())
            && matches!(name, ".git" | "target" | "node_modules")
        {
            continue;
        }
        if path.is_dir() {
            walk_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn contains_glob_meta(pattern: &str) -> bool {
    pattern.contains('*') || pattern.contains('?')
}

pub fn glob_matches(pattern: &str, text: &str) -> bool {
    let pat_parts: Vec<&str> = pattern.split('/').collect();
    let txt_parts: Vec<&str> = text.split('/').collect();
    match_segments(&pat_parts, &txt_parts)
}

fn match_segments(pat: &[&str], txt: &[&str]) -> bool {
    if pat.is_empty() {
        return txt.is_empty();
    }
    if pat[0] == "**" {
        if match_segments(&pat[1..], txt) {
            return true;
        }
        return !txt.is_empty() && match_segments(pat, &txt[1..]);
    }
    if txt.is_empty() {
        return false;
    }
    wildcard_match(pat[0], txt[0]) && match_segments(&pat[1..], &txt[1..])
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_idx, mut match_idx) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(star) = star_idx {
            pi = star + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn matches_double_star_and_single_star_globs() {
        assert!(glob_matches("src/**/*.rs", "src/main.rs"));
        assert!(glob_matches("src/**/*.rs", "src/a/b/mod.rs"));
        assert!(!glob_matches("src/**/*.rs", "tests/a.rs"));
        assert!(glob_matches("*.toml", "vita.toml"));
    }

    #[test]
    fn fingerprint_changes_when_source_file_changes() {
        let temp = tempdir().expect("tempdir");
        let src = temp.path().join("src");
        fs::create_dir_all(&src).expect("mkdir");
        let file = src.join("app.js");
        fs::write(&file, "console.log(1);\n").expect("write v1");

        let env = BTreeMap::new();
        let sources = vec!["src/**".to_string()];
        let fp1 = compute_task_fingerprint("build", "echo hi", temp.path(), &env, &sources)
            .expect("fp1")
            .expect("some fp1");

        fs::write(&file, "console.log(2);\n").expect("write v2");
        let fp2 = compute_task_fingerprint("build", "echo hi", temp.path(), &env, &sources)
            .expect("fp2")
            .expect("some fp2");

        assert_ne!(fp1, fp2);
    }
}
