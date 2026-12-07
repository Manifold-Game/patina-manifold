#!/usr/bin/env bash
# tools/pin-core.sh <commit>: pin the core (patina-lang) at <commit>, a full sha, in every
# manifest that names it by git (the workspace, e2e/manifold, bench/rust-guest). Then
# run `cargo update --workspace` with the patch off (`tools/link-core.sh --off`) so
# Cargo.lock records the commit, and commit the manifests and the lock together.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
sha=${1:?usage: tools/pin-core.sh <full commit sha of patina-lang>}
case "$sha" in
    *[!0-9a-f]*) echo "$sha is not a commit sha" >&2; exit 1 ;;
esac
[ ${#sha} -eq 40 ] || { echo "give the full 40-character sha: cargo fetches by it" >&2; exit 1; }
for m in Cargo.toml e2e/manifold/Cargo.toml bench/rust-guest/Cargo.toml; do
    sed -i -E "s#(git = \"https://github.com/Manifold-Game/patina-lang\", rev = \")[0-9a-f]+\"#\\1$sha\"#" "$here/$m"
done
grep -c "rev = \"$sha\"" "$here/Cargo.toml" "$here/e2e/manifold/Cargo.toml" "$here/bench/rust-guest/Cargo.toml"
