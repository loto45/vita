use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use vita_config::{ResolveOptions, resolve_config};
use vita_env::{SHIM_BINARY_NAME, VitaPaths, is_executable_file, resolve_executable};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("vita-shim: {message}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let mut args = env::args_os();
    let invoked = args
        .next()
        .ok_or_else(|| "missing executable name in argv[0]".to_string())?;

    let binary_name = Path::new(&invoked)
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "invalid executable name in argv[0]".to_string())?
        .to_string();

    if binary_name == SHIM_BINARY_NAME || binary_name == "vita-shim" {
        return Err(
            "vita-shim must be invoked through a tool shim inside VITA_DATA_DIR/shims".to_string(),
        );
    }

    let paths = VitaPaths::from_env().map_err(|err| err.to_string())?;
    let target = resolve_project_executable(&paths, &binary_name)
        .or_else(|| resolve_executable(&paths, &binary_name))
        .ok_or_else(|| format!("unable to locate executable '{binary_name}'"))?;

    let forwarded_args: Vec<_> = args.collect();
    exec_target(&target, &forwarded_args)
}

fn resolve_project_executable(paths: &VitaPaths, binary_name: &str) -> Option<PathBuf> {
    let cwd = env::current_dir().ok()?;
    let resolved = resolve_config(
        &cwd,
        &ResolveOptions {
            global_config: Some(paths.global_config_file()),
            profile: env::var("VITA_PROFILE").ok(),
            target_file: None,
            cli_overrides: Vec::new(),
        },
    )
    .ok()?;

    for tool in resolved.tools.values() {
        let Some(version_dir) = select_installed_dir(paths, &tool.name, &tool.version) else {
            continue;
        };
        for bin_dir in vita_env::bin_dirs_for_install_root(&version_dir) {
            let candidate = bin_dir.join(binary_name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

fn select_installed_dir(paths: &VitaPaths, tool: &str, requested: &str) -> Option<PathBuf> {
    let tool_dir = paths.installs_dir().join(tool.to_ascii_lowercase());
    let req = requested
        .trim()
        .strip_prefix('v')
        .unwrap_or(requested.trim());

    let exact = tool_dir.join(req);
    if exact.is_dir() {
        return Some(exact);
    }

    let mut versions: Vec<String> = fs::read_dir(&tool_dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            (!name.starts_with('.')).then_some(name)
        })
        .collect();

    versions.sort_by(|a, b| compare_numeric_versions(a, b));

    let prefix_dot = format!("{req}.");
    versions
        .into_iter()
        .rev()
        .find(|ver| {
            req.eq_ignore_ascii_case("latest") || ver == req || ver.starts_with(&prefix_dot)
        })
        .map(|matched| tool_dir.join(matched))
}

fn compare_numeric_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parse_parts = |value: &str| -> Vec<u64> {
        value
            .split(['.', '-'])
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    parse_parts(left).cmp(&parse_parts(right))
}

#[cfg(unix)]
fn exec_target(target: &Path, args: &[std::ffi::OsString]) -> Result<ExitCode, String> {
    use std::os::unix::process::CommandExt;
    let error = Command::new(target).args(args).exec();
    Err(format!("failed to execute '{}': {error}", target.display()))
}

#[cfg(not(unix))]
fn exec_target(target: &Path, args: &[std::ffi::OsString]) -> Result<ExitCode, String> {
    let status = Command::new(target)
        .args(args)
        .status()
        .map_err(|error| format!("failed to execute '{}': {error}", target.display()))?;

    let code = status
        .code()
        .and_then(|value| u8::try_from(value).ok())
        .unwrap_or(1);
    Ok(ExitCode::from(code))
}
