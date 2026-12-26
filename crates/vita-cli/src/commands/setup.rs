use std::process::ExitCode;

use vita_core::{ProfileStatus, SetupOptions, run_setup};
use vita_env::VitaPaths;

use crate::cli::SetupArgs;
use crate::output;

pub fn execute(paths: &VitaPaths, args: &SetupArgs, json: bool) -> Result<ExitCode, String> {
    let options = SetupOptions {
        shell: args.shell.map(Into::into),
        mode: args.mode.into(),
        modify_profile: !args.no_modify_profile,
        dry_run: args.dry_run,
    };

    let report = run_setup(paths, &options).map_err(|err| err.to_string())?;

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    println!("Vita setup ({}, mode: {})", report.shell, report.mode);
    if !report.created_directories.is_empty() {
        let prefix = if args.dry_run {
            "Would create"
        } else {
            "Created"
        };
        for dir in &report.created_directories {
            println!("  {prefix} directory: {}", dir.display());
        }
    }

    match report.profile_status {
        ProfileStatus::Added => {
            println!("  Updated profile: {}", report.profile_path.display());
            println!("  Added line: {}", report.activation_line);
        }
        ProfileStatus::AlreadyConfigured => {
            println!(
                "  Profile already configured: {}",
                report.profile_path.display()
            );
        }
        ProfileStatus::Skipped => {
            println!("  Skipped profile modification.");
            println!("  Add manually: {}", report.activation_line);
        }
        ProfileStatus::DryRun => {
            println!("  Would update profile: {}", report.profile_path.display());
            println!("  Would add line: {}", report.activation_line);
        }
    }

    println!("  Active shims: {}", report.shims_total);
    Ok(ExitCode::SUCCESS)
}
