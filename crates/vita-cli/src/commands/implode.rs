use std::io::{self, Write};
use std::process::ExitCode;

use vita_core::{ImplodeOptions, run_implode};
use vita_env::VitaPaths;

use crate::cli::ImplodeArgs;
use crate::output;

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

    let verb = if report.dry_run {
        "Would remove"
    } else {
        "Removed"
    };

    if report.removed_paths.is_empty() && report.cleaned_profiles.is_empty() {
        println!("Nothing to remove.");
    } else {
        for path in &report.removed_paths {
            println!("  {verb}: {}", path.display());
        }
        let profile_verb = if report.dry_run {
            "Would clean profile"
        } else {
            "Cleaned profile"
        };
        for profile in &report.cleaned_profiles {
            println!("  {profile_verb}: {}", profile.display());
        }
    }

    if !report.profile_cleanup_paths.is_empty() {
        println!("Remove 'vita activate' lines from:");
        for profile in &report.profile_cleanup_paths {
            println!("  {}", profile.display());
        }
    }

    if report.deferred_self_delete {
        println!("Scheduled removal of running vita.exe after exit.");
    }

    Ok(ExitCode::SUCCESS)
}

fn confirm_implode() -> Result<bool, String> {
    print!("This will remove Vita binaries, shims, cache, and managed runtimes. Continue? [y/N] ");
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
