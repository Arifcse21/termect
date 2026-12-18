#!/bin/sh
# Termect uninstaller for Linux, macOS and WSL.
#
# install.sh copies this script next to the termect binary. Run it locally:
#   ~/.local/bin/termect-uninstall.sh
# or, when installed as root:
#   /usr/local/bin/termect-uninstall.sh
#
# By default this removes the termect binary and this uninstaller script while
# keeping your configuration, sessions, vault, logs and caches. Set
# TERMECT_PURGE=1 to remove those too.
#
# Environment overrides:
#   TERMECT_INSTALL_DIR        custom install directory
#   TERMECT_PURGE=1            also remove user config, data and cache
#   TERMECT_NO_WSL=1           do not auto-delegate from Git Bash to WSL
#   TERMECT_WSL_DISTRO         specific WSL distribution to use
set -eu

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
            log "Windows detected; running Termect uninstaller inside WSL..."
            wsl_script='uninstaller="$HOME/.local/bin/termect-uninstall.sh"; if [ ! -x "$uninstaller" ]; then uninstaller="/usr/local/bin/termect-uninstall.sh"; fi; if [ ! -x "$uninstaller" ]; then echo "termect-uninstall: installed uninstaller not found in WSL (looked in ~/.local/bin and /usr/local/bin)" >&2; exit 1; fi; '
            if [ "${TERMECT_PURGE:-0}" = "1" ]; then
                wsl_script="${wsl_script}TERMECT_PURGE=1 "
            fi
            wsl_script="${wsl_script}\"\$uninstaller\""
            if [ -n "${TERMECT_WSL_DISTRO:-}" ]; then
                if wsl.exe -d "$TERMECT_WSL_DISTRO" sh -c "$wsl_script" </dev/null; then
                    exit 0
                fi
            else
                if wsl.exe sh -c "$wsl_script" </dev/null; then
                    exit 0
                fi
            fi
            die "WSL uninstall failed. Run the installed uninstaller inside WSL directly."
        fi
        die "native Windows is not supported (Termect runs via WSL). Run the installed termect-uninstall.sh inside WSL."
        ;;
    Linux*|Darwin)
        ;;
    *)
        die "unsupported operating system: $raw_os (supported: Linux, macOS, WSL)"
        ;;
esac

install_dir=""
target=""

if [ -n "${TERMECT_INSTALL_DIR:-}" ]; then
    install_dir="${TERMECT_INSTALL_DIR%/}"
    candidate="$install_dir/termect"
    if [ -e "$candidate" ] || [ -L "$candidate" ]; then
        target="$candidate"
    fi
else
    case "${0##*/}" in
        termect-uninstall.sh)
            script_dir=$(cd "$(dirname "$0")" 2>/dev/null && pwd || true)
            if [ -n "$script_dir" ] && { [ -e "$script_dir/termect" ] || [ -L "$script_dir/termect" ]; }; then
                target="$script_dir/termect"
                install_dir="$script_dir"
            fi
            ;;
    esac

    if [ -z "$target" ]; then
        found=$(command -v termect 2>/dev/null || true)
        if [ -n "$found" ] && { [ -e "$found" ] || [ -L "$found" ]; }; then
            target="$found"
            install_dir=$(dirname "$target")
        fi
    fi

    if [ -z "$target" ] && [ -n "${HOME:-}" ]; then
        candidate="$HOME/.local/bin/termect"
        if [ -e "$candidate" ] || [ -L "$candidate" ]; then
            target="$candidate"
            install_dir="$HOME/.local/bin"
        fi
    fi

    if [ -z "$target" ]; then
        candidate="/usr/local/bin/termect"
        if [ -e "$candidate" ] || [ -L "$candidate" ]; then
            target="$candidate"
            install_dir="/usr/local/bin"
        fi
    fi
fi

helper=""
if [ -n "$install_dir" ]; then
    helper="${install_dir%/}/termect-uninstall.sh"
elif [ -n "${HOME:-}" ] && { [ -e "$HOME/.local/bin/termect-uninstall.sh" ] || [ -L "$HOME/.local/bin/termect-uninstall.sh" ]; }; then
    helper="$HOME/.local/bin/termect-uninstall.sh"
elif [ -e "/usr/local/bin/termect-uninstall.sh" ] || [ -L "/usr/local/bin/termect-uninstall.sh" ]; then
    helper="/usr/local/bin/termect-uninstall.sh"
fi

removed=0

remove_file() {
    path="$1"
    if [ -n "$path" ] && { [ -e "$path" ] || [ -L "$path" ]; }; then
        rm -f "$path" || die "cannot remove $path (try running with appropriate permissions or set TERMECT_INSTALL_DIR)"
        log "Removed $path"
        removed=1
    fi
}

if [ -n "$helper" ]; then
    remove_file "$helper"
fi
if [ -n "$target" ]; then
    remove_file "$target"
fi

if [ "$removed" = "0" ]; then
    log "Termect was not found (already uninstalled)."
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
    log "To remove it too, reinstall and run the uninstaller with TERMECT_PURGE=1, or delete the Termect config/data/cache directories manually."
fi
