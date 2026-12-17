# Installing Patina: the creator toolchain

On Windows, in PowerShell:

```powershell
irm https://docs.manifold.quest/patina/install.ps1 | iex
```

On Linux (x86_64), or macOS:

```bash
curl -fsSL https://docs.manifold.quest/patina/install.sh | sh
```

Each installs the latest release, checked against its signature, with the VS Code extension.
Neither needs Rust, git or C++ build tools on Windows or Linux. Then run `patina --version` in a
new terminal. macOS (and Linux on arm64) has no release archive yet, so the Linux and macOS
command builds `patina` from source there: see [macOS: building from source](#macos-building-from-source).

A release installs two programs side by side. `patina` is the command you type: the
front-end, which works out the host of the project a command names and runs that host's own
program. `patina-manifold` is Manifold's: the front-end runs it for a mod (a folder with a
`mod.toml`), so `patina build <mod>` builds it, and inside a mod's folder `patina build` with
no folder does too. Other hosts join by their own `patina-<host>` program (the toy host of
the Patina book, `patina-toy`, for one): `patina hosts` lists the hosts it finds, and
`patina which <folder>` says which one a folder belongs to.

A release holds everything needed to check, build, format, edit and publish a mod: there is
no engine checkout, cargo, Node or jco to install. Publishing still runs the packer's browser
parity gate, which needs Node and Chromium until it can run somewhere else.

To start a mod, make one and build it:

```sh
patina new my-mod
patina build my-mod
```

`patina new <folder>` makes a mod that builds at once and shows something in game: the click
counter of [Make your first Patina mod](https://docs.manifold.quest/next/scripting/getting-started.html),
a post whose uses count up on the HUD. The folder's name is the mod's id (`--id <id>` gives
another), and the mod is built for the SDK the release carries. Its `README.md` says what
each file is and how to try the mod in game.

Releases live at `https://docs.manifold.quest/patina/<version>/`, each with a signed
`SHA256SUMS`, and `https://docs.manifold.quest/patina/latest.txt` names the newest. The first
releases are previews (`0.1.0-preview.1`).

## Options

To pass options to the one-line installs:

```powershell
& ([scriptblock]::Create((irm https://docs.manifold.quest/patina/install.ps1))) -NoEditor
```

```bash
curl -fsSL https://docs.manifold.quest/patina/install.sh | sh -s -- --no-editor
```

| Linux, macOS | Windows | Does |
|---|---|---|
| `--from <where>` | `-From <where>` | install from a release: the patina folder (`https://docs.manifold.quest/patina/`, whose `latest.txt` names the newest) or one version's folder (`…/patina/0.1.0-preview.1/`), as a URL or a local folder |
| `--archive <file>` | `-Archive <file>` | install an archive with its `SHA256SUMS` and `SHA256SUMS.sig` beside it |
| `--prefix <dir>` | `-Prefix <dir>` | install somewhere else (below) |
| `--no-link` | `-NoPath` | leave `patina` and `patina-manifold` off the `PATH` |
| `--no-editor` | `-NoEditor` | leave the editor extension out (and, with the uninstall, in) |
| `--unsigned` | `-Unsigned` | install a local build with no signature |
| `--uninstall` | `-Uninstall` | remove everything the script installed |
| `--from-source` | | build `patina` and `patina-manifold` from source (below) |

Run from inside an unpacked release folder (`./install.sh`, or `install.ps1` there), a script
installs that release; with no options anywhere else, it installs the latest.

## What gets installed, and where

| | Linux, macOS | Windows |
|---|---|---|
| The release | `~/.local/share/patina/<version>/` (`<prefix>/share/patina/<version>/`) | `%LOCALAPPDATA%\Programs\Patina\<version>\` (`<Prefix>\<version>\`) |
| `patina` and `patina-manifold` on the `PATH` | the links `~/.local/bin/patina` and `~/.local/bin/patina-manifold` (add `~/.local/bin` to your `PATH` if the script says so) | the junction `…\Patina\current`, whose `bin` (holding both) goes on your user `PATH` (new terminals see it) |
| The editor extension | added to each of VS Code (`code`), Cursor (`cursor`) and VSCodium (`codium`) found | the same, found on the `PATH` or in each editor's usual install folder |

Installing a new release replaces the links (or junction), so `patina` is always the one
installed last.

Your host links (`patina hosts link <host> <program>`, for a development build of a host) are
yours: they live in `hosts.toml` in your user config folder (`%APPDATA%\patina` on Windows,
`~/.config/patina` on Linux, `~/Library/Application Support/patina` on macOS; `PATINA_HOME`
overrides it), and installing or uninstalling leaves them alone. A link for `manifold` comes
before the `patina-manifold` installed beside `patina`.

A release folder holds:

```
patina-<version>-<target>/
  bin/patina(.exe)        the front-end: the command you type, which runs each project's
                          host program, and the formatter (`patina fmt`)
  bin/patina-manifold(.exe)  Manifold's host program: the compiler, the language server
                          (`patina lsp`) and `patina publish`, for a mod
  bin/cargo-mod(.exe)     Manifold's packer for the SDK, which `patina publish` runs
  sdk/<track>/            the host bundle of each SDK the release supports
    crates/manifold-wit/wit/        host.json, contract.json, ORDER, the WIT packages
    crates/manifold-contract/signatures.txt
    docs/engine-content/*.ron            the keys the engine ships
    SDK.toml                             the engine commit and contract it was copied from
  editors/patina.vsix     the VS Code extension (Cursor and VSCodium take it too)
  install.sh | install.ps1
  README.txt, VERSION, COMMIT, MANIFEST.sha256   (MANIFEST.sha256: every file's SHA-256,
                                                  which the install checks)
```

An SDK folder has an engine checkout's layout for the three paths the host bundle is read
from, so `patina-manifold` uses it exactly as it would use `--engine <checkout>`.

## The editor extension

The install adds `editors/patina.vsix` with `<editor> --install-extension <file> --force` to
each editor it finds, and says which. It gives the editor Patina's highlighting and runs
`patina lsp` for diagnostics, completion and the rest. With no editor found it says so, and
how to add it later:

```bash
code --install-extension ~/.local/share/patina/<version>/editors/patina.vsix
```

`--no-editor` (`-NoEditor`) leaves it out. An editor installed somewhere the script doesn't
look takes the same command with its own path.

## Uninstalling

```bash
curl -fsSL https://docs.manifold.quest/patina/install.sh | sh -s -- --uninstall
```

```powershell
& ([scriptblock]::Create((irm https://docs.manifold.quest/patina/install.ps1))) -Uninstall
```

This removes every installed version (both programs), the links (or the junction and the
`PATH` entry), and the extension from the editors the script added it to. An extension an
editor had before the script ran is left alone, and so are your host links. Give the same
`--prefix` (`-Prefix`) the install had.

## macOS: building from source

There is no macOS archive yet, so on a Mac (and on Linux arm64) `install.sh` builds `patina`
and `patina-manifold` from source. It does so by itself when the release has no archive for the machine, or with
`--from-source` anywhere:

1. It checks for git, a C linker and Rust. Missing git or a linker, it says how to get them
   (on a Mac, `xcode-select --install`). Missing Rust, it offers to install it with rustup's
   official installer (`https://sh.rustup.rs`), and runs it only on your yes (`--yes` answers
   for you, and runs it without its prompts).
2. It clones `https://github.com/Manifold-Game/patina-manifold` into `./patina-manifold`, in
   the folder you run it from (`--source-dir <dir>` for another), or fetches into the checkout
   already there.
3. It checks out the commit the release was built from, so the compiler matches the release's
   SDK (`--source-ref <ref>` for another; `--source-ref HEAD` builds the checkout as it is). It
   leaves the checkout detached, and refuses a checkout with uncommitted changes.
4. It runs `cargo build --release -p patina`, which builds both programs, and installs them
   to `~/.local/share/patina/source/`, linked as `~/.local/bin/patina` and
   `~/.local/bin/patina-manifold`.

A build from source has no SDK of its own. The SDK is the same on every platform, so the
script takes it and the editor extension from the release's Linux archive, after checking
that archive's signature, digest and manifest as an install does. The build then checks and
builds mods with no engine named, as a release does. Two things differ:
- **No packer.** `patina publish` needs Manifold's `cargo-mod` on the `PATH`, which only a
  release carries for now.
- **No release reachable** (offline, or `--from` a folder with none): the build has no SDK,
  and needs an engine checkout named with `--engine <checkout>` or `PATINA_MANIFOLD_ENGINE`.

`install.ps1` has no build from source: Windows has a release.

## How the download is trusted

The install scripts trust one key: the release key, whose public half is written into each
script and is `release-key.pub` in every release folder. Before installing anything, a script:
- checks that `SHA256SUMS` is signed by the release key, using `ssh-keygen` from OpenSSH (on
  Windows, its built-in OpenSSH client);
- checks the archive against its digest in `SHA256SUMS`, and every file in it against
  `MANIFEST.sha256`;
- refuses an archive with no signature, unless given `--unsigned` (`-Unsigned`) for a local
  build.

`latest.txt` isn't signed. A script installs the version it names only if that version's
`SHA256SUMS` is signed and its archive (and the `VERSION` inside) is that version.

**The one-line installs trust the host.** `curl … | sh` and `irm … | iex` run the script
`docs.manifold.quest` serves over HTTPS, and that script holds the key it checks against.
Someone who could change files on the host could serve a different script, and the signature
check would not catch it. The signature still protects against a damaged or swapped archive,
and makes the archive checkable on its own. Without the host, `latest.txt` could at most name
an older signed release. To trust the key rather than the host:
1. download the script and the version's `SHA256SUMS` and `SHA256SUMS.sig`;
2. check the signature with a `release-key.pub` from somewhere else, such as this repository
   (`tools/release/release-key.pub`):
   ```bash
   echo "patina-release namespaces=\"patina-release\" $(cut -d' ' -f1,2 release-key.pub)" > signers
   ssh-keygen -Y verify -f signers -I patina-release -n patina-release -s SHA256SUMS.sig < SHA256SUMS
   ```
3. check that `install.sh` (or `install.ps1`) matches its line in `SHA256SUMS`. The patina
   folder's install scripts are the newest release's own copies.

## How an installed `patina` finds what it needs

- **The host.** `patina` runs a mod's commands with Manifold's program: a link for
  `manifold` if you made one, else the `patina-manifold` beside it, else one on the `PATH`.
  `patina which <mod> --json` says which, and how it was found.
- **The host bundle.** `check`, `build`, `watch`, `publish` and `lsp` use `--engine`, then
  `PATINA_MANIFOLD_ENGINE`, then (`lsp` only) an `engine/` checkout above the mod. With none
  of those, they use the install's `sdk/<track>/`, where the track is the mod's own
  `[package] sdk` in `mod.toml`. An install that carries one SDK serves a mod that names none.
  A mod naming an SDK the install doesn't carry is told so, with the tracks it has.
- **The packer.** `publish` runs `--cargo-mod <path>` when given, then the install's
  `bin/cargo-mod`, then `cargo-mod` on the `PATH`. The packer must pack for the SDK of the host
  bundle, as before.
- **`patina --version`** prints the front-end's version and the commit it was built from, then
  each host it finds: Manifold's line is `patina-manifold`'s version, each SDK with its
  contract and engine commit, and the packer.

A `patina-manifold` built with plain `cargo build` sits outside an install's `bin/`. It has
none of this and needs `--engine`.

## Building an archive

For whoever builds a release ([tools/release](../tools/release/README.md) has the whole
process). On Linux (and macOS, once there is a Mac):

```bash
tools/release/build.sh [--engine <checkout>] [--out <dir>] [--version <v>] [--vsix <file>]
```

On Windows:

```powershell
powershell -ExecutionPolicy Bypass -File tools\release\build.ps1 [-Engine <checkout>] [-Out <dir>] [-Version <v>] [-Vsix <file>]
```

Each script:
- builds `patina` and `patina-manifold` with the `dist` profile (`release` with thin LTO and no
  symbols), in one `cargo build`, so both carry the release's version and commit;
- builds `cargo-mod` with the engine's `release` profile, in the engine's own target folder;
- copies the SDK, the editor extension (`--vsix`, the `.vsix` patina-lang's
  `editors/vscode/build.sh` makes; without one it warns, and the archive has no `editors/`) and
  writes the manifest;
- checks that the front-end finds `patina-manifold` beside it, and that the packer packs for
  the bundle's SDK;
- packs `patina-<version>-<target>.tar.gz` (or `.zip`) with its digest in `SHA256SUMS`.

The engine is the `engine` link unless named, and its commit is the one the archive's SDK
names. Without `--version`, the version is `0.0.0-local.<commit>`.
