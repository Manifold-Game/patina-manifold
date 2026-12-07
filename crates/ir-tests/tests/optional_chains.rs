//! An optional chain gives an optional [F11, T8]; an entity is asked for a component
//! with `x.Name?`, `x.Name?.f()` and `if let c = x.Name` [C2]; a var keeps a
//! component (`var kept: Purse? = none`) [M1]; and a case that carries no values
//! compares with `==` beside cases that do [A3]. Run by the interpreter.

mod support;

use crate::support::compile;
use patina_interp::world::{PLAYER, World};

const PURSES: &str = "component Purse {
    var coins = 0

    pub fn add(n: int) {
        coins += n
    }
}

component Trap {
    var out = 0
    var kept: Purse? = none

    pub fn touch(p: Player) {
        if let purse = p.Purse {
            purse.add(1)
            out += 1
        }
        p.Purse?.add(10)
        kept = p.Purse?
        if let k = kept {
            k.add(100)
            out += 1000
        }
    }
}
";

#[test]
fn an_entity_is_asked_for_a_component_it_may_not_carry() {
    let c = compile(PURSES);
    for (carries, out, coins) in [(true, 1001, 111), (false, 0, 0)] {
        let mut w = World::new(&c);
        w.m.host.has = Box::new(move |comp, _| comp == "Purse" && carries);
        w.call("Trap.touch", &PLAYER).unwrap();
        assert_eq!(w.int("Trap", "out"), out, "carries a purse: {carries}");
        assert_eq!(w.int("Purse", "coins"), coins, "carries a purse: {carries}");
        // Each ask is of the player's body.
        let asked: Vec<_> =
            w.m.host
                .log
                .iter()
                .filter(|e| e.name == "patina.has.Purse")
                .collect();
        assert_eq!(asked.len(), 3, "{asked:?}");
        assert!(asked.iter().all(|e| e.args == vec![PLAYER[3]]), "{asked:?}");
    }
}
