//! `patina check` on a folder that isn't a Manifold mod: the error says what the folder
//! is and how to go on, not only that `mod.toml` is missing.

use std::path::PathBuf;
use std::process::Command;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("patina-nomod-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::write(dir.join("scripts/garden.pta"), "actor Garden {\n}\n").unwrap();
    dir
}

fn check(dir: &PathBuf) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_patina"))
        .arg("check")
        .arg(dir)
        .output()
        .unwrap();
    assert!(!out.status.success());
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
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
    let _ = std::fs::remove_dir_all(&dir);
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
