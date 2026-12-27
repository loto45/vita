use std::env;
use std::process::{Command, ExitCode};

use vita_config::ToolSpec;
use vita_core::{build_exec_path, resolve_environment};
use vita_env::VitaPaths;

use crate::cli::ExecArgs;

pub fn execute(paths: &VitaPaths, args: &ExecArgs) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let overrides: Vec<ToolSpec> = args
        .tools
        .iter()
        .map(|entry| entry.parse::<ToolSpec>().map_err(|err| err.to_string()))
        .collect::<Result<Vec<_>, _>>()?;

    let env_state = resolve_environment(
        paths,
        &cwd,
        args.profile.clone(),
        args.file.clone(),
        overrides,
        true,
    )
    .map_err(|err| err.to_string())?;

    let exec_path = build_exec_path(paths, &env_state.bin_dirs).map_err(|err| err.to_string())?;

    let (program, cmd_args) = args
        .command
        .split_first()
        .ok_or_else(|| "missing command to execute".to_string())?;

    let resolved_program = env_state
        .bin_dirs
        .iter()
        .find_map(|dir| vita_env::find_executable_in_dir(dir, program));
    let mut command = match &resolved_program {
        Some(path) => Command::new(path),
        None => Command::new(program),
    };
    command.args(cmd_args).env("PATH", exec_path);
    for (key, value) in &env_state.vars {
        command.env(key, value);
    }

    let status = command
        .status()
        .map_err(|err| format!("failed to execute '{program}': {err}"))?;

    let code = status
        .code()
        .and_then(|value| u8::try_from(value).ok())
        .unwrap_or(1);
    Ok(ExitCode::from(code))
}
