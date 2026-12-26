use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Serialize;
use vita_env::{TrustStore, VitaPaths};

use crate::cli::TrustArgs;
use crate::output::{self, Theme};

#[derive(Debug, Serialize)]
struct TrustActionReport {
    action: &'static str,
    path: PathBuf,
    changed: bool,
}

pub fn execute(paths: &VitaPaths, args: &TrustArgs, json: bool) -> Result<ExitCode, String> {
    let mut store = TrustStore::load(paths).map_err(|err| err.to_string())?;
    let theme = Theme::stdout();

    if args.list {
        let entries = store.list();
        if json {
            output::print_json(&entries)?;
            return Ok(ExitCode::SUCCESS);
        }
        if entries.is_empty() {
            theme.step_info("No trusted directories", "");
        } else {
            for dir in entries {
                theme.step_ok(&dir.display().to_string(), "");
            }
        }
        return Ok(ExitCode::SUCCESS);
    }

    let target = match &args.path {
        Some(path) => path.clone(),
        None => {
            env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?
        }
    };

    if args.untrust {
        let (normalized, removed) = store.untrust(&target);
        store.save(paths).map_err(|err| err.to_string())?;
        let report = TrustActionReport {
            action: "untrust",
            path: normalized,
            changed: removed,
        };
        if json {
            output::print_json(&report)?;
            return Ok(ExitCode::SUCCESS);
        }
        if report.changed {
            theme.step_ok("Revoked trust", &report.path.display().to_string());
        } else {
            theme.step_warn(
                "Directory was not trusted",
                &report.path.display().to_string(),
            );
        }
        return Ok(ExitCode::SUCCESS);
    }

    let normalized = store.trust(&target);
    store.save(paths).map_err(|err| err.to_string())?;
    let report = TrustActionReport {
        action: "trust",
        path: normalized,
        changed: true,
    };

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    theme.step_ok("Trusted", &report.path.display().to_string());
    Ok(ExitCode::SUCCESS)
}
