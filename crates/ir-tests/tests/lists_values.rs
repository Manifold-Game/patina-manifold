//! lang-core-2, stage 1: lists as values in a run [T3], run by the interpreter.
//! A list written out anywhere, read by its place (`xs[i]`, a `T?`), changed
//! (`xs[i] = v`, `xs[i] += v`, `insert(v, at:)`, `remove(at:)`), put in order
//! (`sort_by`, stable) and made from another (`map`); a copy keeps its own items.
//! Each against an oracle in Rust.

mod support;

use crate::support::compile;
use patina_interp::world::World;

fn said(src: &str) -> String {
    patina_interp::front::render(src, &crate::support::diagnostics(src))
}

// ---- stage 3: lists across a wait and into a task ----------------------------------

use patina_interp::world::PLAYER;

const HELD: &str = "struct Pair {
    a: int
    b: string
}

component Hold {
    var got = 0
    var sum = 0
    var turns = 0
    var running: Task? = none

    fn later(xs: [int], names: [string]) {
        var ys = xs
        ys.add(100)
        let grid = [[1, 2], [3]]
        let pairs = [Pair(a: 4, b: \"four\"), Pair(a: 5, b: \"five\")]
        wait 1s
        for n in names { got += n.length }
        got += grid.count * 1000 + (grid[0] ?? []).count * 100
        for p in pairs { got += p.a * 10000 + p.b.length * 100000 }
        for y in ys {
            wait 0.1s
            sum = sum * 7 + y
            turns += 1
        }
    }

    on use(player: Player) {
        running = start later([1, 2, 3], names: [\"ab\", \"cde\"])
    }
}
";

/// A list a task is started with, lists made before a wait, and a `for` over a list
/// whose body waits: each kept with the paused call and read again as it was.
#[test]
fn lists_cross_a_wait_and_start_a_task() {
    let c = compile(HELD);
    let mut w = World::new(&c);
    w.call("Hold.use", &PLAYER).unwrap();
    w.run(400).unwrap();
    // 2 + 3, then 2 rows and 2 in the first, then 4 + 5 and four and five.
    assert_eq!(w.int("Hold", "got"), 5 + 2000 + 200 + 90000 + 800000);
    let want = [1i64, 2, 3, 100].iter().fold(0, |s, y| s * 7 + y);
    assert_eq!(w.int("Hold", "sum"), want);
    assert_eq!(w.int("Hold", "turns"), 4);
}

/// A paused call keeps at most 16 KiB: one whose lists hold more fails at the wait,
/// in words.
#[test]
fn a_list_too_large_to_keep_fails_at_the_wait() {
    let c = compile(
        "component Big {
    var n = 0
    var running: Task? = none

    fn later() {
        var s = \"0123456789\"
        s = \"{s}{s}{s}{s}{s}{s}{s}{s}{s}{s}\"
        var xs: [string] = []
        for i in 0 until 200 { xs.add(s) }
        wait 1s
        n = xs.count
    }

    on use(player: Player) {
        running = start later()
    }
}
",
    );
    let mut w = World::new(&c);
    let got = w
        .call("Big.use", &PLAYER)
        .and_then(|_| w.run(100).map(|_| ()));
    let said = format!("{got:?}");
    assert!(said.contains("16 KiB"), "{said}");
    assert_eq!(w.int("Big", "n"), 0);
}

/// A loop over a list of entities can't wait inside it: one gone while it waits
/// would move the items after it (PROVISIONAL, lang-core-2).
#[test]
fn a_loop_over_entities_that_waits_is_refused() {
    let src = "component Hunt {
    var n = 0

    fn chase() {
        let foes = world.all(Hunt)
        for f in foes {
            wait 1s
            n += 1
        }
    }
}
";
    let out = said(src);
    assert!(
        out.contains("a loop over a list of entities can't `wait` inside it"),
        "{out}"
    );
}

/// A string kept across a wait reads back whole. Found on main while building
/// stage 3: the frame wrote a string's length as postcard does (a plain varint)
/// and read it unzigzagged, so a kept string came back at half its length or less.
#[test]
fn a_string_kept_across_a_wait_reads_back_whole() {
    let c = compile(
        "component Words {
    var got = 0
    var running: Task? = none

    fn later(word: string) {
        let long = \"abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789\"
        wait 1s
        got = word.length * 1000 + long.length
    }

    on use(player: Player) {
        running = start later(\"abcde\")
    }
}
",
    );
    let mut w = World::new(&c);
    w.call("Words.use", &PLAYER).unwrap();
    w.run(100).unwrap();
    assert_eq!(w.int("Words", "got"), 5072);
}
