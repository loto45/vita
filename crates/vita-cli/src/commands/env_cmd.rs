use std::collections::BTreeMap;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Serialize;
use vita_core::resolve_environment;
use vita_env::{VitaPaths, render_hook_env_script};

use crate::cli::EnvArgs;
use crate::output;

#[derive(Debug, Serialize)]
struct EnvReport {
    trusted: bool,
    env_loaded: bool,
    bin_dirs: Vec<PathBuf>,
    vars: BTreeMap<String, String>,
}

pub fn execute(paths: &VitaPaths, args: &EnvArgs, json: bool) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let resolved = resolve_environment(
        paths,
        &cwd,
        args.profile.clone(),
        None,
        Vec::new(),
        args.allow_untrusted,
    )
    .map_err(|err| err.to_string())?;

    if let Some(shell) = args.shell {
        let script =
            render_hook_env_script(shell.into(), paths, &resolved.bin_dirs, &resolved.vars);
        print!("{script}");
        return Ok(ExitCode::SUCCESS);
    }

    let report = EnvReport {
        trusted: resolved.trusted,
        env_loaded: resolved.env_loaded,
        bin_dirs: resolved.bin_dirs,
        vars: resolved.vars,
    };

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    if !report.env_loaded {
        eprintln!(
            "warning: directory is not trusted; run 'vita trust' to load project .env variables"
        );
    }

    for dir in &report.bin_dirs {
        println!("PATH+={}", dir.display());
    }
    for (key, value) in &report.vars {
        println!("{key}={value}");
    }
    Ok(ExitCode::SUCCESS)
}
