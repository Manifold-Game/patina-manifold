//! lang-core-1, item 1: `match` in full (C18), run by the interpreter. Literal
//! patterns over ints, bools and strings; a name for the whole value; patterns inside
//! a case's values (literals, cases, cases with values of their own); `where` on any
//! arm but `else`; `Entity with X` and `Player with X` arms; and a guarded arm whose
//! code waits.

mod support;

use crate::support::compile;
use patina_interp::Val;
use patina_interp::world::World;

const ENTITIES: &str = "component Effects {
    var level = 0
}
component Enemy {
    var hp = 0
}
component Purse {
    var coins = 0
}

component Look {
    fn of(target: Entity) -> int => match target {
        who: Player with Purse => 1
        Player => 2
        foe: Entity with Effects, Enemy => 3
        Entity with Effects => 4
        e where e == target => 5
        else => 6
    }
}
";

#[test]
fn entity_arms_test_what_it_carries() {
    let c = compile(ENTITIES);
    // Handles 10 and 11 are players' bodies; 11 carries a purse. 20 carries
    // effects and an enemy, 21 effects alone, 30 nothing.
    for (handle, want) in [(10, 2), (11, 1), (20, 3), (21, 4), (30, 5)] {
        let mut w = World::new(&c);
        w.m.host.players = Box::new(|h| (h == 10 || h == 11).then_some((h, 1, h)));
        w.m.host.has = Box::new(|comp, h| match comp {
            "Purse" => h == 11,
            "Effects" => h == 20 || h == 21,
            "Enemy" => h == 20,
            _ => false,
        });
        let got = w
            .call("Look.of", &[Val::I64(handle), Val::I64(handle)])
            .unwrap();
        assert_eq!(got[0].i64(), want, "of({handle})");
    }
}
