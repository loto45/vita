use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::CommandFactory;
use clap_complete::{Shell, generate};
use vita_env::{ShellKind, VitaPaths};

use crate::cli::{Cli, CompletionArgs};
use crate::output::Theme;

pub fn execute(paths: &VitaPaths, args: &CompletionArgs, json: bool) -> Result<ExitCode, String> {
    let shell_kind: ShellKind = args.shell.into();
    if args.write {
        let target = write_completion_file(paths, shell_kind)?;
        if json {
            crate::output::print_json(&serde_json::json!({
                "shell": shell_kind.as_str(),
                "path": target,
            }))?;
        } else {
            let theme = Theme::stdout();
            theme.step_ok("Installed completions", &target.display().to_string());
        }
        return Ok(ExitCode::SUCCESS);
    }

    let mut cmd = Cli::command();
    generate(
        to_clap_shell(shell_kind),
        &mut cmd,
        "vita",
        &mut io::stdout(),
    );
    Ok(ExitCode::SUCCESS)
}

pub fn write_completion_file(paths: &VitaPaths, shell: ShellKind) -> Result<PathBuf, String> {
    let target = paths.completion_file(shell);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
    }
    let mut buffer = Vec::new();
    let mut cmd = Cli::command();
    generate(to_clap_shell(shell), &mut cmd, "vita", &mut buffer);
    fs::write(&target, buffer)
        .map_err(|err| format!("failed to write {}: {err}", target.display()))?;
    Ok(target)
}

fn to_clap_shell(shell: ShellKind) -> Shell {
    match shell {
        ShellKind::Bash => Shell::Bash,
        ShellKind::Zsh => Shell::Zsh,
        ShellKind::Fish => Shell::Fish,
        ShellKind::Pwsh => Shell::PowerShell,
    }
}
