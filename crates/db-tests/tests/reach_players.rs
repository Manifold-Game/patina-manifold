//! Stage 28, mod reach batch 2: players' names, modes and flight, and bodies'
//! movement settings, stance, velocity, pushes and placing, built through every stage
//! against Manifold's real host bundle, and each glue function run on a scripted
//! engine.
//!
//! - `player.name`, `mode`, `flight_sources` are `player-state`'s reads of the
//!   player's peer; `set_mode`, `grant_flight` and `revoke_flight` its writes, and
//!   `rename` is `player-names.set-display-name`, the name shown given back; a
//!   refusal fails the run;
//! - `entity.movement`'s settings are `motion.movement-of`'s fields, none for no
//!   player's body; a setter is `set-movement` of a change naming that one setting;
//! - `entity.on_ground`, `flying` and `eye` are `motion.body-state`'s; `velocity` is
//!   the row's velocity field, zero without one; `push` is `motion.push`;
//! - `entity.place` is the engine's `EntityOp::Place`;
//! - `on mode_changed(from:, to:)` hears the body's `mode-changed`.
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

const STATE: &str = "manifold:entity/player-state";
const MOTION: &str = "manifold:entity/motion";
/// Where a test hands the guest a key's bytes.
const KEY: u32 = 3 << 20;
/// The player's connection.
const PEER: i64 = 9;
/// The probe's entity: its handle and lasting id.
const ME: (u64, u64) = (4, 40);

const PROBE: &str = "component Probe {
    var n = 0
    var creative = false

    on use(user: Player) {
        let nm = user.name
        let shown = user.rename(to: \"Ada\")
        let md = user.mode
        user.set_mode(to: @game:creative)
        let fs = user.flight_sources
        user.grant_flight(\"game:jet\")
        user.revoke_flight(\"game:jet\")
        let mv = entity.movement
        let a = mv.fly_speed
        let b = mv.no_clip
        let c = mv.fly_follows_view
        let d = mv.fly_momentum
        let e = mv.walk_scale
        let f = mv.jump_scale
        let g = mv.walk_multiplier
        mv.fly_speed = 2.0
        mv.no_clip = true
        mv.fly_follows_view = false
        mv.fly_momentum = 0.5s
        mv.walk_multiplier = 0.5
        let og = entity.on_ground
        let fl = entity.flying
        let ey = entity.eye
        let v = entity.velocity
        entity.push(by: 3m * .up)
        entity.place(at: entity.position, facing: 90deg)
        n += 1
    }

    on mode_changed(from: PlayerMode?, to: PlayerMode) {
        creative = to == @game:creative && from == none
        n += 1
    }
}
";

fn probe_assets() -> patina_sema::Assets {
    let mut a = assets();
    a.add("player_mode", "game:creative");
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
        other => panic!("an f32 wanted: {other:?}"),
    }
}

/// A run with `text` in the guest's memory at [`KEY`].
fn run_with<'m>(linked: &'m patina_manifold::Linked, h: Scripted, text: &str) -> Run<'m> {
    let mut run = Run::new(linked, h);
    run.m.mem.ensure(KEY + 64);
    run.m.mem.write(KEY, text.as_bytes()).unwrap();
    run
}

/// The text a glue function gave back, at `(ptr, len)`.
fn text_of(run: &Run<'_>, ptr: &Val, len: &Val) -> String {
    let bytes = run.m.mem.read(ptr.i32() as u32, len.i32() as u32).unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The player's reads are `player-state`'s, of their peer: a name and a mode are a
/// `string?`, the flight sources a list of strings.
#[test]
fn a_players_name_mode_and_flight_are_read_by_peer() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let state = iface(&backend, STATE);
    let (npo, _) = t
        .option_payload(&t.result_of(&state, "display-name").unwrap())
        .unwrap();
    let (mpo, _) = t
        .option_payload(&t.result_of(&state, "mode").unwrap())
        .unwrap();
    let online = Rc::new(RefCell::new(true));
    let mut h = Scripted::new();
    let on = Rc::clone(&online);
    h.on(&format!("{STATE}#display-name"), move |cx, args| {
        assert_eq!(args[0].i64(), PEER, "the player's peer");
        let rp = args[1].i32() as u32;
        let name = cx.alloc(b"Grace");
        cx.u8(rp, u8::from(*on.borrow()));
        cx.u32(rp + npo, name);
        cx.u32(rp + npo + 4, 5);
        Ok(vec![])
    });
    h.on(&format!("{STATE}#mode"), move |cx, args| {
        let rp = args[1].i32() as u32;
        let mode = cx.alloc(b"game:creative");
        cx.u8(rp, 1);
        cx.u32(rp + mpo, mode);
        cx.u32(rp + mpo + 4, 13);
        Ok(vec![])
    });
    h.on(&format!("{STATE}#flight-sources"), move |cx, args| {
        let rp = args[1].i32() as u32;
        let a = cx.alloc(b"game:jet");
        let b = cx.alloc(b"base:creative");
        let mut list = Vec::new();
        for (at, len) in [(a, 8u32), (b, 13)] {
            list.extend(at.to_le_bytes());
            list.extend(len.to_le_bytes());
        }
        let at = cx.alloc(&list);
        cx.u32(rp, at);
        cx.u32(rp + 4, 2);
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let name = run
        .call("patina.host.player.name", &[Val::I64(PEER)])
        .unwrap();
    assert_eq!(name[0].i32(), 1);
    assert_eq!(text_of(&run, &name[1], &name[2]), "Grace");
    let mode = run
        .call("patina.host.player.mode", &[Val::I64(PEER)])
        .unwrap();
    assert_eq!(text_of(&run, &mode[1], &mode[2]), "game:creative");
    let sources = run
        .call("patina.host.player.flight_sources", &[Val::I64(PEER)])
        .unwrap();
    assert_eq!(sources[1].i32(), 2);
    let row = sources[0].i32() as u32;
    let got: Vec<String> = (0..2)
        .map(|k| {
            let at = run.m.mem.load(patina_ir::MemTy::I32, row + 16 * k).unwrap();
            let len = run
                .m
                .mem
                .load(patina_ir::MemTy::I32, row + 16 * k + 8)
                .unwrap();
            text_of(&run, &at, &len)
        })
        .collect();
    assert_eq!(
        got,
        vec!["game:jet", "base:creative"],
        "Patina's string rows"
    );
    *online.borrow_mut() = false;
    let name = run
        .call("patina.host.player.name", &[Val::I64(PEER)])
        .unwrap();
    assert_eq!(name[0].i32(), 0, "none once they have left");
}

/// The player's writes take the peer and a key; `rename` gives the cleaned name
/// back; a refusal fails the run in the engine's words.
#[test]
fn a_players_writes_go_by_peer_and_a_refusal_fails_the_run() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let state = iface(&backend, STATE);
    let names = iface(&backend, "manifold:entity/player-names");
    let ret = t.result_of(&names, "set-display-name").unwrap();
    let (rpo, _, _) = t.result_payload(&ret).unwrap();
    let gret = t.result_of(&state, "grant-flight").unwrap();
    let (gpo, _, gerr) = t.result_payload(&gret).unwrap();
    let not_own = t.case(&gerr.unwrap(), "not-own").unwrap();
    let asked: Rc<RefCell<Vec<(String, String)>>> = Default::default();
    let mut h = Scripted::new();
    for func in ["set-mode", "grant-flight", "revoke-flight"] {
        let seen = Rc::clone(&asked);
        h.on(&format!("{STATE}#{func}"), move |cx, args| {
            assert_eq!(args[0].i64(), PEER);
            seen.borrow_mut()
                .push((func.to_string(), cx.text(args[1], args[2])));
            if func == "grant-flight" && cx.text(args[1], args[2]) == "other:jet" {
                let rp = args[3].i32() as u32;
                cx.u8(rp, 1);
                cx.u8(rp + gpo, not_own as u8);
                return Ok(vec![]);
            }
            ok(cx, args)
        });
    }
    h.on(
        "manifold:entity/player-names#set-display-name",
        move |cx, args| {
            assert_eq!(cx.text(args[1], args[2]), "  Ada\n");
            let rp = args[3].i32() as u32;
            let shown = cx.alloc(b"Ada");
            cx.u8(rp, 0);
            cx.u32(rp + rpo, shown);
            cx.u32(rp + rpo + 4, 3);
            Ok(vec![])
        },
    );
    let key = |n: usize| [Val::I64(PEER), Val::I32(KEY as i32), Val::I32(n as i32)];
    let mut run = run_with(&linked, h, "game:creative");
    run.call("patina.host.player.set_mode", &key(13)).unwrap();
    run.m.mem.write(KEY, b"game:jet").unwrap();
    run.call("patina.host.player.grant_flight", &key(8))
        .unwrap();
    run.call("patina.host.player.revoke_flight", &key(8))
        .unwrap();
    assert_eq!(
        *asked.borrow(),
        vec![
            ("set-mode".into(), "game:creative".into()),
            ("grant-flight".into(), "game:jet".into()),
            ("revoke-flight".into(), "game:jet".into()),
        ]
    );
    run.m.mem.write(KEY, b"  Ada\n").unwrap();
    let shown = run.call("patina.host.player.rename", &key(6)).unwrap();
    assert_eq!(text_of(&run, &shown[0], &shown[1]), "Ada");
    run.m.mem.write(KEY, b"other:jet").unwrap();
    assert!(
        run.call("patina.host.player.grant_flight", &key(9))
            .is_err()
    );
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(why.contains("the player was not let fly"), "{why}");
}

/// A setting is `movement-of`'s field, none for no player's body; a setter sends a
/// change naming that one setting and no other.
#[test]
fn movement_settings_are_read_and_set_one_at_a_time() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let motion = iface(&backend, MOTION);
    let ret = t.result_of(&motion, "movement-of").unwrap();
    let (po, settings) = t.option_payload(&ret).unwrap();
    let field = |f: &str| po + t.field(&settings, f).unwrap().0;
    let (fly, clip, mul) = (
        field("fly-speed-scale"),
        field("no-clip"),
        field("walk-speed-mul"),
    );
    let body = Rc::new(RefCell::new(true));
    let changes: Rc<RefCell<Vec<Vec<Val>>>> = Default::default();
    let mut h = Scripted::new();
    let b = Rc::clone(&body);
    h.on(&format!("{MOTION}#movement-of"), move |cx, args| {
        assert_eq!(args[0].i64(), ME.0 as i64, "the body's handle");
        let rp = args[1].i32() as u32;
        cx.u8(rp, u8::from(*b.borrow()));
        cx.u32(rp + fly, 1.5f32.to_bits());
        cx.u8(rp + clip, 1);
        cx.u32(rp + mul, 0.25f32.to_bits());
        Ok(vec![])
    });
    let seen = Rc::clone(&changes);
    h.on(&format!("{MOTION}#set-movement"), move |cx, args| {
        seen.borrow_mut().push(args[1..args.len() - 1].to_vec());
        ok(cx, args)
    });
    let mut run = Run::new(&linked, h);
    let me = [Val::I64(ME.0 as i64)];
    let got = run.call("patina.host.movement.fly_speed", &me).unwrap();
    assert_eq!((got[0].i32(), f64_of(&got[1])), (1, 1.5));
    let got = run.call("patina.host.movement.no_clip", &me).unwrap();
    assert_eq!((got[0].i32(), got[1].i32()), (1, 1));
    let got = run
        .call("patina.host.movement.walk_multiplier", &me)
        .unwrap();
    assert_eq!(f64_of(&got[1]), 0.25);
    *body.borrow_mut() = false;
    let got = run.call("patina.host.movement.fly_speed", &me).unwrap();
    assert_eq!(got[0].i32(), 0, "none for no player's body");

    run.call(
        "patina.host.movement.set_fly_momentum",
        &[Val::I64(ME.0 as i64), Val::F64(0.5)],
    )
    .unwrap();
    run.call(
        "patina.host.movement.set_no_clip",
        &[Val::I64(ME.0 as i64), Val::I32(1)],
    )
    .unwrap();
    let changes = changes.borrow();
    // Six options, each a tag and a value: the momentum is the fourth.
    let tags = |c: &[Val]| -> Vec<i32> { (0..6).map(|k| c[2 * k].i32()).collect() };
    assert_eq!(tags(&changes[0]), vec![0, 0, 0, 1, 0, 0]);
    assert_eq!(f32_of(&changes[0][7]), 0.5);
    assert_eq!(tags(&changes[1]), vec![0, 1, 0, 0, 0, 0]);
    assert_eq!(changes[1][3].i32(), 1);
}

/// `on_ground`, `flying` and `eye` are `body-state`'s; `velocity` the row's field;
/// `push` sends the velocity as `f32`s.
#[test]
fn stance_velocity_and_push_are_the_bodys() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let motion = iface(&backend, MOTION);
    let ret = t.result_of(&motion, "body-state").unwrap();
    let (po, stance) = t.option_payload(&ret).unwrap();
    let (ground, _) = t.field(&stance, "on-ground").unwrap();
    let (eye_at, eye) = t.field(&stance, "eye").unwrap();
    let eye: Vec<u32> = ["x", "y", "z"]
        .iter()
        .map(|f| po + eye_at + t.field(&eye, f).unwrap().0)
        .collect();
    let entity = iface(&backend, "manifold:entity/entity");
    let (rpo, _, _) = t
        .result_payload(&t.result_of(&entity, "read-entities").unwrap())
        .unwrap();
    let pushed: Rc<RefCell<Vec<f32>>> = Default::default();
    let mut h = Scripted::new();
    h.on(&format!("{MOTION}#body-state"), move |cx, args| {
        let rp = args[1].i32() as u32;
        cx.u8(rp, 1);
        cx.u8(rp + po + ground, 1);
        for (&o, v) in eye.iter().zip([1.0f64, 65.62, -3.0]) {
            cx.u64(rp + o, v.to_bits());
        }
        Ok(vec![])
    });
    h.on("manifold:entity/entity#read-entities", move |cx, args| {
        assert_eq!(args[2].i32(), 2, "the velocity field alone");
        let rp = args[args.len() - 1].i32() as u32;
        let mut row = Vec::new();
        row.extend(1u32.to_le_bytes());
        row.extend(1u32.to_le_bytes());
        row.extend([0u8; 16]);
        row.extend(ME.0.to_le_bytes());
        row.extend(ME.1.to_le_bytes());
        row.extend(2u32.to_le_bytes());
        row.extend(0u32.to_le_bytes());
        for v in [1.0f32, -2.0, 0.5] {
            row.extend(v.to_le_bytes());
        }
        row.extend(0u32.to_le_bytes());
        cx.list_at(rp, 0, rpo, &row);
        Ok(vec![])
    });
    let seen = Rc::clone(&pushed);
    h.on(&format!("{MOTION}#push"), move |cx, args| {
        assert_eq!(args[0].i64(), ME.0 as i64);
        seen.borrow_mut().extend(args[1..4].iter().map(f32_of));
        ok(cx, args)
    });
    let mut run = Run::new(&linked, h);
    let me = [Val::I64(ME.0 as i64)];
    let got = run.call("patina.host.entity.on_ground", &me).unwrap();
    assert_eq!(got[0].i32(), 1);
    let got = run.call("patina.host.entity.flying", &me).unwrap();
    assert_eq!(got[0].i32(), 0);
    let got = run.call("patina.host.entity.eye", &me).unwrap();
    assert_eq!(got[0].i32(), 1);
    let at: Vec<f64> = got[1..].iter().map(f64_of).collect();
    assert_eq!(at, vec![1.0, 65.62, -3.0]);
    let got = run.call("patina.host.entity.velocity", &me).unwrap();
    let v: Vec<f64> = got.iter().map(f64_of).collect();
    assert_eq!(v, vec![1.0, -2.0, 0.5]);
    run.call(
        "patina.host.entity.push",
        &[
            Val::I64(ME.0 as i64),
            Val::F64(0.0),
            Val::F64(3.0),
            Val::F64(0.0),
        ],
    )
    .unwrap();
    assert_eq!(*pushed.borrow(), vec![0.0, 3.0, 0.0]);
}

/// `place` is `EntityOp::Place`: the creature, the feet, and the facing when one
/// is given.
#[test]
fn place_is_the_engines_op() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let ops: Rc<RefCell<Vec<Vec<u8>>>> = Default::default();
    let mut h = Scripted::new();
    h.on("manifold:entity/entity#check-ops", ok);
    let seen = Rc::clone(&ops);
    h.on("manifold:entity/entity#submit", move |cx, args| {
        let n = args.len();
        let bytes = cx.bytes(args[n - 3], args[n - 2]);
        seen.borrow_mut().push(bytes[4..].to_vec());
        ok(cx, args)
    });
    let mut run = Run::new(&linked, h);
    let at = [Val::F64(1.5), Val::F64(64.0), Val::F64(-2.5)];
    let mut args = vec![Val::I64(7)];
    args.extend(at.iter().cloned());
    args.extend([Val::I32(1), Val::F64(1.25)]);
    run.call("patina.host.entity.place", &args).unwrap();
    let mut args = vec![Val::I64(7)];
    args.extend(at.iter().cloned());
    args.extend([Val::I32(0), Val::F64(0.0)]);
    run.call("patina.host.entity.place", &args).unwrap();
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
    let op = |i: usize| match &decoded[i] {
        Value::Variant(name, Some(inner)) => (name.clone(), inner.as_ref().clone()),
        other => panic!("a variant: {other:?}"),
    };
    let (name, v) = op(0);
    assert_eq!(name, "Place");
    match v.field("target") {
        Some(Value::Variant(name, Some(h))) if name == "Entity" => assert_eq!(uint(h), 7),
        other => panic!("an entity target: {other:?}"),
    }
    let yaw = format!("{:?}", v.field("yaw"));
    assert!(yaw.contains("1.25"), "{yaw}");
    let place = format!("{:?}", v.field("at"));
    assert!(place.contains("64.0") && place.contains("-2.5"), "{place}");
    let (_, v) = op(1);
    assert_eq!(v.field("yaw"), Some(&Value::Option(None)));
}

/// `on mode_changed` runs with the mode left (none) and the one taken.
#[test]
fn mode_changed_is_heard_with_both_modes() {
    let Some((_, linked)) = probe() else {
        return;
    };
    let mut h = Scripted::new();
    h.parts.insert(
        (ME.0, part("probe")),
        Bytes::default().int(0).byte(0).done(),
    );
    let mut run = run_with(&linked, h, "game:creative");
    run.call(
        "patina.dispatch.Probe.mode_changed",
        &[
            Val::I32(1),
            Val::I64(ME.0 as i64),
            Val::I64(ME.1 as i64),
            Val::I64(0),
            Val::I64(0),
            Val::I32(0),
            Val::I32(0),
            Val::I32(0),
            Val::I32(1),
            Val::I32(KEY as i32),
            Val::I32(13),
        ],
    )
    .unwrap();
    run.call("patina.rt.post", &[Val::I32(0)]).unwrap();
    assert_eq!(
        run.host()
            .written(ME.0, part("probe"))
            .last()
            .unwrap()
            .bytes,
        Bytes::default().int(1).byte(1).done(),
        "heard once, from none to creative"
    );
}
