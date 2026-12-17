//! `patina-manifold new <path>`: a new mod, made from the first tutorial's click counter,
//! that builds at once. Each test that makes one builds it too, so the template can't rot.
//! The installed program, run through the front-end, is `install_cli.rs`'s.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

/// A fresh, missing folder for test `name` under the target folder.
fn scratch(name: &str) -> PathBuf {
    let at = root().join("target/new-cli").join(name);
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(&at).unwrap();
    at
}

/// Manifold's program, run on its own, with none of the front-end's variables and the
/// engine named only when given.
fn manifold(engine: Option<&Path>) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_patina-manifold"));
    c.env_remove("PATINA_MANIFOLD_ENGINE")
        .env_remove("PATINA_PROGRAM")
        .env_remove("PATINA_DISPATCH");
    if let Some(e) = engine {
        c.env("PATINA_MANIFOLD_ENGINE", e);
    }
    c
}

fn said(out: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn new_makes_a_mod_that_builds() {
    let Some(engine) = engine() else { return };
    let at = scratch("builds");
    let out = manifold(Some(&engine))
        .current_dir(&at)
        .env("PATINA_PROGRAM", "patina")
        .args(["new", "my-mod"])
        .output()
        .unwrap();
    let (stdout, stderr) = said(&out);
    assert!(out.status.success(), "{stderr}");
    let track = patina::new_cmd::track_of_bundle(&engine).unwrap();
    let readme = Path::new("my-mod").join("README.md");
    let expected = format!(
        "patina: made mod `my-mod` for SDK {track} in my-mod\n\
         \x20 mod.toml                          the manifest: id, name, version and SDK\n\
         \x20 scripts/my-mod.pta                the Counter component: the mod's code\n\
         \x20 data/archetypes/post.ron          the post: an entity type that carries Counter\n\
         \x20 data/declarations/actions.ron     the key that uses the post, E\n\
         \x20 data/declarations/hud_layers.ron  the HUD layer that shows the count\n\
         \x20 assets/ui/hud/counter.ui.ron      what the HUD layer draws\n\
         \x20 README.md                         what each file is, and how to build and try the mod\n\
         \x20 .gitignore                        the files `patina build` writes\n\
         next: patina build my-mod\n\
         then try it in game: {} says how\n",
        readme.display()
    );
    assert_eq!(stdout, expected);

    let m = at.join("my-mod");
    let manifest = std::fs::read_to_string(m.join("mod.toml")).unwrap();
    assert!(manifest.contains("id = \"my-mod\"\n"), "{manifest}");
    assert!(
        manifest.contains(&format!("sdk = \"{track}\"\n")),
        "{manifest}"
    );
    for file in [
        "scripts/my-mod.pta",
        "data/archetypes/post.ron",
        "data/declarations/actions.ron",
        "data/declarations/hud_layers.ron",
        "assets/ui/hud/counter.ui.ron",
        "README.md",
        ".gitignore",
    ] {
        assert!(m.join(file).is_file(), "no {file}");
    }

    // The made mod builds, and its HUD binds to the component's synced var.
    let out = manifold(Some(&engine))
        .arg("build")
        .arg(&m)
        .output()
        .unwrap();
    let (stdout, stderr) = said(&out);
    assert!(out.status.success(), "{stderr}\n{stdout}");
    assert!(stdout.contains("built my-mod"), "{stdout}");
    assert!(!stderr.contains("warning"), "{stderr}");
    assert!(m.join("my_mod.component.wasm").is_file());
    assert!(m.join("contract.toml").is_file());
}

#[test]
fn an_engine_named_on_the_command_line_is_named_in_the_next_command() {
    let Some(engine) = engine() else { return };
    let at = scratch("engine-named");
    let m = at.join("lamp");
    let out = manifold(None)
        .arg("new")
        .arg(&m)
        .arg("--engine")
        .arg(&engine)
        .output()
        .unwrap();
    let (stdout, stderr) = said(&out);
    assert!(out.status.success(), "{stderr}");
    let next = format!(
        "next: patina-manifold build {} --engine {}\n",
        m.display(),
        engine.display()
    );
    assert!(stdout.contains(&next), "{stdout}");
}

#[test]
fn a_folder_with_files_in_it_is_refused() {
    let Some(engine) = engine() else { return };
    let at = scratch("not-empty");
    let m = at.join("garden");
    std::fs::create_dir_all(&m).unwrap();
    std::fs::write(m.join("notes.txt"), "mine").unwrap();
    let out = manifold(Some(&engine)).arg("new").arg(&m).output().unwrap();
    let (_, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(
        stderr.contains("already exists and is not empty: name a new folder for the mod"),
        "{stderr}"
    );
    assert!(!m.join("mod.toml").exists());
    assert_eq!(
        std::fs::read_to_string(m.join("notes.txt")).unwrap(),
        "mine"
    );

    // An empty folder is taken: `patina new .` inside it.
    let empty = at.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let out = manifold(Some(&engine))
        .current_dir(&empty)
        .args(["new", "."])
        .output()
        .unwrap();
    let (stdout, stderr) = said(&out);
    assert!(out.status.success(), "{stderr}");
    assert!(
        stdout.starts_with("patina: made mod `empty` for SDK "),
        "{stdout}"
    );
    assert!(empty.join("scripts/empty.pta").is_file());
}

#[test]
fn a_bad_id_is_refused_with_the_rule() {
    let Some(engine) = engine() else { return };
    let at = scratch("bad-id");
    let m = at.join("My_Mod");
    let out = manifold(Some(&engine)).arg("new").arg(&m).output().unwrap();
    let (_, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(
        stderr
            .contains("`My_Mod` can't be a mod's id: it must start with a lowercase ASCII letter"),
        "{stderr}"
    );
    assert!(stderr.contains(patina::new_cmd::ID_RULE), "{stderr}");
    assert!(stderr.contains("`--id my-mod`"), "{stderr}");
    assert!(!m.exists(), "a refused mod left its folder");

    // A reserved namespace.
    let out = manifold(Some(&engine))
        .arg("new")
        .arg(at.join("manifold"))
        .output()
        .unwrap();
    let (_, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("keeps for itself"), "{stderr}");

    // `--id` names the id the folder can't.
    let out = manifold(Some(&engine))
        .arg("new")
        .arg(&m)
        .args(["--id", "my-mod"])
        .output()
        .unwrap();
    let (_, stderr) = said(&out);
    assert!(out.status.success(), "{stderr}");
    let manifest = std::fs::read_to_string(m.join("mod.toml")).unwrap();
    assert!(manifest.contains("id = \"my-mod\"\n"), "{manifest}");
    assert!(m.join("scripts/my-mod.pta").is_file());
    let readme = std::fs::read_to_string(m.join("README.md")).unwrap();
    assert!(readme.contains("patina build My_Mod\n"), "{readme}");
}

#[test]
fn with_no_engine_and_no_install_it_asks_for_an_engine() {
    let at = scratch("no-engine");
    let m = at.join("lamp");
    let out = manifold(None).arg("new").arg(&m).output().unwrap();
    let (_, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(
        stderr.contains("name the engine checkout with --engine or PATINA_MANIFOLD_ENGINE"),
        "{stderr}"
    );
    assert!(!m.exists());
}

#[test]
fn describe_lists_new() {
    let out = manifold(None).arg("--describe").output().unwrap();
    let (stdout, stderr) = said(&out);
    assert!(out.status.success(), "{stderr}");
    let d: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    let usage: Vec<&str> = d["usage"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|u| u.as_str())
        .collect();
    assert!(
        usage.iter().any(|u| u.starts_with("new <path>")),
        "{usage:?}"
    );
    // And the usage message, for a mistyped `new`.
    let out = manifold(None).arg("new").output().unwrap();
    let (_, stderr) = said(&out);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(
        stderr
            .contains("usage: patina-manifold new <path> [--id <id>] [--engine <engine checkout>]"),
        "{stderr}"
    );
}

/// The new mod is the engine's first tutorial's (`docs/scripting/examples/click-counter`
/// in the engine checkout, when it has one): made with that id, every file is the
/// example's, and the manifest says what the example's does. A change to the tutorial's
/// mod fails here until the template follows it.
#[test]
fn the_new_mod_is_the_first_tutorial_s() {
    let Some(engine) = engine() else { return };
    let example = engine.join("docs/scripting/examples/click-counter");
    if !example.join("mod.toml").is_file() {
        return;
    }
    let at = scratch("tutorial");
    let m = at.join("click-counter");
    let out = manifold(Some(&engine)).arg("new").arg(&m).output().unwrap();
    let (_, stderr) = said(&out);
    assert!(out.status.success(), "{stderr}");
    let read = |p: &Path| std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
    for (made, theirs) in [
        ("scripts/click-counter.pta", "scripts/counter.pta"),
        ("data/archetypes/post.ron", "data/archetypes/post.ron"),
        (
            "data/declarations/actions.ron",
            "data/declarations/actions.ron",
        ),
        (
            "data/declarations/hud_layers.ron",
            "data/declarations/hud_layers.ron",
        ),
        (
            "assets/ui/hud/counter.ui.ron",
            "assets/ui/hud/counter.ui.ron",
        ),
    ] {
        assert_eq!(read(&m.join(made)), read(&example.join(theirs)), "{made}");
    }
    // The manifests, without their comments, the SDK as the engine's.
    let track = patina::new_cmd::track_of_bundle(&engine).unwrap();
    let settings = |text: String| -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                if l.starts_with("sdk = ") {
                    format!("sdk = \"{track}\"")
                } else {
                    l.to_string()
                }
            })
            .collect()
    };
    assert_eq!(
        settings(read(&m.join("mod.toml"))),
        settings(read(&example.join("mod.toml")))
    );
}
