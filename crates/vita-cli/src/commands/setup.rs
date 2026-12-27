use std::process::ExitCode;

use vita_core::{ProfileStatus, SetupOptions, run_setup};
use vita_env::VitaPaths;

use crate::cli::SetupArgs;
use crate::commands::completion::write_completion_file;
use crate::output::{self, Theme};

pub fn execute(paths: &VitaPaths, args: &SetupArgs, json: bool) -> Result<ExitCode, String> {
    let options = SetupOptions {
        shell: args.shell.map(Into::into),
        mode: args.mode.into(),
        modify_profile: !args.no_modify_profile,
        dry_run: args.dry_run,
    };

    let report = run_setup(paths, &options).map_err(|err| err.to_string())?;
    let completion_path = if args.dry_run {
        paths.completion_file(report.shell)
    } else {
        write_completion_file(paths, report.shell)?
    };

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    theme.banner(
        "setup",
        &format!("shell: {}, mode: {}", report.shell, report.mode),
    );

    if !report.created_directories.is_empty() {
        let prefix = if args.dry_run {
            "Would create"
        } else {
            "Created"
        };
        for dir in &report.created_directories {
            theme.step_ok(prefix, &dir.display().to_string());
        }
    }

    match report.profile_status {
        ProfileStatus::Added => {
            theme.step_ok(
                "Updated profile",
                &report.profile_path.display().to_string(),
            );
            theme.step_info("Added hook", &report.activation_line);
        }
        ProfileStatus::AlreadyConfigured => {
            theme.step_ok(
                "Profile already configured",
                &report.profile_path.display().to_string(),
            );
        }
        ProfileStatus::Skipped => {
            theme.step_warn("Skipped profile update", "");
            theme.step_info("Add manually", &report.activation_line);
        }
        ProfileStatus::DryRun => {
            theme.step_info(
                "Would update profile",
                &report.profile_path.display().to_string(),
            );
            theme.step_info("Would add line", &report.activation_line);
        }
    }

    let completion_label = if args.dry_run {
        "Would install completions"
    } else {
        "Installed completions"
    };
    theme.step_ok(completion_label, &completion_path.display().to_string());
    theme.step_info("Active shims", &report.shims_total.to_string());
    Ok(ExitCode::SUCCESS)
}
