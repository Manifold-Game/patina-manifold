//! Stage 30, mod reach batch 4: light, chunks, a block's facts, fluids and who sees
//! an entity, built through every stage against Manifold's real host bundle, and
//! each glue function run on a scripted engine.
//!
//! - `world.sky_light` is `world-edit.sky-light-at` of the place, none where it
//!   isn't loaded; `is_loaded` is whether `block-at` reads it;
//! - `world.hold_chunks` is `block-transaction.hold-chunks` of the box, its corners
//!   each axis's least first, as the mod; `release` is `release-chunks`;
//! - `Block.solid`, `opaque` and `light` are `block-values.facts-of` of the type's
//!   default value;
//! - `world.fluid_at`, `fluid_level` and `is_fluid_source` are `fluid-of` of the
//!   cell's value, the type named back by `asset-key`; `set_fluid` is `fluid-value`
//!   then `set-block`, a refusal of the value the run's failure;
//! - `entity.show_only_to`, `hide_from` and `show_to_everyone` are
//!   `visibility.set-shown-to`, the players' durable ids out of Patina's rows;
//!   `shown_to` is `visibility.shows`.
//!
//! Fails without an engine.

mod review_backend_support;

use std::cell::RefCell;
use std::rc::Rc;

use patina_interp::Val;
use patina_manifold::Backend;
use patina_manifold_interp::scripted::Scripted;
use patina_wasm::abi::Types;
use review_backend_support::*;

const EDIT: &str = "manifold:world/world-edit";
const VALUES: &str = "manifold:world/block-values";
const TRANSACTION: &str = "manifold:world/block-transaction";
const VISIBILITY: &str = "manifold:entity/visibility";
const ENTITY: &str = "manifold:entity/entity";
/// Where a test hands the guest a key's bytes.
const KEY: u32 = 3 << 20;
/// Where it hands the guest a list of players' rows.
const ROWS: u32 = KEY + 64;
/// The probe's entity: its handle.
const ME: i64 = 4;
/// The type id the engine gives `base:water`, and its default value.
const WATER: u32 = 21;
const WATER_VALUE: u32 = 900;
/// The value a cell of flowing water holds.
const FLOWING: u32 = 903;

const PROBE: &str = "component Probe {
    var n = 0

    on use(user: Player) {
        let p = BlockPos(x: 1, y: 64, z: -2)
        if let s = world.sky_light(p) { n += s }
        if world.is_loaded(p) { n += 1 }
        let h = world.hold_chunks(p, to: BlockPos(x: -8, y: 0, z: 20))
        h.release()
        let w = @base:water
        if w.solid || w.opaque { n += w.light }
        if let f = world.fluid_at(p) {
            if f == @base:water { n += 1 }
        }
        n += world.fluid_level(p)
        if world.is_fluid_source(p) { n += 1 }
        world.set_fluid(p, fluid: @base:water, level: 3) ?? return
        entity.show_only_to([user])
        entity.hide_from(world.players)
        entity.show_to_everyone()
        if entity.shown_to(user) { n += 1 }
    }
}
";

fn probe() -> Option<(std::sync::Arc<Backend>, patina_manifold::Linked)> {
    let backend = backend()?;
    let linked = linked(build_with(&backend, &[("probe.pta", PROBE)], assets()));
    Some((backend, linked))
}

fn iface(backend: &Backend, name: &str) -> String {
    format!("{name}@{}", backend.resolved.version)
}

/// The return pointer: an import's last value.
fn rp(args: &[Val]) -> u32 {
    args[args.len() - 1].i32() as u32
}

/// A run with `base:water` at [`KEY`].
fn run_of(linked: &patina_manifold::Linked, h: Scripted) -> Run<'_> {
    let mut run = Run::new(linked, h);
    run.m.mem.ensure(ROWS + 256);
    run.m.mem.write(KEY, b"base:water").unwrap();
    run
}

/// The place `(1, 64, -2)`, as a glue function takes it.
fn place() -> Vec<Val> {
    vec![Val::I64(1), Val::I64(64), Val::I64(-2)]
}

/// `block-at` answering `value`, or `unloaded` when there is none.
fn cells(h: &mut Scripted, backend: &Backend, value: Rc<RefCell<Option<u32>>>) {
    let t = Types::new(&backend.resolve);
    let ret = t.result_of(&iface(backend, EDIT), "block-at").unwrap();
    let (po, _, err) = t.result_payload(&ret).unwrap();
    let unloaded = t.case(&err.unwrap(), "unloaded").unwrap();
    h.on(&format!("{EDIT}#block-at"), move |cx, args| {
        assert_eq!(&args[2..5], &[Val::I32(1), Val::I32(64), Val::I32(-2)]);
        let rp = rp(args);
        match *value.borrow() {
            Some(v) => {
                cx.u8(rp, 0);
                cx.u32(rp + po, v);
            }
            None => {
                cx.u8(rp, 1);
                cx.u8(rp + po, unloaded as u8);
            }
        }
        Ok(vec![])
    });
}

/// `asset-id` naming [`WATER`] for `base:water` under `manifold:block`, and
/// `asset-key` naming it back.
fn water_type(h: &mut Scripted, backend: &Backend) {
    let t = Types::new(&backend.resolve);
    let entity = iface(backend, ENTITY);
    let (ipo, iok, _) = t
        .result_payload(&t.result_of(&entity, "asset-id").unwrap())
        .unwrap();
    let (isome, _) = t.option_payload(&iok.unwrap()).unwrap();
    h.on(&format!("{ENTITY}#asset-id"), move |cx, args| {
        assert_eq!(cx.text(args[0], args[1]), "manifold:block");
        let rp = rp(args);
        let water = cx.text(args[2], args[3]) == "base:water";
        cx.u8(rp, 0);
        cx.u8(rp + ipo, u8::from(water));
        cx.u32(rp + ipo + isome, WATER);
        Ok(vec![])
    });
    let (kpo, kok, _) = t
        .result_payload(&t.result_of(&entity, "asset-key").unwrap())
        .unwrap();
    let (ksome, _) = t.option_payload(&kok.unwrap()).unwrap();
    h.on(&format!("{ENTITY}#asset-key"), move |cx, args| {
        assert_eq!(cx.text(args[0], args[1]), "manifold:block");
        assert_eq!(args[2].i32() as u32, WATER);
        let rp = rp(args);
        let key = cx.alloc(b"base:water");
        cx.u8(rp, 0);
        cx.u8(rp + kpo, 1);
        cx.u32(rp + kpo + ksome, key);
        cx.u32(rp + kpo + ksome + 4, 10);
        Ok(vec![])
    });
}

/// The sky light is `sky-light-at` of the place in the run's world: a level is
/// `(1, level)`, an unloaded place none, as an unread cell is.
#[test]
fn the_sky_light_is_read_and_an_unloaded_place_is_none() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let ret = t.result_of(&iface(&backend, EDIT), "sky-light-at").unwrap();
    let (po, _, err) = t.result_payload(&ret).unwrap();
    let unloaded = t.case(&err.unwrap(), "unloaded").unwrap();
    let light: Rc<RefCell<Option<u8>>> = Rc::new(RefCell::new(Some(15)));
    let mut h = Scripted::new();
    let given = Rc::clone(&light);
    h.on(&format!("{EDIT}#sky-light-at"), move |cx, args| {
        assert_eq!(&args[2..5], &[Val::I32(1), Val::I32(64), Val::I32(-2)]);
        let rp = rp(args);
        match *given.borrow() {
            Some(v) => {
                cx.u8(rp, 0);
                cx.u8(rp + po, v);
            }
            None => {
                cx.u8(rp, 1);
                cx.u8(rp + po, unloaded as u8);
            }
        }
        Ok(vec![])
    });
    let cell = Rc::new(RefCell::new(Some(WATER_VALUE)));
    cells(&mut h, &backend, Rc::clone(&cell));
    let mut run = run_of(&linked, h);
    let got = run.call("patina.host.world.sky_light", &place()).unwrap();
    assert_eq!((got[0].i32(), got[1].i64()), (1, 15));
    *light.borrow_mut() = Some(0);
    let got = run.call("patina.host.world.sky_light", &place()).unwrap();
    assert_eq!((got[0].i32(), got[1].i64()), (1, 0), "covered");
    *light.borrow_mut() = None;
    let got = run.call("patina.host.world.sky_light", &place()).unwrap();
    assert_eq!(got[0].i32(), 0, "none where it isn't loaded");
    let loaded = run.call("patina.host.world.is_loaded", &place()).unwrap();
    assert_eq!(loaded[0].i32(), 1);
    *cell.borrow_mut() = None;
    let loaded = run.call("patina.host.world.is_loaded", &place()).unwrap();
    assert_eq!(loaded[0].i32(), 0, "unloaded");
}

/// A hold names the box's least corner then its greatest, as the mod; the hold
/// is the engine's id, and `release` hands it back.
#[test]
fn a_hold_keeps_a_box_whose_corners_are_put_in_order_and_release_hands_it_back() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let ret = t
        .result_of(&iface(&backend, TRANSACTION), "hold-chunks")
        .unwrap();
    let (po, _, _) = t.result_payload(&ret).unwrap();
    let mut h = Scripted::new();
    h.on(&format!("{TRANSACTION}#hold-chunks"), move |cx, args| {
        let n = args.len();
        let bounds: Vec<i32> = args[n - 7..n - 1].iter().map(|v| v.i32()).collect();
        assert_eq!(bounds, [-8, 0, -2, 1, 64, 20], "least, then greatest");
        let rp = rp(args);
        cx.u8(rp, 0);
        cx.u64(rp + po, 77);
        Ok(vec![])
    });
    h.on(&format!("{TRANSACTION}#release-chunks"), |_, args| {
        assert_eq!(args[0].i64(), 77);
        Ok(vec![Val::I32(1)])
    });
    let mut run = run_of(&linked, h);
    let mut args = place();
    args.extend([Val::I64(-8), Val::I64(0), Val::I64(20)]);
    let hold = run.call("patina.host.world.hold_chunks", &args).unwrap();
    assert_eq!(hold[0].i64(), 77);
    run.call("patina.host.chunk_hold.release", &[Val::I64(77)])
        .unwrap();
    assert_eq!(
        run.host()
            .asked(&format!("{TRANSACTION}#release-chunks"))
            .len(),
        1
    );
}

/// A block's facts are `facts-of` of its type's default value; a key the game has
/// no block of fails the run.
#[test]
fn a_blocks_facts_are_read_of_its_default_value() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let values = iface(&backend, VALUES);
    let (dpo, _, _) = t
        .result_payload(&t.result_of(&values, "default-value").unwrap())
        .unwrap();
    let (fpo, facts, _) = t
        .result_payload(&t.result_of(&values, "facts-of").unwrap())
        .unwrap();
    let facts = facts.unwrap();
    let at = |f: &str| t.field(&facts, f).unwrap().0;
    let (solid, opaque, light) = (at("solid"), at("opaque"), at("light"));
    let mut h = Scripted::new();
    water_type(&mut h, &backend);
    h.on(&format!("{VALUES}#default-value"), move |cx, args| {
        assert_eq!(args[0].i32() as u32, WATER);
        let rp = rp(args);
        cx.u8(rp, 0);
        cx.u32(rp + dpo, WATER_VALUE);
        Ok(vec![])
    });
    h.on(&format!("{VALUES}#facts-of"), move |cx, args| {
        assert_eq!(args[0].i32() as u32, WATER_VALUE);
        let rp = rp(args);
        cx.u8(rp, 0);
        cx.u8(rp + fpo + solid, 0);
        cx.u8(rp + fpo + opaque, 1);
        cx.u8(rp + fpo + light, 6);
        Ok(vec![])
    });
    let mut run = run_of(&linked, h);
    let key = [Val::I32(KEY as i32), Val::I32(10)];
    let got = |run: &mut Run<'_>, fact: &str| {
        run.call(&format!("patina.host.block.{fact}"), &key)
            .unwrap()[0]
    };
    assert_eq!(got(&mut run, "solid").i32(), 0);
    assert_eq!(got(&mut run, "opaque").i32(), 1);
    assert_eq!(got(&mut run, "light").i64(), 6);
    run.m.mem.write(KEY, b"base:noxxx").unwrap();
    assert!(
        run.call("patina.host.block.light", &key).is_err(),
        "no such block"
    );
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(why.contains("no block of the type named"), "{why}");
}

/// The fluid at a place is `fluid-of` of its value: its type named back by its
/// key, its level in eighths and whether it is a source; a place of no fluid, or
/// not loaded, is none, 0 and false.
#[test]
fn a_places_fluid_is_its_type_level_and_source() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let values = iface(&backend, VALUES);
    let (po, ok, _) = t
        .result_payload(&t.result_of(&values, "fluid-of").unwrap())
        .unwrap();
    let (some_po, cell_ty) = t.option_payload(&ok.unwrap()).unwrap();
    let at = |f: &str| t.field(&cell_ty, f).unwrap().0;
    let (fluid, level, source) = (at("fluid"), at("level"), at("source"));
    let mut h = Scripted::new();
    water_type(&mut h, &backend);
    let cell = Rc::new(RefCell::new(Some(FLOWING)));
    cells(&mut h, &backend, Rc::clone(&cell));
    h.on(&format!("{VALUES}#fluid-of"), move |cx, args| {
        let rp = rp(args);
        cx.u8(rp, 0);
        let v = args[0].i32() as u32;
        if v != FLOWING && v != WATER_VALUE {
            cx.u8(rp + po, 0);
            return Ok(vec![]);
        }
        let c = rp + po + some_po;
        cx.u8(rp + po, 1);
        cx.u32(c + fluid, WATER);
        cx.u8(c + level, if v == FLOWING { 5 } else { 8 });
        cx.u8(c + source, u8::from(v == WATER_VALUE));
        Ok(vec![])
    });
    let mut run = run_of(&linked, h);
    let kind = run.call("patina.host.world.fluid_at", &place()).unwrap();
    assert_eq!(kind[0].i32(), 1);
    let bytes = run
        .m
        .mem
        .read(kind[1].i32() as u32, kind[2].i32() as u32)
        .unwrap();
    assert_eq!(bytes, b"base:water");
    let lvl = run.call("patina.host.world.fluid_level", &place()).unwrap();
    assert_eq!(lvl[0].i64(), 5);
    let src = run
        .call("patina.host.world.is_fluid_source", &place())
        .unwrap();
    assert_eq!(src[0].i32(), 0, "flowing");
    *cell.borrow_mut() = Some(WATER_VALUE);
    let src = run
        .call("patina.host.world.is_fluid_source", &place())
        .unwrap();
    assert_eq!(src[0].i32(), 1, "a source");
    for empty in [Some(1), None] {
        *cell.borrow_mut() = empty;
        let kind = run.call("patina.host.world.fluid_at", &place()).unwrap();
        assert_eq!(kind[0].i32(), 0, "{empty:?}");
        let lvl = run.call("patina.host.world.fluid_level", &place()).unwrap();
        assert_eq!(lvl[0].i64(), 0, "{empty:?}");
        let src = run
            .call("patina.host.world.is_fluid_source", &place())
            .unwrap();
        assert_eq!(src[0].i32(), 0, "{empty:?}");
    }
}

/// A fluid is set as `fluid-value` of its type and level, then `set-block` of that
/// value; a level the engine refuses fails the run in words.
#[test]
fn a_fluid_is_set_by_its_value_and_a_refused_level_fails_the_run() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let values = iface(&backend, VALUES);
    let (po, _, err) = t
        .result_payload(&t.result_of(&values, "fluid-value").unwrap())
        .unwrap();
    let out_of_range = t.case(&err.unwrap(), "out-of-range").unwrap();
    let mut h = Scripted::new();
    water_type(&mut h, &backend);
    h.on(&format!("{VALUES}#fluid-value"), move |cx, args| {
        assert_eq!(args[0].i32() as u32, WATER);
        let rp = rp(args);
        let level = args[1].i32();
        if (1..=8).contains(&level) {
            cx.u8(rp, 0);
            cx.u32(rp + po, 1000 + level as u32);
        } else {
            cx.u8(rp, 1);
            cx.u8(rp + po, out_of_range as u8);
        }
        Ok(vec![])
    });
    h.on(&format!("{EDIT}#set-block"), |cx, args| {
        cx.u8(rp(args), 0);
        Ok(vec![])
    });
    let mut run = run_of(&linked, h);
    let args = |level: i64| {
        let mut a = place();
        a.extend([Val::I32(KEY as i32), Val::I32(10), Val::I64(level)]);
        a
    };
    let got = run.call("patina.host.world.set_fluid", &args(3)).unwrap();
    assert_eq!(got[0].i32(), -1, "done");
    let set = run.host().asked(&format!("{EDIT}#set-block"));
    let set = &set[0].args;
    assert_eq!(set[set.len() - 2], Val::I32(1003), "the value set");
    for level in [9, 300, -1] {
        assert!(
            run.call("patina.host.world.set_fluid", &args(level))
                .is_err(),
            "{level}"
        );
        let why = run.host().failing.last().cloned().unwrap_or_default();
        assert!(why.contains("a fluid's level is 1 to 8"), "{why}");
    }
}

/// A rule names its case and the players' durable ids, two halves each, out of
/// Patina's rows; `everyone` names none; `shown_to` asks `shows` of the entity and
/// the player's id. A refusal fails the run.
#[test]
fn who_sees_an_entity_is_set_by_durable_ids_and_read_back() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let vis = iface(&backend, VISIBILITY);
    let rule = t.param_of(&vis, "set-shown-to", "shown").unwrap();
    let case = |c: &str| t.case(&rule, c).unwrap() as i32;
    let (only, all_but, everyone) = (case("only"), case("all-but"), case("everyone"));
    let (po, _, err) = t
        .result_payload(&t.result_of(&vis, "set-shown-to").unwrap())
        .unwrap();
    let gone = t.case(&err.unwrap(), "gone").unwrap();
    type Set = (i32, Vec<u64>);
    let sets: Rc<RefCell<Vec<Set>>> = Rc::new(RefCell::new(Vec::new()));
    let refuse = Rc::new(RefCell::new(false));
    let mut h = Scripted::new();
    let (seen, no) = (Rc::clone(&sets), Rc::clone(&refuse));
    h.on(&format!("{VISIBILITY}#set-shown-to"), move |cx, args| {
        assert_eq!(args[0].i64(), ME);
        let (ptr, n) = (args[2].i32() as u32, args[3].i32() as u32);
        let bytes = if n == 0 {
            Vec::new()
        } else {
            cx.bytes(Val::I32(ptr as i32), Val::I32((16 * n) as i32))
        };
        let ids = bytes
            .chunks(8)
            .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
            .collect();
        seen.borrow_mut().push((args[1].i32(), ids));
        let rp = rp(args);
        if *no.borrow() {
            cx.u8(rp, 1);
            cx.u8(rp + po, gone as u8);
        } else {
            cx.u8(rp, 0);
        }
        Ok(vec![])
    });
    h.on(&format!("{VISIBILITY}#shows"), |_, args| {
        assert_eq!(args[0].i64(), ME);
        Ok(vec![Val::I32(i32::from(args[1].i64() == 11))])
    });
    let mut run = run_of(&linked, h);
    // Two players' rows: peer, id's halves, body and its lasting id.
    for (k, row) in [[9i64, 11, 12, 50, 500], [8, 21, 22, 0, 0]]
        .into_iter()
        .enumerate()
    {
        for (j, v) in row.into_iter().enumerate() {
            let at = ROWS + 40 * k as u32 + 8 * j as u32;
            run.m.mem.write(at, &v.to_le_bytes()).unwrap();
        }
    }
    let list = |n: i32| [Val::I64(ME), Val::I32(ROWS as i32), Val::I32(n)];
    run.call("patina.host.entity.show_only_to", &list(2))
        .unwrap();
    run.call("patina.host.entity.hide_from", &list(1)).unwrap();
    run.call("patina.host.entity.show_to_everyone", &[Val::I64(ME)])
        .unwrap();
    assert_eq!(
        *sets.borrow(),
        [
            (only, vec![11, 12, 21, 22]),
            (all_but, vec![11, 12]),
            (everyone, vec![]),
        ]
    );
    let shown = |run: &mut Run<'_>, high: i64| {
        run.call(
            "patina.host.entity.shown_to",
            &[Val::I64(ME), Val::I64(high), Val::I64(high + 1)],
        )
        .unwrap()[0]
            .i32()
    };
    assert_eq!(shown(&mut run, 11), 1);
    assert_eq!(shown(&mut run, 21), 0);
    *refuse.borrow_mut() = true;
    assert!(
        run.call("patina.host.entity.show_to_everyone", &[Val::I64(ME)])
            .is_err()
    );
    let why = run.host().failing.last().cloned().unwrap_or_default();
    assert!(why.contains("who sees the entity was not set"), "{why}");
}
