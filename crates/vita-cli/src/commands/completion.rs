use std::io;
use std::process::ExitCode;

use clap::CommandFactory;
use clap_complete::{Shell, generate};

use crate::cli::{Cli, CompletionArgs, ShellArg};

pub fn execute(args: &CompletionArgs) -> ExitCode {
    let mut cmd = Cli::command();
    let shell = match args.shell {
        ShellArg::Bash => Shell::Bash,
        ShellArg::Zsh => Shell::Zsh,
        ShellArg::Fish => Shell::Fish,
        ShellArg::Pwsh => Shell::PowerShell,
    };
    generate(shell, &mut cmd, "vita", &mut io::stdout());
    ExitCode::SUCCESS
}
