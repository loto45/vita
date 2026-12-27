# Changelog

All notable changes to **Vita** are documented in this file.

## [1.0.0] - 2026-12-27

### Added
- **Zero-overhead instant environment refresh**: lightweight shell `vita` wrapper for `bash`, `zsh`, `fish`, and `pwsh` that immediately updates `PATH`, `JAVA_HOME`, `GOROOT`, `VIRTUAL_ENV`, and `.env` variables in the same directory after mutating commands (`use`, `install`, `uninstall`, `upgrade`, `sync`, `trust`, `init`) without adding subprocess overhead to shell prompts.
- **Automatic static shell completions**: `vita setup` and `vita completion <shell> --write` persist static completion scripts under `VITA_DATA_DIR/completions/`, sourced in-process by `vita activate` with zero extra subprocess spawns at shell startup, and automatically refreshed during `vita self-update`.
- **SLSA Build Provenance & Package Manager Manifests**: release workflow publishes GitHub Artifact Attestations (`actions/attest-build-provenance`) plus auto-generated Scoop (`vita.json`) and Homebrew (`vita.rb`) manifests alongside `SHA256SUMS.txt`.
- **Weekly Multi-OS Upstream E2E CI**: `.github/workflows/e2e-upstream.yml` verifies real upstream installs (`node`, `python`, `go`, `uv`) across Linux, Windows, and macOS.
- **Documentation**: complete command and migration guide in [docs/COMMANDS.md](docs/COMMANDS.md) and package distribution instructions under `packaging/`.

## [0.1.9] - 2026-12-27

### Added
- Standalone **Rust** sysroot installation (`rustc`, `cargo`, `rust-std`, `clippy`, `rustfmt`) with SHA-256 verification and zero `rustup` dependency.
- Automatic project Python `.venv` activation (`VIRTUAL_ENV` and `.venv/bin` or `.venv/Scripts`) when a `.venv` exists in the active project root.
- Shell completion generator (`vita completion bash|zsh|fish|pwsh`).

### Fixed
- Windows `.cmd`/`.bat` executable resolution in `vita exec` and `vita run`, and native `cmd /D /S /C` command-line preservation in `vita-tasks`.

## [0.1.8] - 2026-12-27

### Added
- Authenticated `GITHUB_TOKEN` / `GH_TOKEN` requests restricted strictly to `https://api.github.com` with clear rate-limit diagnostics.
- Live TTY download/extraction progress bar (automatically disabled for `--json` and non-TTY streams).
- Cross-OS CI workflow (`.github/workflows/ci.yml`) running `rustfmt`, `clippy`, zero-comments check, and tests across `ubuntu-latest`, `windows-latest`, and `macos-latest`.

## [0.1.7] - 2026-12-27

### Added
- Stateful clean environment revert (`__VITA_DIFF`) in `vita hook-env` across `bash`, `zsh`, `fish`, and `pwsh`, cleanly restoring modified variables and removing project paths when switching or leaving directories.

## [0.1.6] - 2026-12-27

### Added
- Automatic `JAVA_HOME` and `GOROOT` environment exports when `java` or `go` are active.
- Shim health inspection in `vita doctor`, self-healing shim rebuilds via the newly installed binary in `vita self-update`, and automatic shim sync in installers.
- Windows ARM64 asset support for `uv`, `gleam`, and `just`, plus per-asset extraction overrides (`strip_components`, `bin_paths`) fixing `uv` Windows `.zip` extraction.

## [0.1.5] - 2026-12-27

### Fixed
- Windows executable filtering (`.exe`, `.cmd`, `.bat`, `.com` only—excluding `.dll` and `.txt` files from shims), shim normalization to `.exe`, Python `Scripts/` discovery, and Windows `vita-shim` invocation resolution.

## [0.1.4] - 2026-12-26

### Fixed
- Native Windows console ANSI color rendering via `anstream` with 16-color palette support.

## [0.1.3] - 2026-12-26

### Added
- Styled CLI output theme across interactive commands and installers.

## [0.1.2] - 2026-12-26

### Added
- Safe Windows binary self-replacement during `vita self-update` and built-in uninstaller (`vita self-uninstall`, `uninstall.ps1`, `uninstall.sh`).

## [0.1.0] - 2026-12-26

### Added
- Initial release of Vita: 8-crate Rust workspace (`vita-env`, `vita-config`, `vita-plugins`, `vita-store`, `vita-tasks`, `vita-core`, `vita-shim`, `vita-cli`), native backends, declarative TOML plugins, embedded Lua 5.4 `vfox`-compatible plugin engine, deterministic `vita.lock`, `.env`/trust support, and parallel DAG task runner.
