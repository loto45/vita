use std::env;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use serde::Serialize;
use vita_core::{build_exec_path, infer_file_runner, resolve_environment, resolve_project_config};
use vita_env::VitaPaths;
use vita_tasks::{TaskRunOptions, run_task_graph};

use crate::cli::RunArgs;
use crate::output::{self, Theme};

#[derive(Debug, Serialize)]
struct TaskSummary {
    name: String,
    command: String,
    description: Option<String>,
    depends: Vec<String>,
    sources: Vec<String>,
}

pub fn execute_tasks(paths: &VitaPaths, json: bool) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let resolved = resolve_project_config(paths, &cwd, None, None, Vec::new())
        .map_err(|err| err.to_string())?;

    let summaries: Vec<TaskSummary> = resolved
        .tasks
        .iter()
        .map(|(name, cfg)| TaskSummary {
            name: name.clone(),
            command: cfg.command().to_string(),
            description: cfg.description().map(str::to_string),
            depends: cfg.depends().to_vec(),
            sources: cfg.sources().to_vec(),
        })
        .collect();

    if json {
        output::print_json(&summaries)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    if summaries.is_empty() {
        theme.step_info("No tasks defined in vita.toml", "");
        return Ok(ExitCode::SUCCESS);
    }

    for task in &summaries {
        let deps = if task.depends.is_empty() {
            String::new()
        } else {
            format!(
                " {}",
                theme.dim(&format!("[depends: {}]", task.depends.join(", ")))
            )
        };
        let detail = task.description.as_deref().unwrap_or(&task.command);
        anstream::println!("  {:<16} {}{deps}", theme.accent(&task.name), detail);
    }
    Ok(ExitCode::SUCCESS)
}

pub fn execute_run(paths: &VitaPaths, args: &RunArgs, json: bool) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let env_state = resolve_environment(paths, &cwd, args.profile.clone(), None, Vec::new(), true)
        .map_err(|err| err.to_string())?;

    if env_state.config.tasks.contains_key(&args.target) {
        let workdir = env_state
            .config
            .project_root
            .clone()
            .unwrap_or_else(|| cwd.clone());
        let path_env =
            build_exec_path(paths, &env_state.bin_dirs).map_err(|err| err.to_string())?;
        let options = TaskRunOptions {
            workdir,
            env: env_state.vars,
            path_env: Some(path_env),
            cache_dir: paths.cache_dir.clone(),
            force: args.force,
            dry_run: args.dry_run,
            capture_output: json,
            extra_args: args.args.clone(),
        };

        let report = run_task_graph(&env_state.config.tasks, &args.target, &options)
            .map_err(|err| err.to_string())?;

        if json {
            output::print_json(&report)?;
            return Ok(ExitCode::SUCCESS);
        }

        let theme = Theme::stdout();
        for entry in &report.entries {
            let badge = if entry.dry_run {
                theme.accent("dry-run")
            } else if entry.cached {
                theme.dim("cached ")
            } else {
                theme.ok("✓ ok   ")
            };
            anstream::println!(
                "  [{badge}] {} {} {}",
                theme.bold(&entry.name),
                theme.dim(&format!("({} ms)", entry.duration_ms)),
                theme.dim(&format!("→ {}", entry.command))
            );
        }
        return Ok(ExitCode::SUCCESS);
    }

    let candidate_file = PathBuf::from(&args.target);
    if candidate_file.is_file() {
        return run_script_file(paths, &cwd, &candidate_file, args);
    }

    Err(format!(
        "target '{}' is neither a task in vita.toml nor an existing file",
        args.target
    ))
}

fn run_script_file(
    paths: &VitaPaths,
    cwd: &std::path::Path,
    file_path: &std::path::Path,
    args: &RunArgs,
) -> Result<ExitCode, String> {
    let runner = infer_file_runner(file_path).map_err(|err| err.to_string())?;
    let env_state = resolve_environment(
        paths,
        cwd,
        args.profile.clone(),
        Some(file_path.to_path_buf()),
        Vec::new(),
        true,
    )
    .map_err(|err| err.to_string())?;

    let path_env = build_exec_path(paths, &env_state.bin_dirs).map_err(|err| err.to_string())?;

    if args.dry_run {
        let theme = Theme::stdout();
        theme.step_info(
            &format!("{} {}", runner.program, runner.prefix_args.join(" ")),
            &file_path.display().to_string(),
        );
        return Ok(ExitCode::SUCCESS);
    }

    let resolved_runner = env_state
        .bin_dirs
        .iter()
        .find_map(|dir| vita_env::find_executable_in_dir(dir, runner.program));
    let mut command = match &resolved_runner {
        Some(path) => Command::new(path),
        None => Command::new(runner.program),
    };
    command
        .args(&runner.prefix_args)
        .arg(file_path)
        .args(&args.args)
        .env("PATH", path_env);
    for (key, value) in &env_state.vars {
        command.env(key, value);
    }

    let status = command.status().map_err(|err| {
        format!(
            "failed to run '{}' via '{}': {err}",
            file_path.display(),
            runner.program
        )
    })?;

    let code = status
        .code()
        .and_then(|value| u8::try_from(value).ok())
        .unwrap_or(1);
    Ok(ExitCode::from(code))
}
