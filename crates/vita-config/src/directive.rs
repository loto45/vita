use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use crate::error::ConfigError;
use crate::schema::{ToolSpec, is_valid_tool_name};

const MAX_SCAN_LINES: usize = 32;
const DIRECTIVE_MARKER: &str = "@vita";

pub fn parse_file_directives(path: &Path) -> Result<Vec<ToolSpec>, ConfigError> {
    let file = File::open(path).map_err(|source| ConfigError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let reader = BufReader::new(file);
    let mut specs = Vec::new();

    for line_result in reader.lines().take(MAX_SCAN_LINES) {
        let Ok(line) = line_result else {
            break;
        };
        if let Some(parsed) = parse_directive_line(&line)? {
            specs.extend(parsed);
        }
    }

    Ok(specs)
}

pub fn parse_directive_line(line: &str) -> Result<Option<Vec<ToolSpec>>, ConfigError> {
    let trimmed = line.trim();
    let stripped = strip_comment_prefix(trimmed);
    let Some(body) = stripped else {
        return Ok(None);
    };

    let Some(rest) = body.strip_prefix(DIRECTIVE_MARKER).filter(|tail| {
        tail.is_empty() || tail.starts_with(char::is_whitespace) || tail.starts_with(':')
    }) else {
        return Ok(None);
    };

    let cleaned = rest
        .trim_start_matches(':')
        .trim()
        .trim_end_matches("*/")
        .trim();

    if cleaned.is_empty() {
        return Err(ConfigError::InvalidDirective(line.to_string()));
    }

    let mut specs = Vec::new();
    for token in cleaned.split_whitespace() {
        let normalized = token.trim_end_matches([',', ';']);
        if normalized.is_empty() {
            continue;
        }
        let spec = if let Some((tool, version)) = normalized.split_once('=') {
            let tool = tool.trim().to_ascii_lowercase();
            let version = version.trim().to_string();
            if !is_valid_tool_name(&tool) || version.is_empty() {
                return Err(ConfigError::InvalidDirective(normalized.to_string()));
            }
            ToolSpec::new(tool, version)
        } else {
            normalized
                .parse::<ToolSpec>()
                .map_err(|_| ConfigError::InvalidDirective(normalized.to_string()))?
        };
        specs.push(spec);
    }

    if specs.is_empty() {
        return Err(ConfigError::InvalidDirective(line.to_string()));
    }

    Ok(Some(specs))
}

fn strip_comment_prefix(trimmed: &str) -> Option<&str> {
    if let Some(rest) = trimmed.strip_prefix("//") {
        Some(rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix('#') {
        Some(rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix("--") {
        Some(rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix("/*") {
        Some(rest.trim())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn parses_inline_directives_across_comment_styles() {
        let js = parse_directive_line("// @vita node=20.18.0")
            .expect("parse js")
            .expect("directive");
        assert_eq!(js, vec![ToolSpec::new("node", "20.18.0")]);

        let multi = parse_directive_line("# @vita: node@22 go=1.23.4")
            .expect("parse multi")
            .expect("directive");
        assert_eq!(
            multi,
            vec![ToolSpec::new("node", "22"), ToolSpec::new("go", "1.23.4")]
        );

        let block = parse_directive_line("/* @vita go=1.22.10 */")
            .expect("parse block")
            .expect("directive");
        assert_eq!(block, vec![ToolSpec::new("go", "1.22.10")]);

        assert_eq!(
            parse_directive_line("const x = 1;").expect("non directive"),
            None
        );
    }

    #[test]
    fn reads_directives_from_file_header() {
        let temp = tempdir().expect("tempdir");
        let script = temp.path().join("script.js");
        fs::write(
            &script,
            "#!/usr/bin/env node\n// @vita node=22.12.0\nconsole.log(1);\n",
        )
        .expect("write script");

        let specs = parse_file_directives(&script).expect("parse file");
        assert_eq!(specs, vec![ToolSpec::new("node", "22.12.0")]);
    }
}
