#!/usr/bin/env bash
# tools/release/smoke.sh: a built release, installed and used as a creator uses it. Where
# test-release.sh runs the scripts on a stand-in, this runs the real programs:
#
#   tools/release/smoke.sh <archive> [--toy <patina-toy program>]
#
# - It installs <archive> (build.sh's .tar.gz on Linux, build.ps1's .zip on Windows, under
#   Git Bash) into a scratch prefix with the release's own installer (--unsigned: a local
#   build has no signature), with no editor and, on Windows, nothing on the user's PATH.
# - With PATINA_MANIFOLD_ENGINE unset and a scratch PATINA_HOME (the front-end's links and
#   cache), the installed `patina`:
#   - builds a real mod (tests/mods/patina-counter) through `patina-manifold`, with the
#     installed SDK and no engine checkout, named by its folder and from inside it;
#   - says, in `patina which <mod> --json`, that the mod is Manifold's, found as `sibling`;
#   - makes a new mod with `patina new` (Manifold is the only host installed) and builds it,
#     for the installed SDK and with no engine checkout;
#   - and `patina-manifold --describe` owns `mod.toml` and lists `new`.
# - With --toy, it links that `patina-toy` (`patina hosts link toy <path>`) and runs a toy
#   project with `patina run <project>`: the front-end routes it by its `patina.toml`.
# - It uninstalls, and checks both programs went and the links file stayed.
#
# Its files are under target/release-smoke.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$(git -C "$here" rev-parse --show-toplevel)" && pwd)
usage="usage: tools/release/smoke.sh <archive> [--toy <patina-toy program>]"
archive=""
toy=""
while [ $# -gt 0 ]; do
  case "$1" in
    --toy) [ $# -ge 2 ] || { echo "$usage" >&2; exit 2; }; toy="$2"; shift 2 ;;
    -h|--help) echo "$usage"; exit 0 ;;
    -*) echo "$usage" >&2; exit 2 ;;
    *) [ -z "$archive" ] || { echo "$usage" >&2; exit 2; }; archive="$1"; shift ;;
  esac
done
[ -n "$archive" ] && [ -f "$archive" ] || { echo "$usage" >&2; exit 2; }
archive=$(cd "$(dirname "$archive")" && pwd)/$(basename "$archive")
if [ -n "$toy" ]; then
  [ -f "$toy" ] || { echo "smoke.sh: no patina-toy at $toy" >&2; exit 2; }
  toy=$(cd "$(dirname "$toy")" && pwd)/$(basename "$toy")
fi

t="$root/target/release-smoke"
rm -rf "$t"
mkdir -p "$t"
passed=0
ok() { passed=$((passed + 1)); echo "ok: $*"; }
fail() { echo "FAILED: $*" >&2; exit 1; }
# `says <what> <output> <expected…>`: the output holds each expected text, in order (JSON's
# keys come sorted, so a JSON answer is asked one key at a time).
says() {
  what="$1"; out="$2"; shift 2
  rest="$out"
  for want in "$@"; do
    case "$rest" in *"$want"*) rest=${rest#*"$want"} ;; *) fail "$what: no \"$want\" in: $out" ;; esac
  done
}

windows=0
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) windows=1 ;; esac
w() { if [ "$windows" = 1 ]; then cygpath -w "$1"; else echo "$1"; fi; }
exe=""
[ "$windows" = 0 ] || exe=.exe

# --- Install -------------------------------------------------------------------------------
prefix="$t/prefix"
if [ "$windows" = 1 ]; then
  case "$archive" in *.zip) ;; *) fail "on Windows the archive is build.ps1's .zip" ;; esac
  # The installer the archive carries.
  mkdir -p "$t/unpacked"
  powershell.exe -NoProfile -Command "Expand-Archive -Path '$(w "$archive")' -DestinationPath '$(w "$t/unpacked")'" >/dev/null
  installer=$(ls "$t"/unpacked/*/install.ps1)
  out=$(powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(w "$installer")" \
    -Archive "$(w "$archive")" -Unsigned -Prefix "$(w "$prefix")" -NoPath -NoEditor 2>&1) \
    || fail "install.ps1: $out"
  bin="$prefix/current/bin"
else
  case "$archive" in *.tar.gz) ;; *) fail "on Linux the archive is build.sh's .tar.gz" ;; esac
  mkdir -p "$t/unpacked"
  tar -xzf "$archive" -C "$t/unpacked"
  installer=$(ls "$t"/unpacked/*/install.sh)
  out=$(sh "$installer" --archive "$archive" --unsigned --prefix "$prefix" --no-editor 2>&1) \
    || fail "install.sh: $out"
  bin="$prefix/bin"
fi
echo "$out"
for p in patina patina-manifold; do
  [ -f "$bin/$p$exe" ] || fail "the install has no $bin/$p$exe"
done
ok "installed both programs in $bin"

patina="$bin/patina$exe"
export PATINA_HOME="$t/home"
mkdir -p "$PATINA_HOME"
unset PATINA_MANIFOLD_ENGINE PATINA_PROGRAM PATINA_DISPATCH

# --- Manifold, through the front-end -------------------------------------------------------
desc=$("$bin/patina-manifold$exe" --describe)
for want in '"patina-host":1' '"id":"manifold"' '"manifests":["mod.toml"]' '"new <path>'; do
  says "patina-manifold --describe" "$desc" "$want"
done
ok "patina-manifold --describe owns mod.toml and lists new"

out=$("$patina" --version)
says "patina --version" "$out" "patina " "manifold (sibling, "
ok "patina --version finds patina-manifold beside it"

m="$t/mods/patina-counter"
mkdir -p "$t/mods"
cp -R "$root/tests/mods/patina-counter" "$m"
# The mod is built for the SDK the archive carries.
# On Linux and macOS `$bin` holds links: the SDK is beside the real programs.
real=$(cd "$(dirname "$(readlink -f "$bin/patina-manifold$exe" 2>/dev/null || echo "$bin/patina-manifold$exe")")" && pwd)
track=$(ls "$real/../sdk" | head -n 1)
sed -i "s/^sdk = .*/sdk = \"$track\"/" "$m/mod.toml"
wasm=$(sed -n 's/^wasm *= *"\(.*\)"/\1/p' "$m/mod.toml" | head -n 1)
[ -n "$wasm" ] || wasm=patina-counter.wasm

out=$("$patina" which "$(w "$m")" --json)
says "patina which --json" "$out" '"host":"manifold"'
says "patina which --json" "$out" '"found":"sibling"'
ok "patina which names manifold, found as sibling"

out=$("$patina" build "$(w "$m")" 2>&1) || fail "patina build <mod>: $out"
says "patina build <mod>" "$out" "host bundle from " "sdk" "patina: built "
[ -f "$m/$wasm" ] || fail "patina build wrote no $wasm: $out"
ok "patina build <mod> built it through patina-manifold, with the installed SDK"

rm -f "$m/$wasm"
out=$(cd "$m/scripts" && "$patina" build 2>&1) || fail "patina build, inside the mod: $out"
[ -f "$m/$wasm" ] || fail "patina build inside the mod wrote no $wasm: $out"
ok "patina build with no folder, inside the mod, built it"

# A new mod, through the front-end: there is no project yet, and Manifold is the only host
# installed, so `patina new` needs no `--host`. It names
# the installed SDK (the newest, when there are several), and builds with no engine.
newest=$(ls "$real/../sdk" | sort -t. -k1,1n -k2,2n | tail -n 1)
mkdir -p "$t/new"
out=$(cd "$t/new" && "$patina" new lamp-post 2>&1) || fail "patina new: $out"
says "patina new" "$out" "patina: made mod \`lamp-post\` for SDK $newest in lamp-post" \
  "scripts/counter.pta" "next: patina build lamp-post"
grep -q "^sdk = \"$newest\"$" "$t/new/lamp-post/mod.toml" || fail "patina new: the mod doesn't name SDK $newest"
ok "patina new made a mod for SDK $newest, with no --host"

out=$(cd "$t/new" && "$patina" build lamp-post 2>&1) || fail "patina build of the new mod: $out"
says "patina build of the new mod" "$out" "host bundle from " "sdk" "patina: built lamp-post"
[ -f "$t/new/lamp-post/lamp_post.component.wasm" ] || fail "patina build wrote no lamp_post.component.wasm: $out"
ok "patina build built the new mod with the installed SDK"

out=$("$patina" bogus "$(w "$m")" 2>&1) && fail "patina bogus succeeded: $out"
says "a command patina-manifold doesn't know" "$out" "usage: patina build"
ok "patina-manifold's usage names patina, run through the front-end"

# --- The toy, linked -----------------------------------------------------------------------
if [ -n "$toy" ]; then
  out=$("$patina" hosts link toy "$(w "$toy")") || fail "patina hosts link toy: $out"
  [ -f "$PATINA_HOME/hosts.toml" ] || fail "hosts link wrote no hosts.toml in PATINA_HOME"
  # Two hosts now: `patina new` asks which, and `--host` picks.
  out=$(cd "$t/new" && "$patina" new both 2>&1) && fail "patina new with two hosts succeeded: $out"
  says "patina new with two hosts" "$out" "several hosts are installed" "toy" "manifold" "pick one with"
  [ -e "$t/new/both" ] && fail "patina new with two hosts made a folder"
  out=$(cd "$t/new" && "$patina" new garden --host toy 2>&1) || fail "patina new --host toy: $out"
  out=$("$patina" run "$(w "$t/new/garden")" 2>&1) || fail "patina run of the new toy project: $out"
  ok "with two hosts, patina new asks for --host; --host toy made a toy project that runs"
  g="$t/toy/counter"
  mkdir -p "$g/scripts"
  printf '[package]\nname = "counter"\nhost = "toy"\n' > "$g/patina.toml"
  cat > "$g/scripts/counter.pta" <<'PTA'
actor Counter {
    saved var count = 0

    on start {
        print("smoke starting at {count}")
    }

    on tick {
        count += 1
    }
}
PTA
  out=$("$patina" which "$(w "$g")" --json)
  says "patina which <toy project> --json" "$out" '"host":"toy"'
  says "patina which <toy project> --json" "$out" '"found":"link"'
  out=$("$patina" run "$(w "$g")" 2>&1) || fail "patina run <toy project>: $out"
  says "patina run <toy project>" "$out" "smoke starting at 0"
  ok "patina run <toy project> ran the linked patina-toy"
fi

# --- Uninstall -----------------------------------------------------------------------------
printf '' >> "$PATINA_HOME/hosts.toml"
if [ "$windows" = 1 ]; then
  out=$(APPDATA="$(w "$PATINA_HOME")" powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(w "$installer")" \
    -Prefix "$(w "$prefix")" -NoPath -NoEditor -Uninstall 2>&1) || fail "install.ps1 -Uninstall: $out"
  [ ! -e "$prefix" ] || fail "-Uninstall left $prefix"
else
  out=$(sh "$installer" --prefix "$prefix" --no-editor --uninstall 2>&1) || fail "install.sh --uninstall: $out"
  [ ! -e "$prefix/bin/patina" ] && [ ! -e "$prefix/bin/patina-manifold" ] && [ ! -e "$prefix/share/patina" ] \
    || fail "--uninstall left files"
fi
says "uninstall" "$out" "left your host links"
[ -f "$PATINA_HOME/hosts.toml" ] || fail "the uninstall removed the links file"
ok "uninstalled both programs; the links file stayed"

echo "smoke.sh: $passed checks passed"
