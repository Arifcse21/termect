#!/bin/sh
# Termect uninstaller for Linux, macOS and WSL.
#
#   curl -fsSL https://termect.arifcse21.com/termect-uninstall.sh | sh
#
# By default this removes the `termect` binary and keeps your configuration,
# sessions, vault, logs and caches. Set TERMECT_PURGE=1 to remove those too.
#
# Environment overrides:
#   TERMECT_INSTALL_DIR        directory containing the installed `termect`
#   TERMECT_SITE_URL           site hosting termect-uninstall.sh (default:
#                              https://termect.arifcse21.com)
#   TERMECT_UNINSTALL_SCRIPT_URL
#                              exact URL used when delegating from Windows to WSL
#   TERMECT_PURGE=1            also remove user config, data and cache
#   TERMECT_NO_WSL=1           do not auto-delegate from Git Bash to WSL
#   TERMECT_WSL_DISTRO         specific WSL distribution to use
set -eu

SITE_URL="${TERMECT_SITE_URL:-https://termect.arifcse21.com}"
SITE_URL="${SITE_URL%/}"
SCRIPT_URL="${TERMECT_UNINSTALL_SCRIPT_URL:-$SITE_URL/termect-uninstall.sh}"

log() {
    printf 'termect-uninstall: %s\n' "$*" >&2
}

warn() {
    printf 'termect-uninstall: warning: %s\n' "$*" >&2
}

die() {
    printf 'termect-uninstall: error: %s\n' "$*" >&2
    exit 1
}

have() {
    command -v "$1" >/dev/null 2>&1
}

raw_os=$(uname -s 2>/dev/null || printf unknown)

case "$raw_os" in
    MINGW*|MSYS*|CYGWIN*)
        if [ "${TERMECT_NO_WSL:-0}" != "1" ] && have wsl.exe; then
            log "Windows detected; uninstalling Termect inside WSL..."
            wsl_purge=""
            if [ "${TERMECT_PURGE:-0}" = "1" ]; then
                wsl_purge="TERMECT_PURGE=1 "
            fi
            if [ -n "${TERMECT_WSL_DISTRO:-}" ]; then
                if wsl.exe -d "$TERMECT_WSL_DISTRO" sh -c "curl -fsSL '$SCRIPT_URL' | ${wsl_purge}sh" </dev/null; then
                    exit 0
                fi
            else
                if wsl.exe sh -c "curl -fsSL '$SCRIPT_URL' | ${wsl_purge}sh" </dev/null; then
                    exit 0
                fi
            fi
            die "WSL uninstall failed. Make sure a WSL distribution is installed and curl is available inside it."
        fi
        die "native Windows is not supported (Termect runs via WSL). Inside WSL run: curl -fsSL $SCRIPT_URL | sh"
        ;;
    Linux*|Darwin)
        ;;
    *)
        die "unsupported operating system: $raw_os (supported: Linux, macOS, WSL)"
        ;;
esac

target=""

if [ -n "${TERMECT_INSTALL_DIR:-}" ]; then
    candidate="${TERMECT_INSTALL_DIR%/}/termect"
    if [ -e "$candidate" ] || [ -L "$candidate" ]; then
        target="$candidate"
    fi
else
    found=$(command -v termect 2>/dev/null || true)
    if [ -n "$found" ] && { [ -e "$found" ] || [ -L "$found" ]; }; then
        target="$found"
    else
        if [ -n "${HOME:-}" ]; then
            candidate="$HOME/.local/bin/termect"
            if [ -e "$candidate" ] || [ -L "$candidate" ]; then
                target="$candidate"
            fi
        fi
        if [ -z "$target" ]; then
            candidate="/usr/local/bin/termect"
            if [ -e "$candidate" ] || [ -L "$candidate" ]; then
                target="$candidate"
            fi
        fi
    fi
fi

removed=0

if [ -n "$target" ]; then
    rm -f "$target" || die "cannot remove $target (try running with appropriate permissions or set TERMECT_INSTALL_DIR)"
    log "Removed $target"
    removed=1
fi

if [ "$removed" = "0" ]; then
    log "Termect binary was not found (already uninstalled)."
else
    log "Termect was uninstalled."
fi

purge_path() {
    path="$1"
    if [ -z "$path" ] || [ "$path" = "/" ]; then
        warn "refusing to remove unsafe path: '$path'"
        return 0
    fi
    if [ -e "$path" ] || [ -L "$path" ]; then
        rm -rf "$path" || die "cannot remove $path"
        log "Removed $path"
    fi
}

if [ "${TERMECT_PURGE:-0}" = "1" ]; then
    log "Removing Termect user data (TERMECT_PURGE=1)..."

    if [ -n "${TERMECT_CONFIG_DIR:-}" ]; then
        purge_path "$TERMECT_CONFIG_DIR"
    elif [ -n "${HOME:-}" ]; then
        purge_path "${XDG_CONFIG_HOME:-$HOME/.config}/termect"
        purge_path "$HOME/Library/Application Support/termect"
    fi

    if [ -n "${TERMECT_DATA_DIR:-}" ]; then
        purge_path "$TERMECT_DATA_DIR"
    elif [ -n "${HOME:-}" ]; then
        purge_path "${XDG_DATA_HOME:-$HOME/.local/share}/termect"
        purge_path "$HOME/Library/Application Support/termect"
    fi

    if [ -n "${TERMECT_CACHE_DIR:-}" ]; then
        purge_path "$TERMECT_CACHE_DIR"
    elif [ -n "${HOME:-}" ]; then
        purge_path "${XDG_CACHE_HOME:-$HOME/.cache}/termect"
        purge_path "$HOME/Library/Caches/termect"
    fi
else
    log "User data was preserved (config, sessions, vault, logs, caches)."
    log "Re-run with TERMECT_PURGE=1 to remove it too."
fi
