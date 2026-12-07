//! lang-core-2, stage 4: maps as values [A5], run by the interpreter. A map in a
//! local, copied (a copy keeps its own entries), changed through a `var`
//! (`m[k] = v`, `m.remove(k)`, `m[k, or: d] += v`), asked (`m[k]`, `m[k, or: d]`,
//! `contains`, `count`, `keys`, `values`), looped over, passed, given back, in a
//! struct's field, a list's item and another map's value; enum cases as keys.
//! Against an oracle in Rust that keeps entries in the order they were added.

mod support;

use crate::support::compile;
use patina_interp::world::World;

// ---- stage 5: maps across a wait and into a task ------------------------------------

use patina_interp::world::PLAYER;

const HELD: &str = "enum Side { left, right }

component Hold {
    var got = 0
    var running: Task? = none

    fn later(m: [string: int]) {
        var by: [Side: [int]] = [:]
        by[.left] = [1, 2]
        by[.right] = [3]
        var mine = m
        wait 1s
        mine[\"z\", or: 0] += 100
        got = mine[\"a\", or: 0] + mine[\"z\", or: 0] * 10 + mine.count * 10000
        got += (by[.left] ?? []).count * 100000 + (by[.right] ?? []).count * 1000000
        for k in mine.keys {
            wait 0.1s
            got += mine[k, or: 0] * 0
        }
    }

    on use(player: Player) {
        var m: [string: int] = [:]
        m[\"a\"] = 7
        m[\"b\"] = 8
        running = start later(m)
    }
}
";

/// A map a task is started with, and maps made before a wait (an enum's keys, list
/// values), kept with the paused call and read again as they were; a loop over a
/// map's keys may wait.
#[test]
fn maps_cross_a_wait_and_start_a_task() {
    let c = compile(HELD);
    let mut w = World::new(&c);
    w.call("Hold.use", &PLAYER).unwrap();
    w.run(400).unwrap();
    // a 7, z 100, three entries, two lists of 2 and 1.
    assert_eq!(w.int("Hold", "got"), 7 + 1000 + 30000 + 200000 + 1000000);
}

/// A list or a map read or changed after a wait only through its name (`add`,
/// `insert`, `m[k]`, `m[k] = v`) is kept by the paused call: the liveness reads the
/// local those name (found while building stage 5: the map came back empty).
#[test]
fn a_local_named_only_by_its_changes_is_kept_across_a_wait() {
    let cases = [
        (
            "var by: [int: int] = [:]\n        by[3] = 5\n        wait 1s\n        got = by[3] ?? 9",
            5,
        ),
        (
            "var by: [Side: int] = [:]\n        by[.left] = 5\n        wait 1s\n        got = by[.left] ?? 9",
            5,
        ),
        (
            "var xs = [1, 2]\n        wait 1s\n        xs.add(3)\n        got = xs.count",
            3,
        ),
        (
            "var xs = [1, 2]\n        wait 1s\n        xs.insert(3, at: 0)\n        got = xs.count",
            3,
        ),
        (
            "var by: [int: int] = [:]\n        by[3] = 5\n        wait 1s\n        by[4] = 6\n        got = by.count",
            2,
        ),
    ];
    for (body, want) in cases {
        let src = format!(
            "enum Side {{ left, right }}

component Hold {{
    var got = 0
    var running: Task? = none

    fn later() {{
        {body}
    }}

    on use(player: Player) {{
        running = start later()
    }}
}}
"
        );
        let c = compile(&src);
        let mut w = World::new(&c);
        w.call("Hold.use", &PLAYER).unwrap();
        w.run(400).unwrap();
        assert_eq!(w.int("Hold", "got"), want, "{body}");
    }
}
