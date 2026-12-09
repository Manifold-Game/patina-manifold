//! Stage 31, mod reach batch 5: the I/O wiring, using and touching, physics
//! queries, an inventory's slots, an item kind's facts and a command's run, built
//! through every stage against Manifold's real host bundle, and each glue function
//! run on a scripted engine.
//!
//! - `entity.send_input` and `fire_output` are `EntityOp::IoInput` and `IoOutput`,
//!   the value the engine's `IoArg` (a number in thousandths, to the nearest);
//! - `entity.set_usable`, `clear_usable`, `set_touch`, `clear_touch` and `interact`
//!   are `SetUsable`, `SetTouch` and `Interact`: one box standing on the entity's
//!   feet, a hold in ticks at the world's rate;
//! - `world.overlap` and `sweep` are `physics.overlap` and `shape-cast`, their
//!   arguments in memory: the run's world, the shape, the place, the bodies' classes;
//! - `inventory.item_in` and `count_in` are `containers.read-slot` of the slot the
//!   layout's sections count to; `Item.max_stack` and `unique` are `items.kind`;
//! - a command run's `word`, `integer`, `number`, `flag` and `place` are
//!   `commands.value`, `given` is `given` and `reply` is `reply`.
//!
//! Heard (`io_fired`, `chat`, `command`): `questbook_run.rs`. Fails without an engine.

mod review_backend_support;

use std::cell::RefCell;
use std::rc::Rc;

use patina_host::Value;
use patina_interp::Val;
use patina_manifold::Backend;
use patina_manifold_interp::scripted::Scripted;
use patina_wasm::abi::Types;
use review_backend_support::*;

const PHYSICS: &str = "manifold:physics/physics";
const CONTAINERS: &str = "manifold:item/containers";
const ITEMS: &str = "manifold:item/items";
const COMMANDS: &str = "manifold:net/commands";
/// Where a test hands the guest text.
const TEXT: u32 = 3 << 20;
/// The probe's entity: its handle and lasting id.
const ME: (u64, u64) = (4, 40);
/// Who uses it.
const USER: (u64, u64) = (5, 50);

const PROBE: &str = "component Probe {
    var n = 0

    on use(user: Player) {
        entity.send_input(\"open\", value: .count(3))
        entity.fire_output(\"opened\", value: .number(1.25))
        entity.set_usable(@game:go, prompt: \"Open\", size: Vec3(x: 1m, y: 2m, z: 0.5m), reach: 2.5m, hold: 0.5s)
        entity.clear_usable()
        entity.set_touch(size: Vec3(x: 2m, y: 1m, z: 2m), by: .players)
        entity.clear_touch()
        entity.interact(entity)
        let near = world.overlap(.sphere(radius: 2m), at: entity.position)
        for e in near { n += 1 }
        if let h = world.sweep(.box(half: Vec3(x: 1m, y: 1m, z: 1m)), from: entity.position, to: Vec3(x: 0m, y: 0m, z: 0m)) {
            n += 1
        }
        if let k = user.inventory.item_in(2) {
            n += k.max_stack
            if k.unique { n += 1 }
        }
        n += user.inventory.count_in(2)
    }

    on command(name: string, run: CommandRun, by: Player?) {
        if let w = run.word(\"name\") { n += 1 }
        if let i = run.integer(\"count\") { n += i }
        if let x = run.number(\"speed\") { n += 1 }
        if let f = run.flag(\"loud\") { n += 1 }
        if let p = run.place(\"at\") { n += 1 }
        if run.given(\"silent\") { n += 1 }
        run.reply(\"done\")
    }
}
";

fn probe_assets() -> patina_sema::Assets {
    let mut a = assets();
    a.add("action", "game:go");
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

/// The return pointer: an import's last value.
fn rp(args: &[Val]) -> u32 {
    args[args.len() - 1].i32() as u32
}

/// A run with `text` at [`TEXT`].
fn run_with<'m>(linked: &'m patina_manifold::Linked, h: Scripted, text: &str) -> Run<'m> {
    let mut run = Run::new(linked, h);
    run.m.mem.ensure(TEXT + 256);
    run.m.mem.write(TEXT, text.as_bytes()).unwrap();
    run
}

// ---- ops ----------------------------------------------------------------------------

/// The ops a run submitted, each its bytes after the frame.
type Ops = Rc<RefCell<Vec<Vec<u8>>>>;

fn op_host(ops: &Ops) -> Scripted {
    let mut h = Scripted::new();
    h.on("manifold:entity/entity#check-ops", ok);
    let seen = Rc::clone(ops);
    h.on("manifold:entity/entity#submit", move |cx, args| {
        let n = args.len();
        let bytes = cx.bytes(args[n - 3], args[n - 2]);
        let len = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(len + 4, bytes.len(), "one op, framed");
        seen.borrow_mut().push(bytes[4..].to_vec());
        ok(cx, args)
    });
    h.on("manifold:world/world-time#tick-rate", |_, _| {
        Ok(vec![Val::I32(20)])
    });
    h
}

fn decode(backend: &Backend, op: &[u8]) -> Value {
    patina_host::value::decode(
        &backend.bundle.schemas,
        &patina_host::schema::Ty::Ref("EntityOp".into()),
        op,
    )
    .expect("the op decodes as the engine's EntityOp")
}

fn variant(v: &Value) -> (&str, Option<&Value>) {
    match v {
        Value::Variant(name, inner) => (name, inner.as_deref()),
        other => panic!("a variant wanted: {other:?}"),
    }
}

/// An op's name and payload.
fn op(v: &Value) -> (&str, &Value) {
    let (name, inner) = variant(v);
    (name, inner.expect("a payload"))
}

/// A `Target::Entity`'s handle.
fn target(v: &Value) -> u64 {
    let (name, inner) = variant(v);
    assert_eq!(name, "Entity");
    uint(inner.expect("a handle"))
}

fn f32s(v: &Value) -> Vec<f32> {
    match v {
        Value::List(xs) | Value::Tuple(xs) => xs
            .iter()
            .map(|x| match x {
                Value::F32(f) => *f,
                other => panic!("an f32 wanted: {other:?}"),
            })
            .collect(),
        Value::Struct(fields) => fields
            .iter()
            .map(|(_, x)| match x {
                Value::F32(f) => *f,
                other => panic!("an f32 wanted: {other:?}"),
            })
            .collect(),
        other => panic!("three f32s wanted: {other:?}"),
    }
}

/// An `IoValue`'s flat values: its case, then each case's own.
fn io_value(case: i32, count: i64, number: f64, words: (u32, u32)) -> Vec<Val> {
    vec![
        Val::I32(case),
        Val::I32(0),
        Val::I64(count),
        Val::F64(number),
        Val::I64(0),
        Val::I64(0),
        Val::I32(0),
        Val::I32(0),
        Val::I32(words.0 as i32),
        Val::I32(words.1 as i32),
    ]
}

/// An input and an output name their port and carry the value as the engine's
/// `IoArg`: a count as `Int`, a number in thousandths, to the nearest, words as
/// `Text`.
#[test]
fn the_wirings_sends_carry_the_port_and_the_value() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let ops: Ops = Default::default();
    let mut run = run_with(&linked, op_host(&ops), "openhi");
    let send = |run: &mut Run<'_>, f: &str, value: Vec<Val>| {
        let mut args = vec![Val::I64(ME.0 as i64), Val::I32(TEXT as i32), Val::I32(4)];
        args.extend(value);
        run.call(f, &args).unwrap();
    };
    send(
        &mut run,
        "patina.host.entity.send_input",
        io_value(2, -3, 0.0, (0, 0)),
    );
    send(
        &mut run,
        "patina.host.entity.fire_output",
        io_value(3, 0, 1.2346, (0, 0)),
    );
    send(
        &mut run,
        "patina.host.entity.fire_output",
        io_value(6, 0, 0.0, (TEXT + 4, 2)),
    );
    send(
        &mut run,
        "patina.host.entity.send_input",
        io_value(0, 0, 0.0, (0, 0)),
    );
    let ops: Vec<Value> = ops.borrow().iter().map(|o| decode(&backend, o)).collect();
    let want = [
        ("IoInput", "Int", Value::Int(-3)),
        ("IoOutput", "Fixed", Value::Int(1235)),
        ("IoOutput", "Text", Value::Str("hi".into())),
    ];
    for (k, (name, case, inner)) in want.into_iter().enumerate() {
        let (got, send) = op(&ops[k]);
        assert_eq!(got, name);
        assert_eq!(target(at(send, "target")), ME.0);
        assert_eq!(text(at(send, "port")), "open");
        let (c, v) = variant(send.field("value").unwrap());
        assert_eq!((c, v), (case, Some(&inner)), "{send:?}");
    }
    let (_, none) = op(&ops[3]);
    assert_eq!(variant(none.field("value").unwrap()), ("None", None));
}

/// A usable entity has one box standing on its feet, its hold in ticks (rounded up
/// at the world's rate), its reach and prompt, pressed from inside too; a touchable
/// one has one box and who it notices; clearing either sends none; `interact` is
/// the user pressing the entity's first volume.
#[test]
fn using_and_touching_set_one_box_on_the_feet() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let ops: Ops = Default::default();
    let mut run = run_with(&linked, op_host(&ops), "game:goOpen");
    let me = Val::I64(ME.0 as i64);
    run.call(
        "patina.host.entity.set_usable",
        &[
            me,
            Val::I32(TEXT as i32),
            Val::I32(7),
            Val::I32(TEXT as i32 + 7),
            Val::I32(4),
            Val::F64(1.0),
            Val::F64(2.0),
            Val::F64(0.5),
            Val::F64(2.5),
            Val::F64(0.52),
        ],
    )
    .unwrap();
    run.call("patina.host.entity.clear_usable", &[me]).unwrap();
    run.call(
        "patina.host.entity.set_touch",
        &[me, Val::F64(2.0), Val::F64(1.0), Val::F64(4.0), Val::I32(0)],
    )
    .unwrap();
    run.call("patina.host.entity.clear_touch", &[me]).unwrap();
    run.call(
        "patina.host.entity.interact",
        &[me, Val::I64(USER.0 as i64), Val::I64(USER.1 as i64)],
    )
    .unwrap();
    let ops: Vec<Value> = ops.borrow().iter().map(|o| decode(&backend, o)).collect();
    assert_eq!(ops.len(), 5, "{ops:#?}");

    let (name, u) = op(&ops[0]);
    assert_eq!(name, "SetUsable");
    assert_eq!(target(at(u, "target")), ME.0);
    let Value::Option(Some(usable)) = u.field("usable").unwrap() else {
        panic!("usable: {u:?}");
    };
    let Value::Tuple(pair) = &**usable else {
        panic!("an action and volumes: {usable:?}");
    };
    assert_eq!(text(&pair[0]), "game:go");
    let volumes = items(&pair[1]);
    assert_eq!(volumes.len(), 1);
    let v = &volumes[0];
    assert_eq!(f32s(at(v, "min")), [-0.5, 0.0, -0.25]);
    assert_eq!(f32s(at(v, "max")), [0.5, 2.0, 0.25]);
    assert_eq!(uint(at(v, "hold_ticks")), 11, "0.52 s at 20 a second, up");
    assert_eq!(at(v, "reach"), &Value::F32(2.5));
    assert_eq!(text(at(v, "prompt")), "Open");
    assert_eq!(at(v, "from_inside"), &Value::Bool(true));

    let (name, u) = op(&ops[1]);
    assert_eq!(name, "SetUsable");
    assert_eq!(u.field("usable").unwrap(), &Value::Option(None));

    let (name, t) = op(&ops[2]);
    assert_eq!(name, "SetTouch");
    let Value::Option(Some(touch)) = t.field("touch").unwrap() else {
        panic!("touch: {t:?}");
    };
    let Value::Tuple(pair) = &**touch else {
        panic!("boxes and who: {touch:?}");
    };
    let boxes = items(&pair[0]);
    assert_eq!(boxes.len(), 1);
    let Value::Tuple(corners) = &boxes[0] else {
        panic!("a box: {:?}", boxes[0]);
    };
    assert_eq!(f32s(&corners[0]), [-1.0, 0.0, -2.0]);
    assert_eq!(f32s(&corners[1]), [1.0, 1.0, 2.0]);
    assert_eq!(variant(&pair[1]), ("Players", None));

    let (name, t) = op(&ops[3]);
    assert_eq!(name, "SetTouch");
    assert_eq!(t.field("touch").unwrap(), &Value::Option(None));

    let (name, i) = op(&ops[4]);
    assert_eq!(name, "Interact");
    assert_eq!(target(at(i, "user")), USER.0);
    assert_eq!(target(at(i, "target")), ME.0);
    assert_eq!(uint(at(i, "volume")), 0);
    assert_eq!(variant(i.field("kind").unwrap()), ("Used", None));
}

// ---- physics ------------------------------------------------------------------------

/// The offsets of `func`'s parameters `names`, as the call lays them out in memory.
fn offsets(t: &Types, iface: &str, func: &str, names: &[&str]) -> Vec<u32> {
    let tys: Vec<_> = names
        .iter()
        .map(|n| t.param_of(iface, func, n).unwrap())
        .collect();
    t.layouts.offsets(tys.iter())
}

/// A shape's flat values: its case, a box's half extents, a sphere's radius, a
/// capsule's radius and half height.
fn shape(case: i32, values: [f64; 6]) -> Vec<Val> {
    let mut out = vec![Val::I32(case)];
    out.extend(values.map(Val::F64));
    out
}

/// An overlap asks in the run's world (the save's own, for code on no entity), with the shape the script named (a sphere
/// of its radius, as `f32`), at the place, unturned, the bodies' classes and the
/// most results; the bodies it finds are the script's entities.
#[test]
fn an_overlap_asks_the_shape_at_the_place_and_lists_the_bodies() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let physics = iface(&backend, PHYSICS);
    let off = offsets(
        &t,
        &physics,
        "overlap",
        &["space", "shape", "at", "filter", "max-results"],
    );
    let shape_ty = t.param_of(&physics, "overlap", "shape").unwrap();
    let sphere = t.case(&shape_ty, "sphere").unwrap();
    let payload = t.variant_payload(&shape_ty).unwrap();
    let ret = t.result_of(&physics, "overlap").unwrap();
    let (po, ok_ty, _) = t.result_payload(&ret).unwrap();
    let entry = t.list_element(&ok_ty.unwrap()).unwrap();
    let esize = t.size(&entry) as usize;
    let (ent_at, _) = t.field(&entry, "entity").unwrap();
    let (id_at, _) = t.field(&entry, "id").unwrap();
    let mut h = Scripted::new();
    let asked: Rc<RefCell<Vec<Vec<u8>>>> = Default::default();
    let seen = Rc::clone(&asked);
    let size = off[4] as usize + 4;
    h.on(&format!("{PHYSICS}#overlap"), move |cx, args| {
        seen.borrow_mut()
            .push(cx.bytes(args[0], Val::I32(size as i32)));
        let mut table = vec![0u8; 2 * esize];
        for (k, (e, id)) in [(9u64, 90u64), (11, 110)].into_iter().enumerate() {
            let at = k * esize;
            table[at + ent_at as usize..at + ent_at as usize + 8].copy_from_slice(&e.to_le_bytes());
            table[at + id_at as usize..at + id_at as usize + 8].copy_from_slice(&id.to_le_bytes());
        }
        let list = cx.alloc(&table);
        let rp = rp(args);
        cx.u8(rp, 0);
        cx.u32(rp + po, list);
        cx.u32(rp + po + 4, 2);
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let mut args = shape(1, [0.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
    args.extend([
        Val::F64(1.0),
        Val::F64(64.0),
        Val::F64(-2.0),
        Val::I64(5000),
    ]);
    let got = run.call("patina.host.world.overlap", &args).unwrap();
    let (list, n) = (got[0].i32() as u32, got[1].i32() as u32);
    assert_eq!(n, 2);
    let first = run.m.mem.read(list, 16).unwrap();
    assert_eq!(
        (
            u64::from_le_bytes(first[..8].try_into().unwrap()),
            u64::from_le_bytes(first[8..].try_into().unwrap())
        ),
        (9, 90),
        "the first body's entity"
    );
    let asked = asked.borrow();
    let a = &asked[0];
    let u64_at = |o: u32| u64::from_le_bytes(a[o as usize..o as usize + 8].try_into().unwrap());
    let f32_at = |o: u32| f32::from_le_bytes(a[o as usize..o as usize + 4].try_into().unwrap());
    let f64_at = |o: u32| f64::from_le_bytes(a[o as usize..o as usize + 8].try_into().unwrap());
    assert_eq!(
        (u64_at(off[0]), u64_at(off[0] + 8)),
        (0, 0),
        "the save's own world"
    );
    assert_eq!(a[off[1] as usize], sphere as u8);
    assert_eq!(f32_at(off[1] + payload), 2.0);
    assert_eq!(
        [f64_at(off[2]), f64_at(off[2] + 8), f64_at(off[2] + 16)],
        [1.0, 64.0, -2.0]
    );
    assert_eq!(f32_at(off[2] + 36), 1.0, "unturned: w is 1");
    assert_ne!(a[off[3] as usize], 0, "the bodies' classes");
    assert_eq!(
        u32::from_le_bytes(a[off[4] as usize..off[4] as usize + 4].try_into().unwrap()),
        1024,
        "at most the engine's most"
    );
}

/// A sweep from one place to another asks along the unit direction for the
/// distance between them; a body it meets is a hit on its entity, terrain a hit
/// on its block, and nothing is none.
#[test]
fn a_sweep_meets_a_body_or_terrain_or_nothing() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let physics = iface(&backend, PHYSICS);
    let off = offsets(
        &t,
        &physics,
        "shape-cast",
        &["space", "shape", "start", "dir", "max", "filter"],
    );
    let ret = t.result_of(&physics, "shape-cast").unwrap();
    let (po, ok_ty, _) = t.result_payload(&ret).unwrap();
    let (hpo, hit) = t.option_payload(&ok_ty.unwrap()).unwrap();
    let (target_at, target_ty) = t.field(&hit, "target").unwrap();
    let (toi_at, _) = t.field(&hit, "toi").unwrap();
    let (point_at, _) = t.field(&hit, "point").unwrap();
    let tp = target_at + t.variant_payload(&target_ty).unwrap();
    let body = t.case(&target_ty, "body").unwrap() as u8;
    let terrain = t.case(&target_ty, "terrain").unwrap() as u8;
    let answer: Rc<RefCell<Option<u8>>> = Rc::new(RefCell::new(Some(body)));
    let asked: Rc<RefCell<Vec<Vec<u8>>>> = Default::default();
    let mut h = Scripted::new();
    let (given, seen) = (Rc::clone(&answer), Rc::clone(&asked));
    let size = off[5] as usize + 4;
    h.on(&format!("{PHYSICS}#shape-cast"), move |cx, args| {
        seen.borrow_mut()
            .push(cx.bytes(args[0], Val::I32(size as i32)));
        let rp = rp(args);
        cx.u8(rp, 0);
        let Some(case) = *given.borrow() else {
            cx.u8(rp + po, 0);
            return Ok(vec![]);
        };
        let h = rp + po + hpo;
        cx.u8(rp + po, 1);
        cx.u8(h + target_at, case);
        if case == body {
            cx.u64(h + tp, 9);
            cx.u64(h + tp + 8, 90);
        } else {
            for (k, c) in [3i32, 60, -4].into_iter().enumerate() {
                cx.u32(h + tp + 4 * k as u32, c as u32);
            }
        }
        cx.u32(h + toi_at, 1.5f32.to_bits());
        for (k, x) in [3.0f64, 61.0, -4.0].into_iter().enumerate() {
            cx.u64(h + point_at + 8 * k as u32, x.to_bits());
        }
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let sweep = |run: &mut Run<'_>, to: [f64; 3]| {
        let mut args = shape(0, [0.5, 1.0, 0.5, 0.0, 0.0, 0.0]);
        args.extend([Val::F64(0.0), Val::F64(64.0), Val::F64(0.0)]);
        args.extend(to.map(Val::F64));
        run.call("patina.host.world.sweep", &args).unwrap()
    };
    let got = sweep(&mut run, [0.0, 64.0, 10.0]);
    assert_eq!(got[0].i32(), 1, "a hit");
    assert_eq!(got[4].f64(), 1.5, "how far along");
    assert_eq!((got[5].i32(), got[6].i64(), got[7].i64()), (1, 9, 90));
    assert_eq!(got[11].i32(), 0, "no block");
    let a = asked.borrow()[0].clone();
    let f32_at = |o: u32| f32::from_le_bytes(a[o as usize..o as usize + 4].try_into().unwrap());
    assert_eq!(
        [f32_at(off[3]), f32_at(off[3] + 4), f32_at(off[3] + 8)],
        [0.0, 0.0, 1.0],
        "the unit direction"
    );
    assert_eq!(f32_at(off[4]), 10.0, "the distance");
    *answer.borrow_mut() = Some(terrain);
    let got = sweep(&mut run, [0.0, 64.0, 10.0]);
    assert_eq!(got[5].i32(), 0, "no entity");
    assert_eq!(
        (got[11].i32(), got[12].i64(), got[13].i64(), got[14].i64()),
        (1, 3, 60, -4)
    );
    *answer.borrow_mut() = None;
    let got = sweep(&mut run, [0.0, 64.0, 10.0]);
    assert_eq!(got[0].i32(), 0, "nothing in the way");
    let asked_before = asked.borrow().len();
    let got = sweep(&mut run, [0.0, 64.0, 0.0]);
    assert_eq!(got[0].i32(), 0, "no length, no sweep");
    assert_eq!(asked.borrow().len(), asked_before, "not asked");
}

/// A mod that asks the physics reads its domain in every server system, and never
/// writes it; one that doesn't declares no such domain.
#[test]
fn asking_the_physics_reads_its_domain() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let physics_of = |decls: &Value| -> Vec<(bool, bool)> {
        items(at(decls, "server"))
            .iter()
            .flat_map(|m| items(at(m, "systems")).iter())
            .flat_map(|s| items(at(s, "domains")).to_vec())
            .filter(|d| matches!(at(d, "domain"), Value::Variant(n, None) if n == "Physics"))
            .map(|d| {
                let flag = |k: &str| matches!(at(&d, k), Value::Bool(true));
                (flag("read"), flag("write"))
            })
            .collect()
    };
    let read = physics_of(&declared(&backend, &linked));
    assert!(!read.is_empty(), "the probe asks the physics");
    assert!(read.iter().all(|f| *f == (true, false)), "{read:?}");
    let plain = linked_of(
        &backend,
        "component Plain {
    var n = 0
    on use(user: Player) { n += 1 }
}
",
    );
    assert!(physics_of(&declared(&backend, &plain)).is_empty());
}

fn linked_of(backend: &std::sync::Arc<Backend>, src: &str) -> patina_manifold::Linked {
    linked(build_with(backend, &[("plain.pta", src)], probe_assets()))
}

// ---- items --------------------------------------------------------------------------

/// The layout: a hotbar of 9, a balance section, a main section of 27.
fn layout(h: &mut Scripted, backend: &Backend) {
    let t = Types::new(&backend.resolve);
    let ret = t.result_of(&iface(backend, CONTAINERS), "layout").unwrap();
    let (po, ok_ty, _) = t.result_payload(&ret).unwrap();
    let (sections_off, sections) = t.field(&ok_ty.unwrap(), "sections").unwrap();
    let section = t.list_element(&sections).unwrap();
    let size = t.size(&section) as usize;
    let (name_off, _) = t.field(&section, "name").unwrap();
    let (slots_off, _) = t.field(&section, "slots").unwrap();
    let (balance_off, _) = t.field(&section, "balance").unwrap();
    h.on(&format!("{CONTAINERS}#layout"), move |cx, args| {
        let rp = rp(args);
        let mut table = vec![0u8; 3 * size];
        for (i, (name, slots, balance)) in [
            ("hotbar", 9u32, false),
            ("coins", 4, true),
            ("main", 27, false),
        ]
        .iter()
        .enumerate()
        {
            let p = cx.alloc(name.as_bytes());
            let e = &mut table[i * size..(i + 1) * size];
            e[name_off as usize..name_off as usize + 4].copy_from_slice(&p.to_le_bytes());
            e[name_off as usize + 4..name_off as usize + 8]
                .copy_from_slice(&(name.len() as u32).to_le_bytes());
            e[slots_off as usize..slots_off as usize + 4].copy_from_slice(&slots.to_le_bytes());
            e[balance_off as usize] = u8::from(*balance);
        }
        let at = cx.alloc(&table);
        cx.u8(rp, 0);
        cx.u32(rp + po + sections_off, at);
        cx.u32(rp + po + sections_off + 4, 3);
        Ok(vec![])
    });
}

/// A slot's item is `read-slot` of the section and index its number counts to
/// (the balance section left out): its kind and count; an empty slot, or a number
/// past the slots, is none and 0, the latter never asked.
#[test]
fn a_slot_is_read_by_its_section_and_index() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let containers = iface(&backend, CONTAINERS);
    let ret = t.result_of(&containers, "read-slot").unwrap();
    let (po, ok_ty, _) = t.result_payload(&ret).unwrap();
    let (spo, stack) = t.option_payload(&ok_ty.unwrap()).unwrap();
    let (kind_at, _) = t.field(&stack, "kind").unwrap();
    let (count_at, _) = t.field(&stack, "count").unwrap();
    let slot_ref = t.param_of(&containers, "read-slot", "slot").unwrap();
    let (section_at, _) = t.field(&slot_ref, "section").unwrap();
    let (index_at, index_ty) = t.field(&slot_ref, "slot").unwrap();
    let index_payload = index_at + t.variant_payload(&index_ty).unwrap();
    let asked: Rc<RefCell<Vec<(String, u32)>>> = Default::default();
    let mut h = Scripted::new();
    layout(&mut h, &backend);
    let seen = Rc::clone(&asked);
    h.on(&format!("{CONTAINERS}#read-slot"), move |cx, args| {
        let a = args[0].i32() as u32;
        let p = cx.bytes(Val::I32((a + section_at) as i32), Val::I32(8));
        let (ptr, len) = (
            u32::from_le_bytes(p[..4].try_into().unwrap()),
            u32::from_le_bytes(p[4..].try_into().unwrap()),
        );
        let name = cx.text(Val::I32(ptr as i32), Val::I32(len as i32));
        let i = cx.bytes(Val::I32((a + index_payload) as i32), Val::I32(4));
        let index = u32::from_le_bytes(i.try_into().unwrap());
        seen.borrow_mut().push((name.clone(), index));
        let rp = rp(args);
        cx.u8(rp, 0);
        if index == 7 {
            cx.u8(rp + po, 0);
            return Ok(vec![]);
        }
        let key = cx.alloc(b"base:apple");
        cx.u8(rp + po, 1);
        cx.u32(rp + po + spo + kind_at, key);
        cx.u32(rp + po + spo + kind_at + 4, 10);
        cx.u32(rp + po + spo + count_at, 12);
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let slot = |n: i64| {
        [
            Val::I64(USER.0 as i64),
            Val::I64(USER.1 as i64),
            Val::I64(n),
        ]
    };
    let got = run
        .call("patina.host.inventory.item_in", &slot(11))
        .unwrap();
    assert_eq!(got[0].i32(), 1);
    let key = run
        .m
        .mem
        .read(got[1].i32() as u32, got[2].i32() as u32)
        .unwrap();
    assert_eq!(key, b"base:apple");
    let got = run
        .call("patina.host.inventory.count_in", &slot(2))
        .unwrap();
    assert_eq!(got[0].i64(), 12);
    let got = run
        .call("patina.host.inventory.item_in", &slot(16))
        .unwrap();
    assert_eq!(got[0].i32(), 0, "an empty slot");
    let got = run
        .call("patina.host.inventory.count_in", &slot(16))
        .unwrap();
    assert_eq!(got[0].i64(), 0);
    for past in [36, -1] {
        let got = run
            .call("patina.host.inventory.item_in", &slot(past))
            .unwrap();
        assert_eq!(got[0].i32(), 0, "{past}: no such slot");
    }
    assert_eq!(
        *asked.borrow(),
        [
            ("main".to_string(), 2),
            ("hotbar".to_string(), 2),
            ("main".to_string(), 7),
            ("main".to_string(), 7),
        ]
    );
}

/// An item kind's facts are `items.kind` of its key: its largest stack, and whether
/// its stacks are unique; a key the game has no item of fails the run.
#[test]
fn an_item_kinds_facts_are_its_registry_entry() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let items_if = iface(&backend, ITEMS);
    let ret = t.result_of(&items_if, "kind").unwrap();
    let (ipo, info) = t.option_payload(&ret).unwrap();
    let (max_at, _) = t.field(&info, "max-stack").unwrap();
    let (identity_at, identity) = t.field(&info, "identity").unwrap();
    let unique = t.case(&identity, "unique").unwrap() as u8;
    let mut h = Scripted::new();
    h.on(&format!("{ITEMS}#kind"), move |cx, args| {
        let rp = rp(args);
        let key = cx.text(args[0], args[1]);
        if key != "base:apple" && key != "base:sword" {
            cx.u8(rp, 0);
            return Ok(vec![]);
        }
        cx.u8(rp, 1);
        let sword = key == "base:sword";
        cx.u32(rp + ipo + max_at, if sword { 1 } else { 64 });
        cx.u8(
            rp + ipo + identity_at,
            if sword { unique } else { 1 - unique },
        );
        Ok(vec![])
    });
    let mut run = run_with(&linked, h, "base:applebase:swordbase:nope!");
    let key = |at: u32, n: i32| [Val::I32((TEXT + at) as i32), Val::I32(n)];
    let max = |run: &mut Run<'_>, k: [Val; 2]| {
        run.call("patina.host.item.max_stack", &k).unwrap()[0].i64()
    };
    let unique_of =
        |run: &mut Run<'_>, k: [Val; 2]| run.call("patina.host.item.unique", &k).unwrap()[0].i32();
    assert_eq!(max(&mut run, key(0, 10)), 64);
    assert_eq!(unique_of(&mut run, key(0, 10)), 0);
    assert_eq!(max(&mut run, key(10, 10)), 1);
    assert_eq!(unique_of(&mut run, key(10, 10)), 1);
    assert!(run.call("patina.host.item.max_stack", &key(20, 9)).is_err());
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(why.contains("the game has no item of that kind"), "{why}");
}

// ---- a command's run ----------------------------------------------------------------

/// A run's values are `commands.value` of the run and the name, each read as the
/// kind it asks for (a whole number read as a number too), none when not given or
/// given as another kind; `given` asks `given`; `reply` sends the words and whether
/// they are an error, a refusal failing the run.
#[test]
fn a_runs_values_are_read_by_name_and_reply_answers_it() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let commands = iface(&backend, COMMANDS);
    let ret = t.result_of(&commands, "value").unwrap();
    let (vpo, value) = t.option_payload(&ret).unwrap();
    let pay = vpo + t.variant_payload(&value).unwrap();
    let case = |c: &str| t.case(&value, c).unwrap() as u8;
    let (word, int, float, boolean, coords) = (
        case("word"),
        case("int"),
        case("float"),
        case("bool"),
        case("coords"),
    );
    let (rpo, _, err) = t
        .result_payload(&t.result_of(&commands, "reply").unwrap())
        .unwrap();
    let gone = t.case(&err.unwrap(), "gone").unwrap() as u8;
    let mut h = Scripted::new();
    h.on(&format!("{COMMANDS}#value"), move |cx, args| {
        assert_eq!(args[0].i64(), 31, "the run");
        let rp = rp(args);
        let name = cx.text(args[1], args[2]);
        cx.u8(rp, 1);
        match name.as_str() {
            "name" => {
                let p = cx.alloc(b"west");
                cx.u8(rp + vpo, word);
                cx.u32(rp + pay, p);
                cx.u32(rp + pay + 4, 4);
            }
            "count" => {
                cx.u8(rp + vpo, int);
                cx.u64(rp + pay, (-6i64) as u64);
            }
            "speed" => {
                cx.u8(rp + vpo, float);
                cx.u64(rp + pay, 2.5f64.to_bits());
            }
            "loud" => {
                cx.u8(rp + vpo, boolean);
                cx.u8(rp + pay, 1);
            }
            "at" => {
                cx.u8(rp + vpo, coords);
                for (k, x) in [1.0f64, 2.0, 3.0].into_iter().enumerate() {
                    cx.u64(rp + pay + 8 * k as u32, x.to_bits());
                }
            }
            _ => cx.u8(rp, 0),
        }
        Ok(vec![])
    });
    h.on(&format!("{COMMANDS}#given"), |cx, args| {
        Ok(vec![Val::I32(i32::from(
            cx.text(args[1], args[2]) == "loud",
        ))])
    });
    let replies: Rc<RefCell<Vec<(String, i32)>>> = Default::default();
    let (seen, refuse) = (Rc::clone(&replies), Rc::new(RefCell::new(false)));
    let no = Rc::clone(&refuse);
    h.on(&format!("{COMMANDS}#reply"), move |cx, args| {
        seen.borrow_mut()
            .push((cx.text(args[1], args[2]), args[3].i32()));
        let rp = rp(args);
        if *no.borrow() {
            cx.u8(rp, 1);
            cx.u8(rp + rpo, gone);
        } else {
            cx.u8(rp, 0);
        }
        Ok(vec![])
    });
    let mut run = run_with(&linked, h, "namecountspeedloudatnope");
    let name = |at: u32, n: i32| [Val::I64(31), Val::I32((TEXT + at) as i32), Val::I32(n)];
    let got = run.call("patina.host.command.word", &name(0, 4)).unwrap();
    assert_eq!(got[0].i32(), 1);
    assert_eq!(run.m.mem.read(got[1].i32() as u32, 4).unwrap(), b"west");
    let got = run
        .call("patina.host.command.integer", &name(4, 5))
        .unwrap();
    assert_eq!((got[0].i32(), got[1].i64()), (1, -6));
    let got = run.call("patina.host.command.number", &name(4, 5)).unwrap();
    assert_eq!(
        (got[0].i32(), got[1].f64()),
        (1, -6.0),
        "a whole number as a number"
    );
    let got = run.call("patina.host.command.number", &name(9, 5)).unwrap();
    assert_eq!((got[0].i32(), got[1].f64()), (1, 2.5));
    let got = run
        .call("patina.host.command.integer", &name(9, 5))
        .unwrap();
    assert_eq!(got[0].i32(), 0, "a number is no whole number");
    let got = run.call("patina.host.command.flag", &name(14, 4)).unwrap();
    assert_eq!((got[0].i32(), got[1].i32()), (1, 1));
    let got = run.call("patina.host.command.place", &name(18, 2)).unwrap();
    let place: Vec<f64> = got[1..].iter().map(|v| v.f64()).collect();
    assert_eq!((got[0].i32(), place), (1, vec![1.0, 2.0, 3.0]));
    let got = run.call("patina.host.command.word", &name(20, 4)).unwrap();
    assert_eq!(got[0].i32(), 0, "not given");
    let given = |run: &mut Run<'_>, at, n| {
        run.call("patina.host.command.given", &name(at, n)).unwrap()[0].i32()
    };
    assert_eq!(given(&mut run, 14, 4), 1);
    assert_eq!(given(&mut run, 20, 4), 0);
    let reply = [
        Val::I64(31),
        Val::I32(TEXT as i32),
        Val::I32(4),
        Val::I32(1),
    ];
    run.call("patina.host.command.reply", &reply).unwrap();
    assert_eq!(*replies.borrow(), [("name".to_string(), 1)]);
    *refuse.borrow_mut() = true;
    assert!(run.call("patina.host.command.reply", &reply).is_err());
}
