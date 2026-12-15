#!/usr/bin/env bash
# tools/release/verify.sh: check a release folder's SHA256SUMS.sig against the release
# key (release-key.pub), then every file SHA256SUMS lists against its digest.
#
#   tools/release/verify.sh <version folder>    patina/<version>/
#   tools/release/verify.sh <patina folder>     patina/, which holds latest.txt
#
# Given the patina folder, it checks the version latest.txt names as above, then that the
# folder's install.sh, install.ps1 and release-key.pub are the ones that version's signed
# SHA256SUMS lists: the one-line installs run the folder's scripts.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
dir="${1:?usage: tools/release/verify.sh <folder>}"
dir="${dir%/}"
if [ -f "$dir/latest.txt" ]; then
  v=$(head -n 1 "$dir/latest.txt" | tr -d '[:space:]')
  [ -n "$v" ] && [ -d "$dir/$v" ] || { echo "verify.sh: $dir/latest.txt names ${v:-nothing}, which $dir doesn't hold" >&2; exit 1; }
  "$here/verify.sh" "$dir/$v"
  for f in install.sh install.ps1 release-key.pub; do
    [ -f "$dir/$f" ] || { echo "verify.sh: $dir has no $f" >&2; exit 1; }
    want=$(awk -v f="$f" '$2 == f || $2 == "*" f { print $1 }' "$dir/$v/SHA256SUMS")
    [ -n "$want" ] || { echo "verify.sh: $dir/$v/SHA256SUMS lists no $f" >&2; exit 1; }
    [ "$(sha256sum "$dir/$f" | cut -d' ' -f1)" = "$want" ] \
      || { echo "verify.sh: $dir/$f FAILED: it isn't the $f release $v signed" >&2; exit 1; }
  done
  echo "verify.sh: $dir: latest.txt names $v; install.sh, install.ps1 and release-key.pub are $v's"
  exit 0
fi
signers=$(mktemp "${XDG_RUNTIME_DIR:-$HOME/.cache}/patina-signers.XXXXXX")
trap 'rm -f "$signers"' EXIT
printf 'patina-release namespaces="patina-release" %s\n' "$(cut -d' ' -f1,2 "$here/release-key.pub")" > "$signers"
ssh-keygen -Y verify -f "$signers" -I patina-release -n patina-release \
  -s "$dir/SHA256SUMS.sig" < "$dir/SHA256SUMS" >/dev/null
(cd "$dir" && sha256sum --quiet --strict -c SHA256SUMS)
echo "verify.sh: $dir: SHA256SUMS signed by the release key; $(wc -l < "$dir/SHA256SUMS" | tr -d ' ') files match"
