//! `patina-manifold check` on a folder that isn't a Manifold mod: the error says what the
//! folder is and how to go on, not only that `mod.toml` is missing. Through the front-end
//! another host's project never reaches Manifold's program; run on its own, or with
//! `--host manifold`, it does. With no folder named, the mod is the one around the current
//! folder.

use std::path::PathBuf;
use std::process::Command;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("patina-nomod-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::write(dir.join("scripts/garden.pta"), "actor Garden {\n}\n").unwrap();
    dir
}

/// Manifold's program, run on its own: with no engine named, so that a command that
/// found its mod stops at the engine, and none of the front-end's variables.
fn manifold() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_patina-manifold"));
    c.env_remove("PATINA_MANIFOLD_ENGINE")
        .env_remove("PATINA_PROGRAM")
        .env_remove("PATINA_DISPATCH");
    c
}

/// What a command that fails says, stdout then stderr.
fn failed(c: &mut Command) -> String {
    let out = c.output().unwrap();
    assert!(!out.status.success());
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn check(dir: &PathBuf) -> String {
    failed(manifold().arg("check").arg(dir))
}

#[test]
fn a_toy_project_is_named_as_one() {
    let dir = folder("toy");
    std::fs::write(
        dir.join("patina.toml"),
        "[package]\nname = \"garden\"\nhost = \"toy\"\n",
    )
    .unwrap();
    let said = check(&dir);
    assert!(said.contains("mod.toml: no such file"), "{said}");
    assert!(said.contains("the toy host's project"), "{said}");
    assert!(said.contains("built from patina-lang"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_host_s_project_names_that_host() {
    let dir = folder("bevy");
    std::fs::write(
        dir.join("patina.toml"),
        "[package]\nname = \"g\"\nhost = 'bevy'\n",
    )
    .unwrap();
    let said = check(&dir);
    assert!(said.contains("a project for the `bevy` host"), "{said}");
    assert!(
        said.contains("`patina check` runs it with that host's own program, `patina-bevy`"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_that_names_no_host_is_told_to_name_one() {
    let dir = folder("nohost");
    std::fs::write(dir.join("patina.toml"), "[package]\nname = \"g\"\n").unwrap();
    let said = check(&dir);
    assert!(said.contains("a project that names no host"), "{said}");
    assert!(
        said.contains("name its host in its `patina.toml`"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn with_no_folder_outside_a_mod_it_says_where_it_looked() {
    let dir = folder("nofolder");
    let said = failed(manifold().arg("check").current_dir(dir.join("scripts")));
    assert!(said.contains("no mod here: neither "), "{said}");
    assert!(
        said.contains("nor a folder above it has a `mod.toml`"),
        "{said}"
    );
    // Run on its own, it names itself; through the front-end, the command typed.
    assert!(
        said.contains("run `patina-manifold check` inside a mod's folder"),
        "{said}"
    );
    let said = failed(
        manifold()
            .env("PATINA_PROGRAM", "patina")
            .arg("build")
            .current_dir(dir.join("scripts")),
    );
    assert!(
        said.contains("run `patina build` inside a mod's folder, or name the folder: `patina build <mod folder>`"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn with_no_folder_inside_a_mod_it_is_that_mod() {
    // A mod, and the current folder two below it: the command finds the mod and goes on
    // to ask for its engine.
    let dir = folder("inside");
    std::fs::write(dir.join("mod.toml"), "[package]\nid = \"inside\"\n").unwrap();
    std::fs::create_dir_all(dir.join("scripts/deeper")).unwrap();
    let said = failed(
        manifold()
            .arg("check")
            .current_dir(dir.join("scripts/deeper")),
    );
    assert!(
        said.contains("name the engine checkout with --engine or PATINA_MANIFOLD_ENGINE"),
        "{said}"
    );
    // Named, a folder or a file inside it is that mod too.
    let said = check(&dir.join("scripts"));
    assert!(said.contains("PATINA_MANIFOLD_ENGINE"), "{said}");
    let said = check(&dir.join("scripts/garden.pta"));
    assert!(said.contains("PATINA_MANIFOLD_ENGINE"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn inside_a_toy_project_with_no_folder_it_names_the_project() {
    let dir = folder("toyinside");
    std::fs::write(
        dir.join("patina.toml"),
        "[package]\nname = \"garden\"\nhost = \"toy\"\n",
    )
    .unwrap();
    let said = failed(manifold().arg("check").current_dir(dir.join("scripts")));
    assert!(said.contains("the toy host's project"), "{said}");
    assert!(said.contains("`patina-toy`"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_usage_names_the_program() {
    let said = failed(manifold().arg("bogus"));
    assert!(
        said.starts_with("usage: patina-manifold build|check|watch|publish [<mod folder>]"),
        "{said}"
    );
    assert!(said.contains("\n       patina-manifold lsp "), "{said}");
    let said = failed(manifold().env("PATINA_PROGRAM", "patina").arg("bogus"));
    assert!(
        said.starts_with("usage: patina build|check|watch|publish [<mod folder>]"),
        "{said}"
    );
    assert!(
        said.contains("\n       patina fmt [--check] [paths]"),
        "{said}"
    );
}

#[test]
fn describe_owns_mod_toml() {
    let out = manifold().arg("--describe").output().unwrap();
    assert!(out.status.success());
    let said: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    assert_eq!(said["patina-host"], patina_cli::HOST_PROTOCOL, "{said:#}");
    assert_eq!(said["id"], "manifold", "{said:#}");
    assert_eq!(
        said["manifests"],
        serde_json::json!(["mod.toml"]),
        "{said:#}"
    );
    assert!(
        said["usage"].as_array().is_some_and(|u| u.iter().any(|l| l
            .as_str()
            .is_some_and(|l| l.starts_with("build|check|watch|publish [<mod folder>]")))),
        "{said:#}"
    );
    assert!(
        said["version"]
            .as_str()
            .is_some_and(|v| v.starts_with("patina-manifold ")),
        "{said:#}"
    );
}

#[test]
fn a_bare_folder_says_what_a_mod_is() {
    let dir = folder("bare");
    let said = check(&dir);
    assert!(said.contains("mod.toml: no such file"), "{said}");
    assert!(
        said.contains("a Manifold mod is a folder with a `mod.toml`"),
        "{said}"
    );
    assert!(!said.contains("patina.toml"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}
