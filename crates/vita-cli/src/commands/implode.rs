use std::io::{self, Write};
use std::process::ExitCode;

use vita_core::{ImplodeOptions, run_implode};
use vita_env::VitaPaths;

use crate::cli::ImplodeArgs;
use crate::output::{self, Theme};

pub fn execute(paths: &VitaPaths, args: &ImplodeArgs, json: bool) -> Result<ExitCode, String> {
    if !args.dry_run && !args.yes {
        if json {
            return Err("pass --yes to confirm implode in JSON mode".to_string());
        }
        if !confirm_implode()? {
            println!("Aborted.");
            return Ok(ExitCode::SUCCESS);
        }
    }

    let options = ImplodeOptions {
        remove_config: args.config,
        clean_profiles: !args.keep_profile,
        dry_run: args.dry_run,
    };

    let report = run_implode(paths, &options).map_err(|err| err.to_string())?;

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    theme.banner("uninstall", if report.dry_run { "dry-run" } else { "" });

    let verb = if report.dry_run {
        "Would remove"
    } else {
        "Removed"
    };

    if report.removed_paths.is_empty() && report.cleaned_profiles.is_empty() {
        theme.step_info("Nothing to remove", "");
    } else {
        for path in &report.removed_paths {
            theme.step_ok(verb, &path.display().to_string());
        }
        let profile_verb = if report.dry_run {
            "Would clean profile"
        } else {
            "Cleaned profile"
        };
        for profile in &report.cleaned_profiles {
            theme.step_ok(profile_verb, &profile.display().to_string());
        }
    }

    if !report.profile_cleanup_paths.is_empty() {
        theme.step_warn("Remove 'vita activate' lines from:", "");
        for profile in &report.profile_cleanup_paths {
            anstream::println!("    {}", theme.dim(&profile.display().to_string()));
        }
    }

    if report.deferred_self_delete {
        theme.step_info("Scheduled removal of running vita.exe after exit", "");
    }

    Ok(ExitCode::SUCCESS)
}

fn confirm_implode() -> Result<bool, String> {
    let theme = Theme::stdout();
    anstream::print!(
        "{} This will remove Vita binaries, shims, cache, and managed runtimes. Continue? [y/N] ",
        theme.warn("!")
    );
    io::stdout()
        .flush()
        .map_err(|err| format!("failed to flush stdout: {err}"))?;
    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|err| format!("failed to read confirmation: {err}"))?;
    let answer = input.trim().to_ascii_lowercase();
    Ok(answer == "y" || answer == "yes")
}
