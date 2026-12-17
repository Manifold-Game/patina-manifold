# tools/release: the creator toolchain's archives

These scripts build and install Patina's creator toolchain: one archive per platform that
holds `patina` (the core's front-end, the command a creator types) and `patina-manifold`
(Manifold's host program, which the front-end finds beside itself and runs for a mod), the
engine's packer (`cargo-mod`), the host bundle of each SDK it supports and the VS Code
extension. [docs/install.md](../../docs/install.md) says what a creator gets and
how to install it:

```powershell
irm https://docs.manifold.quest/patina/install.ps1 | iex          # Windows
```

```bash
curl -fsSL https://docs.manifold.quest/patina/install.sh | sh    # Linux; macOS builds from source
```

This page is for whoever builds a release.

| Script | Runs on | Does |
|---|---|---|
| `build.sh` | Linux (macOS once there is a Mac) | builds `patina` and `patina-manifold` (`--profile dist`, one `cargo build`, both with the release's version and commit) and `cargo-mod` (`--release`, in the engine's own target folder), copies `sdk/<track>/` and the extension (`--vsix`), and packs `patina-<version>-<target>.tar.gz` with `SHA256SUMS` |
| `build.ps1` | Windows | the same (`-Vsix`), as a `.zip` |
| `install.sh` | Linux, macOS | installs the latest release (no arguments), one from `--from` (the patina folder or a version's) or `--archive`, after checking the signature, `SHA256SUMS` and `MANIFEST.sha256`; to `<prefix>/share/patina/<version>/`, linked as `<prefix>/bin/patina` and `<prefix>/bin/patina-manifold`; `--uninstall` removes both and leaves the user's host links (`hosts.toml`); adds the extension to VS Code, Cursor or VSCodium; builds from source where there is no archive (macOS, Linux arm64) |
| `install.ps1` | Windows | the same from a release, to `<Prefix>\<version>`, with `<Prefix>\current` pointing at it and its `bin` (both programs) on the user's `PATH`; works piped into `iex` |
| `README.txt` | | the archive's README; `@VERSION@`, `@TARGET@`, `@TRACK@`, `@ENGINE@` and `@COMMIT@` are filled in by the build |
| `stage-site.sh` | Linux | lays out `patina/<version>/` as `docs.manifold.quest` would serve it (archives, install scripts, `release-key.pub`, `index.html`), writes `SHA256SUMS` over them and signs it; puts the release's install scripts, key and `latest.txt` in `patina/` |
| `sign.sh`, `verify.sh` | Linux | sign a folder's `SHA256SUMS` with the release key; check the signature and every digest (`verify.sh <site>/patina` also checks that the patina folder's files are the latest release's) |
| `publish.sh` | Linux | uploads a staged release and the patina folder's files to the docs host: a dry run by default, and `--apply` needs `PATINA_PUBLISH_APPROVED=<version>` |
| `release-key.pub` | | the release key's public half, also written into `install.sh` and `install.ps1` |
| `hosting/` | | the host's layout and the Caddy route the docs site needs |
| `test-release.sh` | Linux, Git Bash on Windows | the pipeline end to end on a stand-in release (below) |
| `smoke.sh` | Linux, Git Bash on Windows | a real archive installed into a scratch prefix and used: `patina build` of a real mod through `patina-manifold` with no engine checkout, `patina new` and a build of the mod it makes, `patina which --json`, and with `--toy <patina-toy>` a toy project run through a host link (below) |

**Releasing is the owner's call.** The owner decided where releases live
(`docs.manifold.quest/patina/<version>/`, Q2), how they are signed (Q3) and the name, Patina
(Q8, settled), and approved a first preview, `0.1.0-preview.1`, for Windows and
Linux. Nothing has been uploaded yet: `publish.sh --apply` needs the owner's
`PATINA_PUBLISH_APPROVED=<version>` for each release.
- **Signing.** `SHA256SUMS` is signed with `ssh-keygen -Y sign` (namespace `patina-release`) by
  an ed25519 key kept off every repository, at `~/.config/patina-release/release_ed25519` on the
  release machine (`PATINA_RELEASE_KEY`). Its public half is `release-key.pub`, and the same line
  is in `install.sh` (`RELEASE_KEY`) and `install.ps1` (`$ReleaseKey`), which verify the
  signature before installing anything. `test-release.sh` checks that the three agree.
- **A new key** (lost or rotated): generate it with
  `ssh-keygen -t ed25519 -C patina-release -f ~/.config/patina-release/release_ed25519`, then
  replace `release-key.pub` and the line in both install scripts. Releases signed with the old
  key no longer install with the new scripts.
- **The one-line installs** run the patina folder's `install.sh` and `install.ps1`, which
  `stage-site.sh` copies from the release it stages and `publish.sh` replaces with each release.
  They trust the HTTPS host for the script itself; [docs/install.md](../../docs/install.md#how-the-download-is-trusted)
  says so, and how to check a script against the key instead.
- `patina publish` still needs Node and Chromium for the parity gate (Q1).

## Releasing one: 0.1.0-preview.1

Build both archives from one commit of patina-manifold that is pushed to `main`: `COMMIT` in
the archive names it, and a Mac's build from source checks it out. Use one `.vsix` for both.

1. **The extension**, once, from patina-lang (`editors/vscode`, the extension
   `manifoldgames.patina`); its build prints the `.vsix` path:
   ```bash
   vsix=$(<patina-lang>/editors/vscode/build.sh "$PWD/target/vsix" | tail -n 1)
   ```
   Copy the same file to the desktop for the Windows build.
2. **The Linux archive**, on the laptop:
   ```bash
   tools/release/build.sh --version 0.1.0-preview.1 --vsix "$vsix"
   ```
   It writes `target/release-archives/patina-0.1.0-preview.1-x86_64-unknown-linux-gnu.tar.gz`
   and `SHA256SUMS`.
3. **The Windows archive**, on the desktop (from the committed HEAD):
   ```bash
   patina-desktop-run <worktree> <slot> "powershell -NoProfile -ExecutionPolicy Bypass -File tools\release\build.ps1 -Version 0.1.0-preview.1 -Vsix <path>\patina.vsix -Out <dir>"
   ```
   Bring `<dir>\patina-0.1.0-preview.1-x86_64-pc-windows-msvc.zip` and the `SHA256SUMS`
   beside it to the laptop, together in one folder (`<win>` below): `stage-site.sh` checks the
   archive against it.
4. **Stage and sign**, on the laptop:
   ```bash
   tools/release/stage-site.sh --version 0.1.0-preview.1 \
     target/release-archives/patina-0.1.0-preview.1-x86_64-unknown-linux-gnu.tar.gz \
     <win>/patina-0.1.0-preview.1-x86_64-pc-windows-msvc.zip
   tools/release/verify.sh target/release-site/patina
   ```
   That writes `target/release-site/patina/0.1.0-preview.1/` and the patina folder's
   `install.sh`, `install.ps1`, `release-key.pub` and `latest.txt`.
5. **Check it** (below): on Linux,
   `sh target/release-site/patina/install.sh --from target/release-site/patina --prefix <scratch>`;
   on Windows, `install.ps1 -From <copy of target\release-site\patina> -Prefix <scratch> -NoPath`.
6. **The host**, once, before the first upload: the docs site's Caddy file needs the route in
   `hosting/manifold-docs.patina.caddy` ([hosting](hosting/README.md)).
7. **Publish**:
   ```bash
   tools/release/publish.sh --version 0.1.0-preview.1        # the plan; nothing is sent
   PATINA_PUBLISH_APPROVED=0.1.0-preview.1 tools/release/publish.sh --version 0.1.0-preview.1 --apply
   ```
   Then run each one-line install on a clean machine.

## Building one

- **The engine** is the `engine` link (or `--engine` / `-Engine`). Its commit is the one the
  archive's `sdk/<track>/SDK.toml` and `cargo-mod --version` name.
- **The version** is `--version` / `-Version` (or `PATINA_RELEASE_VERSION`). With none, it is
  `0.0.0-local.<commit>`. A version starts with a digit and holds only letters, digits, `.`,
  `+` and `-`; `patina --version`, `VERSION`, the archive's and the folder's names carry it as
  given, and nothing sorts versions: `latest.txt` is the one staged last.
- **The extension** is `--vsix` / `-Vsix`: the `.vsix` patina-lang's `editors/vscode/build.sh`
  (or `build.ps1`) makes, copied to `editors/patina.vsix`. Without one the build warns, and the
  archive has no extension.
- **On the desktop**, a Windows archive builds from the committed HEAD:

  ```bash
  patina-desktop-run <worktree> <slot> "powershell -NoProfile -ExecutionPolicy Bypass -File tools\release\build.ps1 -Out <dir>"
  ```

  Set `PATINA_BUILD_COMMIT` and `PATINA_ENGINE_COMMIT` when git can't be asked there. The engine
  builds in `<CARGO_TARGET_DIR>-engine`, one target folder per tree.
- **Each build checks what it packed:** `patina-manifold --describe` answers, `patina --version`
  finds `patina-manifold` beside it (with a scratch `PATINA_HOME`, so the builder's own host
  links don't stand in) and lists the SDK, and the packer must pack for the bundle's SDK, or
  the build fails.

## What to check before handing one out

- **The smoke test.** `tools/release/smoke.sh <archive> --toy <patina-toy>` (Git Bash on
  Windows, with the `.zip`): it installs the archive with its own installer into
  `target/release-smoke`, then, with no engine named and a scratch `PATINA_HOME`, builds
  `tests/mods/patina-counter` with the installed `patina` (by its folder, and from inside
  it), checks `patina which <mod> --json` names `manifold` found as `sibling`, makes a mod
  with `patina --host manifold new` and builds it for the installed SDK, links the
  toy (`patina hosts link toy <path>`) and runs a toy project with `patina run`, and
  uninstalls. Build the toy from patina-lang (`cargo build -p patina-toy --bin patina-toy`)
  at the core commit the release pins.
- **Install round trip.** Install it into a scratch prefix, with `-NoPath` on Windows. Then:
  - check a mod with no engine named (`patina check <mod>`, with `PATINA_MANIFOLD_ENGINE` unset),
    and `patina check` inside the mod's folder;
  - run `patina fmt --check`;
  - run a real `patina publish` of a test mod, which goes through the installed packer, its
    in-process transpile and the parity gate;
  - open a mod in VS Code: the extension is installed (`code --list-extensions` lists
    `manifoldgames.patina`) and shows `patina lsp`'s diagnostics;
  - uninstall, and check the extension went with it.
- **The tests:**
  - `tools/release/test-release.sh`: staging, signing, the patina folder, installing (from a
    version folder, the patina folder, no arguments, piped into `sh`, an archive, an unpacked
    release), both programs installed and linked, the editor extension and `--no-editor`,
    uninstalling (both programs go, the host links stay), tampering (an archive
    changed after signing, a `SHA256SUMS` changed or signed by another key, no signature, a
    `latest.txt` naming a forged or misnamed release), a build from source with stand-in git
    and cargo, and `publish.sh`'s plan. On Windows (Git Bash) it also runs `install.ps1`: from
    a file and from its text (as `irm | iex`), `-NoEditor`, `-Uninstall`, and the tampered
    `latest.txt`. With no release key on the machine it runs a copy of the scripts that
    trusts a throwaway key. Editors are a stand-in (`PATINA_EDITOR_CMD`).
  - `cargo test -p patina --test install_cli --test no_mod_toml_cli` and the library's unit
    tests: an install's `patina` building a mod through the `patina-manifold` beside it, and
    `patina-manifold --describe`.
  - On the engine: `manifold-jco-glue`'s golden test and cargo-mod's suite with
    `MANIFOLD_RUN_JCO_TESTS=1`.
