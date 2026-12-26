#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
INSTALL_DIR="${VITA_INSTALL_DIR:-$HOME/.local/bin}"
RUN_SETUP=0

while [ $# -gt 0 ]; do
    case "$1" in
        --setup)
            RUN_SETUP=1
            shift
            ;;
        --install-dir)
            INSTALL_DIR="$2"
            shift 2
            ;;
        *)
            printf 'error: unknown option: %s\n' "$1" >&2
            exit 1
            ;;
    esac
done

cargo build --manifest-path "${ROOT_DIR}/Cargo.toml" --release --bins

mkdir -p "$INSTALL_DIR"
install -m 0755 "${ROOT_DIR}/target/release/vita" "${INSTALL_DIR}/vita"
install -m 0755 "${ROOT_DIR}/target/release/vita-shim" "${INSTALL_DIR}/vita-shim"

printf 'Installed vita and vita-shim into %s\n' "$INSTALL_DIR"
"${INSTALL_DIR}/vita" --version

if [ "$RUN_SETUP" -eq 1 ]; then
    "${INSTALL_DIR}/vita" setup
fi
