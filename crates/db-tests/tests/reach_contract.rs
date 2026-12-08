//! Stage 26, mod reach: what the engine's contract offered that scripts could not
//! reach, built through every stage against Manifold's real host bundle, and each
//! glue function run on a scripted engine.
//!
//! - `entity.yaw`, `pitch` and `look` are the row's pose (`read-entities`, pose); a
//!   gone entity fails the run, as `position` does; `look` is the unit vector of the
//!   engine's yaw and pitch (yaw 0 looks along -z, a positive yaw turns left);
//! - `entity.alive` is the row's state without the dead flag, false for a gone
//!   entity; `entity.kind` is `archetype-key` of the row's archetype, none for a gone
//!   entity;
//! - `world.tick`, `tick_rate`, `seed` and `downtime` are `world-time`'s, the last in
//!   seconds; `clock.daylight` is the sun's light, 1 with no day;
//! - `player.allied(with:)` is `teams.allied` of the two ids; `entity.send_to(…)` is
//!   `send-entity`; `brain.hold_look(at:)` is `hold-look`; `inventory.slots` adds up
//!   the layout's sections, a balance section left out;
//! - `world.play_particles` is `effect-cues.play` with handle 0; `start_particles`
//!   plays with a handle of the mod's own (top bit set, differing per start) that
//!   `stop` ends;
//! - `world.spawn(…, facing:, variant:)` writes them into the engine's
//!   `SpawnArchetype`; a spawn that names neither keeps the plain spawn's code.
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

/// One `effect-cues.play`: the effect's key, whether it follows an entity, the entity,
/// the scale and the handle.
type Played = (String, bool, u64, f32, u64);

const ROWS: &str = "manifold:entity/entity#read-entities";
const KEY_OF: &str = "manifold:entity/entity#archetype-key";
const PLAY: &str = "manifold:render/effect-cues#play";
const STOP: &str = "manifold:render/effect-cues#stop";

/// The probe's entity: its handle and lasting id.
const ME: (u64, u64) = (4, 40);
const YAW: f32 = 0.75;
const PITCH: f32 = -0.25;

const PROBE: &str = "type Creature = Entity with Brain

component Probe {
    var n = 0

    on use(user: Player) {
        let y = entity.yaw
        let p = entity.pitch
        let lk = entity.look
        let a = entity.alive
        let k = entity.kind
        let t = world.tick
        let r = world.tick_rate
        let s = world.seed
        let d = world.downtime
        let dl = world.clock.daylight
        let al = user.allied(with: user)
        let slots = user.inventory.slots
        entity.send_to(world.space, at: entity.position)
        if let c: Creature = user.entity_within(8m) {
            c.Brain.hold_look(at: entity.position)
        }
        world.play_particles(@game:sparks, at: entity.position, follow: entity)
        let lp = world.start_particles(@game:sparks, at: entity.position, scale: 2.0)
        lp.stop()
        n += 1
    }
}
";

fn probe_assets() -> patina_sema::Assets {
    let mut a = assets();
    a.add("particles", "game:sparks");
    a
}

fn probe() -> Option<(std::sync::Arc<Backend>, patina_manifold::Linked)> {
    let backend = backend()?;
    let linked = linked(build_with(
        &backend,
        &[("probe.pta", PROBE)],
        probe_assets(),
    ));
    Some((backend, linked))
}

/// One row (of the entity `ME`) of `read-entities` for the fields asked: its pose,
/// its archetype (dense id 3) or its state (`state`); `gone`, no row.
fn rows(fields: i32, state: u64, gone: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if gone {
        out.extend(0u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        return out;
    }
    out.extend(1u32.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend([0u8; 16]);
    out.extend(ME.0.to_le_bytes());
    out.extend(ME.1.to_le_bytes());
    out.extend((fields as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    if fields & 1 != 0 {
        out.extend(0u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        for x in [1.0f64, 2.0, 3.0] {
            out.extend(x.to_le_bytes());
        }
        out.extend(YAW.to_le_bytes());
        out.extend(PITCH.to_le_bytes());
    } else if fields & 4 != 0 {
        out.extend(3u32.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend([0u8; 2]);
    } else if fields & 64 != 0 {
        out.extend(state.to_le_bytes());
    }
    out
}

/// A host whose entity rows are `ME`'s (no rows when `gone`), its state `state`,
/// and its archetype `game:goblin`.
fn host(backend: &Backend, state: u64, gone: bool) -> Scripted {
    let mut h = Scripted::new();
    let t = Types::new(&backend.resolve);
    let v = &backend.resolved.version;
    let entity = format!("manifold:entity/entity@{v}");
    let (rpo, _, _) = t
        .result_payload(&t.result_of(&entity, "read-entities").unwrap())
        .unwrap();
    h.on(ROWS, move |cx, args| {
        let rp = args[args.len() - 1].i32() as u32;
        let fields = args[2].i32();
        cx.list_at(rp, 0, rpo, &rows(fields, state, gone));
        Ok(vec![])
    });
    let ret = t.result_of(&entity, "archetype-key").unwrap();
    let (kpo, ok, _) = t.result_payload(&ret).unwrap();
    let (spo, _) = t.option_payload(&ok.unwrap()).unwrap();
    h.on(KEY_OF, move |cx, args| {
        assert_eq!(args[0].i32(), 3, "the row's archetype");
        let rp = args[1].i32() as u32;
        let key = cx.alloc(b"game:goblin");
        cx.u8(rp, 0);
        cx.u8(rp + kpo, 1);
        cx.u32(rp + kpo + spo, key);
        cx.u32(rp + kpo + spo + 4, 11);
        Ok(vec![])
    });
    h
}

fn f64_of(v: &Val) -> f64 {
    match v {
        Val::F64(x) => *x,
        other => panic!("an f64 wanted: {other:?}"),
    }
}

/// `yaw` and `pitch` are the row's angles; `look` is their unit vector, as the
/// engine turns a body.
#[test]
fn yaw_pitch_and_look_are_the_rows_pose() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let mut run = Run::new(&linked, host(&backend, 0, false));
    let yaw = run
        .call("patina.host.entity.yaw", &[Val::I64(ME.0 as i64)])
        .unwrap();
    assert_eq!(f64_of(&yaw[0]), f64::from(YAW));
    let pitch = run
        .call("patina.host.entity.pitch", &[Val::I64(ME.0 as i64)])
        .unwrap();
    assert_eq!(f64_of(&pitch[0]), f64::from(PITCH));
    let look = run
        .call("patina.host.entity.look", &[Val::I64(ME.0 as i64)])
        .unwrap();
    let (y, p) = (f64::from(YAW), f64::from(PITCH));
    let want = [-y.sin() * p.cos(), p.sin(), -y.cos() * p.cos()];
    for (got, want) in look.iter().zip(want) {
        assert!(
            (f64_of(got) - want).abs() < 1e-12,
            "{look:?} against {want}"
        );
    }
    // A gone entity has no look: the run fails, saying so.
    let mut run = Run::new(&linked, host(&backend, 0, true));
    assert!(run.call("patina.host.entity.yaw", &[Val::I64(9)]).is_err());
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(why.contains("the entity is gone"), "{why}");
}

/// `alive` is the state without the dead flag; a gone entity is not alive.
#[test]
fn alive_is_the_state_without_the_dead_flag() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let alive = |state: u64, gone: bool| {
        let mut run = Run::new(&linked, host(&backend, state, gone));
        run.call("patina.host.entity.alive", &[Val::I64(ME.0 as i64)])
            .unwrap()[0]
            .i32()
    };
    assert_eq!(alive(1 | 4, false), 1, "an agent, persistent");
    assert_eq!(alive(1 | 16, false), 0, "dead");
    assert_eq!(alive(0, true), 0, "gone");
}

/// `kind` is the key of the row's archetype; none for a gone entity.
#[test]
fn kind_is_the_rows_archetype_key() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let mut run = Run::new(&linked, host(&backend, 0, false));
    let kind = run
        .call("patina.host.entity.kind", &[Val::I64(ME.0 as i64)])
        .unwrap();
    assert_eq!(kind[0].i32(), 1, "some kind");
    let key = run
        .m
        .mem
        .read(kind[1].i32() as u32, kind[2].i32() as u32)
        .unwrap()
        .to_vec();
    assert_eq!(key, b"game:goblin");
    let mut run = Run::new(&linked, host(&backend, 0, true));
    let kind = run.call("patina.host.entity.kind", &[Val::I64(9)]).unwrap();
    assert_eq!(kind[0].i32(), 0, "a gone entity is of no kind");
    assert!(run.host().asked(KEY_OF).is_empty());
}

/// The world's clock, seed and downtime are `world-time`'s; the sky's light is the
/// sun's, 1 with no day.
#[test]
fn the_worlds_clock_is_world_times() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let iface = format!("manifold:world/world-time@{}", backend.resolved.version);
    let ret = t.result_of(&iface, "sun-of").unwrap();
    let (spo, sun) = t.option_payload(&ret).unwrap();
    let (light, _) = t.field(&sun, "light").unwrap();
    let mut h = host(&backend, 0, false);
    h.on("manifold:world/world-time#tick", |_, _| {
        Ok(vec![Val::I64(1234)])
    });
    h.on("manifold:world/world-time#tick-rate", |_, _| {
        Ok(vec![Val::I32(30)])
    });
    h.on("manifold:world/world-time#seed", |_, _| {
        Ok(vec![Val::I64(-5)])
    });
    h.on("manifold:world/world-time#downtime-ms", |_, _| {
        Ok(vec![Val::I64(2500)])
    });
    let day = Rc::new(RefCell::new(true));
    let d = Rc::clone(&day);
    h.on("manifold:world/world-time#sun-of", move |cx, args| {
        let rp = args[args.len() - 1].i32() as u32;
        cx.u8(rp, u8::from(*d.borrow()));
        cx.u32(rp + spo + light, 0.25f32.to_bits());
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let one = |run: &mut Run<'_>, name: &str| run.call(name, &[]).unwrap()[0];
    assert_eq!(one(&mut run, "patina.host.world.tick").i64(), 1234);
    assert_eq!(one(&mut run, "patina.host.world.tick_rate").i64(), 30);
    assert_eq!(one(&mut run, "patina.host.world.seed").i64(), -5);
    assert_eq!(f64_of(&one(&mut run, "patina.host.world.downtime")), 2.5);
    assert_eq!(f64_of(&one(&mut run, "patina.host.clock.daylight")), 0.25);
    *day.borrow_mut() = false;
    assert_eq!(f64_of(&one(&mut run, "patina.host.clock.daylight")), 1.0);
}

/// `allied` asks `teams.allied` of the two players' ids; `send_to` and `hold_look`
/// are `send-entity` and `hold-look` of the entity's handle, a refusal failing the
/// run.
#[test]
fn allied_send_and_hold_look_are_the_engines() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let mut h = host(&backend, 0, false);
    h.on("manifold:entity/teams#allied", |_, args| {
        let ids: Vec<i64> = args.iter().map(|a| a.i64()).collect();
        assert_eq!(ids, vec![1, 2, 3, 4], "the two ids' halves");
        Ok(vec![Val::I32(1)])
    });
    let refuse = Rc::new(RefCell::new(false));
    let r = Rc::clone(&refuse);
    h.on(
        "manifold:world/world-spaces#send-entity",
        move |cx, args| {
            assert_eq!(args[0].i64(), ME.0 as i64, "the entity's handle");
            assert_eq!(
                (args[1].i64(), args[2].i64()),
                (1, 6),
                "a runtime world, (1, 6)"
            );
            assert_eq!(args[3].i32(), 1, "a place given");
            assert_eq!(f64_of(&args[4]), 7.0);
            let rp = args[args.len() - 1].i32() as u32;
            cx.u8(rp, u8::from(*r.borrow()));
            Ok(vec![])
        },
    );
    h.on("manifold:entity/brain#hold-look", |cx, args| {
        assert_eq!(args[0].i64(), ME.0 as i64);
        assert_eq!(args[1].i32(), 0, "let go");
        ok(cx, args)
    });
    let mut run = Run::new(&linked, h);
    // The glue takes the two ids' halves alone.
    let allied = run.call(
        "patina.host.player.allied",
        &[Val::I64(1), Val::I64(2), Val::I64(3), Val::I64(4)],
    );
    assert_eq!(allied.unwrap()[0].i32(), 1);
    let send = [
        Val::I64(ME.0 as i64),
        Val::I64(7),
        Val::I32(1),
        Val::F64(7.0),
        Val::F64(0.0),
        Val::F64(0.0),
    ];
    run.call("patina.host.entity.send_to", &send).unwrap();
    *refuse.borrow_mut() = true;
    assert!(run.call("patina.host.entity.send_to", &send).is_err());
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(why.contains("the entity wasn't sent"), "{why}");
    run.call(
        "patina.host.brain.hold_look",
        &[
            Val::I64(ME.0 as i64),
            Val::I32(0),
            Val::F64(0.0),
            Val::F64(0.0),
            Val::F64(0.0),
        ],
    )
    .unwrap();
    assert_eq!(run.host().asked("manifold:entity/brain#hold-look").len(), 1);
}

/// `slots` adds up the layout's sections, a balance section left out.
#[test]
fn slots_add_up_the_layouts_sections() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let iface = format!("manifold:item/containers@{}", backend.resolved.version);
    let ret = t.result_of(&iface, "layout").unwrap();
    let (po, ok, _) = t.result_payload(&ret).unwrap();
    let (sections_off, sections) = t.field(&ok.unwrap(), "sections").unwrap();
    let section = t.list_element(&sections).unwrap();
    let size = t.size(&section) as usize;
    let (slots_off, _) = t.field(&section, "slots").unwrap();
    let (balance_off, _) = t.field(&section, "balance").unwrap();
    let mut h = host(&backend, 0, false);
    h.on("manifold:item/containers#layout", move |cx, args| {
        let rp = args[args.len() - 1].i32() as u32;
        let mut table = vec![0u8; 3 * size];
        for (i, (slots, balance)) in [(9u32, false), (4, true), (27, false)].iter().enumerate() {
            let e = &mut table[i * size..(i + 1) * size];
            e[slots_off as usize..slots_off as usize + 4].copy_from_slice(&slots.to_le_bytes());
            e[balance_off as usize] = u8::from(*balance);
        }
        let at = cx.alloc(&table);
        cx.u8(rp, 0);
        cx.u32(rp + po + sections_off, at);
        cx.u32(rp + po + sections_off + 4, 3);
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let n = run
        .call(
            "patina.host.inventory.slots",
            &[Val::I64(ME.0 as i64), Val::I64(ME.1 as i64)],
        )
        .unwrap();
    assert_eq!(n[0].i64(), 36);
}

/// Particles from server code: `play` with handle 0 (following the entity given);
/// a loop with a nonzero handle of the mod's own, a new one each start, that `stop`
/// ends.
#[test]
fn server_particles_are_effect_cues() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let played: Rc<RefCell<Vec<Played>>> = Default::default();
    let stopped: Rc<RefCell<Vec<u64>>> = Default::default();
    let mut h = host(&backend, 0, false);
    h.on("manifold:world/world-time#tick", |_, _| {
        Ok(vec![Val::I64(500)])
    });
    let p = Rc::clone(&played);
    h.on(PLAY, move |cx, args| {
        assert_eq!(args.len(), 16, "the effect's flat values");
        let scale = match args[10] {
            Val::F32(x) => x,
            ref other => panic!("an f32 scale: {other:?}"),
        };
        p.borrow_mut().push((
            cx.text(args[0], args[1]),
            args[5].i32() != 0,
            args[6].i64() as u64,
            scale,
            args[15].i64() as u64,
        ));
        Ok(vec![])
    });
    let s = Rc::clone(&stopped);
    h.on(STOP, move |_, args| {
        s.borrow_mut().push(args[0].i64() as u64);
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    // The effect's key, where a test hands the guest bytes.
    let key = 3u32 << 20;
    run.m.mem.ensure(key + 64);
    run.m.mem.write(key, b"game:sparks").unwrap();
    let args = |follow: bool| {
        vec![
            Val::I32(key as i32),
            Val::I32(11),
            Val::F64(1.0),
            Val::F64(2.0),
            Val::F64(3.0),
            Val::F64(2.0),
            Val::I32(i32::from(follow)),
            Val::I64(ME.0 as i64),
            Val::I64(ME.1 as i64),
        ]
    };
    run.call("patina.host.world.play_particles", &args(true))
        .unwrap();
    let a = run
        .call("patina.host.world.start_particles", &args(false))
        .unwrap()[0]
        .i64() as u64;
    let b = run
        .call("patina.host.world.start_particles", &args(false))
        .unwrap()[0]
        .i64() as u64;
    run.call("patina.host.effect_loop.stop", &[Val::I64(a as i64)])
        .unwrap();
    let played = played.borrow();
    assert_eq!(played[0], ("game:sparks".into(), true, ME.0, 2.0, 0));
    assert!(!played[1].1, "a loop that follows nothing");
    assert_eq!(played[1].4, a);
    assert!(
        a >> 63 == 1 && b >> 63 == 1,
        "a loop's handle has its top bit set"
    );
    assert_ne!(a, b, "two loops started in one tick differ");
    assert_eq!(*stopped.borrow(), vec![a]);
}

const NEST: &str = "component Nest {
    sync var n = 0
    on use(other) {
        world.spawn(@game:goblin, at: 2m * .east, facing: 90deg, variant: \"big\")
        world.spawn(@game:goblin, at: 2m * .east)
        n += 1
    }
}
";

/// A spawn naming its facing and variant writes them into the engine's
/// `SpawnArchetype` (the facing as the engine's yaw); one naming neither keeps the
/// plain spawn's code.
#[test]
fn a_spawn_names_its_facing_and_variant() {
    let Some(backend) = backend() else { return };
    let linked = linked(build(&backend, &[("nest.pta", NEST)]));
    assert!(linked.pir.function("patina.host.spawn.posed").is_some());
    assert!(linked.pir.function("patina.host.spawn").is_some());
    let t = Types::new(&backend.resolve);
    let entity = format!("manifold:entity/entity@{}", backend.resolved.version);
    let (apo, aok, _) = t
        .result_payload(&t.result_of(&entity, "archetype-id").unwrap())
        .unwrap();
    let (aspo, _) = t.option_payload(&aok.unwrap()).unwrap();
    let (rpo, _, _) = t
        .result_payload(&t.result_of(&entity, "reserve-ids").unwrap())
        .unwrap();
    let ops: Rc<RefCell<Vec<Vec<u8>>>> = Default::default();
    let mut h = Scripted::new();
    h.parts.insert((ME.0, part("nest")), vec![]);
    h.parts
        .insert((ME.0, part("nest--public")), Bytes::default().int(0).done());
    h.on("manifold:entity/entity#archetype-id", move |cx, args| {
        assert_eq!(cx.text(args[0], args[1]), "game:goblin");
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
    h.on("manifold:entity/entity#check-ops", ok);
    let seen = Rc::clone(&ops);
    h.on("manifold:entity/entity#submit", move |cx, args| {
        let n = args.len();
        let bytes = cx.bytes(args[n - 3], args[n - 2]);
        seen.borrow_mut().push(bytes[4..].to_vec());
        ok(cx, args)
    });
    let mut run = Run::new(&linked, h);
    run.dispatch("Nest", "use", ME, ME).unwrap();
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
    assert_eq!(decoded.len(), 2, "{decoded:#?}");
    let spawn = |v: &Value| match v {
        Value::Variant(name, Some(inner)) if name == "SpawnAs" => {
            inner.field("spawn").expect("a spawn").clone()
        }
        other => panic!("a SpawnAs: {other:?}"),
    };
    let posed = spawn(&decoded[0]);
    assert_eq!(
        posed.field("yaw"),
        Some(&Value::F32(std::f32::consts::FRAC_PI_2))
    );
    assert_eq!(
        posed.field("variant"),
        Some(&Value::Option(Some(Box::new(Value::Str("big".into())))))
    );
    assert_eq!(uint(at(&posed, "archetype")), 3);
    assert_eq!(posed.field("owner"), Some(&Value::Option(None)));
    let plain = spawn(&decoded[1]);
    assert_eq!(plain.field("yaw"), Some(&Value::F32(0.0)));
    assert_eq!(plain.field("variant"), Some(&Value::Option(None)));
}

const SHRINE: &str = "component Shrine {
    sync var n = 0
    on use(other) {
        other.set_stat_base(@base:stat/speed, to: 4.5)
        other.add_stat_modifier(@base:stat/speed, change: .more, by: -0.5, key: \"frost\")
        other.remove_stat_modifiers(\"frost\")
        other.revive(10.0)
        other.revive(5.0, at: 2m * .east, facing: 90deg)
        other.set_presentation(\"game:door_open\", to: 1.0)
        other.bump_presentation(\"game:rings\")
        n += 1
    }
}
";

/// A stat's base and modifiers, a revival and presentation fields are the engine's
/// `EntityOp`s on the entity by its handle, checked and submitted as the mod: a
/// modifier's key is the 32-bit FNV-1a of its words, and a revival names its place
/// and facing only when given one.
#[test]
fn stat_revive_and_presentation_ops_reach_the_engine() {
    let Some(backend) = backend() else { return };
    let mut a = assets();
    a.add("stat", "base:stat/speed");
    let linked = linked(build_with(&backend, &[("shrine.pta", SHRINE)], a));
    let t = Types::new(&backend.resolve);
    let iface = format!("manifold:entity/gameplay@{}", backend.resolved.version);
    let (po, ok_ty, _) = t
        .result_payload(&t.result_of(&iface, "stat-id").unwrap())
        .unwrap();
    let (spo, _) = t.option_payload(&ok_ty.unwrap()).unwrap();
    let ops: Rc<RefCell<Vec<Vec<u8>>>> = Default::default();
    let mut h = Scripted::new();
    h.parts.insert((ME.0, part("shrine")), vec![]);
    h.parts.insert(
        (ME.0, part("shrine--public")),
        Bytes::default().int(0).done(),
    );
    h.on("manifold:entity/gameplay#stat-id", move |cx, args| {
        assert_eq!(cx.text(args[0], args[1]), "base:stat/speed");
        let rp = args[2].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + po, 1);
        cx.u32(rp + po + spo, 5);
        Ok(vec![])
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
    run.dispatch("Shrine", "use", ME, user).unwrap();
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
    assert_eq!(decoded.len(), 7, "{decoded:#?}");
    let op = |i: usize| match &decoded[i] {
        Value::Variant(name, Some(inner)) => (name.as_str(), inner.as_ref().clone()),
        other => panic!("a variant: {other:?}"),
    };
    let target = |v: &Value| match v.field("target") {
        Some(Value::Variant(name, Some(h))) if name == "Entity" => uint(h),
        other => panic!("an entity target: {other:?}"),
    };
    let frost = {
        let mut h: u32 = 0x811c_9dc5;
        for b in b"frost" {
            h = (h ^ u32::from(*b)).wrapping_mul(0x0100_0193);
        }
        u64::from(h)
    };

    let (name, v) = op(0);
    assert_eq!(name, "SetStatBase");
    assert_eq!(target(&v), user.0);
    assert_eq!(uint(at(&v, "stat")), 5);
    assert_eq!(v.field("value"), Some(&Value::F32(4.5)));

    let (name, v) = op(1);
    assert_eq!(name, "AddStatModifier");
    assert_eq!(v.field("op"), Some(&Value::Variant("More".into(), None)));
    assert_eq!(v.field("value"), Some(&Value::F32(-0.5)));
    assert_eq!(uint(at(&v, "key")), frost);

    let (name, v) = op(2);
    assert_eq!(name, "RemoveStatModifiers");
    assert_eq!(uint(at(&v, "key")), frost);

    let (name, v) = op(3);
    assert_eq!(name, "Revive");
    assert_eq!(v.field("health"), Some(&Value::F32(10.0)));
    assert_eq!(v.field("at"), Some(&Value::Option(None)));
    let (_, v) = op(4);
    match v.field("at") {
        Some(Value::Option(Some(pose))) => {
            assert_eq!(
                pose.field("yaw"),
                Some(&Value::F32(std::f32::consts::FRAC_PI_2))
            );
        }
        other => panic!("a pose: {other:?}"),
    }

    let (name, v) = op(5);
    assert_eq!(name, "SetPresentation");
    assert_eq!(v.field("field"), Some(&Value::Str("game:door_open".into())));
    assert_eq!(v.field("value"), Some(&Value::F32(1.0)));
    let (name, v) = op(6);
    assert_eq!(name, "BumpPresentation");
    assert_eq!(v.field("field"), Some(&Value::Str("game:rings".into())));
}
