use super::*;

#[test]
fn a_kept_file_is_written_once_and_read_only() {
    let dir = std::env::temp_dir().join(format!("patina-keep-test-{}", std::process::id()));
    let p = keep_file(&dir, "manifold.pta", "host type Item: asset(item)\n").unwrap();
    assert_eq!(
        std::fs::read_to_string(&p).unwrap(),
        "host type Item: asset(item)\n"
    );
    assert!(std::fs::metadata(&p).unwrap().permissions().readonly());
    assert_eq!(
        keep_file(&dir, "manifold.pta", "host type Item: asset(item)\n"),
        Some(p.clone())
    );
    let other = keep_file(&dir, "manifold.pta", "host type Sound: asset(sound)\n").unwrap();
    assert_ne!(other, p);
    // Read-only files are removed by making their folder's files writable first.
    for f in [&p, &other] {
        let mut perms = std::fs::metadata(f).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(f, perms).unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_mod_toml_says_its_version() {
    let t = "[package]\nid = \"a\"\nversion = \"0.3.1\"\n[deps]\nversion = \"9\"\n";
    assert_eq!(version_of_mod_toml(t).as_deref(), Some("0.3.1"));
    assert_eq!(version_of_mod_toml("[deps]\nversion = \"1\"\n"), None);
}

#[test]
fn the_overlay_answers_open_files_and_lists_unsaved_ones() {
    let o = Overlay::default();
    let dir = std::env::temp_dir();
    let p = dir.join("patina-lsp-overlay-test-unsaved.pta");
    assert!(o.stamp(&p).is_none());
    o.set(&p, Some("component A {}".into()));
    assert_eq!(o.read(&p).unwrap(), b"component A {}");
    assert!(
        o.list(&dir)
            .iter()
            .any(|(n, d)| n == "patina-lsp-overlay-test-unsaved.pta" && !d)
    );
    let first = o.stamp(&p).unwrap();
    o.set(&p, Some("component B {}".into()));
    assert_ne!(o.stamp(&p).unwrap(), first, "an edit is a change");
    assert!(o.write(&p, b"x").is_err());
    o.set(&p, None);
    assert!(o.stamp(&p).is_none());
}

#[test]
fn a_file_in_no_mod_is_told_what_its_folder_is() {
    let dir = std::env::temp_dir().join(format!("patina-notice-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let o = Overlay::default();
    let file = dir.join("garden/scripts/garden.pta");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "actor Garden {\n}\n").unwrap();

    // Neither file: a warning, the file's own folder.
    let n = notice_of(&o, &file).unwrap();
    assert_eq!(n.folder, dir.join("garden/scripts"));
    let d = n.diagnostic();
    assert_eq!(d["severity"], 2, "{d:#}");
    assert_eq!(d["range"]["start"], json!({ "line": 0, "character": 0 }));
    assert_eq!(d["range"]["end"], json!({ "line": 0, "character": 0 }));
    assert!(d.get("code").is_none(), "{d:#}");
    let m = d["message"].as_str().unwrap();
    assert!(m.starts_with("this file is in no Manifold mod"), "{m}");
    assert!(
        m.contains("help: a Manifold mod is a folder with a `mod.toml`"),
        "{m}"
    );
    assert_eq!(n.shown()["params"]["type"], 3);

    // The toy's project, above the file: information, the project's folder.
    std::fs::write(
        dir.join("garden/patina.toml"),
        "[package]\nname = \"garden\"\nhost = \"toy\"\n",
    )
    .unwrap();
    let n = notice_of(&o, &file).unwrap();
    assert_eq!(n.folder, dir.join("garden"));
    let d = n.diagnostic();
    assert_eq!(d["severity"], 3, "{d:#}");
    let m = d["message"].as_str().unwrap();
    assert!(
        m.starts_with(
            "the folder `garden` has a `patina.toml`: it is the toy host's project \
             (`host = \"toy\"`), not a Manifold mod\nhelp: `patina check` runs it with the \
             toy host's own program, `patina-toy`"
        ),
        "{m}"
    );
    let shown = n.shown()["params"]["message"].as_str().unwrap().to_string();
    assert!(shown.contains("the toy host's project"), "{shown}");

    // Another host's, in single quotes, as the editor holds it unsaved.
    o.set(
        &dir.join("garden/patina.toml"),
        Some("[package]\nhost = 'bevy'\n".into()),
    );
    let m = notice_of(&o, &file).unwrap().diagnostic()["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(m.contains("it is a project for the `bevy` host"), "{m}");
    assert!(m.contains("that host's own program, `patina-bevy`"), "{m}");

    // A `mod.toml` above it: nothing to tell.
    std::fs::write(dir.join("garden/mod.toml"), "[package]\nid = \"garden\"\n").unwrap();
    assert_eq!(notice_of(&o, &file), None);

    // A copy the server keeps (the host's prelude): nothing to tell.
    let kept = keep_file(&dir, "manifold.pta", "host type Item: asset(item)\n").unwrap();
    assert_eq!(notice_of(&o, &kept), None);
    let mut perms = std::fs::metadata(&kept).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&kept, perms).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}
