# Vita Command & Configuration Reference

## Shell & Installation

| Command | Description |
| --- | --- |
| `vita setup [--shell <bash\|zsh\|fish\|pwsh>] [--mode <hook\|shims>]` | Creates Vita directories, configures shell profile activation, installs static shell completions, and rebuilds shims. |
| `vita activate <shell> [--mode <hook\|shims>]` | Prints the shell activation script (including instant `vita` wrapper and static completion loader). |
| `vita hook-env -s <shell>` | Emits minimal stateful PATH/env diff (`__VITA_DIFF`) for the current directory. |
| `vita completion <shell> [--write]` | Prints shell completions to stdout, or persists them to `VITA_DATA_DIR/completions/` with `--write`. |
| `vita doctor` | Verifies binaries, PATH, shell activation, directories, shim health, and competing managers. |
| `vita paths` | Displays resolved XDG / `VITA_*` directories. |
| `vita self-update [--check] [--version <tag>]` | Downloads, SHA-256 verifies, installs a new Vita release, and refreshes shims and completions. |
| `vita self-uninstall [--yes] [--config] [--keep-profile] [--dry-run]` | Cleanly removes Vita binaries, data, cache, optional config, and shell profile hooks. |

## Toolchains & Versions

| Command | Description |
| --- | --- |
| `vita init [--force]` | Creates `vita.toml`, importing detected legacy files (`.nvmrc`, `.python-version`, `go.mod`, `rust-toolchain.toml`, `.tool-versions`, `mise.toml`, etc.). |
| `vita use <tool>@<version> [-g\|--global] [--no-install] [--offline]` | Pins a tool version in `vita.toml` (or global config) and installs it. Alias: `vita u`. |
| `vita install [tool@version ...] [--offline]` | Installs specified tools or all tools declared in the active project. Alias: `vita i`. |
| `vita uninstall <tool>@<version>` | Removes an installed tool version and updates shims. Alias: `vita rm`. |
| `vita upgrade [tool ...] [--offline]` | Upgrades installed project tools to the newest version matching their specs. Alias: `vita up`. |
| `vita ls` | Lists all locally installed tools and versions. |
| `vita ls-remote <tool> [--limit <n>] [--offline]` | Lists available upstream versions for a tool. |
| `vita current [path]` | Shows resolved active tool versions and their configuration sources. |
| `vita which <binary>` | Resolves the exact executable path for the current project. |
| `vita exec [--file <path>] -- <command...>` | Executes a command with the resolved project (or per-file `@vita` directive) environment. |
| `vita shims [--rebuild]` | Lists or rebuilds native `vita-shim` executables. |

## Lockfile, Cache & Plugins

| Command | Description |
| --- | --- |
| `vita lock [--check] [--offline]` | Generates or verifies `vita.lock` with exact versions and SHA-256 checksums. |
| `vita sync [--offline]` | Installs the exact tool versions pinned in `vita.lock`. |
| `vita cache info \| clean \| prune [--dry-run]` | Inspects cache size, clears downloads, or prunes unused installed tool versions. |
| `vita plugin ls` | Lists native Rust backends, built-in catalog entries, and installed TOML/Lua plugins. |
| `vita plugin search [query]` | Searches community plugins from the `vfox` registry. |
| `vita plugin add <source>` | Installs a plugin by community name, GitHub `owner/repo`, local path, or URL. |
| `vita plugin remove <name>` | Removes an installed TOML or Lua plugin. Alias: `vita plugin rm`. |
| `vita plugin new <name>` | Scaffolds a new declarative TOML plugin manifest. |

## Environment, Trust & Tasks

| Command | Description |
| --- | --- |
| `vita trust [--untrust] [--show] [path]` | Grants or revokes permission for a directory to load `.env` files, `[env]` tables, and tasks. |
| `vita env [--profile <name>] [--shell <shell>]` | Prints resolved project environment variables (including `JAVA_HOME`, `GOROOT`, and `.venv`). |
| `vita tasks` | Lists tasks defined in `vita.toml`. |
| `vita run <task> [--force]` | Executes a task DAG in parallel waves with incremental SHA-256 source-file caching. |

All inspection and management commands accept `--json` for machine-readable output.

## `vita.toml` Example

```toml
[tools]
node = "22"
python = "3.13"
go = "1.23"
rust = "1.84.0"

[env]
APP_ENV = "development"
_.file = ".env"

[env.production]
APP_ENV = "production"

[tasks.lint]
run = "npm run lint"
sources = ["src/**/*.ts", "package.json"]

[tasks.test]
run = "npm test"
depends = ["lint"]
```

## Per-File `@vita` Directives

Vita can resolve tool versions directly from the header of a script when using `vita exec --file <script> -- ...`:

```js
// @vita node=20.18.0
console.log(process.version);
```

Supported comment prefixes: `//`, `#`, `--`, `;`, and `/* ... */`.

## Migrating from `mise`, `vfox`, `nvm`, or `pyenv`

1. Install Vita and run `vita setup`.
2. Inside an existing repository, run `vita init` to automatically import `.tool-versions`, `mise.toml`, `.nvmrc`, `.node-version`, `.python-version`, `go.mod`, `rust-toolchain.toml`, `.java-version`, `.sdkmanrc`, `.ruby-version`, or `global.json`.
3. Run `vita install` and `vita lock` to pin reproducible SHA-256 artifacts.
4. For specialized runtimes not in Vita's native backends or built-in catalog, run `vita plugin search <lang>` and `vita plugin add <lang>` (full `vfox` Lua 5.4 plugin compatibility).
5. Remove the old version manager initialization line from your shell profile and verify with `vita doctor`.
