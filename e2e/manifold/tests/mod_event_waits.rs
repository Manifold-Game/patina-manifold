//! Stage 36: waiting for another mod's event, end to end. A paused call waits for a
//! dependency's `pub event` as it waits for its own mod's: the engine wakes it on the
//! dependency's raise (`tasks.pause-on`, crossmod-1 E1), as it hands the raise to the
//! dependent's handlers.
//!
//! Two mods: the hinge mod (`patina-e2e-hinges`, a `pub component Hinge` that swings
//! every second and raises `pub event opened(swing:)` as it opens) and the watcher's
//! (`patina-e2e-watch`, which depends on it: a `DoorWatch` beside the hinge). The
//! watcher waits three ways: for its need's event, in a race against thirty seconds,
//! and for the event of the hinge on an entity value (the body of the player who used
//! it).

mod support;

use manifold_mod_test::{ModTest, ServeOptions, Server};
use support::{Session, home, ints, player_pack, write};

const HINGES: &str = "patina-e2e-hinges";
const WATCH: &str = "patina-e2e-watch";
const PACK: &str = "patina-e2e-watch-holders";

fn a_mod(dir: &std::path::Path, id: &str, deps: &str, script: &str) {
    write(
        dir,
        "mod.toml",
        &format!(
            "[package]
id = \"{id}\"
name = \"{id}\"
display_name = \"{id}\"
version = \"0.1.0\"
sdk = \"0.2\"
side = \"both\"
kind = \"game-module\"
wasm = \"{}.component.wasm\"
data_format = 1

[deps]
{deps}
[runtime]
memory = \"scratch\"
",
            id.replace('-', "_")
        ),
    );
    write(dir, "scripts/main.pta", script);
}

const HINGE: &str = "pub component Hinge {
    sync var open = false
    pub var swings = 0
    pub event opened(swing: int)

    on every 1s {
        open = !open
        swings += 1
        if open { emit opened(swing: swings) }
    }
}
";

const DOOR_WATCH: &str = "component DoorWatch {
    needs hinge: Hinge
    var started = false
    sync var heard = 0
    sync var swing = 0
    sync var raced = 0
    sync var seen = 0

    on tick {
        if !started {
            started = true
            start listen()
            start race()
        }
    }

    on use(user: Entity) {
        if let p: Entity with Hinge = user {
            start watch(p)
        }
    }

    fn listen() {
        let s = wait hinge.opened
        heard += 1
        swing = s
    }

    fn race() {
        let r = wait first {
            hinge.opened => 1
            30s => 2
        }
        raced = r
    }

    fn watch(p: Entity with Hinge) {
        let came = wait p.Hinge.opened
        if let s = came {
            seen = s
        }
    }
}
";

/// `DoorWatch`'s synced vars: heard, swing, raced, seen.
fn watched(server: &mut Server, door: u64) -> Vec<i64> {
    ints(&support::part(
        server,
        door,
        &format!("{WATCH}:door_watch--public"),
    ))
}

#[test]
fn a_task_waits_for_another_mods_event() {
    home();
    let tmp = tempfile::tempdir().unwrap();
    let hinges = tmp.path().join(HINGES);
    a_mod(&hinges, HINGES, "", HINGE);
    let watch = tmp.path().join(WATCH);
    a_mod(&watch, WATCH, &format!("{HINGES} = \"^0.1\"\n"), DOOR_WATCH);
    Session::open(&hinges, &[])
        .build()
        .expect("the hinge mod builds");
    Session::open(&watch, std::slice::from_ref(&hinges))
        .build()
        .expect("the watcher builds against it");

    // The players' bodies carry a hinge too: the entity value a use hands the watch.
    let hinge_parts = [format!("{HINGES}:hinge"), format!("{HINGES}:hinge--public")];
    let players = tmp.path().join(PACK);
    let body_parts: Vec<&str> = hinge_parts.iter().map(String::as_str).collect();
    player_pack(&players, PACK, &body_parts, false);
    let mut listed = String::new();
    for p in hinge_parts.iter().map(String::as_str).chain([
        &format!("{WATCH}:door_watch") as &str,
        &format!("{WATCH}:door_watch--public"),
    ]) {
        listed.push_str(&format!("        \"{p}\": (),\n"));
    }
    write(
        &players,
        "data/archetypes/door.ron",
        &format!(
            "Archetype(id: \"{PACK}:door\", persistence: External,
    components: {{
        \"manifold-sim:position\": (),
{listed}    }})
"
        ),
    );

    let booted = ModTest::at(&watch)
        .with_dev_mod(&hinges)
        .with_dev_mod(&players)
        .boot()
        .expect("the mods boot");
    let mut server = booted
        .serve_with(ServeOptions::default().development())
        .expect("a development session");
    let mut ada = server.join("ada").expect("ada joins");
    let mut body = None;
    for _ in 0..400 {
        body = ada
            .player_id()
            .and_then(|p| support::body_of(&mut server, p));
        if body.is_some() {
            break;
        }
        server.step_with(&mut [&mut ada], 1).unwrap();
    }
    let body = body.expect("ada's body");
    let at = support::position(&mut server, body);
    let door = support::spawn(&mut server, &format!("{PACK}:door"), at);
    server.step_with(&mut [&mut ada], 2).unwrap();
    support::use_entity(&mut server, body, door);
    server.step_with(&mut [&mut ada], 2).unwrap();

    // Waiting: each of the three pauses on one event, none checked every tick.
    let waits = support::tasks(&mut server, WATCH);
    assert_eq!(waits.len(), 3, "{waits:#?}");
    assert!(waits.iter().all(|(_, t)| t.events.len() == 1), "{waits:#?}");
    assert!(waits.iter().all(|(_, t)| !t.wake.every_tick), "{waits:#?}");
    assert_eq!(
        watched(&mut server, door),
        [0, 0, 0, 0],
        "nothing heard yet"
    );

    // Three seconds: both hinges open at least once.
    let rate = support::tick_rate(&mut server);
    server.step_with(&mut [&mut ada], 3 * rate).unwrap();
    let [heard, swing, raced, seen] = watched(&mut server, door)[..] else {
        panic!("four synced vars");
    };
    assert_eq!(heard, 1, "the need's wait ended once");
    assert!(swing % 2 == 1, "with the swing that opened it: {swing}");
    assert_eq!(raced, 1, "the event arm won the race");
    assert!(
        seen % 2 == 1,
        "the hinge on the body opened, its swing given: {seen}"
    );
    assert!(support::tasks(&mut server, WATCH).is_empty());
    let problems = support::notices(&mut server);
    assert!(problems.is_empty(), "no problem: {problems:#?}");
    server.shutdown().unwrap();
}
