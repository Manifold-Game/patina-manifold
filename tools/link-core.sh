#!/usr/bin/env bash
# tools/link-core.sh <core checkout>: build this repository against a local checkout of
# the core (patina-lang) instead of the commit Cargo.toml pins. Writes
# `.cargo/config.toml` (ignored) from `.cargo/config.toml.example`, with the checkout's
# path, and links it at `core/` (ignored too) for the scripts that read the core's
# files (bench/run.sh, bench/rust-guest). `tools/link-core.sh --off` removes both.
#
# Cargo.lock records the local crates while the patch is on; restore it
# (`git checkout Cargo.lock`) before committing anything but a bump of the pin.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
# `core/` is a link (a junction on Windows). Remove only the link, never what it
# points at, and refuse to touch a real folder there.
unlink_core() {
    [ -e "$here/core" ] || [ -L "$here/core" ] || return 0
    if command -v cygpath >/dev/null; then
        fsutil reparsepoint query "$(cygpath -w "$here/core")" >/dev/null 2>&1 || {
            echo "core/ is a real folder, not a link: move it away first" >&2
            exit 1
        }
        cmd //c rmdir "$(cygpath -w "$here/core")"
    else
        [ -L "$here/core" ] || { echo "core/ is a real folder, not a link" >&2; exit 1; }
        rm -f "$here/core"
    fi
}
if [ "${1:-}" = --off ]; then
    rm -f "$here/.cargo/config.toml"
    unlink_core
    echo "core: the pinned commit"
    exit 0
fi
core=${1:?usage: tools/link-core.sh <core checkout> | --off}
core=$(cd "$core" && pwd)
[ -f "$core/crates/patina-syntax/Cargo.toml" ] || {
    echo "$core is no checkout of patina-lang (no crates/patina-syntax)" >&2
    exit 1
}
# Cargo on Windows reads a drive path (E:/…), not Git Bash's (/e/…).
native=$( (cd "$core" && pwd -W) 2>/dev/null || echo "$core")
sed "s|\"CORE/|\"$native/|" "$here/.cargo/config.toml.example" > "$here/.cargo/config.toml"
unlink_core
# Git Bash's `ln -s` copies a folder unless symlinks are enabled: use a junction there.
if command -v cygpath >/dev/null; then
    cmd //c mklink //J "$(cygpath -w "$here/core")" "$(cygpath -w "$core")" >/dev/null
else
    ln -s "$core" "$here/core"
fi
echo "core: $core"
