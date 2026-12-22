//! The entity ops of the mod reach ([`patina_manifold::reach_ops`],
//! [`patina_manifold::reach_use`]) written from values a run computes, not
//! literals: a component's vars, a vector chosen by an `if`, an interpolated
//! prompt, a time made by multiplying. Each op the handler submits is decoded as
//! the engine's `EntityOp` against Manifold's real host bundle, whose strings must
//! be UTF-8 as postcard's are; a failure prints the op's bytes.
//!
//! `entity.set_usable` once wrote its prompt as `text` for each reader: a message
//! (a catalog key and its arguments in the host's wire form) inside the op's
//! string. A literal decoded as a key with a length byte before it and a zero
//! after; `"... {price}"` carried the number zigzagged, a byte past ASCII for most
//! numbers, and the engine refused the op as malformed. [`USABLE_WIRE`] is the op
//! the door below must submit, byte for byte; `e2e/manifold/tests/usable_wire.rs`
//! decodes the same bytes with the engine's own decoder.

mod review_backend_support;

use std::cell::RefCell;
use std::rc::Rc;

use patina_host::Value;
use patina_interp::Val;
use patina_manifold_interp::scripted::Scripted;
use patina_wasm::abi::Types;
use review_backend_support::*;

/// The door's entity: its handle and lasting id.
const ME: (u64, u64) = (4, 40);
/// Who uses it.
const USER: (u64, u64) = (7, 70);

/// The `SetUsable` record the door's first call must submit (after the frame's
/// length): op 14, `Target::Entity(4)`, `Some(("game:go", [volume]))`, the volume a
/// 1.4 by 3 by 3 box on the feet, held 40 ticks (2 s at 20 a second), reach 2.5,
/// prompt `"Hold to open: $150"`, pressed from inside.
pub const USABLE_WIRE: &str = "0e0004010767616d653a676f01333333bf000000000000c0bf3333333f000040400000c03f280000204012486f6c6420746f206f70656e3a202431353001";

const DOOR: &str = "component Door {
    var price = 150
    var across_x = true
    var door_reach = 2.5m
    var door_hold_s = 2.0

    on use(other) {
        let size = if across_x { Vec3(x: 1.4m, y: 3m, z: 3m) } else { Vec3(x: 3m, y: 3m, z: 1.4m) }
        entity.set_usable(@game:go, prompt: \"Hold to open: ${price}\", size: size, reach: door_reach, hold: door_hold_s * 1s)
        entity.set_usable(@game:go, prompt: \"Tür {price} € öffnen\", size: size, reach: door_reach, hold: door_hold_s * 1s)
        entity.set_usable(@game:go, prompt: \"Open\", size: size, reach: door_reach, hold: door_hold_s * 1s)
    }
}
";

const WIRED: &str = "component Wired {
    var n = 3
    var x = 1.5
    var leash = 24
    var speed = 0.5
    var hp = 10.0
    var wide = 2m
    var turn = 90deg
    var port = \"open\"
    var field = \"game:door_open\"
    var key = \"frost\"
    var every = 2.0
    var near = true

    on use(other) {
        let at = if near { wide * .east } else { 1m * .east }
        let size = if near { Vec3(x: wide, y: 1m, z: wide) } else { Vec3(x: 1m, y: wide, z: 1m) }
        entity.set_touch(size: size, by: .players)
        entity.interact(other)
        other.walk_to(goal: at, speed: speed)
        other.place(at: at, facing: turn)
        other.set_home(at: at, leash: leash)
        entity.send_input(port, value: .count(n))
        entity.fire_output(\"{port}ed\", value: .number(x))
        other.revive(hp, at: at, facing: turn)
        other.set_stat_base(@base:stat/speed, to: x)
        other.add_stat_modifier(@base:stat/speed, change: .more, by: x, key: key)
        other.remove_stat_modifiers(key)
        other.set_presentation(field, to: x)
        other.bump_presentation(field)
        other.run_spawner(.spawn_all)
        other.configure_spawner(max_alive: n, every: every * 1s, leash: leash)
    }
}
";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The ops a run submitted, each its bytes after the frame.
type Ops = Rc<RefCell<Vec<Vec<u8>>>>;

/// A host that answers the ops' calls: their check, the submit (kept), the tick
/// rate (20 a second) and a stat's id (5).
fn host(backend: &patina_manifold::Backend, ops: &Ops) -> Scripted {
    let t = Types::new(&backend.resolve);
    let iface = format!("manifold:entity/gameplay@{}", backend.resolved.version);
    let (po, ok_ty, _) = t
        .result_payload(&t.result_of(&iface, "stat-id").unwrap())
        .unwrap();
    let (spo, _) = t.option_payload(&ok_ty.unwrap()).unwrap();
    let mut h = Scripted::new();
    h.on("manifold:entity/gameplay#stat-id", move |cx, args| {
        assert_eq!(cx.text(args[0], args[1]), "base:stat/speed");
        let rp = args[2].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + po, 1);
        cx.u32(rp + po + spo, 5);
        Ok(vec![])
    });
    h.on("manifold:entity/entity#check-ops", ok);
    let seen = Rc::clone(ops);
    h.on("manifold:entity/entity#submit", move |cx, args| {
        let n = args.len();
        let bytes = cx.bytes(args[n - 3], args[n - 2]);
        let len = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(len + 4, bytes.len(), "one op, framed: {}", hex(&bytes));
        seen.borrow_mut().push(bytes[4..].to_vec());
        ok(cx, args)
    });
    h.on("manifold:world/world-time#tick-rate", |_, _| {
        Ok(vec![Val::I32(20)])
    });
    h
}

/// Build `files`, give the entity every part at its declared default, dispatch
/// `component`'s `use` and decode each op it submitted as the engine's `EntityOp`.
fn run_use(component: &str, files: &[(&str, &str)]) -> Option<(Vec<Vec<u8>>, Vec<Value>)> {
    let backend = backend()?;
    let mut a = assets();
    a.add("action", "game:go");
    a.add("stat", "base:stat/speed");
    let linked = linked(build_with(&backend, files, a));
    let decls = declared(&backend, &linked);
    let ops: Ops = Default::default();
    let mut h = host(&backend, &ops);
    fresh(&mut h, &decls, ME.0, false);
    let mut run = Run::new(&linked, h);
    run.dispatch(component, "use", ME, USER).unwrap();
    let raw = ops.borrow().clone();
    let decoded = raw
        .iter()
        .enumerate()
        .map(|(k, op)| {
            patina_host::value::decode(
                &backend.bundle.schemas,
                &patina_host::schema::Ty::Ref("EntityOp".into()),
                op,
            )
            .unwrap_or_else(|e| {
                panic!(
                    "op {k} does not decode as the engine's EntityOp ({e}): {}",
                    hex(op)
                )
            })
        })
        .collect();
    Some((raw, decoded))
}

/// An op's name and payload.
fn op(v: &Value) -> (&str, &Value) {
    match v {
        Value::Variant(name, Some(inner)) => (name, inner),
        other => panic!("an op with a payload wanted: {other:?}"),
    }
}

/// The volume of a `SetUsable`, and its action.
fn volume(v: &Value) -> (&str, &Value) {
    let (name, u) = op(v);
    assert_eq!(name, "SetUsable");
    let Value::Option(Some(usable)) = u.field("usable").unwrap() else {
        panic!("usable: {u:?}");
    };
    let Value::Tuple(pair) = &**usable else {
        panic!("an action and volumes: {usable:?}");
    };
    let volumes = items(&pair[1]);
    assert_eq!(volumes.len(), 1);
    (text(&pair[0]), &volumes[0])
}

fn f32s(v: &Value) -> Vec<f32> {
    let of = |x: &Value| match x {
        Value::F32(f) => *f,
        other => panic!("an f32 wanted: {other:?}"),
    };
    match v {
        Value::List(xs) | Value::Tuple(xs) => xs.iter().map(of).collect(),
        Value::Struct(fields) => fields.iter().map(|(_, x)| of(x)).collect(),
        other => panic!("three f32s wanted: {other:?}"),
    }
}

/// The door's call, as written: an interpolated prompt, a size an `if` chose, a
/// reach and a hold from vars. Its prompt is the words with the number in them,
/// ASCII or not, and the first op is [`USABLE_WIRE`] byte for byte.
#[test]
fn a_usable_door_from_computed_values_reaches_the_engine() {
    let Some((raw, ops)) = run_use("Door", &[("door.pta", DOOR)]) else {
        return;
    };
    assert_eq!(ops.len(), 3, "{ops:#?}");
    assert_eq!(hex(&raw[0]), USABLE_WIRE, "the door's op");
    let prompts = ["Hold to open: $150", "Tür 150 € öffnen", "Open"];
    for (k, want) in prompts.into_iter().enumerate() {
        let (action, v) = volume(&ops[k]);
        let bytes = hex(&raw[k]);
        assert_eq!(action, "game:go", "{bytes}");
        assert_eq!(text(at(v, "prompt")), want, "{bytes}");
        assert_eq!(f32s(at(v, "min")), [-0.7, 0.0, -1.5], "{bytes}");
        assert_eq!(f32s(at(v, "max")), [0.7, 3.0, 1.5], "{bytes}");
        assert_eq!(uint(at(v, "hold_ticks")), 40, "2 s at 20 a second: {bytes}");
        assert_eq!(at(v, "reach"), &Value::F32(2.5), "{bytes}");
        assert_eq!(at(v, "from_inside"), &Value::Bool(true), "{bytes}");
    }
}

/// Every other op of the reach, each from vars, a vector an `if` chose and an
/// interpolated port: each decodes as the engine's op, with the values given.
#[test]
fn every_reach_op_from_computed_values_reaches_the_engine() {
    let Some((raw, ops)) = run_use("Wired", &[("wired.pta", WIRED)]) else {
        return;
    };
    let names: Vec<&str> = ops.iter().map(|o| op(o).0).collect();
    let all: Vec<String> = raw.iter().map(|r| hex(r)).collect();
    assert_eq!(
        names,
        [
            "SetTouch",
            "Interact",
            "WalkTo",
            "Place",
            "SetHome",
            "IoInput",
            "IoOutput",
            "Revive",
            "SetStatBase",
            "AddStatModifier",
            "RemoveStatModifiers",
            "SetPresentation",
            "BumpPresentation",
            "ControlSpawner",
            "ControlSpawner",
        ],
        "{all:#?}"
    );
    let field = |k: usize, name: &str| -> Value {
        op(&ops[k])
            .1
            .field(name)
            .unwrap_or_else(|| panic!("op {k} has no `{name}`: {}", all[k]))
            .clone()
    };
    // The touch box: 2 by 1 by 2 on the feet, from (-1, 0, -1) to (1, 1, 1).
    let touch = format!("{:?}", field(0, "touch"));
    assert!(
        touch.contains("F32(-1.0)") && touch.contains("F32(1.0)"),
        "{touch}: {}",
        all[0]
    );
    // The I/O ports: a var's words, and an interpolation's.
    assert_eq!(text(&field(5, "port")), "open", "{}", all[5]);
    assert_eq!(text(&field(6, "port")), "opened", "{}", all[6]);
    // The presentation field: a var's words.
    assert_eq!(text(&field(11, "field")), "game:door_open", "{}", all[11]);
    assert_eq!(text(&field(12, "field")), "game:door_open", "{}", all[12]);
}
