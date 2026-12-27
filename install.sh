#!/usr/bin/env sh
set -eu

REPO="${VITA_REPO:-loto45/vita}"
VERSION="${VITA_VERSION:-latest}"
INSTALL_DIR="${VITA_INSTALL_DIR:-$HOME/.local/bin}"
ACTIVATE=0
NO_MODIFY_PATH=0

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    C_RESET="$(printf '\033[0m')"
    C_GREEN="$(printf '\033[1;32m')"
    C_CYAN="$(printf '\033[36m')"
    C_DIM="$(printf '\033[2m')"
    C_RED="$(printf '\033[1;31m')"
else
    C_RESET=""
    C_GREEN=""
    C_CYAN=""
    C_DIM=""
    C_RED=""
fi

while [ $# -gt 0 ]; do
    case "$1" in
        --activate)
            ACTIVATE=1
            shift
            ;;
        --no-modify-path)
            NO_MODIFY_PATH=1
            shift
            ;;
        --version)
            VERSION="$2"
            shift 2
            ;;
        --install-dir)
            INSTALL_DIR="$2"
            shift 2
            ;;
        --repo)
            REPO="$2"
            shift 2
            ;;
        *)
            printf '%serror:%s unknown option: %s\n' "$C_RED" "$C_RESET" "$1" >&2
            exit 1
            ;;
    esac
done

print_banner() {
    printf '\n'
    printf '%s __   __ ___ _____  _   %s\n' "$C_GREEN" "$C_RESET"
    printf '%s \\ \\ / /|_ _|_   _|/_\\  %s\n' "$C_GREEN" "$C_RESET"
    printf '%s  \\ V /  | |  | | / _ \\ %s\n' "$C_CYAN" "$C_RESET"
    printf '%s   \\_/  |___| |_|/_/ \\_\\%s\n' "$C_CYAN" "$C_RESET"
    printf '%s  Fast runtime, environment & task manager%s\n\n' "$C_DIM" "$C_RESET"
}

step_info() {
    printf '  %s->%s %s %s%s%s\n' "$C_CYAN" "$C_RESET" "$1" "$C_DIM" "$2" "$C_RESET"
}

step_ok() {
    printf '  %s[ok]%s %s %s%s%s\n' "$C_GREEN" "$C_RESET" "$1" "$C_DIM" "$2" "$C_RESET"
}

need_cmd() {
    command -v "$1" >/dev/null 2>&1
}

download_file() {
    url="$1"
    dest="$2"
    label="$3"
    if need_cmd curl; then
        if ! curl -fsSL -H "User-Agent: vita-installer" "$url" -o "$dest"; then
            printf '%serror:%s failed to download %s from %s\n' "$C_RED" "$C_RESET" "$label" "$url" >&2
            printf 'Verify that release %s exists at https://github.com/%s/releases\n' "$tag" "$REPO" >&2
            exit 1
        fi
    elif need_cmd wget; then
        if ! wget -qO "$dest" "$url"; then
            printf '%serror:%s failed to download %s from %s\n' "$C_RED" "$C_RESET" "$label" "$url" >&2
            printf 'Verify that release %s exists at https://github.com/%s/releases\n' "$tag" "$REPO" >&2
            exit 1
        fi
    else
        printf '%serror:%s curl or wget is required\n' "$C_RED" "$C_RESET" >&2
        exit 1
    fi
}

fetch_latest_release() {
    url="$1"
    if need_cmd curl; then
        curl -sSL -H "User-Agent: vita-installer" -w '\n%{http_code}' "$url"
    elif need_cmd wget; then
        if body="$(wget -qO- "$url" 2>/dev/null)"; then
            printf '%s\n200\n' "$body"
        else
            printf '\n404\n'
        fi
    else
        printf '%serror:%s curl or wget is required\n' "$C_RED" "$C_RESET" >&2
        exit 1
    fi
}

detect_target() {
    os="$(uname -s)"
    arch="$(uname -m)"

    case "$os" in
        Linux) os_part="unknown-linux-musl" ;;
        Darwin) os_part="apple-darwin" ;;
        *)
            printf '%serror:%s unsupported OS: %s\n' "$C_RED" "$C_RESET" "$os" >&2
            exit 1
            ;;
    esac

    case "$arch" in
        x86_64 | amd64) arch_part="x86_64" ;;
        aarch64 | arm64) arch_part="aarch64" ;;
        *)
            printf '%serror:%s unsupported architecture: %s\n' "$C_RED" "$C_RESET" "$arch" >&2
            exit 1
            ;;
    esac

    printf '%s-%s\n' "$arch_part" "$os_part"
}

resolve_version() {
    if [ "$VERSION" != "latest" ]; then
        case "$VERSION" in
            v*) printf '%s\n' "$VERSION" ;;
            *) printf 'v%s\n' "$VERSION" ;;
        esac
        return
    fi

    api_url="https://api.github.com/repos/${REPO}/releases/latest"
    response="$(fetch_latest_release "$api_url")"
    http_code="$(printf '%s\n' "$response" | tail -n 1)"
    body="$(printf '%s\n' "$response" | sed '$d')"

    if [ "$http_code" = "404" ]; then
        printf '%serror:%s no published GitHub Release was found for %s yet.\n' "$C_RED" "$C_RESET" "$REPO" >&2
        printf 'Check https://github.com/%s/releases or build from source with Cargo.\n' "$REPO" >&2
        exit 1
    fi

    if [ "$http_code" != "200" ]; then
        printf '%serror:%s failed to query %s (HTTP %s)\n' "$C_RED" "$C_RESET" "$api_url" "$http_code" >&2
        exit 1
    fi

    tag="$(printf '%s\n' "$body" \
        | sed -n 's/.*"tag_name":[[:space:]]*"\([^"]*\)".*/\1/p' \
        | head -n 1)"

    if [ -z "$tag" ]; then
        printf '%serror:%s unable to resolve latest release tag from %s\n' "$C_RED" "$C_RESET" "$REPO" >&2
        exit 1
    fi

    printf '%s\n' "$tag"
}

compute_sha256() {
    file="$1"
    if need_cmd sha256sum; then
        sha256sum "$file" | awk '{print $1}'
    elif need_cmd shasum; then
        shasum -a 256 "$file" | awk '{print $1}'
    else
        printf '%serror:%s sha256sum or shasum is required for checksum verification\n' "$C_RED" "$C_RESET" >&2
        exit 1
    fi
}

extract_expected_sha256() {
    sums_file="$1"
    asset="$2"
    awk -v target="$asset" '
        {
            name = $2
            sub(/^\*/, "", name)
            sub(/^\.\//, "", name)
            if (name == target) {
                print tolower($1)
                exit
            }
        }
    ' "$sums_file"
}

main() {
    print_banner
    target="$(detect_target)"
    step_info "Resolving release" "(${REPO}, ${target})"
    tag="$(resolve_version)"
    asset="vita-${tag}-${target}.tar.gz"
    base_url="https://github.com/${REPO}/releases/download/${tag}"

    tmp_dir="$(mktemp -d)"
    trap 'rm -rf "$tmp_dir"' EXIT INT TERM

    archive_path="${tmp_dir}/${asset}"
    sums_path="${tmp_dir}/SHA256SUMS.txt"

    step_info "Downloading" "$asset"
    download_file "${base_url}/${asset}" "$archive_path" "$asset"
    download_file "${base_url}/SHA256SUMS.txt" "$sums_path" "SHA256SUMS.txt"

    expected="$(extract_expected_sha256 "$sums_path" "$asset")"
    if [ -z "$expected" ]; then
        printf '%serror:%s missing checksum entry for %s\n' "$C_RED" "$C_RESET" "$asset" >&2
        exit 1
    fi

    actual="$(compute_sha256 "$archive_path" | tr '[:upper:]' '[:lower:]')"
    if [ "$actual" != "$expected" ]; then
        printf '%serror:%s sha256 mismatch for %s\n' "$C_RED" "$C_RESET" "$asset" >&2
        exit 1
    fi
    step_ok "Verified SHA-256 checksum" ""

    mkdir -p "$INSTALL_DIR" "${tmp_dir}/unpack"
    tar -xzf "$archive_path" -C "${tmp_dir}/unpack"

    installed_any=0
    for bin_name in vita vita-shim; do
        bin_src="$(find "${tmp_dir}/unpack" -type f -name "$bin_name" | head -n 1)"
        if [ -n "$bin_src" ]; then
            install -m 0755 "$bin_src" "${INSTALL_DIR}/${bin_name}"
            installed_any=1
        fi
    done

    if [ "$installed_any" -eq 0 ]; then
        printf '%serror:%s release archive did not contain vita binaries\n' "$C_RED" "$C_RESET" >&2
        exit 1
    fi

    step_ok "Installed vita ${tag}" "-> ${INSTALL_DIR}"
    if [ -x "${INSTALL_DIR}/vita" ] && "${INSTALL_DIR}/vita" shims --rebuild >/dev/null 2>&1; then
        step_ok "Shims synchronized" ""
    fi
    printf '\n'

    if [ "$ACTIVATE" -eq 1 ] && [ "$NO_MODIFY_PATH" -eq 0 ]; then
        "${INSTALL_DIR}/vita" setup
    else
        printf '  %sReady!%s Run: %s%s/vita setup%s\n\n' "$C_GREEN" "$C_RESET" "$C_CYAN" "$INSTALL_DIR" "$C_RESET"
    fi
}

main
