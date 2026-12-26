use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::EnvError;

pub fn parse_dotenv(contents: &str) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();

    for raw_line in contents.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = trimmed
            .strip_prefix("export ")
            .map_or(trimmed, str::trim_start);
        let Some((raw_key, raw_value)) = body.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            continue;
        }
        let value = parse_value(raw_value.trim());
        vars.insert(key.to_string(), value);
    }

    vars
}

pub fn load_dotenv_file(path: &Path) -> Result<BTreeMap<String, String>, EnvError> {
    if !path.is_file() {
        return Ok(BTreeMap::new());
    }
    let contents = fs::read_to_string(path).map_err(|source| EnvError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(parse_dotenv(&contents))
}

pub fn load_dotenv_files(paths: &[PathBuf]) -> Result<BTreeMap<String, String>, EnvError> {
    let mut merged = BTreeMap::new();
    for path in paths {
        for (key, value) in load_dotenv_file(path)? {
            merged.insert(key, value);
        }
    }
    Ok(merged)
}

fn parse_value(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        return unescape_double_quoted(&raw[1..raw.len() - 1]);
    }
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        return raw[1..raw.len() - 1].to_string();
    }
    match raw.split_once(" #") {
        Some((before, _)) => before.trim_end().to_string(),
        None => raw.to_string(),
    }
}

fn unescape_double_quoted(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\'
            && let Some(next) = chars.next()
        {
            match next {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dotenv_quotes_exports_and_escapes() {
        let raw = "\
# comment
export APP_ENV=production
API_URL=\"https://api.example.com/v1\"
SINGLE='hello world'
MULTILINE=\"line1\\nline2\"
INLINE=value # trailing comment
";
        let vars = parse_dotenv(raw);
        assert_eq!(vars["APP_ENV"], "production");
        assert_eq!(vars["API_URL"], "https://api.example.com/v1");
        assert_eq!(vars["SINGLE"], "hello world");
        assert_eq!(vars["MULTILINE"], "line1\nline2");
        assert_eq!(vars["INLINE"], "value");
    }
}
