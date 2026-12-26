#!/usr/bin/env sh
set -eu

INSTALL_DIR="${VITA_INSTALL_DIR:-$HOME/.local/bin}"
KEEP_CONFIG=0

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    C_RESET="$(printf '\033[0m')"
    C_GREEN="$(printf '\033[1;32m')"
    C_CYAN="$(printf '\033[36m')"
    C_DIM="$(printf '\033[2m')"
    C_YELLOW="$(printf '\033[1;33m')"
    C_RED="$(printf '\033[1;31m')"
else
    C_RESET=""
    C_GREEN=""
    C_CYAN=""
    C_DIM=""
    C_YELLOW=""
    C_RED=""
fi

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
            printf '%serror:%s unknown option: %s\n' "$C_RED" "$C_RESET" "$1" >&2
            exit 1
            ;;
    esac
done

printf '\n'
printf '%s __   __ ___ _____  _   %s\n' "$C_GREEN" "$C_RESET"
printf '%s \\ \\ / /|_ _|_   _|/_\\  %s\n' "$C_GREEN" "$C_RESET"
printf '%s  \\ V /  | |  | | / _ \\ %s\n' "$C_CYAN" "$C_RESET"
printf '%s   \\_/  |___| |_|/_/ \\_\\%s\n' "$C_CYAN" "$C_RESET"
printf '%s  Uninstaller%s\n\n' "$C_DIM" "$C_RESET"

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
        printf '  %s[ok]%s Removed %s%s%s\n' "$C_GREEN" "$C_RESET" "$C_DIM" "$target" "$C_RESET"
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
        printf '  %s[ok]%s Cleaned profile %s%s%s\n' "$C_GREEN" "$C_RESET" "$C_DIM" "$profile" "$C_RESET"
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

printf '\n'
if [ "$removed_any" -eq 0 ]; then
    printf '  %sVita was not installed.%s\n\n' "$C_YELLOW" "$C_RESET"
else
    printf '  %sVita has been uninstalled.%s\n\n' "$C_GREEN" "$C_RESET"
fi
