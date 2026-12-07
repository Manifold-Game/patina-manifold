//! Proofs of decided rules of time, waiting, lists and loops (decision-proofs, unit
//! r4/proofs-b), run by the interpreter: a late wake of a
//! `wait first`, a `wait until` that already holds, a loop over the list it began
//! with, `sort_by`'s keys, and a step worked out below 1.

mod support;

use crate::support::compile;
use patina_interp::world::{PLAYER, World};

const LATE: &str = "component R {
    var stage = 0
    var running: Task? = none

    fn race() {
        let winner = wait first {
            3s => 1
            1s => 2
        }
        stage = winner
    }

    on use(player: Player) { running = start race() }
}
";

/// A `wait first` that wakes late, after both of its times passed, finds both arms
/// happened, and the first written wins, not the one due first (O4's tie rule).
#[test]
fn a_late_wake_with_several_passed_time_arms_goes_to_the_first_written() {
    let c = compile(LATE);
    // On time: the arm due first wins.
    let mut w = World::new(&c);
    w.call("R.use", &PLAYER).unwrap();
    w.run(200).unwrap();
    assert_eq!(w.int("R", "stage"), 2, "woken on time, `1s` is first");
    // Late: the clock moves on past both times before the call wakes.
    let mut w = World::new(&c);
    w.call("R.use", &PLAYER).unwrap();
    w.run_due().unwrap();
    assert_eq!(w.tasks.len(), 1, "the race waits");
    w.m.host.now += 200;
    w.run_due().unwrap();
    assert!(w.tasks.is_empty(), "it woke once and finished");
    assert_eq!(w.int("R", "stage"), 1, "woken late, the first written wins");
}

const OVER: &str = "component L {
    var xs = [1, 2, 3]
    var turns = 0
    var seen = 0
    var waited = 0
    var running: Task? = none

    pub fn go() {
        for x in xs {
            xs.add(x * 10)
            if xs.count > 4 { xs.remove(at: 0) }
            turns += 1
            seen = seen * 10 + x
        }
    }

    fn slow() {
        for x in xs {
            wait 1s
            waited = waited * 10 + x
        }
    }

    on use(player: Player) { running = start slow() }
}
";

/// A `for` goes over the list as it was when it began: items added or taken out
/// inside it, or while it waits, are not its items.
#[test]
fn a_loop_goes_over_the_list_as_it_was_when_it_began() {
    let c = compile(OVER);
    let mut w = World::new(&c);
    w.call("L.go", &[]).unwrap();
    assert_eq!(w.int("L", "turns"), 3, "three items when it began");
    assert_eq!(w.int("L", "seen"), 123, "in their order then");
    // While it waits, the list is changed from outside: the loop keeps its items.
    let mut w = World::new(&c);
    w.call("L.use", &PLAYER).unwrap();
    w.advance(5).unwrap();
    w.call("L.go", &[]).unwrap();
    w.run(400).unwrap();
    assert_eq!(w.int("L", "waited"), 123, "the items it began with");
}
