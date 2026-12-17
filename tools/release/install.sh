#!/bin/sh
# install.sh: install Patina's creator toolchain (`patina` and `patina-manifold`, its SDK and
# packer, and the VS Code extension) from a release, on Linux; build them from source where no
# release is built (macOS, Linux on arm64). `patina` is the front-end a person types: it runs
# each project's host program, and finds Manifold's, `patina-manifold`, beside itself.
#
#   curl -fsSL https://docs.manifold.quest/patina/install.sh | sh                  the latest release
#   curl -fsSL https://docs.manifold.quest/patina/install.sh | sh -s -- <options>
#   ./install.sh                    inside an unpacked release: that release; anywhere else: the latest
#   ./install.sh --from <where>     a release: the patina folder (its latest.txt names the newest
#                                   version) or one version's folder, as a URL or a path
#   ./install.sh --archive <patina-….tar.gz>    an archive with SHA256SUMS and SHA256SUMS.sig beside it
#   ./install.sh --from-source      build `patina` and `patina-manifold` from source (see below)
#   options: [--prefix <dir>] [--no-link] [--no-editor] [--unsigned] [--uninstall]
#            [--source-dir <dir>] [--source-ref <ref>] [--yes]
#
# - A release is signed: SHA256SUMS.sig is an `ssh-keygen -Y` signature of SHA256SUMS by the
#   release key, whose public half is RELEASE_KEY below. With --from (or no arguments, outside
#   a release) or --archive, the script checks that signature (ssh-keygen, from OpenSSH), then
#   the archive against its digest in SHA256SUMS, then every file of the release against its
#   MANIFEST.sha256, before it installs anything. --unsigned installs an archive with no
#   signature (a local build): its files are still checked against SHA256SUMS, when there is
#   one, and the manifest.
# - --from fetches latest.txt (from a patina folder), SHA256SUMS, its signature and this
#   platform's archive (with curl or wget for a URL; copied for a path), and nothing else.
#   latest.txt is not signed: the version it names must be the signed archive's.
# - Inside an unpacked release there is no signature to check: the files are checked against
#   the manifest only.
# - It installs the release to <prefix>/share/patina/<version>/ (default prefix ~/.local) and
#   links <prefix>/bin/patina and <prefix>/bin/patina-manifold to it, replacing earlier links.
#   The release's `patina-manifold` finds its SDK and its packer beside itself.
# - The release's editors/patina.vsix is added to each of VS Code (`code`), Cursor (`cursor`)
#   and VSCodium (`codium`) that is found, with `<editor> --install-extension`, unless
#   --no-editor. PATINA_EDITOR_CMD names the one editor command to use instead of looking.
# - --from-source (and, by itself, a platform the release has no archive for) clones
#   https://github.com/Manifold-Game/patina-manifold into --source-dir (default
#   ./patina-manifold), or fetches into the checkout already there, checks out the commit the
#   release was built from (--source-ref <ref> for another; HEAD builds the checkout as it
#   is), runs `cargo build --release -p patina` and installs its two programs to
#   <prefix>/share/patina/source/. It needs git, a C linker and Rust; it offers to install Rust
#   with rustup's official installer (https://sh.rustup.rs), which it runs without asking only
#   with --yes. The SDK and the editor extension are the release's: the SDK is the same on
#   every platform, so they are taken, checked as above, from the release's Linux archive. A
#   source build has no packer (`patina publish` needs `cargo-mod` on the PATH); with no
#   release reachable it has no SDK either, and needs `--engine <checkout>` or
#   PATINA_MANIFOLD_ENGINE.
# - --uninstall removes the links, every installed version, and the editor extension from the
#   editors this script added it to (unless --no-editor). It leaves the user's own host links
#   (`patina hosts link`, in hosts.toml in the user's config folder) alone.
#
# The programs it installs, side by side in bin/: the front-end and Manifold's host.
# - PATINA_RELEASES replaces https://docs.manifold.quest/patina/ (where releases live), and
#   PATINA_INSTALL_TARGET this machine's target (x86_64-unknown-linux-gnu, …).
#
# The script is functions, and `main` is called on its last line: a download cut short runs
# nothing.
set -eu

# The release key's public half (tools/release/release-key.pub; install.ps1 holds the same).
RELEASE_KEY="ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBrcXcMrs98GFVe5oflveJF6vwzMxoDRQiVfHmwD2rKF"
# Where releases live: latest.txt names the newest, <version>/ holds each.
LATEST="${PATINA_RELEASES:-https://docs.manifold.quest/patina/}"
SOURCE_REPO="https://github.com/Manifold-Game/patina-manifold"
EXTENSION_ID="manifoldgames.patina"
PROGRAMS="patina patina-manifold"

say() { echo "install.sh: $*"; }
die() { echo "install.sh: $*" >&2; exit 1; }

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | cut -d' ' -f1
  else die "no sha256sum or shasum to check the release with"
  fi
}

# This machine's release target, or nothing for a platform no release is built for.
detect_target() {
  if [ -n "${PATINA_INSTALL_TARGET:-}" ]; then echo "$PATINA_INSTALL_TARGET"; return 0; fi
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) echo x86_64-unknown-linux-gnu ;;
    Linux-aarch64|Linux-arm64) echo aarch64-unknown-linux-gnu ;;
    Darwin-x86_64) echo x86_64-apple-darwin ;;
    Darwin-arm64) echo aarch64-apple-darwin ;;
  esac
}

# `SHA256SUMS` in folder $1, signed by the release key, or the install stops.
check_signature() {
  sums="$1/SHA256SUMS"
  [ -f "$sums.sig" ] || die "no SHA256SUMS.sig beside SHA256SUMS in $1: not installing an unsigned release (--unsigned for a local build)"
  command -v ssh-keygen >/dev/null 2>&1 || die "no ssh-keygen (OpenSSH) to check the release's signature with"
  printf 'patina-release namespaces="patina-release" %s\n' "$RELEASE_KEY" > "$work/allowed_signers"
  ssh-keygen -Y verify -f "$work/allowed_signers" -I patina-release -n patina-release \
    -s "$sums.sig" < "$sums" >/dev/null 2>&1 \
    || die "SHA256SUMS in $1 is not signed by the release key: not installing it"
  say "checked SHA256SUMS's signature (the release key)"
}

# Fetch $1/$2 into $3: a URL with curl or wget, a path by copying. Fails without a word.
try_fetch() {
  case "$1" in
    http://*|https://*|file://*)
      if command -v curl >/dev/null 2>&1; then curl -fsSL -o "$3" "${1%/}/$2" 2>/dev/null
      elif command -v wget >/dev/null 2>&1; then wget -q -O "$3" "${1%/}/$2"
      else die "no curl or wget to fetch ${1%/}/$2 with"
      fi ;;
    *) cp "${1%/}/$2" "$3" 2>/dev/null ;;
  esac
}
fetch() {
  try_fetch "$@" && return 0
  case "$1" in
    http://*|https://*|file://*) die "couldn't fetch ${1%/}/$2" ;;
    *) die "no $2 in $1" ;;
  esac
}

# Open the release at $1: one version's folder, or the patina folder whose latest.txt names
# one. Fetches SHA256SUMS and its signature into $work/rel and checks the signature. Sets
# `rel` (the version folder) and `rel_version` (the version latest.txt named, if it did).
# With $2 = soft, a release that can't be reached returns 1; a bad signature still stops.
open_release() {
  rel="$1"
  rel_version=""
  rm -rf "$work/rel"
  mkdir -p "$work/rel"
  if try_fetch "$1" latest.txt "$work/rel/latest.txt"; then
    rel_version=$(head -n 1 "$work/rel/latest.txt" | tr -d '[:space:]')
    case "$rel_version" in
      [0-9]*) ;;
      *) die "${1%/}/latest.txt doesn't name a version" ;;
    esac
    case "$rel_version" in
      *[!0-9A-Za-z.+-]*) die "${1%/}/latest.txt doesn't name a version" ;;
    esac
    rel="${1%/}/$rel_version/"
    say "the latest release is $rel_version ($rel)"
    rm -f "$work/rel/latest.txt"
  fi
  if [ "${2:-}" = soft ]; then
    try_fetch "$rel" SHA256SUMS "$work/rel/SHA256SUMS" || return 1
  else
    fetch "$rel" SHA256SUMS "$work/rel/SHA256SUMS"
  fi
  fetch "$rel" SHA256SUMS.sig "$work/rel/SHA256SUMS.sig"
  check_signature "$work/rel"
}

# The archive the opened release lists whose name ends in $1 (nothing for none). When
# latest.txt named the version, the archive must be that version's.
release_archive() {
  found=$(awk -v t="$1" '{ f = $2; sub(/^\*/, "", f) } f ~ /^patina-/ && length(f) > length(t) && substr(f, length(f) - length(t) + 1) == t { print f; exit }' "$work/rel/SHA256SUMS")
  if [ -n "$found" ] && [ -n "$rel_version" ]; then
    case "$found" in
      "patina-$rel_version-"*) ;;
      *) die "latest.txt names $rel_version, but its folder holds $found: not installing it" ;;
    esac
  fi
  echo "$found"
}

# Check archive $1 against the SHA256SUMS beside it, unpack it into $2, and set `src` to the
# release folder it holds.
unpack_archive() {
  sums="$(dirname "$1")/SHA256SUMS"
  base="$(basename "$1")"
  if [ -f "$sums" ]; then
    want=$(awk -v f="$base" '$2 == f || $2 == "*" f { print $1 }' "$sums")
    [ -n "$want" ] || die "$sums lists no $base"
    [ "$(sha256 "$1")" = "$want" ] || die "$base doesn't match its digest in SHA256SUMS: not installing it"
    say "checked $base against SHA256SUMS"
  elif [ "$signed" = 1 ]; then
    die "no SHA256SUMS beside $base"
  else
    say "no SHA256SUMS beside $base: checking the files inside it only"
  fi
  mkdir -p "$2"
  tar -xzf "$1" -C "$2"
  set -- "$2"/*/
  [ $# -eq 1 ] && [ -d "$1" ] || die "$base doesn't hold one release folder"
  src="${1%/}"
}

# Check every file of the release folder $1 against its manifest; set `version`.
check_release() {
  [ -f "$1/VERSION" ] || die "$1 is not an unpacked release (no VERSION)"
  for p in $PROGRAMS; do
    [ -x "$1/bin/$p" ] || die "$1 is not an unpacked release (no bin/$p)"
  done
  [ -f "$1/MANIFEST.sha256" ] || die "$1 has no MANIFEST.sha256 to check its files by"
  version=$(cat "$1/VERSION")
  bad=0
  while read -r want path; do
    path=${path#\*}
    [ -f "$1/$path" ] || { echo "install.sh: missing $path" >&2; bad=1; continue; }
    [ "$(sha256 "$1/$path")" = "$want" ] || { echo "install.sh: $path doesn't match the manifest" >&2; bad=1; }
  done < "$1/MANIFEST.sha256"
  [ "$bad" = 0 ] || die "the release's files don't match its manifest: not installing it"
  if [ -n "$rel_version" ] && [ "$version" != "$rel_version" ]; then
    die "latest.txt names $rel_version, but the release in its folder is $version: not installing it"
  fi
  say "checked $(wc -l < "$1/MANIFEST.sha256" | tr -d ' ') files of patina $version"
}

# The editor commands to add the extension with, one a line: PATINA_EDITOR_CMD, or each of
# VS Code, Cursor and VSCodium found on the PATH (or, on macOS, in /Applications).
editor_commands() {
  if [ -n "${PATINA_EDITOR_CMD:-}" ]; then printf '%s\n' "$PATINA_EDITOR_CMD"; return 0; fi
  for e in "code:Visual Studio Code" "cursor:Cursor" "codium:VSCodium"; do
    c=${e%%:*}
    app="/Applications/${e#*:}.app/Contents/Resources/app/bin/$c"
    if p=$(command -v "$c" 2>/dev/null); then printf '%s\n' "$p"
    elif [ "$(uname -s)" = Darwin ] && [ -x "$app" ]; then printf '%s\n' "$app"
    fi
  done
}

# Add the install $1's editors/patina.vsix to each editor found. An editor it adds it to,
# that didn't have it before, is written to share/patina/.editors, for --uninstall.
add_editor_extension() {
  vsix="$1/editors/patina.vsix"
  if [ ! -f "$vsix" ]; then say "this release has no editor extension (editors/patina.vsix)"; return 0; fi
  if [ "$editor" = 0 ]; then say "left the editor extension out (--no-editor): $vsix"; return 0; fi
  record="$prefix/share/patina/.editors"
  editor_commands > "$work/editors"
  added=0
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    had=0
    if "$p" --list-extensions < /dev/null 2>/dev/null | grep -qix "$EXTENSION_ID"; then had=1; fi
    if "$p" --install-extension "$vsix" --force < /dev/null >/dev/null 2>&1; then
      say "added the Patina extension to $(basename "$p")"
      added=1
      if [ "$had" = 0 ] && ! grep -qxF "$p" "$record" 2>/dev/null; then printf '%s\n' "$p" >> "$record"; fi
    else
      say "couldn't add the Patina extension to $p: run $p --install-extension $vsix"
    fi
  done < "$work/editors"
  [ "$added" = 1 ] || say "no VS Code, Cursor or VSCodium found: to add the Patina extension later, run <editor> --install-extension $vsix"
}

# Link <prefix>/bin/patina and patina-manifold to the install $1, run the front-end (which
# finds patina-manifold beside it), and add the editor extension.
finish_install() {
  if [ "$link" = 1 ]; then
    mkdir -p "$prefix/bin"
    for p in $PROGRAMS; do
      ln -sfn "$1/bin/$p" "$prefix/bin/$p"
      say "linked $prefix/bin/$p"
    done
    "$prefix/bin/patina" --version
  else
    "$1/bin/patina" --version
  fi
  add_editor_extension "$1"
  if [ "$link" = 1 ]; then
    case ":${PATH}:" in
      *":$prefix/bin:"*) ;;
      *) say "add $prefix/bin to your PATH to run patina by name" ;;
    esac
  fi
}

# Copy the checked release folder $1 to share/patina/$2, and finish.
install_release() {
  dest="$prefix/share/patina/$2"
  rm -rf "$dest.new"
  cp -R "$1" "$dest.new"
  rm -rf "$dest"
  mv "$dest.new" "$dest"
  say "installed patina $2 in $dest"
  finish_install "$dest"
}

uninstall_all() {
  record="$prefix/share/patina/.editors"
  if [ -f "$record" ]; then
    if [ "$editor" = 1 ]; then
      while IFS= read -r p; do
        [ -n "$p" ] || continue
        if [ -x "$p" ] && "$p" --uninstall-extension "$EXTENSION_ID" < /dev/null >/dev/null 2>&1; then
          say "removed the Patina extension from $(basename "$p")"
        else
          say "couldn't remove the Patina extension from $p: run $p --uninstall-extension $EXTENSION_ID"
        fi
      done < "$record"
    else
      say "left the Patina extension in your editors (--no-editor)"
    fi
  fi
  for p in $PROGRAMS; do
    [ -L "$prefix/bin/$p" ] || continue
    case "$(readlink "$prefix/bin/$p")" in
      "$prefix/share/patina/"*) rm -f "$prefix/bin/$p"; say "removed $prefix/bin/$p" ;;
      *) say "left $prefix/bin/$p: it points elsewhere" ;;
    esac
  done
  rm -rf "$prefix/share/patina"
  say "removed $prefix/share/patina"
  say "left your host links (patina hosts link) as they are"
}

# --- Building from source -------------------------------------------------------------------

# Whether to go ahead with $1 (a question): 0 with --yes or a yes on the terminal, 1 for no,
# 2 with no terminal to ask on.
ask() {
  [ "$yes" = 1 ] && return 0
  (: < /dev/tty) 2>/dev/null || return 2
  printf 'install.sh: %s [y/N] ' "$1" > /dev/tty
  read -r answer < /dev/tty || answer=""
  case "$answer" in y|Y|yes|Yes|YES) return 0 ;; *) return 1 ;; esac
}

# git, a C linker and cargo, or the install stops saying how to get them; cargo it offers
# to install with rustup.
need_tools() {
  if ! command -v git >/dev/null 2>&1; then
    case "$(uname -s)" in
      Darwin) die "building from source needs git: run \`xcode-select --install\` (Apple's command line tools, which bring git and a C linker), then this again" ;;
      *) die "building from source needs git: install it with your package manager (Debian, Ubuntu: sudo apt install git; Fedora: sudo dnf install git; Arch: sudo pacman -S git), then run this again" ;;
    esac
  fi
  if ! command -v cc >/dev/null 2>&1 && ! command -v gcc >/dev/null 2>&1 && ! command -v clang >/dev/null 2>&1; then
    case "$(uname -s)" in
      Darwin) die "building from source needs a C linker: run \`xcode-select --install\` (Apple's command line tools), then this again" ;;
      *) die "building from source needs a C linker (cc): install your system's build tools (Debian, Ubuntu: sudo apt install build-essential; Fedora: sudo dnf install gcc; Arch: sudo pacman -S base-devel), then run this again" ;;
    esac
  fi
  cargo_bin="${CARGO_HOME:-$HOME/.cargo}/bin"
  if ! command -v cargo >/dev/null 2>&1 && [ -x "$cargo_bin/cargo" ]; then PATH="$cargo_bin:$PATH"; export PATH; fi
  command -v cargo >/dev/null 2>&1 && return 0
  say "building from source needs Rust (cargo), which isn't installed"
  asked=0
  ask "install Rust now with rustup, its official installer (https://sh.rustup.rs)?" || asked=$?
  case "$asked" in
    0) ;;
    2) die "no terminal to ask on: install Rust from https://rustup.rs and run this again, or pass --yes to let this script run rustup's installer" ;;
    *) die "not installing Rust: install it from https://rustup.rs, then run this again" ;;
  esac
  command -v curl >/dev/null 2>&1 || die "no curl to fetch rustup's installer with"
  if [ "$yes" = 1 ]; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y || die "rustup's installer failed"
  else
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh || die "rustup's installer failed"
  fi
  PATH="$cargo_bin:$PATH"
  export PATH
  command -v cargo >/dev/null 2>&1 || die "rustup ran, but there is still no cargo in $cargo_bin"
}

# Take the SDK and the editor extension for a source build from the checked release folder
# $1: sets `sdk_src`, `sdk_version` and `sdk_commit` (the commit it was built from).
use_sdk_of() {
  sdk_src="$1"
  sdk_version="$version"
  sdk_commit=$(cat "$1/COMMIT" 2>/dev/null || true)
}

# The SDK and editor extension for a source build, from the opened release's Linux archive
# (the SDK is the same on every platform), checked as an install checks it.
release_sdk() {
  name=$(release_archive "-x86_64-unknown-linux-gnu.tar.gz")
  [ -n "$name" ] || name=$(release_archive ".tar.gz")
  if [ -z "$name" ]; then say "the release has no .tar.gz archive to take the SDK from"; return 0; fi
  fetch "$rel" "$name" "$work/rel/$name"
  say "fetched $name, for its SDK and editor extension"
  signed=1
  unpack_archive "$work/rel/$name" "$work/sdk"
  check_release "$src"
  use_sdk_of "$src"
}

build_from_source() {
  need_tools
  dir="${source_dir:-$(pwd)/patina-manifold}"
  if [ -e "$dir/.git" ]; then
    say "fetching into the checkout in $dir"
    git -C "$dir" fetch --quiet origin || die "couldn't fetch $dir's origin"
  elif [ -e "$dir" ]; then
    die "$dir is not a git checkout: name another folder with --source-dir"
  else
    say "cloning $SOURCE_REPO into $dir"
    git clone --quiet "$SOURCE_REPO" "$dir" || die "couldn't clone $SOURCE_REPO"
  fi
  ref="$source_ref"
  if [ -z "$ref" ]; then
    case "$sdk_commit" in
      ''|*-dirty)
        ref=origin/HEAD
        [ -z "$sdk_src" ] || say "release $sdk_version names no commit to build: building origin/HEAD, which may not match its SDK" ;;
      *) ref="$sdk_commit" ;;
    esac
  fi
  if [ "$ref" != HEAD ]; then
    [ -z "$(git -C "$dir" status --porcelain --untracked-files=no)" ] \
      || die "$dir has uncommitted changes: commit or stash them, or pass --source-ref HEAD to build it as it is"
    git -C "$dir" -c advice.detachedHead=false checkout --quiet --detach "$ref" || die "couldn't check out $ref in $dir"
    say "checked out $ref in $dir (detached: \`git -C $dir switch main\` goes back to the branch)"
  fi
  head=$(git -C "$dir" rev-parse HEAD)
  short=$(git -C "$dir" rev-parse --short=10 HEAD)
  label="source.$short"
  if [ -n "$sdk_commit" ] && [ "$(git -C "$dir" rev-parse --verify --quiet "$sdk_commit^{commit}" 2>/dev/null || true)" = "$head" ]; then
    label="$sdk_version+source"
  fi
  say "building patina $label in $dir (cargo build --release -p patina; a first build takes a few minutes)"
  (cd "$dir" && PATINA_RELEASE_VERSION="$label" PATINA_BUILD_COMMIT="$short" cargo build --release --locked -p patina) \
    || die "the build failed"

  dest="$prefix/share/patina/source"
  rm -rf "$dest.new"
  mkdir -p "$dest.new/bin"
  for p in $PROGRAMS; do
    built="${CARGO_TARGET_DIR:-$dir/target}/release/$p"
    [ -f "$built" ] || built="$built.exe"
    [ -f "$built" ] || die "the build made no ${built%.exe}"
    cp "$built" "$dest.new/bin/$p"
    chmod 755 "$dest.new/bin/$p"
  done
  if [ -n "$sdk_src" ]; then
    cp -R "$sdk_src/sdk" "$dest.new/sdk"
    [ ! -d "$sdk_src/editors" ] || cp -R "$sdk_src/editors" "$dest.new/editors"
  fi
  echo "$label" > "$dest.new/VERSION"
  rm -rf "$dest"
  mv "$dest.new" "$dest"
  say "installed patina $label (built in $dir) in $dest"
  if [ -n "$sdk_src" ]; then
    say "its SDK is release $sdk_version's"
  else
    say "it has no SDK: name an engine checkout with --engine <checkout> or PATINA_MANIFOLD_ENGINE to check or build a mod"
  fi
  say "it has no packer: \`patina publish\` needs Manifold's cargo-mod on the PATH (a release carries it)"
  finish_install "$dest"
}

# --- The install ----------------------------------------------------------------------------

main() {
  prefix="${HOME}/.local"
  archive=""
  from=""
  link=1
  editor=1
  unsigned=0
  uninstall=0
  from_source=0
  source_dir=""
  source_ref=""
  yes=0
  usage="usage: install.sh [--from <url|folder> | --archive <file.tar.gz> | --from-source] [--prefix <dir>] [--no-link] [--no-editor] [--unsigned] [--uninstall] [--source-dir <dir>] [--source-ref <ref>] [--yes]"
  while [ $# -gt 0 ]; do
    case "$1" in
      --prefix|--archive|--from|--source-dir|--source-ref)
        [ $# -ge 2 ] || die "$1 needs a value"
        case "$1" in
          --prefix) prefix="$2" ;;
          --archive) archive="$2" ;;
          --from) from="$2" ;;
          --source-dir) source_dir="$2" ;;
          --source-ref) source_ref="$2" ;;
        esac
        shift 2 ;;
      --no-link) link=0; shift ;;
      --no-editor) editor=0; shift ;;
      --unsigned) unsigned=1; shift ;;
      --uninstall) uninstall=1; shift ;;
      --from-source) from_source=1; shift ;;
      --yes|-y) yes=1; shift ;;
      -h|--help) echo "$usage"; exit 0 ;;
      *) echo "$usage" >&2; exit 2 ;;
    esac
  done
  [ -z "$archive" ] || [ -z "$from" ] || die "give --from or --archive, not both"

  if [ "$uninstall" = 1 ]; then
    uninstall_all
    return 0
  fi

  work=""
  trap '[ -z "$work" ] || rm -rf "$work"' EXIT
  trap 'exit 1' INT TERM
  mkdir -p "$prefix/share/patina"
  work=$(mktemp -d "$prefix/share/patina/.install.XXXXXX")
  signed=0
  rel=""
  rel_version=""
  sdk_src=""
  sdk_version=""
  sdk_commit=""
  target=$(detect_target)

  if [ "$from_source" = 1 ]; then
    if [ -n "$archive" ]; then
      [ -f "$archive" ] || die "no archive at $archive"
      if [ "$unsigned" = 0 ]; then check_signature "$(dirname "$archive")"; signed=1; fi
      unpack_archive "$archive" "$work/sdk"
      check_release "$src"
      use_sdk_of "$src"
    elif open_release "${from:-$LATEST}" soft; then
      release_sdk
    else
      say "couldn't reach the release at ${from:-$LATEST}: building with no SDK"
    fi
    build_from_source
    return 0
  fi

  # Inside an unpacked release (the script is a file beside its VERSION and manifest), that
  # release; with nothing named, anywhere else (`curl … | sh`), the latest.
  here=""
  if [ -z "$archive" ] && [ -z "$from" ] && [ -f "$0" ]; then
    here=$(cd "$(dirname "$0")" && pwd)
    [ -f "$here/VERSION" ] && [ -f "$here/MANIFEST.sha256" ] || here=""
  fi
  if [ -z "$archive" ] && [ -z "$from" ] && [ -z "$here" ]; then
    from="$LATEST"
    say "installing the latest release from $from"
  fi

  if [ -n "$from" ]; then
    open_release "$from"
    name=""
    [ -z "$target" ] || name=$(release_archive "-$target.tar.gz")
    if [ -z "$name" ]; then
      say "the release has no archive for ${target:-$(uname -s) $(uname -m)}: building patina from source"
      release_sdk
      build_from_source
      return 0
    fi
    fetch "$rel" "$name" "$work/rel/$name"
    say "fetched $name"
    archive="$work/rel/$name"
    signed=1
  elif [ -n "$archive" ]; then
    [ -f "$archive" ] || die "no archive at $archive"
    if [ "$unsigned" = 0 ]; then
      check_signature "$(dirname "$archive")"
      signed=1
    fi
  fi

  if [ -n "$archive" ]; then
    unpack_archive "$archive" "$work/unpack"
  else
    src="$here"
    say "installing the unpacked release in $src: there is no signature to check here (--from or --archive check it)"
  fi
  check_release "$src"
  install_release "$src" "$version"
}

main "$@"
