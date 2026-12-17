//! An installed `patina` (the creator toolchain, FL T02): the front-end `patina` and
//! Manifold's host program `patina-manifold` side by side in an install's `bin/`, the
//! SDK's host bundle in `sdk/<track>/` and the packer beside them. `patina-manifold` checks
//! a mod with no engine named, says what it carries, and publishes with the packer it was
//! installed with; the front-end finds it beside itself and runs it for a mod.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The engine checkout the tests read the host bundle from.
fn engine() -> Option<PathBuf> {
    let e = std::env::var_os("PATINA_MANIFOLD_ENGINE")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("engine"));
    if e.join("crates/manifold-wit/wit/host.json").is_file() {
        return Some(e);
    }
    assert!(
        std::env::var_os("PATINA_SKIP_ENGINE_TESTS").is_some_and(|v| v == "1"),
        "no engine checkout at {}: set PATINA_MANIFOLD_ENGINE or link engine/",
        e.display()
    );
    None
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

/// A program's file name on this system (`patina-manifold.exe` on Windows).
fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// A fresh install under the target folder (never the system's temporary folder): the
/// test's `patina` and `patina-manifold` in `bin/`, and SDK 0.2's bundle copied from the
/// engine checkout.
fn install(name: &str, engine: &Path) -> PathBuf {
    let at = root().join("target/install-cli").join(name);
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(at.join("bin")).unwrap();
    std::fs::copy(
        env!("CARGO_BIN_EXE_patina-manifold"),
        at.join("bin").join(exe("patina-manifold")),
    )
    .unwrap();
    std::fs::copy(
        env!("CARGO_BIN_EXE_patina"),
        at.join("bin").join(exe("patina")),
    )
    .unwrap();
    let sdk = at.join("sdk/0.2");
    copy_dir(
        &engine.join("crates/manifold-wit/wit"),
        &sdk.join("crates/manifold-wit/wit"),
    );
    std::fs::create_dir_all(sdk.join("crates/manifold-contract")).unwrap();
    std::fs::copy(
        engine.join("crates/manifold-contract/signatures.txt"),
        sdk.join("crates/manifold-contract/signatures.txt"),
    )
    .unwrap();
    copy_dir(
        &engine.join("docs/engine-content"),
        &sdk.join("docs/engine-content"),
    );
    std::fs::write(
        sdk.join("SDK.toml"),
        "track = \"0.2\"\ncontract = \"0.2.0\"\nengine = \"test\"\n",
    )
    .unwrap();
    at
}

/// The installed `patina-manifold`, run on its own, with no engine named anywhere.
fn installed(at: &Path) -> Command {
    let mut c = Command::new(at.join("bin").join(exe("patina-manifold")));
    c.env_remove("PATINA_MANIFOLD_ENGINE");
    c
}

/// The installed front-end, `patina`, as a person runs it: no engine named, and its own
/// settings (host links, the describe cache) in a folder of the install's, not the user's.
fn front(at: &Path) -> Command {
    let mut c = Command::new(at.join("bin").join(exe("patina")));
    c.env_remove("PATINA_MANIFOLD_ENGINE")
        .env_remove("PATINA_PROGRAM")
        .env_remove("PATINA_DISPATCH")
        .env("PATINA_HOME", at.join("home"));
    c
}

/// A copy of test mod `name` beside the install, with its `mod.toml` as `edit` makes it.
fn a_mod(at: &Path, name: &str, edit: impl Fn(String) -> String) -> PathBuf {
    let dir = at.join("mods").join(name);
    copy_dir(&root().join("tests/mods").join(name), &dir);
    let toml = std::fs::read_to_string(dir.join("mod.toml")).unwrap();
    std::fs::write(dir.join("mod.toml"), edit(toml)).unwrap();
    dir
}

#[test]
fn an_installed_patina_checks_a_mod_with_its_own_sdk() {
    let Some(engine) = engine() else { return };
    let at = install("check", &engine);
    let m = a_mod(&at, "patina-counter", |t| t);
    let out = installed(&at).arg("check").arg(&m).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    // The host bundle is the install's SDK the mod names (`sdk = "0.2"`).
    let sep = std::path::MAIN_SEPARATOR;
    assert!(
        err.contains("host bundle from ") && err.contains(&format!("{sep}sdk{sep}0.2 (contract ")),
        "{err}"
    );
}

#[test]
fn a_mod_for_an_sdk_the_install_lacks_is_told_which_it_has() {
    let Some(engine) = engine() else { return };
    let at = install("lacks", &engine);
    let m = a_mod(&at, "patina-counter", |t| {
        t.replace("sdk = \"0.2\"", "sdk = \"0.9\"")
    });
    let out = installed(&at).arg("check").arg(&m).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("this patina carries no SDK 0.9 (it has: 0.2)"),
        "{err}"
    );
}

#[test]
fn a_patina_outside_an_install_still_needs_an_engine() {
    let out = Command::new(env!("CARGO_BIN_EXE_patina-manifold"))
        .env_remove("PATINA_MANIFOLD_ENGINE")
        .arg("check")
        .arg(root().join("tests/mods/patina-counter"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("name the engine checkout with --engine or PATINA_MANIFOLD_ENGINE"),
        "{err}"
    );
}

#[test]
fn version_names_the_sdk_and_the_packer() {
    let Some(engine) = engine() else { return };
    let at = install("version", &engine);
    let out = installed(&at).arg("--version").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    assert!(said.starts_with("patina-manifold "), "{said}");
    assert!(
        said.contains("SDK 0.2, contract 0.2.0, engine test\n"),
        "{said}"
    );
    assert!(said.contains("no packer"), "{said}");
    // Outside an install it says so.
    let out = Command::new(env!("CARGO_BIN_EXE_patina-manifold"))
        .arg("--version")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("not installed with an SDK"), "{said}");
}

/// `publish` runs the packer installed beside it, before any on the `PATH`. The packer
/// here stands in for cargo-mod (a shell script, so on Unix): it names SDK 0.2 and writes
/// the archive it was asked for, saying what it was given.
#[cfg(unix)]
#[test]
fn publish_runs_the_installed_packer() {
    use std::os::unix::fs::PermissionsExt;
    let Some(engine) = engine() else { return };
    let at = install("publish", &engine);
    let packer = at.join("bin/cargo-mod");
    std::fs::write(
        &packer,
        "#!/bin/sh\n\
         # A stand-in for the engine's packer.\n\
         [ \"$1\" = mod ] || exit 9\n\
         if [ \"$2\" = --version ]; then echo 'cargo-mod 0.2.0 (SDK 0.2, engine stand-in)'; exit 0; fi\n\
         [ \"$2\" = publish ] || exit 8\n\
         manifest=\"$4\"\n\
         printf 'packed by the installed packer\\n' > \"${manifest%/*}/patina-counter.mod\"\n\
         echo 'cargo-mod: packed by the installed packer'\n",
    )
    .unwrap();
    std::fs::set_permissions(&packer, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = installed(&at).arg("--version").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let shown = packer.canonicalize().unwrap();
    assert!(
        said.contains(&format!("packer {}\n", shown.display())),
        "{said}"
    );

    let m = a_mod(&at, "patina-counter", |t| t);
    let out = installed(&at)
        // A `cargo-mod` on the PATH that would fail: the installed one is run first.
        .env("PATH", at.join("no-such-folder"))
        .arg("publish")
        .arg(&m)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{err}\n{stdout}");
    assert!(
        err.contains("cargo-mod: packed by the installed packer"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(m.join("patina-counter.mod")).unwrap(),
        "packed by the installed packer\n"
    );
}

#[test]
fn the_front_end_builds_a_mod_through_patina_manifold_beside_it() {
    let Some(engine) = engine() else { return };
    let at = install("front", &engine);
    let m = a_mod(&at, "patina-counter", |t| t);

    // Which host, and how it was found: Manifold's, beside the front-end.
    let out = front(&at)
        .arg("which")
        .arg(&m)
        .arg("--json")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    let which: serde_json::Value = serde_json::from_str(said.trim()).unwrap();
    assert_eq!(which["host"], "manifold", "{which:#}");
    assert_eq!(which["found"], "sibling", "{which:#}");
    assert!(
        which["manifest"]
            .as_str()
            .is_some_and(|p| p.ends_with("mod.toml")),
        "{which:#}"
    );

    // `patina build <mod>`: patina-manifold builds it with the installed SDK.
    let out = front(&at).arg("build").arg(&m).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{err}\n{stdout}");
    let sep = std::path::MAIN_SEPARATOR;
    assert!(
        err.contains(&format!("{sep}sdk{sep}0.2 (contract ")),
        "{err}"
    );
    assert!(stdout.contains("patina: built "), "{stdout}");
    assert!(m.join("patina_counter.component.wasm").is_file());

    // `patina check` inside the mod, with no folder: the mod around the current folder.
    let out = front(&at)
        .arg("check")
        .current_dir(m.join("scripts"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");

    // `patina --version`: the front-end's, then Manifold's line.
    let out = front(&at).arg("--version").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    assert!(said.starts_with("patina "), "{said}");
    assert!(said.contains("manifold (sibling, "), "{said}");
    assert!(said.contains("patina-manifold "), "{said}");
    assert!(said.contains("SDK 0.2, contract 0.2.0"), "{said}");

    // Through the front-end, patina-manifold's usage names `patina`.
    let out = front(&at).arg("bogus").arg(&m).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.starts_with("usage: patina build|check|watch|publish [<mod folder>]"),
        "{err}"
    );
}

/// `patina new` through the installed front-end, with no engine anywhere: the host is named
/// (`--host manifold`, as there is no project yet), the new mod names the installed SDK, and
/// `patina build` builds it with that SDK.
#[test]
fn the_front_end_makes_a_new_mod_that_builds_with_the_installed_sdk() {
    let Some(engine) = engine() else { return };
    let at = install("new", &engine);
    std::fs::create_dir_all(at.join("mods")).unwrap();
    let out = front(&at)
        .current_dir(at.join("mods"))
        .args(["--host", "manifold", "new", "lamp-post"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{err}\n{stdout}");
    assert!(
        stdout.starts_with("patina: made mod `lamp-post` for SDK 0.2 in lamp-post\n"),
        "{stdout}"
    );
    assert!(
        stdout.contains("\nnext: patina build lamp-post\n"),
        "{stdout}"
    );
    let m = at.join("mods/lamp-post");
    let manifest = std::fs::read_to_string(m.join("mod.toml")).unwrap();
    assert!(manifest.contains("sdk = \"0.2\"\n"), "{manifest}");

    let out = front(&at)
        .current_dir(at.join("mods"))
        .args(["build", "lamp-post"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{err}\n{stdout}");
    let sep = std::path::MAIN_SEPARATOR;
    assert!(
        err.contains(&format!("{sep}sdk{sep}0.2 (contract ")),
        "{err}"
    );
    assert!(m.join("lamp_post.component.wasm").is_file());
}
