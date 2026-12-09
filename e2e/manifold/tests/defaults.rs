//! A trait's default runs in its trait's mod, whoever offers it (stage 39, the
//! owner's decision, 2026-12-09), on the engine.
//!
//! `patina-e2e-shapes` declares `Shape` with two defaults (`twice` from `area`,
//! `quad` from `twice`) and a `Gauge` that asks things and values for `quad`.
//! `patina-e2e-tiles`, built against it, offers `Shape` from a component (`Tile`,
//! which writes `area` and `twice` and leaves `quad`) and from a struct (`Square`,
//! which writes only `area`). Every default the tiles leave runs in the shapes mod,
//! through the engine, with the tile or the square as its receiver; and its bare
//! `twice()` reaches the tile's own `twice`, not the default's.

mod support;

use manifold_mod_test::{ModTest, ServeOptions};
use support::{Session, home, ints, player_pack, write};

const SHAPES: &str = "patina-e2e-shapes";
const TILES: &str = "patina-e2e-tiles";
const FLOOR: &str = "patina-e2e-floor";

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

/// - The tile's own `quad()` (a forward) goes through the engine to the shapes
///   mod's default, whose `twice()` is the tile's 100: 200.
/// - The gauge finds the tile by `Shape` and asks it for `quad`: the same 200.
/// - The gauge asks a `Square(side: 2)` for `quad`: the square leaves `quad` and
///   `twice`, so both run in the shapes mod on the square's value, and `area` is
///   the square's 4: 16.
#[test]
fn a_dependencys_default_runs_in_its_mod_for_a_component_and_a_struct() {
    home();
    let tmp = tempfile::tempdir().unwrap();
    let shapes = tmp.path().join(SHAPES);
    a_mod(
        &shapes,
        SHAPES,
        "",
        "pub value trait Shape {
    fn area() -> int
    fn twice() -> int => area() * 2
    fn quad() -> int => twice() * 2
}

/// A shape of the trait's own mod, so `Shape` is a value here as in the tiles
/// mod, which offers it from a struct too.
pub struct Disc: Shape {
    r: int

    fn area() -> int => r * 3
}

pub component Gauge {
    sync var swept = 0
    sync var measured = 0

    pub fn sweep() -> int {
        for s in world.all(Shape) {
            swept += s.quad()
        }
        return swept
    }

    pub fn measure(s: Shape) -> int {
        measured = s.quad()
        return measured
    }
}
",
    );
    let tiles = tmp.path().join(TILES);
    a_mod(
        &tiles,
        TILES,
        &format!("{SHAPES} = \"^0.1\"\n"),
        "pub struct Square: Shape {
    side: int

    fn area() -> int => side * side
}

component Tile: Shape {
    needs gauge: Gauge
    sync var own = 0
    sync var far = 0
    sync var value = 0

    fn area() -> int => 3
    fn twice() -> int => 100

    on use(user: Entity) {
        own = quad()
        far = gauge.sweep()
        value = gauge.measure(Square(side: 2))
    }
}
",
    );
    Session::open(&shapes, &[])
        .build()
        .expect("the shapes mod builds");
    Session::open(&tiles, std::slice::from_ref(&shapes))
        .build()
        .expect("the tiles mod builds against it");

    let players = tmp.path().join(FLOOR);
    player_pack(&players, FLOOR, &[], false);
    write(
        &players,
        "data/archetypes/slab.ron",
        &format!(
            "Archetype(id: \"{FLOOR}:slab\", persistence: External,
    components: {{
        \"manifold-sim:position\": (),
        \"{TILES}:tile\": (),
        \"{TILES}:tile--public\": (),
        \"{SHAPES}:gauge\": (),
        \"{SHAPES}:gauge--public\": (),
    }})
"
        ),
    );

    let booted = ModTest::at(&tiles)
        .with_dev_mod(&shapes)
        .with_dev_mod(&players)
        .boot()
        .expect("the three mods boot");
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
    let slab = support::spawn(&mut server, &format!("{FLOOR}:slab"), at);
    server.step_with(&mut [&mut ada], 2).unwrap();

    support::use_entity(&mut server, body, slab);
    server.step_with(&mut [&mut ada], 4).unwrap();
    let problems = support::notices(&mut server);
    assert!(problems.is_empty(), "no problem: {problems:#?}");
    let tile = ints(&support::part(
        &mut server,
        slab,
        &format!("{TILES}:tile--public"),
    ));
    assert_eq!(
        tile,
        [200, 200, 16],
        "the tile's own quad, the gauge's sweep of it, and the square's quad"
    );
    let gauge = ints(&support::part(
        &mut server,
        slab,
        &format!("{SHAPES}:gauge--public"),
    ));
    assert_eq!(gauge, [200, 16], "what the gauge swept and measured");
    server.shutdown().unwrap();
}
