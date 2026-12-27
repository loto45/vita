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

    match (shell, mode) {
        (ShellKind::Bash, ActivationMode::Hook) => format!(
            "export VITA_SHELL=bash\n\
case \":$PATH:\" in\n\
  *:\"{install_dir}\":*) ;;\n\
  *) export PATH=\"{install_dir}:$PATH\" ;;\n\
esac\n\
_vita_hook() {{\n\
  local previous_exit=$?\n\
  if [ \"${{_VITA_LAST_PWD:-}}\" != \"$PWD\" ]; then\n\
    _VITA_LAST_PWD=\"$PWD\"\n\
    eval \"$(vita hook-env -s bash)\"\n\
  fi\n\
  return $previous_exit\n\
}}\n\
if [[ \";${{PROMPT_COMMAND:-}};\" != *\";_vita_hook;\"* ]]; then\n\
  PROMPT_COMMAND=\"_vita_hook${{PROMPT_COMMAND:+;$PROMPT_COMMAND}}\"\n\
fi\n\
_vita_hook\n"
        ),
        (ShellKind::Zsh, ActivationMode::Hook) => format!(
            "export VITA_SHELL=zsh\n\
case \":$PATH:\" in\n\
  *:\"{install_dir}\":*) ;;\n\
  *) export PATH=\"{install_dir}:$PATH\" ;;\n\
esac\n\
_vita_hook() {{\n\
  if [[ \"${{_VITA_LAST_PWD:-}}\" != \"$PWD\" ]]; then\n\
    _VITA_LAST_PWD=\"$PWD\"\n\
    eval \"$(vita hook-env -s zsh)\"\n\
  fi\n\
}}\n\
autoload -Uz add-zsh-hook\n\
add-zsh-hook chpwd _vita_hook\n\
_vita_hook\n"
        ),
        (ShellKind::Fish, ActivationMode::Hook) => format!(
            "set -gx VITA_SHELL fish\n\
fish_add_path -p \"{install_dir}\"\n\
function _vita_hook --on-variable PWD\n\
  if test \"$_VITA_LAST_PWD\" != \"$PWD\"\n\
    set -g _VITA_LAST_PWD \"$PWD\"\n\
    vita hook-env -s fish | source\n\
  end\n\
end\n\
_vita_hook\n"
        ),
        (ShellKind::Pwsh, ActivationMode::Hook) => format!(
            "$env:VITA_SHELL = 'pwsh'\n\
if (-not ($env:PATH.Split([IO.Path]::PathSeparator) -contains '{install_dir}')) {{\n\
  $env:PATH = '{install_dir}' + [IO.Path]::PathSeparator + $env:PATH\n\
}}\n\
function global:_vita_hook {{\n\
  if ($global:_VitaLastPwd -ne $PWD.Path) {{\n\
    $global:_VitaLastPwd = $PWD.Path\n\
    vita hook-env -s pwsh | Out-String | Invoke-Expression\n\
  }}\n\
}}\n\
if (-not (Test-Path function:global:_vita_original_prompt)) {{\n\
  Copy-Item function:global:prompt function:global:_vita_original_prompt\n\
  function global:prompt {{\n\
    _vita_hook\n\
    _vita_original_prompt\n\
  }}\n\
}}\n\
_vita_hook\n"
        ),
        (ShellKind::Bash | ShellKind::Zsh, ActivationMode::Shims) => {
            let name = shell.as_str();
            format!(
                "export VITA_SHELL={name}\n\
export PATH=\"{shims_dir}:{install_dir}:$PATH\"\n"
            )
        }
        (ShellKind::Fish, ActivationMode::Shims) => format!(
            "set -gx VITA_SHELL fish\n\
fish_add_path -p \"{install_dir}\"\n\
fish_add_path -p \"{shims_dir}\"\n"
        ),
        (ShellKind::Pwsh, ActivationMode::Shims) => format!(
            "$env:VITA_SHELL = 'pwsh'\n\
$env:PATH = '{shims_dir}' + [IO.Path]::PathSeparator + '{install_dir}' + [IO.Path]::PathSeparator + $env:PATH\n"
        ),
    }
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
}
