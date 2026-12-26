#!/usr/bin/env sh
set -eu

INSTALL_DIR="${VITA_INSTALL_DIR:-$HOME/.local/bin}"
KEEP_CONFIG=0

while [ $# -gt 0 ]; do
    case "$1" in
        --keep-config)
            KEEP_CONFIG=1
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

DATA_DIR="${VITA_DATA_DIR:-${VITA_HOME:+$VITA_HOME/data}}"
if [ -z "$DATA_DIR" ]; then
    DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/vita"
fi

CACHE_DIR="${VITA_CACHE_DIR:-${VITA_HOME:+$VITA_HOME/cache}}"
if [ -z "$CACHE_DIR" ]; then
    CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/vita"
fi

CONFIG_DIR="${VITA_CONFIG_DIR:-${VITA_HOME:+$VITA_HOME/config}}"
if [ -z "$CONFIG_DIR" ]; then
    CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/vita"
fi

removed_any=0

remove_target() {
    target="$1"
    if [ -e "$target" ] || [ -L "$target" ]; then
        rm -rf "$target"
        printf '  Removed: %s\n' "$target"
        removed_any=1
    fi
}

clean_profile() {
    profile="$1"
    if [ ! -f "$profile" ]; then
        return
    fi
    if grep -q 'vita activate' "$profile" 2>/dev/null; then
        tmp_file="${profile}.vita-tmp.$$"
        grep -v 'vita activate' "$profile" > "$tmp_file" || true
        mv "$tmp_file" "$profile"
        printf '  Cleaned profile: %s\n' "$profile"
        removed_any=1
    fi
}

remove_target "${INSTALL_DIR}/vita"
remove_target "${INSTALL_DIR}/vita-shim"
remove_target "$DATA_DIR"
remove_target "$CACHE_DIR"

if [ "$KEEP_CONFIG" -eq 0 ]; then
    remove_target "$CONFIG_DIR"
fi

clean_profile "${HOME}/.bashrc"
clean_profile "${HOME}/.zshrc"
clean_profile "${HOME}/.config/fish/config.fish"
clean_profile "${HOME}/.config/powershell/Microsoft.PowerShell_profile.ps1"

if [ "$removed_any" -eq 0 ]; then
    printf 'Vita was not installed.\n'
else
    printf 'Vita has been uninstalled.\n'
fi
