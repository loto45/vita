use std::process::ExitCode;

use vita_core::{CheckStatus, run_doctor};
use vita_env::VitaPaths;

use crate::output;

pub fn execute(paths: &VitaPaths, version: &str, json: bool) -> Result<ExitCode, String> {
    let report = run_doctor(paths, version);

    if json {
        output::print_json(&report)?;
    } else {
        println!("vita {} ({}/{})", report.version, report.os, report.arch);
        if let Some(target) = &report.target {
            println!("target: {target}");
        }
        println!();

        for check in &report.checks {
            let badge = match check.status {
                CheckStatus::Ok => "OK",
                CheckStatus::Warn => "WARN",
                CheckStatus::Fail => "FAIL",
            };
            println!("[{badge:<4}] {}: {}", check.label, check.message);
            if let Some(hint) = &check.hint {
                println!("       hint: {hint}");
            }
        }
    }

    if report.healthy {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(1))
    }
}
