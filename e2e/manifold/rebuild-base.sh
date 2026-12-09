#!/usr/bin/env bash
# Rebuild the base library's code packs for the linked engine, in place: each pack's
# shipped component and contract.toml, built by this repository's compiler against the
# engine checkout linked at `engine/` (the one this suite builds), from the base
# checkout linked at `base/` (or PATINA_MANIFOLD_BASE). Run it when the suite's base
# tests fail to boot a base pack with "rebuild it against this engine's contract": the
# engine's contract moved (a payload's shape, an import) since the checkout's
# committed components were built. The tool is
# `crates/patina/tests/base_release.rs`'s build; it never writes a ledger or grades a
# version (its release does, for a base release).
#
#   ./rebuild-base.sh                      every base pack with code
#   ./rebuild-base.sh base-logic,base-items  only those
#
# CARGO names the cargo to run (`CARGO="bellows local cargo"`); RUSTUP_TOOLCHAIN and
# CARGO_BUILD_JOBS pass through. Commit the rebuilt components on a base branch that
# says which engine they were built for.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
top="$(cd "$here/../.." && pwd)"
export PATINA_MANIFOLD_ENGINE="${PATINA_MANIFOLD_ENGINE:-$top/engine}"
export PATINA_MANIFOLD_BASE="${PATINA_MANIFOLD_BASE:-$top/base}"
if [ $# -gt 0 ]; then
    export PATINA_BASE_RELEASE_ONLY="$1"
fi
cd "$top"
# shellcheck disable=SC2086
${CARGO:-cargo} test --locked -p patina --test base_release \
    build_the_base_packs_that_hold_code_for_the_linked_engine -- --ignored --exact --nocapture
