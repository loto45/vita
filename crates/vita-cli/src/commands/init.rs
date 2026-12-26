use std::env;
use std::process::ExitCode;

use vita_core::init_project;

use crate::cli::InitArgs;
use crate::output;

pub fn execute(args: &InitArgs, json: bool) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let report = init_project(&cwd, args.force).map_err(|err| err.to_string())?;

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    println!("Created {}", report.config_path.display());
    if report.detected_tools.is_empty() {
        println!("  No legacy version files detected; add tools with 'vita use <tool>@<version>'");
    } else {
        for (name, version) in &report.detected_tools {
            println!("  detected {name} = {version}");
        }
    }

    Ok(ExitCode::SUCCESS)
}
