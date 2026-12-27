use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::VitaPaths;
use crate::shell::{ActivationMode, ShellKind};

pub const VITA_DIFF_ENV_VAR: &str = "__VITA_DIFF";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookEnvState {
    #[serde(default)]
    pub prev_env: BTreeMap<String, Option<String>>,
    #[serde(default)]
    pub added_paths: Vec<PathBuf>,
}

impl HookEnvState {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.prev_env.is_empty() && self.added_paths.is_empty()
    }
}

pub fn render_activation_script(
    shell: ShellKind,
    paths: &VitaPaths,
    mode: ActivationMode,
) -> String {
    let install_dir = escape_for_shell(shell, &paths.install_dir);
    let shims_dir = escape_for_shell(shell, &paths.shims_dir());
    let completion_snippet = render_completion_snippet(shell, paths);

    match (shell, mode) {
        (ShellKind::Bash, ActivationMode::Hook) => {
            render_bash_hook_activation(&install_dir, &completion_snippet)
        }
        (ShellKind::Zsh, ActivationMode::Hook) => {
            render_zsh_hook_activation(&install_dir, &completion_snippet)
        }
        (ShellKind::Fish, ActivationMode::Hook) => {
            render_fish_hook_activation(&install_dir, &completion_snippet)
        }
        (ShellKind::Pwsh, ActivationMode::Hook) => {
            let vita_bin = escape_for_shell(shell, &paths.vita_binary());
            render_pwsh_hook_activation(&install_dir, &vita_bin, &completion_snippet)
        }
        (ShellKind::Bash | ShellKind::Zsh, ActivationMode::Shims) => {
            let name = shell.as_str();
            format!(
                "export VITA_SHELL={name}\n\
export PATH=\"{shims_dir}:{install_dir}:$PATH\"\n\
{completion_snippet}"
            )
        }
        (ShellKind::Fish, ActivationMode::Shims) => format!(
            "set -gx VITA_SHELL fish\n\
fish_add_path -p \"{install_dir}\"\n\
fish_add_path -p \"{shims_dir}\"\n\
{completion_snippet}"
        ),
        (ShellKind::Pwsh, ActivationMode::Shims) => format!(
            "$env:VITA_SHELL = 'pwsh'\n\
$env:PATH = '{shims_dir}' + [IO.Path]::PathSeparator + '{install_dir}' + [IO.Path]::PathSeparator + $env:PATH\n\
{completion_snippet}"
        ),
    }
}

fn render_completion_snippet(shell: ShellKind, paths: &VitaPaths) -> String {
    let comp_file = escape_for_shell(shell, &paths.completion_file(shell));
    match shell {
        ShellKind::Bash => format!("if [ -f \"{comp_file}\" ]; then . \"{comp_file}\"; fi\n"),
        ShellKind::Zsh => {
            let comp_dir = escape_for_shell(shell, &paths.completions_dir());
            format!(
                "if [ -f \"{comp_file}\" ]; then\n\
  if (( $+functions[compdef] )); then\n\
    source \"{comp_file}\"\n\
  else\n\
    fpath=(\"{comp_dir}\" $fpath)\n\
  fi\n\
fi\n"
            )
        }
        ShellKind::Fish => format!(
            "if test -f \"{comp_file}\"\n\
  source \"{comp_file}\"\n\
end\n"
        ),
        ShellKind::Pwsh => format!("if (Test-Path '{comp_file}') {{ . '{comp_file}' }}\n"),
    }
}

fn render_bash_hook_activation(install_dir: &str, completion_snippet: &str) -> String {
    format!(
        "export VITA_SHELL=bash\n\
case \":$PATH:\" in\n\
  *:\"{install_dir}\":*) ;;\n\
  *) export PATH=\"{install_dir}:$PATH\" ;;\n\
esac\n\
_vita_hook() {{\n\
  local previous_exit=$?\n\
  if [ \"${{_VITA_LAST_PWD:-}}\" != \"$PWD\" ]; then\n\
    _VITA_LAST_PWD=\"$PWD\"\n\
    eval \"$(command vita hook-env -s bash)\"\n\
  fi\n\
  return $previous_exit\n\
}}\n\
vita() {{\n\
  command vita \"$@\"\n\
  local _vita_exit=$?\n\
  local _vita_cmd=\"\"\n\
  local _vita_arg\n\
  for _vita_arg in \"$@\"; do\n\
    case \"$_vita_arg\" in\n\
      -*) ;;\n\
      *) _vita_cmd=\"$_vita_arg\"; break ;;\n\
    esac\n\
  done\n\
  case \"$_vita_cmd\" in\n\
    use|u|install|i|uninstall|rm|upgrade|up|sync|trust|init)\n\
      _VITA_LAST_PWD=\"\"\n\
      _vita_hook\n\
      ;;\n\
  esac\n\
  return $_vita_exit\n\
}}\n\
if [[ \";${{PROMPT_COMMAND:-}};\" != *\";_vita_hook;\"* ]]; then\n\
  PROMPT_COMMAND=\"_vita_hook${{PROMPT_COMMAND:+;$PROMPT_COMMAND}}\"\n\
fi\n\
{completion_snippet}\
_vita_hook\n"
    )
}

fn render_zsh_hook_activation(install_dir: &str, completion_snippet: &str) -> String {
    format!(
        "export VITA_SHELL=zsh\n\
case \":$PATH:\" in\n\
  *:\"{install_dir}\":*) ;;\n\
  *) export PATH=\"{install_dir}:$PATH\" ;;\n\
esac\n\
_vita_hook() {{\n\
  if [[ \"${{_VITA_LAST_PWD:-}}\" != \"$PWD\" ]]; then\n\
    _VITA_LAST_PWD=\"$PWD\"\n\
    eval \"$(command vita hook-env -s zsh)\"\n\
  fi\n\
}}\n\
vita() {{\n\
  command vita \"$@\"\n\
  local _vita_exit=$?\n\
  local _vita_cmd=\"\"\n\
  local _vita_arg\n\
  for _vita_arg in \"$@\"; do\n\
    case \"$_vita_arg\" in\n\
      -*) ;;\n\
      *) _vita_cmd=\"$_vita_arg\"; break ;;\n\
    esac\n\
  done\n\
  case \"$_vita_cmd\" in\n\
    use|u|install|i|uninstall|rm|upgrade|up|sync|trust|init)\n\
      _VITA_LAST_PWD=\"\"\n\
      _vita_hook\n\
      ;;\n\
  esac\n\
  return $_vita_exit\n\
}}\n\
autoload -Uz add-zsh-hook\n\
add-zsh-hook chpwd _vita_hook\n\
{completion_snippet}\
_vita_hook\n"
    )
}

fn render_fish_hook_activation(install_dir: &str, completion_snippet: &str) -> String {
    format!(
        "set -gx VITA_SHELL fish\n\
fish_add_path -p \"{install_dir}\"\n\
function _vita_hook --on-variable PWD\n\
  if test \"$_VITA_LAST_PWD\" != \"$PWD\"\n\
    set -g _VITA_LAST_PWD \"$PWD\"\n\
    command vita hook-env -s fish | source\n\
  end\n\
end\n\
function vita --wraps vita\n\
  command vita $argv\n\
  set -l _vita_exit $status\n\
  set -l _vita_cmd \"\"\n\
  for _vita_arg in $argv\n\
    if not string match -q -- '-*' $_vita_arg\n\
      set _vita_cmd $_vita_arg\n\
      break\n\
    end\n\
  end\n\
  switch $_vita_cmd\n\
    case use u install i uninstall rm upgrade up sync trust init\n\
      set -g _VITA_LAST_PWD \"\"\n\
      _vita_hook\n\
  end\n\
  return $_vita_exit\n\
end\n\
{completion_snippet}\
_vita_hook\n"
    )
}

fn render_pwsh_hook_activation(
    install_dir: &str,
    vita_bin: &str,
    completion_snippet: &str,
) -> String {
    format!(
        "$env:VITA_SHELL = 'pwsh'\n\
if (-not ($env:PATH.Split([IO.Path]::PathSeparator) -contains '{install_dir}')) {{\n\
  $env:PATH = '{install_dir}' + [IO.Path]::PathSeparator + $env:PATH\n\
}}\n\
$global:_VitaBin = '{vita_bin}'\n\
if (-not (Test-Path $global:_VitaBin)) {{\n\
  $global:_VitaBin = (Get-Command -Name vita -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source)\n\
}}\n\
function global:_vita_hook {{\n\
  if ($global:_VitaLastPwd -ne $PWD.Path) {{\n\
    $global:_VitaLastPwd = $PWD.Path\n\
    & $global:_VitaBin hook-env -s pwsh | Out-String | Invoke-Expression\n\
  }}\n\
}}\n\
function global:vita {{\n\
  & $global:_VitaBin @args\n\
  $exitCode = $LASTEXITCODE\n\
  $cmd = ''\n\
  foreach ($arg in $args) {{\n\
    if ($arg -and -not $arg.ToString().StartsWith('-')) {{\n\
      $cmd = $arg.ToString()\n\
      break\n\
    }}\n\
  }}\n\
  if ($cmd -in @('use','u','install','i','uninstall','rm','upgrade','up','sync','trust','init')) {{\n\
    $global:_VitaLastPwd = ''\n\
    _vita_hook\n\
  }}\n\
  $global:LASTEXITCODE = $exitCode\n\
}}\n\
if (-not (Test-Path function:global:_vita_original_prompt)) {{\n\
  Copy-Item function:global:prompt function:global:_vita_original_prompt\n\
  function global:prompt {{\n\
    _vita_hook\n\
    _vita_original_prompt\n\
  }}\n\
}}\n\
{completion_snippet}\
_vita_hook\n"
    )
}

pub fn render_hook_env_script(
    shell: ShellKind,
    paths: &VitaPaths,
    tool_bin_dirs: &[PathBuf],
    env_vars: &BTreeMap<String, String>,
) -> String {
    let mut ordered = Vec::with_capacity(tool_bin_dirs.len() + 2);
    for dir in tool_bin_dirs {
        ordered.push(dir.clone());
    }
    ordered.push(paths.shims_dir());
    ordered.push(paths.install_dir.clone());

    let mut script = String::new();
    match shell {
        ShellKind::Bash | ShellKind::Zsh => {
            for dir in ordered.iter().rev() {
                let escaped = escape_for_shell(shell, dir);
                let _ = writeln!(
                    script,
                    "case \":$PATH:\" in *:\"{escaped}\":*) ;; *) export PATH=\"{escaped}:$PATH\" ;; esac"
                );
            }
        }
        ShellKind::Fish => {
            for dir in ordered.iter().rev() {
                let escaped = escape_for_shell(shell, dir);
                let _ = writeln!(script, "fish_add_path -p \"{escaped}\"");
            }
        }
        ShellKind::Pwsh => {
            for dir in ordered.iter().rev() {
                let escaped = escape_for_shell(shell, dir);
                let _ = writeln!(
                    script,
                    "if (-not ($env:PATH.Split([IO.Path]::PathSeparator) -contains '{escaped}')) {{ $env:PATH = '{escaped}' + [IO.Path]::PathSeparator + $env:PATH }}"
                );
            }
        }
    }

    script.push_str(&render_env_exports(shell, env_vars));
    script
}

pub fn render_hook_env_diff_script(
    shell: ShellKind,
    paths: &VitaPaths,
    tool_bin_dirs: &[PathBuf],
    desired_env: &BTreeMap<String, String>,
    current_env: &BTreeMap<String, String>,
    current_path: Option<&OsStr>,
) -> String {
    let had_diff_var = lookup_env(current_env, VITA_DIFF_ENV_VAR).is_some();
    let prev_state: HookEnvState = lookup_env(current_env, VITA_DIFF_ENV_VAR)
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or_default();

    let mut script = String::new();

    let existing_paths: Vec<PathBuf> = current_path
        .map(|raw| env::split_paths(raw).collect())
        .unwrap_or_default();
    let final_paths = compute_updated_paths(
        &existing_paths,
        &prev_state.added_paths,
        tool_bin_dirs,
        &paths.shims_dir(),
        &paths.install_dir,
    );
    if !paths_equal(&existing_paths, &final_paths) {
        append_set_path(&mut script, shell, &final_paths);
    }

    let mut new_prev_env: BTreeMap<String, Option<String>> = BTreeMap::new();

    for (key, original) in &prev_state.prev_env {
        if !is_manageable_env_key(key) || desired_env.contains_key(key) {
            continue;
        }
        match original {
            Some(old_value) => {
                if lookup_env(current_env, key).map(String::as_str) != Some(old_value.as_str()) {
                    append_set_env(&mut script, shell, key, old_value);
                }
            }
            None => {
                if lookup_env(current_env, key).is_some() {
                    append_unset_env(&mut script, shell, key);
                }
            }
        }
    }

    for (key, desired_value) in desired_env {
        if !is_manageable_env_key(key) {
            continue;
        }
        let original = if let Some(saved) = prev_state.prev_env.get(key) {
            saved.clone()
        } else {
            lookup_env(current_env, key).cloned()
        };
        new_prev_env.insert(key.clone(), original);

        if lookup_env(current_env, key).map(String::as_str) != Some(desired_value.as_str()) {
            append_set_env(&mut script, shell, key, desired_value);
        }
    }

    let next_state = HookEnvState {
        prev_env: new_prev_env,
        added_paths: dedup_paths(tool_bin_dirs),
    };

    if next_state.is_empty() {
        if had_diff_var {
            append_unset_env(&mut script, shell, VITA_DIFF_ENV_VAR);
        }
    } else if next_state != prev_state || !had_diff_var {
        if let Ok(serialized) = serde_json::to_string(&next_state) {
            append_set_env(&mut script, shell, VITA_DIFF_ENV_VAR, &serialized);
        }
    }

    script
}

pub fn render_env_exports(shell: ShellKind, env_vars: &BTreeMap<String, String>) -> String {
    let mut script = String::new();
    for (key, value) in env_vars {
        if !is_manageable_env_key(key) {
            continue;
        }
        append_set_env(&mut script, shell, key, value);
    }
    script
}

fn compute_updated_paths(
    existing_paths: &[PathBuf],
    prev_added: &[PathBuf],
    tool_bin_dirs: &[PathBuf],
    shims_dir: &Path,
    install_dir: &Path,
) -> Vec<PathBuf> {
    let mut result = Vec::with_capacity(existing_paths.len() + tool_bin_dirs.len() + 2);
    let mut seen = Vec::with_capacity(existing_paths.len() + tool_bin_dirs.len() + 2);

    for dir in tool_bin_dirs
        .iter()
        .chain([shims_dir.to_path_buf(), install_dir.to_path_buf()].iter())
    {
        let key = normalize_path_key(dir);
        if !key.is_empty() && !seen.contains(&key) {
            seen.push(key);
            result.push(dir.clone());
        }
    }

    let removed_keys: Vec<String> = prev_added.iter().map(|p| normalize_path_key(p)).collect();
    for dir in existing_paths {
        let key = normalize_path_key(dir);
        if key.is_empty() || removed_keys.contains(&key) || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        result.push(dir.clone());
    }

    result
}

fn dedup_paths(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(paths.len());
    let mut seen = Vec::with_capacity(paths.len());
    for dir in paths {
        let key = normalize_path_key(dir);
        if !key.is_empty() && !seen.contains(&key) {
            seen.push(key);
            out.push(dir.clone());
        }
    }
    out
}

fn paths_equal(left: &[PathBuf], right: &[PathBuf]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right.iter())
            .all(|(a, b)| normalize_path_key(a) == normalize_path_key(b))
}

fn normalize_path_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let trimmed = if raw.len() > 1 {
        raw.trim_end_matches(['/', '\\'])
    } else {
        raw.as_ref()
    };
    if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

fn append_set_path(script: &mut String, shell: ShellKind, dirs: &[PathBuf]) {
    match shell {
        ShellKind::Bash | ShellKind::Zsh | ShellKind::Pwsh => {
            let joined = join_paths_for_shell(shell, dirs);
            append_set_env(script, shell, "PATH", &joined);
        }
        ShellKind::Fish => {
            let _ = write!(script, "set -gx PATH");
            for dir in dirs {
                let escaped = escape_fish(&dir.to_string_lossy());
                let _ = write!(script, " '{escaped}'");
            }
            script.push('\n');
        }
    }
}

fn join_paths_for_shell(shell: ShellKind, dirs: &[PathBuf]) -> String {
    let sep = match shell {
        ShellKind::Pwsh if cfg!(windows) => ";",
        ShellKind::Pwsh | ShellKind::Bash | ShellKind::Zsh | ShellKind::Fish => ":",
    };
    dirs.iter()
        .map(|dir| dir.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(sep)
}

fn append_set_env(script: &mut String, shell: ShellKind, key: &str, value: &str) {
    match shell {
        ShellKind::Bash | ShellKind::Zsh => {
            let escaped = escape_posix_single(value);
            let _ = writeln!(script, "export {key}='{escaped}'");
        }
        ShellKind::Fish => {
            let escaped = escape_fish(value);
            let _ = writeln!(script, "set -gx {key} '{escaped}'");
        }
        ShellKind::Pwsh => {
            let escaped = value.replace('\'', "''");
            let _ = writeln!(script, "$env:{key} = '{escaped}'");
        }
    }
}

fn append_unset_env(script: &mut String, shell: ShellKind, key: &str) {
    match shell {
        ShellKind::Bash | ShellKind::Zsh => {
            let _ = writeln!(script, "unset {key}");
        }
        ShellKind::Fish => {
            let _ = writeln!(script, "set -e {key}");
        }
        ShellKind::Pwsh => {
            let _ = writeln!(
                script,
                "Remove-Item -Path 'Env:{key}' -ErrorAction SilentlyContinue"
            );
        }
    }
}

fn is_manageable_env_key(key: &str) -> bool {
    if key.eq_ignore_ascii_case("PATH") || key == VITA_DIFF_ENV_VAR {
        return false;
    }
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn lookup_env<'a>(env_map: &'a BTreeMap<String, String>, key: &str) -> Option<&'a String> {
    if let Some(val) = env_map.get(key) {
        return Some(val);
    }
    if cfg!(windows) {
        env_map
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    } else {
        None
    }
}

fn escape_for_shell(shell: ShellKind, path: &Path) -> String {
    let raw = path.to_string_lossy();
    match shell {
        ShellKind::Pwsh => raw.replace('\'', "''"),
        ShellKind::Bash | ShellKind::Zsh | ShellKind::Fish => {
            raw.replace('\\', "\\\\").replace('"', "\\\"")
        }
    }
}

fn escape_posix_single(value: &str) -> String {
    value.replace('\'', "'\"'\"'")
}

fn escape_fish(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn sample_paths() -> VitaPaths {
        let map = HashMap::from([("HOME", "/home/tester")]);
        VitaPaths::from_lookup(|k| map.get(k).map(|v| (*v).to_string())).expect("sample paths")
    }

    #[test]
    fn renders_bash_hook_with_pwd_guard() {
        let script =
            render_activation_script(ShellKind::Bash, &sample_paths(), ActivationMode::Hook);
        assert!(script.contains("VITA_SHELL=bash"));
        assert!(script.contains("_VITA_LAST_PWD"));
        assert!(script.contains("vita hook-env -s bash"));
    }

    #[test]
    fn renders_all_shells_in_both_modes() {
        let paths = sample_paths();
        for shell in ShellKind::all() {
            let hook = render_activation_script(shell, &paths, ActivationMode::Hook);
            let shims = render_activation_script(shell, &paths, ActivationMode::Shims);
            assert!(hook.contains("VITA_SHELL"));
            assert!(shims.contains("shims"));
        }
    }

    #[test]
    fn renders_hook_env_for_tool_paths_and_env_vars() {
        let paths = sample_paths();
        let extra = vec![PathBuf::from(
            "/home/tester/.local/share/vita/installs/node/22/bin",
        )];
        let env_vars = BTreeMap::from([("NODE_ENV".to_string(), "development".to_string())]);
        let output = render_hook_env_script(ShellKind::Zsh, &paths, &extra, &env_vars);
        assert!(output.contains("installs/node/22/bin"));
        assert!(output.contains("shims"));
        assert!(output.contains("export NODE_ENV='development'"));
    }

    #[test]
    fn diffs_and_reverts_paths_and_env_across_project_transitions() {
        let paths = sample_paths();
        let node_bin = paths.installs_dir().join("node").join("20").join("bin");
        let go_bin = paths.installs_dir().join("go").join("1.23").join("bin");
        let node_str = node_bin.to_string_lossy().to_string();
        let go_str = go_bin.to_string_lossy().to_string();

        let mut env_map = BTreeMap::from([("NODE_ENV".to_string(), "staging".to_string())]);
        let base_path =
            env::join_paths([Path::new("/usr/local/bin"), Path::new("/usr/bin")]).expect("join");

        let enter_node = render_hook_env_diff_script(
            ShellKind::Bash,
            &paths,
            std::slice::from_ref(&node_bin),
            &BTreeMap::from([
                ("NODE_ENV".to_string(), "development".to_string()),
                ("API_KEY".to_string(), "secret".to_string()),
            ]),
            &env_map,
            Some(&base_path),
        );
        assert!(enter_node.contains(&node_str));
        assert!(enter_node.contains("export NODE_ENV='development'"));
        assert!(enter_node.contains("export API_KEY='secret'"));
        assert!(enter_node.contains("export __VITA_DIFF="));

        let state_node = HookEnvState {
            prev_env: BTreeMap::from([
                ("NODE_ENV".to_string(), Some("staging".to_string())),
                ("API_KEY".to_string(), None),
            ]),
            added_paths: vec![node_bin.clone()],
        };
        env_map.insert("NODE_ENV".to_string(), "development".to_string());
        env_map.insert("API_KEY".to_string(), "secret".to_string());
        env_map.insert(
            VITA_DIFF_ENV_VAR.to_string(),
            serde_json::to_string(&state_node).expect("serialize node state"),
        );
        let path_in_node = env::join_paths([
            node_bin.as_path(),
            paths.shims_dir().as_path(),
            paths.install_dir.as_path(),
            Path::new("/usr/local/bin"),
            Path::new("/usr/bin"),
        ])
        .expect("join node path");

        let switch_to_go = render_hook_env_diff_script(
            ShellKind::Bash,
            &paths,
            std::slice::from_ref(&go_bin),
            &BTreeMap::from([
                ("NODE_ENV".to_string(), "production".to_string()),
                ("GOROOT".to_string(), "/home/tester/go".to_string()),
            ]),
            &env_map,
            Some(&path_in_node),
        );
        assert!(!switch_to_go.contains(&node_str));
        assert!(switch_to_go.contains(&go_str));
        assert!(switch_to_go.contains("unset API_KEY"));
        assert!(switch_to_go.contains("export NODE_ENV='production'"));
        assert!(switch_to_go.contains("export GOROOT='/home/tester/go'"));

        let state_go = HookEnvState {
            prev_env: BTreeMap::from([
                ("NODE_ENV".to_string(), Some("staging".to_string())),
                ("GOROOT".to_string(), None),
            ]),
            added_paths: vec![go_bin.clone()],
        };
        env_map.remove("API_KEY");
        env_map.insert("NODE_ENV".to_string(), "production".to_string());
        env_map.insert("GOROOT".to_string(), "/home/tester/go".to_string());
        env_map.insert(
            VITA_DIFF_ENV_VAR.to_string(),
            serde_json::to_string(&state_go).expect("serialize go state"),
        );
        let path_in_go = env::join_paths([
            go_bin.as_path(),
            paths.shims_dir().as_path(),
            paths.install_dir.as_path(),
            Path::new("/usr/local/bin"),
            Path::new("/usr/bin"),
        ])
        .expect("join go path");

        let leave_all = render_hook_env_diff_script(
            ShellKind::Bash,
            &paths,
            &[],
            &BTreeMap::new(),
            &env_map,
            Some(&path_in_go),
        );
        assert!(!leave_all.contains(&go_str));
        assert!(leave_all.contains("export NODE_ENV='staging'"));
        assert!(leave_all.contains("unset GOROOT"));
        assert!(leave_all.contains("unset __VITA_DIFF"));
    }

    #[test]
    fn renders_pwsh_and_fish_unsets_and_path_updates() {
        let paths = sample_paths();
        let java_bin = paths.installs_dir().join("java").join("21").join("bin");
        let java_str = java_bin.to_string_lossy().to_string();
        let state = HookEnvState {
            prev_env: BTreeMap::from([("JAVA_HOME".to_string(), None)]),
            added_paths: vec![java_bin.clone()],
        };
        let env_map = BTreeMap::from([
            ("JAVA_HOME".to_string(), "/tmp/java".to_string()),
            (
                VITA_DIFF_ENV_VAR.to_string(),
                serde_json::to_string(&state).expect("serialize"),
            ),
        ]);
        let current_path = env::join_paths([java_bin.as_path(), Path::new("/usr/bin")])
            .expect("join current path");

        let pwsh = render_hook_env_diff_script(
            ShellKind::Pwsh,
            &paths,
            &[],
            &BTreeMap::new(),
            &env_map,
            Some(&current_path),
        );
        assert!(pwsh.contains("Remove-Item -Path 'Env:JAVA_HOME' -ErrorAction SilentlyContinue"));
        assert!(pwsh.contains("Remove-Item -Path 'Env:__VITA_DIFF' -ErrorAction SilentlyContinue"));
        assert!(pwsh.contains("$env:PATH = "));
        assert!(!pwsh.contains(&java_str));

        let fish = render_hook_env_diff_script(
            ShellKind::Fish,
            &paths,
            &[],
            &BTreeMap::new(),
            &env_map,
            Some(&current_path),
        );
        assert!(fish.contains("set -e JAVA_HOME"));
        assert!(fish.contains("set -e __VITA_DIFF"));
        assert!(fish.contains("set -gx PATH "));
        assert!(!fish.contains(&java_str));
    }

    #[test]
    fn renders_instant_vita_wrapper_and_completions_for_all_shells() {
        let paths = sample_paths();
        for shell in ShellKind::all() {
            let hook = render_activation_script(shell, &paths, ActivationMode::Hook);
            assert!(hook.contains("use"));
            assert!(hook.contains("sync"));
            assert!(hook.contains("_vita_hook"));
            assert!(hook.contains("completions"));

            let shims = render_activation_script(shell, &paths, ActivationMode::Shims);
            assert!(shims.contains("completions"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn bash_wrapper_refreshes_same_directory_and_preserves_exit_code() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;

        let temp = tempfile::tempdir().expect("tempdir");
        let bin_dir = temp.path().join("bin");
        let data_dir = temp.path().join("data");
        let comp_dir = data_dir.join("completions");
        fs::create_dir_all(&bin_dir).expect("mkdir bin");
        fs::create_dir_all(&comp_dir).expect("mkdir completions");

        let count_file = temp.path().join("hook_count");
        let comp_marker = temp.path().join("comp_loaded");
        fs::write(
            comp_dir.join("vita.bash"),
            format!("echo loaded > '{}'\n", comp_marker.display()),
        )
        .expect("write completion");

        let mock_vita = bin_dir.join("vita");
        let mock_script = format!(
            "#!/usr/bin/env bash\n\
if [ \"$1\" = \"hook-env\" ]; then\n\
  n=$(cat '{count}' 2>/dev/null || echo 0)\n\
  n=$((n + 1))\n\
  echo \"$n\" > '{count}'\n\
  echo \"export MOCK_HOOK_CALLS=$n\"\n\
  exit 0\n\
fi\n\
if [ \"$1\" = \"use\" ]; then\n\
  exit 7\n\
fi\n\
exit 0\n",
            count = count_file.display()
        );
        fs::write(&mock_vita, mock_script).expect("write mock vita");
        let mut perms = fs::metadata(&mock_vita).expect("meta").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&mock_vita, perms).expect("chmod");

        let paths = VitaPaths {
            home_dir: temp.path().to_path_buf(),
            install_dir: bin_dir,
            config_dir: temp.path().join("config"),
            data_dir,
            cache_dir: temp.path().join("cache"),
        };
        let activation = render_activation_script(ShellKind::Bash, &paths, ActivationMode::Hook);
        let test_script = format!(
            "{activation}\n\
initial=$MOCK_HOOK_CALLS\n\
vita --version\n\
after_version=$MOCK_HOOK_CALLS\n\
vita use node@22\n\
use_exit=$?\n\
after_use=$MOCK_HOOK_CALLS\n\
echo \"$initial:$after_version:$use_exit:$after_use\"\n"
        );
        let output = Command::new("bash")
            .arg("-c")
            .arg(test_script)
            .output()
            .expect("run bash");
        assert!(
            output.status.success(),
            "bash stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout.trim(), "1:1:7:2");
        assert!(comp_marker.is_file());
    }
}
