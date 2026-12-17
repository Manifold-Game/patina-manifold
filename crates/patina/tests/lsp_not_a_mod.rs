//! `patina lsp` on a file in no Manifold mod (a toy project from patina-lang's book,
//! another host's project, a loose file): the file is told what its folder is and how
//! to go on, as `patina check` says it (`no_mod_toml_cli`), and the folder's notice is
//! shown once. A `mod.toml` added above it takes the notice away and checks the file
//! in its mod; a file in a mod is told nothing.

mod lsp_support;
use lsp_support::*;

use std::path::Path;

use serde_json::{Value, json};

/// The notice among a file's diagnostics.
fn notice(d: &[Value]) -> Option<&Value> {
    d.iter().find(|x| {
        x["message"]
            .as_str()
            .is_some_and(|m| m.contains("not a Manifold mod") || m.contains("in no Manifold mod"))
    })
}

fn at_start(n: &Value) {
    let at = json!({ "line": 0, "character": 0 });
    assert_eq!(n["range"], json!({ "start": at, "end": at }), "{n:#}");
    assert_eq!(n["source"], "patina", "{n:#}");
}

/// A request answered: everything the server sent before it has arrived.
fn settle(c: &mut Client, uri: &str) {
    c.hover(uri, json!({ "line": 0, "character": 0 }));
}

fn project(dir: &Path, manifest: &str) {
    write(dir, "patina.toml", manifest);
    write(dir, "scripts/garden.pta", "actor Garden {\n}\n");
    write(dir, "scripts/pond.pta", "actor Pond {\n}\n");
}

#[test]
fn a_toy_project_is_named_on_each_file_and_shown_once() {
    let dir = folder("notice-toy").join("garden");
    project(
        &dir,
        "[package]\nname = \"garden\"\nhost = \"toy\"\nentry = \"scripts/garden.pta\"\n",
    );
    let mut c = Client::start(None, json!({}));
    let garden = c.open(&dir.join("scripts/garden.pta"));
    let pond = c.open(&dir.join("scripts/pond.pta"));
    for u in [&garden, &pond] {
        let d = c.diagnostics(u);
        assert_eq!(d.len(), 1, "{d:#?}");
        let n = notice(&d).unwrap_or_else(|| panic!("no notice: {d:#?}"));
        at_start(n);
        assert_eq!(n["severity"], 3, "information: {n:#}");
        assert!(n.get("code").is_none(), "{n:#}");
        assert_eq!(
            n["message"],
            "the folder `garden` has a `patina.toml`: it is the toy host's project \
             (`host = \"toy\"`), not a Manifold mod\nhelp: `patina check` runs it with the \
             toy host's own program, `patina-toy` (built from patina-lang; `patina hosts link \
             toy <path>` names a build), or make it a Manifold mod: a `mod.toml` and its \
             scripts under `scripts/`"
        );
    }
    // An edit keeps the notice, beside the file's syntax errors, and shows nothing again.
    c.change(&garden, "actor Garden {\n    var = 1\n}\n");
    let d = c.diagnostics(&garden);
    assert!(notice(&d).is_some(), "{d:#?}");
    assert!(d.iter().any(|x| x["code"] == "P0101"), "{d:#?}");
    settle(&mut c, &garden);
    let shown = c.shown_so_far("patina.toml");
    assert_eq!(shown.len(), 1, "once for the folder: {shown:#?}");
    assert_eq!(shown[0]["type"], 3, "{shown:#?}");
    let said = shown[0]["message"].as_str().unwrap();
    assert!(said.contains("garden"), "{said}");
    assert!(said.contains("the toy host's project"), "{said}");
    assert!(said.contains("built from patina-lang"), "{said}");
    // Closed: the notice goes with it.
    c.drain();
    c.close(&pond);
    assert_eq!(c.diagnostics(&pond), Vec::<Value>::new());
    assert_eq!(c.stop(), 0);
}

#[test]
fn another_host_s_project_names_that_host() {
    let dir = folder("notice-bevy");
    project(&dir.join("single"), "[package]\nhost = 'bevy'\n");
    project(&dir.join("double"), "[package]\nhost = \"bevy\"\n");
    let mut c = Client::start(None, json!({}));
    for p in ["single", "double"] {
        let u = c.open(&dir.join(p).join("scripts/garden.pta"));
        let d = c.diagnostics(&u);
        let n = notice(&d).unwrap_or_else(|| panic!("no notice: {d:#?}"));
        at_start(n);
        assert_eq!(n["severity"], 3, "{n:#}");
        let m = n["message"].as_str().unwrap();
        assert!(
            m.starts_with(&format!(
                "the folder `{p}` has a `patina.toml`: it is a project for the `bevy` host, \
                 not a Manifold mod\nhelp: "
            )),
            "{m}"
        );
        settle(&mut c, &u);
    }
    let shown = c.shown_so_far("`bevy` host");
    assert_eq!(shown.len(), 2, "once for each folder: {shown:#?}");
    assert_eq!(c.stop(), 0);
}

#[test]
fn a_loose_file_is_warned_of() {
    let dir = folder("notice-loose");
    write(&dir, "a.pta", "component A {\n}\n");
    write(&dir, "b.pta", "component B {\n}\n");
    let mut c = Client::start(None, json!({}));
    let a = c.open(&dir.join("a.pta"));
    let b = c.open(&dir.join("b.pta"));
    for u in [&a, &b] {
        let d = c.diagnostics(u);
        assert_eq!(d.len(), 1, "{d:#?}");
        let n = notice(&d).unwrap();
        at_start(n);
        assert_eq!(n["severity"], 2, "a warning: {n:#}");
        assert_eq!(
            n["message"],
            "this file is in no Manifold mod: no folder above it has a `mod.toml`\nhelp: a \
             Manifold mod is a folder with a `mod.toml` and its scripts under `scripts/`; see \
             https://docs.manifold.quest/"
        );
    }
    settle(&mut c, &a);
    let shown = c.shown_so_far("in no Manifold mod");
    assert_eq!(shown.len(), 1, "{shown:#?}");
    assert_eq!(shown[0]["type"], 3, "{shown:#?}");
    assert_eq!(c.stop(), 0);
}

/// The example's scripts, with no `mod.toml` above them yet: the `mod.toml`'s text.
fn unmade_mod(dir: &Path) -> (std::path::PathBuf, String) {
    let m = example_mod(dir, "01-door");
    let toml = std::fs::read_to_string(m.join("mod.toml")).unwrap();
    std::fs::remove_file(m.join("mod.toml")).unwrap();
    (m, toml)
}

fn has_error(d: &[Value], starts: &str) -> bool {
    errors(d)
        .iter()
        .any(|x| x["message"].as_str().is_some_and(|m| m.starts_with(starts)))
}

#[test]
fn a_mod_toml_added_takes_the_notice_away_and_checks_the_file() {
    let Some(engine) = engine() else { return };
    let mistakes = root().join("examples/scripts/01-door/mistakes");
    let mut c = Client::start(Some(&engine), json!({}));

    // Made, then the file edited: the edit looks again.
    let (edited, toml) = unmade_mod(&folder("notice-edit"));
    let k3 = std::fs::read_to_string(mistakes.join("k3.pta")).unwrap();
    let door = c.open_text(&edited.join("scripts/locked_door.pta"), &k3);
    let d = c.diagnostics(&door);
    assert!(notice(&d).is_some(), "{d:#?}");
    assert!(errors(&d).is_empty(), "syntax alone, outside a mod: {d:#?}");
    write(&edited, "mod.toml", &toml);
    c.change(&door, &k3);
    let d = c.diagnostics_until(&door, |d| {
        has_error(d, "`Hinge` has no function named `toogle`")
    });
    assert!(notice(&d).is_none(), "{d:#?}");

    // Made, and the watcher says so.
    let (watched, toml) = unmade_mod(&folder("notice-watch"));
    let h2 = std::fs::read_to_string(mistakes.join("h2.pta")).unwrap();
    let hinge = c.open_text(&watched.join("scripts/hinge.pta"), &h2);
    let d = c.diagnostics(&hinge);
    assert!(notice(&d).is_some(), "{d:#?}");
    write(&watched, "mod.toml", &toml);
    c.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": uri(&watched.join("mod.toml")), "type": 1 }] }),
    );
    let d = c.diagnostics_until(&hinge, |d| has_error(d, "`open_angle` is used as an angle"));
    assert!(notice(&d).is_none(), "{d:#?}");
    assert_eq!(c.stop(), 0);
}

#[test]
fn a_file_in_a_mod_is_told_nothing() {
    let Some(engine) = engine() else { return };
    let dir = folder("notice-mod");
    let m = example_mod(&dir, "01-door");
    // A `patina.toml` beside the `mod.toml` changes nothing: the `mod.toml` decides.
    write(&m, "patina.toml", "[package]\nhost = \"toy\"\n");
    let mut c = Client::start(Some(&engine), json!({}));
    let hinge = c.open(&m.join("scripts/hinge.pta"));
    let door = c.open(&m.join("scripts/locked_door.pta"));
    for u in [&hinge, &door] {
        let d = c.diagnostics(u);
        assert!(notice(&d).is_none(), "{d:#?}");
        assert!(errors(&d).is_empty(), "the door builds: {d:#?}");
    }
    // A real error still comes, and still no notice.
    let h2 =
        std::fs::read_to_string(root().join("examples/scripts/01-door/mistakes/h2.pta")).unwrap();
    c.change(&hinge, &h2);
    let d = c.diagnostics_until(&hinge, |d| has_error(d, "`open_angle` is used as an angle"));
    assert!(notice(&d).is_none(), "{d:#?}");
    settle(&mut c, &hinge);
    assert_eq!(c.shown_so_far("Manifold mod"), Vec::<Value>::new());
    assert_eq!(c.stop(), 0);
}
