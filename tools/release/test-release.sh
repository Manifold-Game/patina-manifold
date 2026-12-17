#!/usr/bin/env bash
# tools/release/test-release.sh: the release pipeline end to end on a stand-in release (a
# `bin/patina` and a `bin/patina-manifold` that print their versions, a dummy editor
# extension, a stand-in SDK), with no build and no network (tools/release/smoke.sh runs a
# real build):
# - stage-site.sh lays it out and signs it, with the patina folder's install scripts, key
#   and latest.txt, and verify.sh checks both folders;
# - install.sh installs it from the version folder (`--from <path>`, `--from file://`), from
#   the patina folder (latest.txt), with no arguments (the latest, as `curl … | sh` runs it),
#   and from the archive; installs and links both programs, and --uninstall removes both and
#   leaves the user's host links (hosts.toml); adds the extension to an editor (a stand-in,
#   PATINA_EDITOR_CMD), or not with --no-editor, and removes it on --uninstall only where it
#   added it;
# - it refuses a SHA256SUMS that isn't the signed one, an archive that doesn't match its
#   digest, one with no signature, and a patina folder whose latest.txt is tampered with;
# - a platform with no archive builds from source (stand-in git and cargo): the release's
#   commit, its SDK and extension taken from the Linux archive;
# - publish.sh plans an upload (the version and the patina folder's files) without
#   connecting, and refuses --apply without approval;
# - on Windows (powershell.exe), install.ps1 the same way: from the patina folder, piped
#   into iex, -NoEditor, -Uninstall, and refusing a tampered latest.txt without closing the
#   caller's session.
#
#   tools/release/test-release.sh
#
# With the release key (PATINA_RELEASE_KEY, default ~/.config/patina-release/release_ed25519)
# it signs with it and runs these scripts. Without it, it runs a copy of them that trusts a
# throwaway key instead, so every check but the release key's own runs anywhere. Its files
# are under target/release-test.
set -euo pipefail

src_here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$(git -C "$src_here" rev-parse --show-toplevel)" && pwd)
t="$root/target/release-test"
rm -rf "$t"
mkdir -p "$t"
v=0.1.0-preview.1
commit=c0ffee1234
passed=0
ok() { passed=$((passed + 1)); echo "ok: $*"; }
fail() { echo "FAILED: $*" >&2; exit 1; }
# `refused <what> <expected message> <command…>`: the command fails, saying the message.
refused() {
  what="$1"; msg="$2"; shift 2
  if out=$("$@" 2>&1); then fail "$what: it succeeded: $out"; fi
  case "$out" in *"$msg"*) ok "$what" ;; *) fail "$what: said $out" ;; esac
}
# `says <what> <output> <expected…>`: the output holds each expected text, in order.
says() {
  what="$1"; out="$2"; shift 2
  rest="$out"
  for want in "$@"; do
    case "$rest" in *"$want"*) rest=${rest#*"$want"} ;; *) fail "$what: no \"$want\" in: $out" ;; esac
  done
}

# A file:// URL of a path. Git Bash: Windows' curl takes a drive path; links are real links.
furl() { echo "file://$1"; }
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) export MSYS=winsymlinks:nativestrict; furl() { echo "file:///$(cygpath -m "$1")"; } ;;
esac
python=""
for p in python3 python; do
  if "$p" -c '' >/dev/null 2>&1; then python="$p"; break; fi
done
[ -n "$python" ] || fail "no python3 to make the stand-in .zip with"

# The key baked into both install scripts is release-key.pub's.
pub=$(cut -d' ' -f1,2 "$src_here/release-key.pub")
grep -qF "RELEASE_KEY=\"$pub\"" "$src_here/install.sh" || fail "install.sh's RELEASE_KEY isn't release-key.pub"
grep -qF "\$ReleaseKey = '$pub'" "$src_here/install.ps1" || fail "install.ps1's \$ReleaseKey isn't release-key.pub"
ok "install.sh and install.ps1 hold release-key.pub"

key="${PATINA_RELEASE_KEY:-$HOME/.config/patina-release/release_ed25519}"
if [ -f "$key" ]; then
  here="$src_here"
  echo "test-release.sh: signing with the release key ($key)"
else
  echo "test-release.sh: no release key at $key: running a copy of the scripts that trusts a throwaway key"
  # A copy of the scripts that trusts a throwaway key: the same scripts, another key line.
  here="$t/tools/release"
  mkdir -p "$here"
  cp "$src_here"/*.sh "$src_here"/install.ps1 "$here/"
  key="$t/test_key"
  ssh-keygen -q -t ed25519 -N '' -C patina-release-test -f "$key"
  test_pub=$(cut -d' ' -f1,2 "$key.pub")
  echo "$test_pub patina-release-test" > "$here/release-key.pub"
  sed -i "s|$pub|$test_pub|" "$here/install.sh" "$here/install.ps1"
  grep -qF "$test_pub" "$here/install.sh" && grep -qF "$test_pub" "$here/install.ps1" || fail "the test key isn't in the copied scripts"
fi
export PATINA_RELEASE_KEY="$key"
# The stand-in archive is Linux's, wherever this runs.
export PATINA_INSTALL_TARGET=x86_64-unknown-linux-gnu
unset PATINA_RELEASES CARGO_TARGET_DIR

# An editor stand-in: it logs each call, and keeps the extensions it has in a file.
mkdir -p "$t/bin"
cat > "$t/bin/editor" <<SH
#!/bin/sh
echo "\$*" >> "$t/editor.log"
case "\$1" in
  --list-extensions) cat "$t/editor.has" 2>/dev/null ;;
  --install-extension) echo manifoldgames.patina > "$t/editor.has" ;;
  --uninstall-extension) rm -f "$t/editor.has" ;;
esac
SH
chmod +x "$t/bin/editor"
export PATINA_EDITOR_CMD="$t/bin/editor"

# A stand-in release for each platform.
for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
  r="$t/build/patina-$v-$target"
  mkdir -p "$r/bin" "$r/sdk/0.2" "$r/editors"
  printf '#!/bin/sh\necho "patina %s (stand-in)"\n' "$v" > "$r/bin/patina"
  printf '#!/bin/sh\necho "patina-manifold %s (stand-in)"\n' "$v" > "$r/bin/patina-manifold"
  chmod +x "$r/bin/patina" "$r/bin/patina-manifold"
  printf 'track = "0.2"\n' > "$r/sdk/0.2/SDK.toml"
  printf 'PK\003\004 a stand-in extension\n' > "$r/editors/patina.vsix"
  echo "$v" > "$r/VERSION"
  echo "$commit" > "$r/COMMIT"
done
# Windows: a patina.exe and a patina-manifold.exe that print their versions, where there is
# a compiler for them.
win=0
if command -v powershell.exe >/dev/null 2>&1; then
  win=1
  for p in patina patina-manifold; do
    rm "$t/build/patina-$v-x86_64-pc-windows-msvc/bin/$p"
    powershell.exe -NoProfile -Command "Add-Type -OutputType ConsoleApplication -OutputAssembly '$(cygpath -w "$t/build/patina-$v-x86_64-pc-windows-msvc/bin/$p.exe")' -TypeDefinition 'public static class P { public static void Main() { System.Console.WriteLine(\"$p $v (stand-in)\"); } }'" \
      || fail "couldn't build the stand-in $p.exe"
  done
fi
for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
  r="$t/build/patina-$v-$target"
  (cd "$r" && find . -type f ! -name MANIFEST.sha256 | sed 's|^\./||' | LC_ALL=C sort | xargs sha256sum > MANIFEST.sha256)
done
tar -C "$t/build" -czf "$t/build/patina-$v-x86_64-unknown-linux-gnu.tar.gz" "patina-$v-x86_64-unknown-linux-gnu"
(cd "$t/build" && "$python" -c 'import shutil,sys; shutil.make_archive(sys.argv[1], "zip", ".", sys.argv[1])' "patina-$v-x86_64-pc-windows-msvc")

# --- Staging -------------------------------------------------------------------------------
"$here/stage-site.sh" --version "$v" --out "$t/site" \
  "$t/build/patina-$v-x86_64-unknown-linux-gnu.tar.gz" "$t/build/patina-$v-x86_64-pc-windows-msvc.zip" >/dev/null
s="$t/site/patina"
d="$s/$v"
[ "$(cat "$s/latest.txt")" = "$v" ] || fail "latest.txt"
for f in install.sh install.ps1 release-key.pub index.html SHA256SUMS SHA256SUMS.sig \
  "patina-$v-x86_64-unknown-linux-gnu.tar.gz" "patina-$v-x86_64-pc-windows-msvc.zip"; do
  [ -f "$d/$f" ] || fail "the staged release has no $f"
done
[ "$(wc -l < "$d/SHA256SUMS")" = 6 ] || fail "SHA256SUMS lists $(wc -l < "$d/SHA256SUMS") files, not 6"
"$here/verify.sh" "$d" >/dev/null
ok "staged and signed $v: $(ls "$d" | wc -l) files, verify.sh passes"
for f in install.sh install.ps1 release-key.pub; do
  cmp -s "$s/$f" "$d/$f" || fail "the patina folder's $f isn't $v's"
done
out=$("$here/verify.sh" "$s")
says "verify.sh on the patina folder" "$out" "latest.txt names $v" "are $v's"
ok "the patina folder holds $v's install.sh, install.ps1 and release-key.pub, and latest.txt; verify.sh passes"
cp -R "$s" "$t/bad-root"
echo "# changed" >> "$t/bad-root/install.sh"
refused "verify.sh on a patina folder whose install.sh isn't the release's" "isn't the install.sh release $v signed" \
  "$here/verify.sh" "$t/bad-root"
refused "stage-site.sh with a version that doesn't start with a digit" "is not a version" \
  "$here/stage-site.sh" --version "v$v" --out "$t/nosite" "$t/build/patina-$v-x86_64-unknown-linux-gnu.tar.gz"

# --- Installing ----------------------------------------------------------------------------
out=$("$d/install.sh" --from "$d" --prefix "$t/p1" --no-link)
says "--from <version folder>" "$out" "checked SHA256SUMS's signature" "checked patina-$v-x86_64-unknown-linux-gnu.tar.gz against SHA256SUMS" "installed patina $v" "added the Patina extension to editor"
[ -x "$t/p1/share/patina/$v/bin/patina" ] && [ -x "$t/p1/share/patina/$v/bin/patina-manifold" ] || fail "--from <path> didn't install both programs"
[ -f "$t/p1/share/patina/$v/editors/patina.vsix" ] && [ -f "$t/p1/share/patina/$v/COMMIT" ] || fail "--from <path> left out editors/ or COMMIT"
grep -qxF -- "--install-extension $t/p1/share/patina/$v/editors/patina.vsix --force" "$t/editor.log" || fail "the editor wasn't asked to install the extension: $(cat "$t/editor.log")"
grep -qxF "$t/bin/editor" "$t/p1/share/patina/.editors" || fail "the editor it added the extension to isn't recorded"
ok "install --from <version folder>, with the editor extension"

out=$("$d/install.sh" --from "$s" --prefix "$t/p5" --no-link --no-editor)
says "--from <patina folder>" "$out" "the latest release is $v" "checked SHA256SUMS's signature" "installed patina $v" "left the editor extension out (--no-editor)"
[ ! -f "$t/p5/share/patina/.editors" ] || fail "--no-editor recorded an editor"
ok "install --from <patina folder> (latest.txt), --no-editor"

if command -v curl >/dev/null 2>&1 || command -v wget >/dev/null 2>&1; then
  rm -f "$t/editor.has"
  out=$("$d/install.sh" --from "$(furl "$d")/" --prefix "$t/p2")
  says "--from file://" "$out" "fetched patina-$v-x86_64-unknown-linux-gnu.tar.gz" "patina $v (stand-in)"
  says "--from file:// links" "$out" "linked $t/p2/bin/patina" "linked $t/p2/bin/patina-manifold"
  [ -L "$t/p2/bin/patina" ] && [ -L "$t/p2/bin/patina-manifold" ] || fail "--from file:// didn't link both programs"
  ok "install --from file://<version folder>, both programs linked"
  : > "$t/editor.log"
  # The user's host links (`patina hosts link`) are theirs: an uninstall leaves them.
  mkdir -p "$t/config/patina"
  printf '[hosts]\ntoy = "/somewhere/patina-toy"\n' > "$t/config/patina/hosts.toml"
  out=$(XDG_CONFIG_HOME="$t/config" "$d/install.sh" --prefix "$t/p2" --uninstall)
  says "--uninstall" "$out" "removed the Patina extension from editor" "removed $t/p2/bin/patina" \
    "removed $t/p2/bin/patina-manifold" "removed $t/p2/share/patina" "left your host links"
  [ ! -e "$t/p2/share/patina" ] && [ ! -e "$t/p2/bin/patina" ] && [ ! -e "$t/p2/bin/patina-manifold" ] || fail "--uninstall left files"
  [ -f "$t/config/patina/hosts.toml" ] || fail "--uninstall removed the user's host links"
  grep -qxF -- "--uninstall-extension manifoldgames.patina" "$t/editor.log" || fail "--uninstall didn't remove the extension"
  ok "uninstall, with the extension; both programs removed, the host links left"

  # With no arguments, outside a release: the latest from PATINA_RELEASES (the docs site's
  # patina folder by default), as `curl … | sh` runs it.
  out=$(PATINA_RELEASES="$(furl "$s")/" sh "$s/install.sh" --prefix "$t/p6" --no-link)
  says "no arguments" "$out" "installing the latest release from $(furl "$s")/" "the latest release is $v" "installed patina $v"
  ok "install.sh with no arguments installs the latest"
  out=$(PATINA_RELEASES="$(furl "$s")/" sh -s -- --prefix "$t/p7" --no-link < "$s/install.sh")
  says "piped into sh" "$out" "the latest release is $v" "installed patina $v"
  ok "install.sh piped into sh installs the latest"

  # The extension was already there (not this script's): an uninstall leaves it.
  echo manifoldgames.patina > "$t/editor.has"
  : > "$t/editor.log"
  "$d/install.sh" --from "$(furl "$s")/" --prefix "$t/p10" --no-link >/dev/null
  grep -q -- "--install-extension" "$t/editor.log" || fail "the extension wasn't updated"
  [ ! -s "$t/p10/share/patina/.editors" ] || fail "an extension the editor had already was recorded as this script's"
  : > "$t/editor.log"
  "$d/install.sh" --prefix "$t/p10" --uninstall >/dev/null
  ! grep -q -- "--uninstall-extension" "$t/editor.log" || fail "--uninstall removed an extension it didn't add"
  ok "uninstall leaves an extension the script didn't add"
fi
"$d/install.sh" --archive "$d/patina-$v-x86_64-unknown-linux-gnu.tar.gz" --prefix "$t/p3" --no-link >/dev/null
ok "install --archive (signed)"
mkdir -p "$t/unpacked"
tar -xzf "$d/patina-$v-x86_64-unknown-linux-gnu.tar.gz" -C "$t/unpacked"
cp "$d/install.sh" "$t/unpacked/patina-$v-x86_64-unknown-linux-gnu/"
out=$("$t/unpacked/patina-$v-x86_64-unknown-linux-gnu/install.sh" --prefix "$t/p11" --no-link --no-editor)
says "inside an unpacked release" "$out" "installing the unpacked release in" "installed patina $v"
ok "install.sh inside an unpacked release installs that release"

# --- Refusals ------------------------------------------------------------------------------
# SHA256SUMS changed after signing: the signature no longer holds.
cp -R "$d" "$t/forged"
printf "%064d  extra\n" 0 >> "$t/forged/SHA256SUMS"
refused "a SHA256SUMS the key didn't sign" "is not signed by the release key" \
  "$d/install.sh" --from "$t/forged" --prefix "$t/p4"
# Signed by another key.
ssh-keygen -q -t ed25519 -N '' -f "$t/other_key"
cp -R "$d" "$t/other"
rm "$t/other/SHA256SUMS.sig"
ssh-keygen -q -Y sign -f "$t/other_key" -n patina-release "$t/other/SHA256SUMS"
refused "SHA256SUMS signed by another key" "is not signed by the release key" \
  "$d/install.sh" --from "$t/other" --prefix "$t/p4"
refused "sign.sh with another key" "is not the key release-key.pub names" \
  env PATINA_RELEASE_KEY="$t/other_key" "$here/sign.sh" "$t/other"
# The archive changed, its signed digest kept.
cp -R "$d" "$t/tampered"
printf x >> "$t/tampered/patina-$v-x86_64-unknown-linux-gnu.tar.gz"
refused "an archive that doesn't match its signed digest" "doesn't match its digest in SHA256SUMS" \
  "$d/install.sh" --archive "$t/tampered/patina-$v-x86_64-unknown-linux-gnu.tar.gz" --prefix "$t/p4"
refused "verify.sh on the tampered archive" "FAILED" "$here/verify.sh" "$t/tampered"
# No signature: refused, unless --unsigned (a local build).
cp -R "$d" "$t/unsigned"
rm "$t/unsigned/SHA256SUMS.sig"
refused "an archive with no signature" "not installing an unsigned release" \
  "$d/install.sh" --archive "$t/unsigned/patina-$v-x86_64-unknown-linux-gnu.tar.gz" --prefix "$t/p4"
"$d/install.sh" --archive "$t/unsigned/patina-$v-x86_64-unknown-linux-gnu.tar.gz" --prefix "$t/p4" --unsigned --no-link >/dev/null
ok "--unsigned installs a local build"

# A patina folder whose latest.txt is tampered with. latest.txt isn't signed: what it names
# is installed only if that folder's SHA256SUMS is signed and its archive is that version's.
bad_root() {
  rm -rf "$t/bad"
  mkdir -p "$t/bad"
  cp "$s/install.sh" "$s/install.ps1" "$s/release-key.pub" "$t/bad/"
  echo "$1" > "$t/bad/latest.txt"
}
bad_root 9.9.9
cp -R "$t/forged" "$t/bad/9.9.9"
refused "latest.txt naming a forged release" "is not signed by the release key" \
  "$d/install.sh" --from "$t/bad" --prefix "$t/p4"
bad_root 9.9.9
cp -R "$d" "$t/bad/9.9.9"
refused "latest.txt naming a genuine release under another version" "latest.txt names 9.9.9, but its folder holds patina-$v-" \
  "$d/install.sh" --from "$t/bad" --prefix "$t/p4"
bad_root ../$v
refused "latest.txt naming a path" "latest.txt doesn't name a version" \
  "$d/install.sh" --from "$t/bad" --prefix "$t/p4"
bad_root 9.9.9
refused "latest.txt naming a release that isn't there" "no SHA256SUMS in" \
  "$d/install.sh" --from "$t/bad" --prefix "$t/p4"
if ls -d "$t"/p*/share/patina/.install.* >/dev/null 2>&1; then fail "an install left its work folder"; fi

# --- From source, where the release has no archive -----------------------------------------
# Stand-ins for git (clone, fetch, status, checkout, rev-parse), cargo (build makes a
# `patina` that prints the version it was given) and a C linker; each logs its calls.
fake="$t/fakebin"
mkdir -p "$fake"
cat > "$fake/git" <<SH
#!/bin/sh
echo "git \$*" >> "$t/source.log"
dir=.
while :; do
  case "\$1" in -C) dir="\$2"; shift 2 ;; -c) shift 2 ;; *) break ;; esac
done
last=""
for a in "\$@"; do last="\$a"; done
case "\$1" in
  clone) mkdir -p "\$last/.git"; echo 0123456789abcdef > "\$last/.git/HEAD" ;;
  status) [ ! -f "\$dir/.git/dirty" ] || echo " M src/lib.rs" ;;
  checkout) [ "\$last" = origin/HEAD ] || echo "\$last" > "\$dir/.git/HEAD" ;;
  rev-parse)
    if [ "\$last" = HEAD ]; then
      case "\$2" in --short=*) cut -c1-10 "\$dir/.git/HEAD" ;; *) cat "\$dir/.git/HEAD" ;; esac
    else
      echo "\${last%'^{commit}'}"
    fi ;;
esac
SH
cat > "$fake/cargo" <<SH
#!/bin/sh
echo "cargo \$* (PATINA_RELEASE_VERSION=\$PATINA_RELEASE_VERSION)" >> "$t/source.log"
mkdir -p target/release
printf '#!/bin/sh\necho "patina %s (stand-in source build)"\n' "\$PATINA_RELEASE_VERSION" > target/release/patina
printf '#!/bin/sh\necho "patina-manifold %s (stand-in source build)"\n' "\$PATINA_RELEASE_VERSION" > target/release/patina-manifold
chmod +x target/release/patina target/release/patina-manifold
SH
printf '#!/bin/sh\nexit 0\n' > "$fake/cc"
chmod +x "$fake/git" "$fake/cargo" "$fake/cc"

out=$(PATH="$fake:$PATH" PATINA_INSTALL_TARGET=aarch64-apple-darwin \
  "$d/install.sh" --from "$s" --prefix "$t/p8" --source-dir "$t/src/patina-manifold")
says "no archive for the platform" "$out" "the latest release is $v" \
  "the release has no archive for aarch64-apple-darwin: building patina from source" \
  "fetched patina-$v-x86_64-unknown-linux-gnu.tar.gz, for its SDK and editor extension" \
  "checked patina-$v-x86_64-unknown-linux-gnu.tar.gz against SHA256SUMS" \
  "cloning https://github.com/Manifold-Game/patina-manifold into $t/src/patina-manifold" \
  "checked out $commit" "building patina $v+source" "installed patina $v+source" \
  "its SDK is release $v's" "it has no packer" "linked $t/p8/bin/patina" \
  "patina $v+source (stand-in source build)" "added the Patina extension to editor"
grep -qxF "cargo build --release --locked -p patina (PATINA_RELEASE_VERSION=$v+source)" "$t/source.log" || fail "cargo wasn't asked to build patina: $(cat "$t/source.log")"
for f in bin/patina bin/patina-manifold sdk/0.2/SDK.toml editors/patina.vsix VERSION; do
  [ -f "$t/p8/share/patina/source/$f" ] || fail "the source install has no $f"
done
[ ! -e "$t/p8/share/patina/source/bin/cargo-mod" ] || fail "the source install took Linux's packer"
ok "a platform with no archive builds the release's commit from source, with the release's SDK and extension"

: > "$t/source.log"
out=$(PATH="$fake:$PATH" "$d/install.sh" --from-source --source-ref HEAD --archive "$d/patina-$v-x86_64-unknown-linux-gnu.tar.gz" \
  --prefix "$t/p8" --source-dir "$t/src/patina-manifold" --no-editor)
says "--from-source --source-ref HEAD" "$out" "fetching into the checkout in $t/src/patina-manifold" \
  "building patina $v+source" "installed patina $v+source"
! grep -q "checkout" "$t/source.log" || fail "--source-ref HEAD checked something out"
ok "--from-source on an existing checkout, built as it is"
touch "$t/src/patina-manifold/.git/dirty"
refused "--from-source on a checkout with changes" "has uncommitted changes" \
  env PATH="$fake:$PATH" "$d/install.sh" --from-source --from "$s" --prefix "$t/p8" --source-dir "$t/src/patina-manifold"
mkdir -p "$t/src/not-a-checkout"
refused "--from-source into a folder that isn't a checkout" "is not a git checkout" \
  env PATH="$fake:$PATH" "$d/install.sh" --from-source --from "$s" --prefix "$t/p8" --source-dir "$t/src/not-a-checkout"
out=$(PATH="$fake:$PATH" "$d/install.sh" --from-source --from "$t/nowhere" --prefix "$t/p12" \
  --source-dir "$t/src/nosdk" --no-editor)
says "--from-source with no release" "$out" "building with no SDK" "building patina source.0123456789" \
  "it has no SDK: name an engine checkout with --engine"
[ ! -e "$t/p12/share/patina/source/sdk" ] || fail "a source build with no release has an SDK"
ok "--from-source with no release reachable builds origin/HEAD, with no SDK, and says so"
# No cargo and no terminal to ask on: it says how to get Rust, and installs nothing.
if command -v setsid >/dev/null 2>&1 || ! (: < /dev/tty) 2>/dev/null; then
  nocargo="$t/nocargo-bin"
  mkdir -p "$nocargo"
  cp "$fake/git" "$fake/cc" "$nocargo/"
  path=$nocargo
  IFS=: read -r -a dirs <<< "$PATH"
  # A folder that holds cargo (on some systems /usr/bin itself) is replaced by a copy of
  # its links without the Rust tools, so the rest of what it holds stays reachable.
  n=0
  for p in "${dirs[@]}"; do
    if [ -x "$p/cargo" ] || [ -x "$p/cargo.exe" ]; then
      n=$((n + 1))
      shadow="$t/no-rust-$n"
      mkdir -p "$shadow"
      for f in "$p"/*; do
        case ${f##*/} in cargo|cargo.exe|rustc|rustc.exe|rustup|rustup.exe) continue ;; esac
        [ -f "$f" ] && [ -x "$f" ] && ln -s "$f" "$shadow/${f##*/}" 2>/dev/null
      done
      path="$path:$shadow"
    else
      path="$path:$p"
    fi
  done
  runner=()
  if command -v setsid >/dev/null 2>&1; then runner=(setsid -w); fi
  refused "--from-source with no Rust and no terminal" "install Rust from https://rustup.rs" \
    env PATH="$path" CARGO_HOME="$t/no-cargo-home" "${runner[@]}" "$d/install.sh" --from-source --from "$s" \
    --prefix "$t/p13" --source-dir "$t/src/norust"
fi

# --- publish.sh ----------------------------------------------------------------------------
out=$(DOCS_HOST=no-such-host.invalid "$here/publish.sh" --site "$t/site" --version "$v")
says "publish.sh dry run" "$out" "Dry run: nothing was sent to no-such-host.invalid" \
  "/srv/patina-releases/$v/SHA256SUMS.sig" "/srv/patina-releases/install.sh (replaced: $v/install.sh)" \
  "/srv/patina-releases/install.ps1" "/srv/patina-releases/release-key.pub" "/srv/patina-releases/latest.txt"
ok "publish.sh plans the upload, with the patina folder's files"
refused "publish.sh --apply without approval" "needs PATINA_PUBLISH_APPROVED=$v" \
  env -u PATINA_PUBLISH_APPROVED DOCS_HOST=no-such-host.invalid "$here/publish.sh" --site "$t/site" --version "$v" --apply
mkdir -p "$t/forged-site/patina" && cp -R "$t/forged" "$t/forged-site/patina/$v" && echo "$v" > "$t/forged-site/patina/latest.txt"
cp "$s/install.sh" "$s/install.ps1" "$s/release-key.pub" "$t/forged-site/patina/"
refused "publish.sh on a forged SHA256SUMS" "Signature verification failed" \
  env DOCS_HOST=no-such-host.invalid "$here/publish.sh" --site "$t/forged-site" --version "$v"
mkdir -p "$t/bad-site" && cp -R "$t/bad-root" "$t/bad-site/patina"
refused "publish.sh on a patina folder whose install.sh isn't the release's" "isn't the install.sh release $v signed" \
  env DOCS_HOST=no-such-host.invalid "$here/publish.sh" --site "$t/bad-site" --version "$v"

# --- install.ps1, on Windows ---------------------------------------------------------------
if [ "$win" = 1 ]; then
  w() { cygpath -w "$1"; }
  ps() { powershell.exe -NoProfile -ExecutionPolicy Bypass "$@"; }
  printf '@echo off\r\necho %%*>> "%s"\r\n' "$(w "$t/editor-ps.log")" > "$t/bin/editor.cmd"
  export PATINA_EDITOR_CMD="$(w "$t/bin/editor.cmd")"
  out=$(ps -File "$(w "$s/install.ps1")" -From "$(w "$s")" -Prefix "$(w "$t/w1")" -NoPath 2>&1)
  says "install.ps1 -From <patina folder>" "$out" "the latest release is $v" "checked SHA256SUMS's signature" \
    "checked patina-$v-x86_64-pc-windows-msvc.zip against SHA256SUMS" "installed patina $v" "patina $v (stand-in)" \
    "added the Patina extension to editor.cmd"
  [ -f "$t/w1/$v/editors/patina.vsix" ] && [ -d "$t/w1/current" ] || fail "install.ps1 installed nothing"
  [ -f "$t/w1/current/bin/patina.exe" ] && [ -f "$t/w1/current/bin/patina-manifold.exe" ] || fail "install.ps1 didn't install both programs"
  grep -qF -- "--install-extension" "$t/editor-ps.log" || fail "install.ps1 didn't ask the editor"
  ok "install.ps1 -From <patina folder>, both programs, with the editor extension"
  mkdir -p "$t/appdata/patina"
  printf '[hosts]\ntoy = "C:/somewhere/patina-toy.exe"\n' > "$t/appdata/patina/hosts.toml"
  out=$(APPDATA="$(w "$t/appdata")" ps -File "$(w "$s/install.ps1")" -Prefix "$(w "$t/w1")" -NoPath -Uninstall 2>&1)
  says "install.ps1 -Uninstall" "$out" "removed the Patina extension from editor.cmd" "removed" "left your host links"
  [ ! -e "$t/w1" ] || fail "install.ps1 -Uninstall left $t/w1"
  [ -f "$t/appdata/patina/hosts.toml" ] || fail "install.ps1 -Uninstall removed the user's host links"
  grep -qF -- "--uninstall-extension manifoldgames.patina" "$t/editor-ps.log" || fail "install.ps1 -Uninstall didn't remove the extension"
  ok "install.ps1 -Uninstall, with the extension"
  out=$(ps -File "$(w "$d/install.ps1")" -From "file:///$(cygpath -m "$d")" -Prefix "$(w "$t/w2")" -NoPath -NoEditor 2>&1)
  says "install.ps1 -From file://<version folder> -NoEditor" "$out" "fetched patina-$v-x86_64-pc-windows-msvc.zip" \
    "installed patina $v" "left the editor extension out (-NoEditor)"
  ok "install.ps1 -From file://<version folder>, -NoEditor"
  # As `irm …/install.ps1 | iex` runs it: no script file, no arguments, the latest. Its
  # options go through the scriptblock form (-Prefix, and -NoPath to leave the user's PATH
  # alone); a refusal says so and leaves the caller's session running.
  out=$(PATINA_RELEASES="$(w "$s")" ps -Command "& ([scriptblock]::Create((Get-Content -Raw '$(w "$s/install.ps1")'))) -Prefix '$(w "$t/w4")' -NoPath; 'session still here'" 2>&1)
  says "install.ps1 as a scriptblock" "$out" "installing the latest release from" "the latest release is $v" \
    "installed patina $v" "session still here"
  [ -f "$t/w4/$v/VERSION" ] || fail "install.ps1 as a scriptblock installed nothing"
  ok "install.ps1 run from its text (irm | iex) installs the latest"
  for bad in forged genuine; do
    bad_root 9.9.9
    if [ $bad = forged ]; then cp -R "$t/forged" "$t/bad/9.9.9"; msg="is not signed by the release key"
    else cp -R "$d" "$t/bad/9.9.9"; msg="latest.txt names 9.9.9, but its folder holds patina-$v-"; fi
    if out=$(ps -File "$(w "$s/install.ps1")" -From "$(w "$t/bad")" -Prefix "$(w "$t/w3")" -NoPath 2>&1); then
      fail "install.ps1 on a tampered latest.txt ($bad): it succeeded: $out"
    fi
    says "install.ps1 on a tampered latest.txt ($bad)" "$out" "$msg"
    out=$(PATINA_RELEASES="$(w "$t/bad")" LOCALAPPDATA="$(w "$t/localappdata")" \
      ps -Command "Get-Content -Raw '$(w "$s/install.ps1")' | iex; 'session still here'" 2>&1)
    says "install.ps1 piped into iex, on a tampered latest.txt ($bad)" "$out" "$msg" "session still here"
    ok "install.ps1 refuses a latest.txt naming a $bad release, run from a file and piped into iex"
  done
  [ ! -e "$t/w3/9.9.9" ] && [ ! -e "$t/localappdata/Programs/Patina/9.9.9" ] || fail "install.ps1 installed a tampered release"
fi

echo "test-release.sh: $passed checks passed"
