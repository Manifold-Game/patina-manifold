//! Stage 27, mod reach batch 1: where a creature can stand and go, its home, who
//! draws or sees a place, a placed spawner's control, a spawn's category and game
//! rules, built through every stage against Manifold's real host bundle, and each
//! glue function run on a scripted engine.
//!
//! - `world.can_stand`, `nearest_standable` and `reachable` name a prefab: the glue
//!   asks `archetype-id`, then `nav.profile-of`, and calls the navigation read with
//!   the profile's key; a prefab the world hasn't fails the run;
//! - `entity.home` is `nav.home-of`'s anchor (the cell's middle at its floor) and
//!   `leash` its radius, 0 for none;
//! - `world.watchers` asks `entity.watchers` of a sphere; `seen_by` asks `seen-by`,
//!   the cone in degrees when given; each answers a list of players;
//! - `world.rule_<kind>` reads `game-rules.rule` of the world; `set_rule_<kind>` and
//!   `reset_rule` are `game-rule-writes`', a refusal failing the run;
//! - `entity.set_home`, `walk_to`, `run_spawner` and `configure_spawner` are the
//!   engine's `EntityOp`s; `world.spawn(…, category:)` writes the category into the
//!   engine's `SpawnArchetype`.
//!
//! Fails without an engine.

mod review_backend_support;

use std::cell::RefCell;
use std::rc::Rc;

use patina_host::Value;
use patina_interp::Val;
use patina_manifold::Backend;
use patina_manifold_interp::scripted::Scripted;
use patina_wasm::abi::Types;
use review_backend_support::*;

const NAV: &str = "manifold:entity/nav";
/// Where a test hands the guest a key's bytes.
const KEY: u32 = 3 << 20;

/// A player entry as a test writes it: the peer, the id's halves, and the body's
/// handle and lasting id when it has one.
type Entry = (u64, u64, u64, Option<(u64, u64)>);

/// Each rule written: its key, and the value's core values.
type Written = Rc<RefCell<Vec<(String, Vec<Val>)>>>;

const PROBE: &str = "component Scout {
    var n = 0

    on use(other) {
        let a = world.can_stand(entity.position, for: @game:goblin)
        let b = world.nearest_standable(entity.position, for: @game:goblin, within: 3)
        let c = world.reachable(from: entity.position, to: other.position, for: @game:goblin)
        let h = other.home
        let l = other.leash
        let w = world.watchers(at: entity.position, within: 4m)
        let s = world.seen_by(entity.position, cone: 90deg)
        let yes = world.rule_on(\"game:on\")
        let i = world.rule_int(\"game:count\")
        let f = world.rule_float(\"game:count\")
        let t = world.rule_text(\"game:mood\")
        world.set_rule_int(\"game:count\", to: 3)
        world.set_rule_text(\"game:mood\", to: \"wild\")
        world.set_rule_float(\"game:rate\", to: 0.5)
        world.set_rule_on(\"game:on\", to: true)
        world.reset_rule(\"game:count\")
        n += 1
    }
}
";

fn probe() -> Option<(std::sync::Arc<Backend>, patina_manifold::Linked)> {
    let backend = backend()?;
    let linked = linked(build(&backend, &[("scout.pta", PROBE)]));
    Some((backend, linked))
}

fn iface(backend: &Backend, name: &str) -> String {
    format!("{name}@{}", backend.resolved.version)
}

fn f64_of(v: &Val) -> f64 {
    match v {
        Val::F64(x) => *x,
        other => panic!("an f64 wanted: {other:?}"),
    }
}

fn f32_of(v: &Val) -> f32 {
    match v {
        Val::F32(x) => *x,
        Val::I32(bits) => f32::from_bits(*bits as u32),
        Val::I64(bits) => f32::from_bits(*bits as u32),
        other => panic!("an f32 wanted: {other:?}"),
    }
}

/// A host whose `game:goblin` is dense id 3 (`known` false: none) and walks under
/// `test:walker`.
fn host(backend: &Backend, known: bool) -> Scripted {
    let t = Types::new(&backend.resolve);
    let entity = iface(backend, "manifold:entity/entity");
    let (apo, aok, _) = t
        .result_payload(&t.result_of(&entity, "archetype-id").unwrap())
        .unwrap();
    let (aspo, _) = t.option_payload(&aok.unwrap()).unwrap();
    let nav = iface(backend, NAV);
    let (ppo, _) = t
        .option_payload(&t.result_of(&nav, "profile-of").unwrap())
        .unwrap();
    let mut h = Scripted::new();
    h.on("manifold:entity/entity#archetype-id", move |cx, args| {
        assert_eq!(cx.text(args[0], args[1]), "game:goblin");
        let rp = args[2].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + apo, u8::from(known));
        cx.u32(rp + apo + aspo, 3);
        Ok(vec![])
    });
    h.on("manifold:entity/nav#profile-of", move |cx, args| {
        assert_eq!(args[0].i32(), 3, "the prefab's dense id");
        let rp = args[1].i32() as u32;
        let key = cx.alloc(b"test:walker");
        cx.u8(rp, 1);
        cx.u32(rp + ppo, key);
        cx.u32(rp + ppo + 4, 11);
        Ok(vec![])
    });
    h
}

/// A run with `game:goblin`'s key in the guest's memory.
fn run_with<'m>(linked: &'m patina_manifold::Linked, h: Scripted) -> Run<'m> {
    let mut run = Run::new(linked, h);
    run.m.mem.ensure(KEY + 64);
    run.m.mem.write(KEY, b"game:goblin").unwrap();
    run
}

fn place(x: f64, y: f64, z: f64) -> Vec<Val> {
    vec![Val::F64(x), Val::F64(y), Val::F64(z)]
}

fn goblin() -> [Val; 2] {
    [Val::I32(KEY as i32), Val::I32(11)]
}

/// `can_stand` asks `is-standable` of the place's cell (each coordinate rounded
/// down) with the prefab's profile; a prefab the world hasn't fails the run.
#[test]
fn can_stand_reads_the_cell_for_the_prefabs_profile() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let (po, _, _) = t
        .result_payload(&t.result_of(&iface(&backend, NAV), "is-standable").unwrap())
        .unwrap();
    let mut h = host(&backend, true);
    h.on("manifold:entity/nav#is-standable", move |cx, args| {
        let cell: Vec<i32> = args[2..5].iter().map(|v| v.i32()).collect();
        assert_eq!(cell, vec![1, 64, -3], "the cell, rounded down");
        assert_eq!(cx.text(args[5], args[6]), "test:walker");
        let rp = args[7].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + po, 1);
        Ok(vec![])
    });
    let mut run = run_with(&linked, h);
    let mut args = place(1.5, 64.0, -2.25);
    args.extend(goblin());
    let got = run.call("patina.host.world.can_stand", &args).unwrap();
    assert_eq!(got[0].i32(), 1);

    let mut run = run_with(&linked, host(&backend, false));
    assert!(run.call("patina.host.world.can_stand", &args).is_err());
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(why.contains("this world has no such prefab"), "{why}");
}

/// `nearest_standable` gives the cell's middle at its floor, or none; `within` is
/// held to a byte.
#[test]
fn nearest_standable_is_the_cells_middle() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let ret = t
        .result_of(&iface(&backend, NAV), "nearest-standable")
        .unwrap();
    let (po, ok, _) = t.result_payload(&ret).unwrap();
    let (opo, cell) = t.option_payload(&ok.unwrap()).unwrap();
    let offs: Vec<u32> = ["x", "y", "z"]
        .iter()
        .map(|f| t.field(&cell, f).unwrap().0)
        .collect();
    let found = Rc::new(RefCell::new(true));
    let f = Rc::clone(&found);
    let mut h = host(&backend, true);
    h.on("manifold:entity/nav#nearest-standable", move |cx, args| {
        assert_eq!(f64_of(&args[2]), 4.0);
        assert_eq!(cx.text(args[5], args[6]), "test:walker");
        assert_eq!(args[7].i32(), 255, "a radius held to a byte");
        let rp = args[8].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + po, u8::from(*f.borrow()));
        for (o, v) in offs.iter().zip([4i32, 70, -9]) {
            cx.u32(rp + po + opo + o, v as u32);
        }
        Ok(vec![])
    });
    let mut run = run_with(&linked, h);
    let mut args = place(4.0, 70.0, -8.5);
    args.extend(goblin());
    args.push(Val::I64(1000));
    let got = run
        .call("patina.host.world.nearest_standable", &args)
        .unwrap();
    assert_eq!(got[0].i32(), 1);
    let at: Vec<f64> = got[1..].iter().map(f64_of).collect();
    assert_eq!(at, vec![4.5, 70.0, -8.5]);
    *found.borrow_mut() = false;
    let got = run
        .call("patina.host.world.nearest_standable", &args)
        .unwrap();
    assert_eq!(got[0].i32(), 0, "none standable");
}

/// `reachable` is the engine's answer as the prelude's `Reach`; a refusal fails the
/// run.
#[test]
fn reachable_is_the_engines_answer() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let (po, _, _) = t
        .result_payload(&t.result_of(&iface(&backend, NAV), "reachable").unwrap())
        .unwrap();
    let refuse = Rc::new(RefCell::new(false));
    let r = Rc::clone(&refuse);
    let mut h = host(&backend, true);
    h.on("manifold:entity/nav#reachable", move |cx, args| {
        let from: Vec<f64> = args[2..5].iter().map(f64_of).collect();
        let to: Vec<f64> = args[5..8].iter().map(f64_of).collect();
        assert_eq!((from, to), (vec![1.0, 2.0, 3.0], vec![9.0, 2.0, 3.0]));
        let rp = args[10].i32() as u32;
        // Refused: unknown-profile.
        cx.u8(rp, u8::from(*r.borrow()));
        cx.u8(rp + po, 2);
        Ok(vec![])
    });
    let mut run = run_with(&linked, h);
    let mut args = place(1.0, 2.0, 3.0);
    args.extend(place(9.0, 2.0, 3.0));
    args.extend(goblin());
    let got = run.call("patina.host.world.reachable", &args).unwrap();
    assert_eq!(got[0].i32(), 2, "unknown");
    *refuse.borrow_mut() = true;
    assert!(run.call("patina.host.world.reachable", &args).is_err());
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(
        why.contains("whether the way is open was not read"),
        "{why}"
    );
}

/// `home` is the anchor cell's middle at its floor, `leash` its radius; none and 0
/// without a home.
#[test]
fn home_and_leash_are_home_of() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let ret = t.result_of(&iface(&backend, NAV), "home-of").unwrap();
    let (hpo, home) = t.option_payload(&ret).unwrap();
    let (anchor_at, anchor) = t.field(&home, "anchor").unwrap();
    let (radius_at, _) = t.field(&home, "radius").unwrap();
    let offs: Vec<u32> = ["x", "y", "z"]
        .iter()
        .map(|f| t.field(&anchor, f).unwrap().0)
        .collect();
    let has = Rc::new(RefCell::new(true));
    let hh = Rc::clone(&has);
    let mut h = Scripted::new();
    h.on("manifold:entity/nav#home-of", move |cx, args| {
        assert_eq!(args[0].i64(), 7, "the creature's handle");
        let rp = args[1].i32() as u32;
        cx.u8(rp, u8::from(*hh.borrow()));
        for (o, v) in offs.iter().zip([-2i32, 64, 5]) {
            cx.u32(rp + hpo + anchor_at + o, v as u32);
        }
        cx.u32(rp + hpo + radius_at, 48 | 0xABCD_0000);
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let home = run.call("patina.host.entity.home", &[Val::I64(7)]).unwrap();
    assert_eq!(home[0].i32(), 1);
    let at: Vec<f64> = home[1..].iter().map(f64_of).collect();
    assert_eq!(at, vec![-1.5, 64.0, 5.5]);
    let leash = run
        .call("patina.host.entity.leash", &[Val::I64(7)])
        .unwrap();
    assert_eq!(leash[0].i64(), 48, "the radius's sixteen bits");
    *has.borrow_mut() = false;
    let home = run.call("patina.host.entity.home", &[Val::I64(7)]).unwrap();
    assert_eq!(home[0].i32(), 0);
    let leash = run
        .call("patina.host.entity.leash", &[Val::I64(7)])
        .unwrap();
    assert_eq!(leash[0].i64(), 0);
}

/// `watchers` asks of a sphere and `seen_by` of a place and a cone in degrees: each
/// a list of players, a body 0 for one without.
#[test]
fn watchers_and_seen_by_are_lists_of_players() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let entity = iface(&backend, "manifold:entity/entity");
    let ret = t.result_of(&entity, "watchers").unwrap();
    let (po, ok, _) = t.result_payload(&ret).unwrap();
    let entry = t.list_element(&ok.unwrap()).unwrap();
    let size = t.size(&entry) as usize;
    let (player_at, player) = t.field(&entry, "player").unwrap();
    let (peer_at, _) = t.field(&player, "peer").unwrap();
    let (id_at, id) = t.field(&player, "id").unwrap();
    let (hi_at, _) = t.field(&id, "high").unwrap();
    let (lo_at, _) = t.field(&id, "low").unwrap();
    let (body_at, body) = t.field(&entry, "body").unwrap();
    let (bpo, eref) = t.option_payload(&body).unwrap();
    let (ent_at, _) = t.field(&eref, "entity").unwrap();
    let (eid_at, _) = t.field(&eref, "id").unwrap();
    let sphere = t
        .case(&t.param_of(&entity, "watchers", "shape").unwrap(), "sphere")
        .unwrap();
    let table = move |rows: &[Entry]| {
        let mut out = vec![0u8; rows.len() * size];
        for (i, (peer, hi, lo, body)) in rows.iter().enumerate() {
            let e = &mut out[i * size..(i + 1) * size];
            let mut put = |at: u32, v: u64| {
                e[at as usize..at as usize + 8].copy_from_slice(&v.to_le_bytes());
            };
            put(player_at + peer_at, *peer);
            put(player_at + id_at + hi_at, *hi);
            put(player_at + id_at + lo_at, *lo);
            if let Some((ent, eid)) = body {
                put(body_at + bpo + ent_at, *ent);
                put(body_at + bpo + eid_at, *eid);
                e[body_at as usize] = 1;
            }
        }
        out
    };
    let mut h = Scripted::new();
    let rows = table;
    h.on("manifold:entity/entity#watchers", move |cx, args| {
        assert_eq!(args[2].i32(), sphere as i32, "a sphere");
        assert_eq!(f64_of(&args[3]), 1.0);
        assert_eq!(f32_of(&args[6]), 4.0, "its radius");
        let rp = args[args.len() - 1].i32() as u32;
        cx.list_at(
            rp,
            0,
            po,
            &rows(&[(1, 2, 3, Some((40, 41))), (5, 6, 7, None)]),
        );
        // The list's length counts entries, not bytes.
        cx.u32(rp + po + 4, 2);
        Ok(vec![])
    });
    h.on("manifold:entity/entity#seen-by", move |cx, args| {
        assert_eq!(args[5].i32(), 1, "a cone given");
        assert!((f32_of(&args[6]) - 90.0).abs() < 1e-4, "in degrees");
        let rp = args[args.len() - 1].i32() as u32;
        cx.list_at(rp, 0, po, &table(&[(8, 9, 10, Some((50, 51)))]));
        cx.u32(rp + po + 4, 1);
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let mut args = place(1.0, 2.0, 3.0);
    args.push(Val::F64(4.0));
    let got = run.call("patina.host.world.watchers", &args).unwrap();
    assert_eq!(got[1].i32(), 2);
    let read = |run: &mut Run<'_>, ptr: i32, n: usize| -> Vec<i64> {
        let bytes = run
            .m
            .mem
            .read(ptr as u32, (n * 40) as u32)
            .unwrap()
            .to_vec();
        bytes
            .chunks(8)
            .map(|c| i64::from_le_bytes(c.try_into().unwrap()))
            .collect()
    };
    assert_eq!(
        read(&mut run, got[0].i32(), 2),
        vec![1, 2, 3, 40, 41, 5, 6, 7, 0, 0]
    );
    let mut args = place(1.0, 2.0, 3.0);
    args.extend([Val::I32(1), Val::F64(std::f64::consts::FRAC_PI_2)]);
    let got = run.call("patina.host.world.seen_by", &args).unwrap();
    assert_eq!(got[1].i32(), 1);
    assert_eq!(read(&mut run, got[0].i32(), 1), vec![8, 9, 10, 50, 51]);
}

/// A rule reads as the kind asked (an int as a float too; another kind as nothing);
/// a write is `set-rule` of the world with the value's case, a refusal failing the
/// run in the engine's words; a reset is `reset-rule`.
#[test]
fn rules_are_read_and_written_by_kind() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let rules = iface(&backend, "manifold:world/game-rules");
    let ret = t.result_of(&rules, "rule").unwrap();
    let (vpo, value) = t.option_payload(&ret).unwrap();
    let payload = vpo + t.variant_payload(&value).unwrap();
    let case = |name: &str| t.case(&value, name).unwrap() as u8;
    let (int_case, text_case) = (case("int"), case("text"));
    let mut h = Scripted::new();
    h.on("manifold:world/game-rules#rule", move |cx, args| {
        assert_eq!(args[0].i32(), 0, "the world's value");
        let key = cx.text(args[3], args[4]);
        let rp = args[5].i32() as u32;
        cx.u8(rp, 1);
        match key.as_str() {
            "game:count" => {
                cx.u8(rp + vpo, int_case);
                cx.u64(rp + payload, 12);
            }
            _ => {
                let at = cx.alloc(b"calm");
                cx.u8(rp + vpo, text_case);
                cx.u32(rp + payload, at);
                cx.u32(rp + payload + 4, 4);
            }
        }
        Ok(vec![])
    });
    let writes: Written = Default::default();
    let w = Rc::clone(&writes);
    let refuse = Rc::new(RefCell::new(false));
    let r = Rc::clone(&refuse);
    h.on(
        "manifold:world/game-rule-writes#set-rule",
        move |cx, args| {
            let key = cx.text(args[3], args[4]);
            w.borrow_mut().push((key, args[5..args.len() - 1].to_vec()));
            let rp = args[args.len() - 1].i32() as u32;
            cx.u8(rp, u8::from(*r.borrow()));
            // `not-own`, when refused.
            cx.u8(rp + 4, 1);
            Ok(vec![])
        },
    );
    h.on("manifold:world/game-rule-writes#reset-rule", ok);
    let mut run = Run::new(&linked, h);
    let key = |run: &mut Run<'_>, k: &str| {
        run.m.mem.ensure(KEY + 64);
        run.m.mem.write(KEY, k.as_bytes()).unwrap();
        vec![Val::I32(KEY as i32), Val::I32(k.len() as i32)]
    };
    let k = key(&mut run, "game:count");
    let got = run.call("patina.host.world.rule.int", &k).unwrap();
    assert_eq!(got[0].i64(), 12);
    let got = run.call("patina.host.world.rule.float", &k).unwrap();
    assert_eq!(f64_of(&got[0]), 12.0, "an int rule reads as a float");
    let got = run.call("patina.host.world.rule.on", &k).unwrap();
    assert_eq!(got[0].i32(), 0, "another kind reads as nothing");
    let k = key(&mut run, "game:mood");
    let got = run.call("patina.host.world.rule.text", &k).unwrap();
    let text = run
        .m
        .mem
        .read(got[0].i32() as u32, got[1].i32() as u32)
        .unwrap()
        .to_vec();
    assert_eq!(text, b"calm");

    let k = key(&mut run, "game:count");
    let mut args = k.clone();
    args.push(Val::I64(3));
    run.call("patina.host.world.set_rule.int", &args).unwrap();
    let mut args = k.clone();
    args.push(Val::F64(0.5));
    run.call("patina.host.world.set_rule.float", &args).unwrap();
    let mut args = k.clone();
    args.push(Val::I32(1));
    run.call("patina.host.world.set_rule.on", &args).unwrap();
    {
        let writes = writes.borrow();
        let value_case = |name: &str| {
            let v = t
                .param_of(
                    &iface(&backend, "manifold:world/game-rule-writes"),
                    "set-rule",
                    "value",
                )
                .unwrap();
            t.case(&v, name).unwrap() as i32
        };
        assert_eq!(writes[0].0, "game:count");
        assert_eq!(writes[0].1[0].i32(), value_case("int"));
        assert_eq!(writes[0].1[1].i64(), 3);
        assert_eq!(writes[1].1[0].i32(), value_case("float"));
        assert_eq!(f32_of(&writes[1].1[1]), 0.5);
        assert_eq!(writes[2].1[0].i32(), value_case("bool"));
        assert_eq!(writes[2].1[1].i64() as i32, 1);
    }
    run.call("patina.host.world.reset_rule", &k).unwrap();
    assert_eq!(
        run.host()
            .asked("manifold:world/game-rule-writes#reset-rule")
            .len(),
        1
    );
    *refuse.borrow_mut() = true;
    let mut args = k.clone();
    args.push(Val::I64(3));
    assert!(run.call("patina.host.world.set_rule.int", &args).is_err());
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(why.contains("the rule was not set"), "{why}");
}

const KEEPER: &str = "component Keeper {
    sync var n = 0
    on use(other) {
        other.set_home(at: 2m * .east, leash: 24)
        other.set_home(at: none)
        other.walk_to(goal: 2m * .east, speed: 0.5)
        other.walk_to(goal: none)
        other.run_spawner(.spawn_all)
        other.configure_spawner(max_alive: 3, every: 2s, leash: 40)
        other.configure_spawner(leash: 70000)
        world.spawn(@game:goblin, at: 2m * .east, category: @game:horde)
        n += 1
    }
}
";

/// A home, a walk and a spawner's control are the engine's `EntityOp`s on the entity
/// by its handle, submitted as the mod; a spawn's category is written into its
/// `SpawnArchetype`.
#[test]
fn home_walk_spawner_and_category_reach_the_engine() {
    let Some(backend) = backend() else { return };
    let mut a = assets();
    a.add("spawn_category", "game:horde");
    let linked = linked(build_with(&backend, &[("keeper.pta", KEEPER)], a));
    let t = Types::new(&backend.resolve);
    let entity = iface(&backend, "manifold:entity/entity");
    let (apo, aok, _) = t
        .result_payload(&t.result_of(&entity, "archetype-id").unwrap())
        .unwrap();
    let (aspo, _) = t.option_payload(&aok.unwrap()).unwrap();
    let (rpo, _, _) = t
        .result_payload(&t.result_of(&entity, "reserve-ids").unwrap())
        .unwrap();
    let ops: Rc<RefCell<Vec<Vec<u8>>>> = Default::default();
    let me = (4u64, 40u64);
    let mut h = Scripted::new();
    h.parts.insert((me.0, part("keeper")), vec![]);
    h.parts.insert(
        (me.0, part("keeper--public")),
        Bytes::default().int(0).done(),
    );
    h.on("manifold:entity/entity#archetype-id", move |cx, args| {
        let rp = args[2].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + apo, 1);
        cx.u32(rp + apo + aspo, 3);
        Ok(vec![])
    });
    h.on("manifold:entity/entity#reserve-ids", move |cx, args| {
        let rp = args[1].i32() as u32;
        cx.list_at(rp, 0, rpo, &77u64.to_le_bytes());
        Ok(vec![])
    });
    h.on("manifold:world/world-time#tick-rate", |_, _| {
        Ok(vec![Val::I32(30)])
    });
    h.on("manifold:entity/entity#check-ops", ok);
    let seen = Rc::clone(&ops);
    h.on("manifold:entity/entity#submit", move |cx, args| {
        let n = args.len();
        let bytes = cx.bytes(args[n - 3], args[n - 2]);
        let len = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(len + 4, bytes.len(), "one op, framed");
        seen.borrow_mut().push(bytes[4..].to_vec());
        ok(cx, args)
    });
    let user = (7, 70);
    let mut run = Run::new(&linked, h);
    run.dispatch("Keeper", "use", me, user).unwrap();
    let decoded: Vec<Value> = ops
        .borrow()
        .iter()
        .map(|op| {
            patina_host::value::decode(
                &backend.bundle.schemas,
                &patina_host::schema::Ty::Ref("EntityOp".into()),
                op,
            )
            .expect("an EntityOp")
        })
        .collect();
    assert_eq!(decoded.len(), 8, "{decoded:#?}");
    let op = |i: usize| match &decoded[i] {
        Value::Variant(name, Some(inner)) => (name.clone(), inner.as_ref().clone()),
        other => panic!("a variant: {other:?}"),
    };
    let target = |v: &Value| match v.field("target") {
        Some(Value::Variant(name, Some(h))) if name == "Entity" => uint(h),
        other => panic!("an entity target: {other:?}"),
    };
    let some = |v: Option<&Value>| match v {
        Some(Value::Option(Some(inner))) => inner.as_ref().clone(),
        other => panic!("a value: {other:?}"),
    };

    let (name, v) = op(0);
    assert_eq!(name, "SetHome");
    assert_eq!(target(&v), user.0);
    let home = some(v.field("home"));
    assert_eq!(uint(at(&home, "radius")), 24);
    let anchor = at(&home, "anchor");
    assert_eq!(
        format!("{anchor:?}").matches("Int(").count(),
        3,
        "{anchor:?}"
    );
    let (_, v) = op(1);
    assert_eq!(v.field("home"), Some(&Value::Option(None)));

    let (name, v) = op(2);
    assert_eq!(name, "WalkTo");
    assert_eq!(uint(at(&v, "speed_percent")), 50);
    assert!(matches!(v.field("goal"), Some(Value::Option(Some(_)))));
    let (_, v) = op(3);
    assert_eq!(v.field("goal"), Some(&Value::Option(None)));
    assert_eq!(uint(at(&v, "speed_percent")), 100);

    let (name, v) = op(4);
    assert_eq!(name, "ControlSpawner");
    assert_eq!(
        v.field("control"),
        Some(&Value::Variant("SpawnAll".into(), None))
    );
    let settings = |v: &Value| match v.field("control") {
        Some(Value::Variant(name, Some(s))) if name == "Configure" => s.as_ref().clone(),
        other => panic!("a configure: {other:?}"),
    };
    let (_, v) = op(5);
    let s = settings(&v);
    assert_eq!(uint(&some(s.field("max_alive"))), 3);
    assert_eq!(
        uint(&some(s.field("cadence_ticks"))),
        60,
        "2s at 30 a second"
    );
    assert_eq!(uint(&some(s.field("leash"))), 40);
    let (_, v) = op(6);
    let s = settings(&v);
    assert_eq!(s.field("max_alive"), Some(&Value::Option(None)));
    assert_eq!(s.field("cadence_ticks"), Some(&Value::Option(None)));
    assert_eq!(uint(&some(s.field("leash"))), 65_535, "held to a u16");

    let (name, v) = op(7);
    assert_eq!(name, "SpawnAs");
    let spawn = v.field("spawn").expect("a spawn").clone();
    assert_eq!(
        spawn.field("category"),
        Some(&Value::Option(Some(Box::new(Value::Str(
            "game:horde".into()
        )))))
    );
}
