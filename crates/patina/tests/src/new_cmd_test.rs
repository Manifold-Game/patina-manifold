use super::*;

fn starter(id: &str) -> Starter {
    Starter {
        id: id.into(),
        sdk: "0.2".into(),
        dir: id.into(),
    }
}

#[test]
fn ids_are_checked_as_the_engine_checks_them() {
    // The engine's own cases (manifold-modloader's `validate_mod_id` tests).
    for id in ["a", "test-game", "factory-steel", "mod123", "a1-b2"] {
        assert_eq!(check_id(id), Ok(()), "{id}");
    }
    for id in [
        "",
        "-bad",
        "bad-",
        "Bad",
        "has--double",
        "has space",
        "123start",
        "snake_case",
    ] {
        assert!(check_id(id).is_err(), "{id:?}");
    }
    // And its reserved namespaces.
    for id in RESERVED_IDS {
        let why = check_id(id).unwrap_err();
        assert!(why.contains("keeps for itself"), "{why}");
    }
}

#[test]
fn a_bad_id_suggests_a_good_one() {
    assert_eq!(suggest_id("My_Mod").as_deref(), Some("my-mod"));
    assert_eq!(suggest_id("my mod 2").as_deref(), Some("my-mod-2"));
    assert_eq!(suggest_id("3d-garden").as_deref(), Some("d-garden"));
    assert_eq!(suggest_id("bad--").as_deref(), Some("bad"));
    assert_eq!(suggest_id("123"), None);
    assert_eq!(suggest_id("good"), None);
    assert_eq!(suggest_id("Manifold"), None);
}

#[test]
fn the_names_come_from_the_id() {
    let s = starter("my-first-mod");
    assert_eq!(s.display_name(), "My First Mod");
    assert_eq!(s.wasm(), "my_first_mod.component.wasm");
}

#[test]
fn every_placeholder_is_filled() {
    let s = Starter {
        id: "my-mod".into(),
        sdk: "0.7".into(),
        dir: "a folder".into(),
    };
    let files = s.files();
    let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        [
            "mod.toml",
            "scripts/counter.pta",
            "data/archetypes/post.ron",
            "data/declarations/actions.ron",
            "data/declarations/hud_layers.ron",
            "assets/ui/hud/counter.ui.ron",
            "README.md",
            ".gitignore",
        ]
    );
    for (path, text) in &files {
        assert!(!text.contains("{{"), "{path} keeps a placeholder:\n{text}");
        assert!(!what(path).is_empty(), "{path} isn't described");
    }
    let manifest = &files[0].1;
    for line in [
        "id = \"my-mod\"",
        "name = \"my-mod\"",
        "display_name = \"My Mod\"",
        "version = \"0.1.0\"",
        "sdk = \"0.7\"",
        "wasm = \"my_mod.component.wasm\"",
    ] {
        assert!(manifest.lines().any(|l| l == line), "{line}:\n{manifest}");
    }
    let readme = &files[6].1;
    assert!(readme.contains("patina build \"a folder\"\n"), "{readme}");
    assert!(readme.contains("/entity spawn my-mod:post"), "{readme}");
    for page in [
        "getting-started.html",
        "make-a-locked-door.html",
        "show-state-on-a-screen.html",
    ] {
        assert!(
            readme.contains(&format!(
                "https://docs.manifold.quest/next/scripting/{page}"
            )),
            "{page}"
        );
    }
}

#[test]
fn the_newest_track_is_compared_by_number() {
    let tracks = ["0.2", "0.10", "0.9"].map(String::from);
    assert_eq!(newest(&tracks).map(String::as_str), Some("0.10"));
    assert_eq!(newest(&[]), None);
}

#[test]
fn a_folder_with_files_is_refused_and_left_alone() {
    let dir = std::env::temp_dir().join(format!("patina-new-unit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    let why = make(&dir, &starter("my-mod")).unwrap_err();
    assert!(why.contains("already exists and is not empty"), "{why}");
    assert!(!dir.join("mod.toml").exists());
    // An empty folder is taken.
    std::fs::remove_file(dir.join("notes.txt")).unwrap();
    let made = make(&dir, &starter("my-mod")).unwrap();
    assert_eq!(made.len(), 8);
    assert!(dir.join("scripts/counter.pta").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}
