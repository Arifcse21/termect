#!/bin/sh
# Termect one-line installer for Linux, macOS and WSL.
#
#   curl -fsSL https://arifcse21.com/install.sh | sh
#
# Environment overrides:
#   TERMECT_VERSION            latest (default) or a release tag such as v0.1.0
#   TERMECT_INSTALL_DIR        install directory (default: ~/.local/bin, or
#                              /usr/local/bin when run as root)
#   TERMECT_SITE_URL           site hosting install.sh and releases (default:
#                              https://arifcse21.com)
#   TERMECT_RELEASE_BASE_URL   exact base URL containing termect-<target>.tar.gz
#                              and SHA256SUMS
#   TERMECT_REPO               GitHub owner/repo fallback (default:
#                              Arifcse21/termect)
#   TERMECT_FORCE_SOURCE=1     skip prebuilt archives and build from source
#   TERMECT_REQUIRE_CHECKSUM=1 fail if SHA256SUMS is missing
#   TERMECT_NO_WSL=1           do not auto-delegate from Git Bash to WSL
#   TERMECT_WSL_DISTRO         specific WSL distribution to use
set -eu

SITE_URL="${TERMECT_SITE_URL:-https://arifcse21.com}"
SITE_URL="${SITE_URL%/}"
REPO="${TERMECT_REPO:-Arifcse21/termect}"
VERSION="${TERMECT_VERSION:-latest}"
SCRIPT_URL="${TERMECT_INSTALL_SCRIPT_URL:-$SITE_URL/install.sh}"

if [ -n "${TERMECT_INSTALL_DIR:-}" ]; then
    INSTALL_DIR="$TERMECT_INSTALL_DIR"
elif [ "$(id -u 2>/dev/null || printf 0)" = "0" ]; then
    INSTALL_DIR="/usr/local/bin"
elif [ -n "${HOME:-}" ]; then
    INSTALL_DIR="$HOME/.local/bin"
else
    printf 'termect-install: error: HOME is not set; specify TERMECT_INSTALL_DIR\n' >&2
    exit 1
fi

log() {
    printf 'termect-install: %s\n' "$*" >&2
}

warn() {
    printf 'termect-install: warning: %s\n' "$*" >&2
}

die() {
    printf 'termect-install: error: %s\n' "$*" >&2
    exit 1
}

have() {
    command -v "$1" >/dev/null 2>&1
}

raw_os=$(uname -s 2>/dev/null || printf unknown)
raw_arch=$(uname -m 2>/dev/null || printf unknown)

case "$raw_os" in
    MINGW*|MSYS*|CYGWIN*)
        if [ "${TERMECT_NO_WSL:-0}" != "1" ] && have wsl.exe; then
            log "Windows detected; Termect needs Unix PTYs, installing inside WSL..."
            if [ -n "${TERMECT_WSL_DISTRO:-}" ]; then
                if wsl.exe -d "$TERMECT_WSL_DISTRO" sh -c "curl -fsSL '$SCRIPT_URL' | sh" </dev/null; then
                    exit 0
                fi
            else
                if wsl.exe sh -c "curl -fsSL '$SCRIPT_URL' | sh" </dev/null; then
                    exit 0
                fi
            fi
            die "WSL installation failed. Make sure a WSL distribution is installed and curl is available inside it."
        fi
        die "native Windows is not supported yet (Termect requires Unix PTYs). Install WSL, then run: curl -fsSL $SCRIPT_URL | sh"
        ;;
    Linux*)
        os=linux
        ;;
    Darwin)
        os=darwin
        ;;
    *)
        die "unsupported operating system: $raw_os (supported: Linux, macOS, WSL)"
        ;;
esac

case "$raw_arch" in
    x86_64|amd64)
        arch=x86_64
        ;;
    aarch64|arm64)
        arch=aarch64
        ;;
    *)
        die "unsupported architecture: $raw_arch (supported: x86_64, aarch64)"
        ;;
esac

if [ "$os" = "darwin" ]; then
    target="$arch-apple-darwin"
else
    libc=gnu
    if [ -f /etc/alpine-release ]; then
        libc=musl
    elif have ldd && ldd --version 2>&1 | head -n 1 | grep -qi musl; then
        libc=musl
    fi
    target="$arch-unknown-linux-$libc"
fi

case "$VERSION" in
    latest)
        release_path="latest"
        github_path="latest/download"
        ;;
    v*)
        release_path="$VERSION"
        github_path="download/$VERSION"
        ;;
    *)
        VERSION="v$VERSION"
        release_path="$VERSION"
        github_path="download/$VERSION"
        ;;
esac

asset="termect-$target.tar.gz"

tmpdir=""
cleanup() {
    if [ -n "$tmpdir" ]; then
        rm -rf "$tmpdir"
    fi
}
trap cleanup 0 HUP INT TERM

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/termect.XXXXXX" 2>/dev/null || mktemp -d -t termect) || die "cannot create a temporary directory"

download() {
    url="$1"
    dest="$2"
    rm -f "$dest"
    if have curl; then
        curl -fsSL --retry 2 --connect-timeout 15 --max-time 300 -o "$dest" "$url"
    elif have wget; then
        wget -q -T 30 -t 2 -O "$dest" "$url"
    else
        die "curl or wget is required to download Termect"
    fi
}

verify_checksum() {
    sums="$1"
    file="$2"
    name="$3"

    expected=$(awk -v name="$name" '
        {
            f = $2
            sub(/^\*/, "", f)
            sub(/^\.\//, "", f)
            if (f == name) {
                print $1
                exit
            }
        }
    ' "$sums")
    [ -n "$expected" ] || die "SHA256SUMS has no entry for $name"

    actual=""
    if have sha256sum; then
        actual=$(sha256sum "$file" | awk '{print $1}')
    elif have shasum; then
        actual=$(shasum -a 256 "$file" | awk '{print $1}')
    elif have openssl; then
        actual=$(openssl dgst -sha256 "$file" | awk '{print $NF}')
    else
        warn "no SHA-256 tool found; skipping checksum verification"
        return 0
    fi

    expected=$(printf '%s' "$expected" | tr 'A-F' 'a-f')
    actual=$(printf '%s' "$actual" | tr 'A-F' 'a-f')
    [ "$expected" = "$actual" ] || die "checksum verification failed for $name"
    log "Checksum verified for $name"
}

bin_path=""

try_release_base() {
    base="${1%/}"
    archive="$tmpdir/$asset"
    sums="$tmpdir/SHA256SUMS"

    if ! download "$base/$asset" "$archive" 2>/dev/null; then
        rm -f "$archive"
        return 1
    fi
    if ! tar -tzf "$archive" >/dev/null 2>&1; then
        rm -f "$archive"
        return 1
    fi

    rm -f "$sums"
    if download "$base/SHA256SUMS" "$sums" 2>/dev/null && [ -s "$sums" ]; then
        verify_checksum "$sums" "$archive" "$asset"
    elif [ "${TERMECT_REQUIRE_CHECKSUM:-0}" = "1" ]; then
        die "SHA256SUMS not found at $base (TERMECT_REQUIRE_CHECKSUM=1)"
    else
        warn "SHA256SUMS not found at $base; skipping checksum verification"
    fi

    extract="$tmpdir/extract"
    rm -rf "$extract"
    mkdir -p "$extract"
    tar -xzf "$archive" -C "$extract" </dev/null || die "failed to extract $asset"

    if [ -f "$extract/termect" ]; then
        bin_path="$extract/termect"
    else
        bin_path=$(find "$extract" -type f -name termect 2>/dev/null | head -n 1 || true)
    fi
    [ -n "$bin_path" ] || die "$asset does not contain a termect binary"
    return 0
}

if [ -n "${TERMECT_RELEASE_BASE_URL:-}" ]; then
    release_bases="${TERMECT_RELEASE_BASE_URL%/}"
else
    release_bases="$SITE_URL/releases/$release_path
https://github.com/$REPO/releases/$github_path"
fi

if [ "${TERMECT_FORCE_SOURCE:-0}" != "1" ]; then
    log "Looking for Termect for $target..."
    for base in $release_bases; do
        if try_release_base "$base"; then
            log "Downloaded $asset"
            break
        fi
    done
fi

if [ -z "$bin_path" ]; then
    have cargo || die "no prebuilt binary is available for $target and Cargo/Rust is not installed. Install Rust from https://rustup.rs, or publish $asset and SHA256SUMS under $SITE_URL/releases/$release_path"

    log "No prebuilt binary available; building from source with Cargo..."
    src_dir="$tmpdir/src"
    if have git; then
        if [ "$VERSION" = "latest" ]; then
            git clone --depth 1 "https://github.com/$REPO.git" "$src_dir" </dev/null >&2 \
                || die "failed to clone https://github.com/$REPO.git"
        else
            git clone --depth 1 --branch "$VERSION" "https://github.com/$REPO.git" "$src_dir" </dev/null >&2 \
                || die "failed to clone https://github.com/$REPO.git at $VERSION"
        fi
    else
        if [ "$VERSION" = "latest" ]; then
            src_url="https://github.com/$REPO/archive/refs/heads/main.tar.gz"
        else
            src_url="https://github.com/$REPO/archive/refs/tags/$VERSION.tar.gz"
        fi
        log "Downloading source from $src_url"
        download "$src_url" "$tmpdir/source.tar.gz" || die "failed to download source"
        mkdir -p "$src_dir"
        tar -xzf "$tmpdir/source.tar.gz" -C "$src_dir" --strip-components=1 </dev/null \
            || die "failed to extract source"
    fi
    (cd "$src_dir" && cargo build --release --locked </dev/null >&2)
    bin_path="$src_dir/target/release/termect"
fi

[ -f "$bin_path" ] || die "no termect binary found after installation step"

mkdir -p "$INSTALL_DIR" || die "cannot create install directory: $INSTALL_DIR"
dest="$INSTALL_DIR/termect"
tmp_dest="$INSTALL_DIR/.termect.$$.tmp"
cp "$bin_path" "$tmp_dest" || die "cannot copy termect to $INSTALL_DIR"
chmod 755 "$tmp_dest" || {
    rm -f "$tmp_dest"
    die "cannot make termect executable"
}
mv -f "$tmp_dest" "$dest" || {
    rm -f "$tmp_dest"
    die "cannot install termect to $dest"
}

if version_out=$("$dest" --version 2>/dev/null </dev/null); then
    log "Installed $version_out to $dest"
else
    log "Installed termect to $dest"
fi

case ":${PATH:-}:" in
    *":$INSTALL_DIR:"*)
        ;;
    *)
        log "Add $INSTALL_DIR to your PATH:"
        printf '  export PATH="%s:$PATH"\n' "$INSTALL_DIR" >&2
        ;;
esac

log "Run 'termect' to start."
