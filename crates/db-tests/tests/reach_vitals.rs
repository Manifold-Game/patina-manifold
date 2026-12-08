//! Stage 29, mod reach batch 3: an entity's effects in force, a stat's parts and a
//! mod's own modifier, built through every stage against Manifold's real host
//! bundle, and each glue function run on a scripted engine.
//!
//! - `entity.effects` is `gameplay.effects-of`, each row a Patina `ActiveEffect`:
//!   the key, level, stacks, the ticks left in seconds at the world's rate (none:
//!   until removed) and the source;
//! - `entity.stat_base` and `stat_fraction` are `gameplay.read-stat-parts` of the
//!   one entity and stat, for that part: none for NaN or no row;
//! - `entity.stat_modifier` is `gameplay.stat-modifier`, the change by its case's
//!   number and the key by its 32-bit FNV-1a, as `add_stat_modifier` keys it.
//!
//! The events (`damage_cancelled`, `attack_cancelled`, `effect_applied`,
//! `effect_ended`) are `questbook_run`'s. Fails without an engine.

mod review_backend_support;

use std::cell::RefCell;
use std::rc::Rc;

use patina_interp::Val;
use patina_ir::MemTy;
use patina_manifold::Backend;
use patina_manifold_interp::scripted::Scripted;
use patina_wasm::abi::Types;
use review_backend_support::*;

const GAMEPLAY: &str = "manifold:entity/gameplay";
/// Where a test hands the guest a key's bytes.
const KEY: u32 = 3 << 20;
/// Where it hands the guest a modifier's key.
const NAME: u32 = KEY + 64;
/// The entity read: its handle.
const FOE: u64 = 4;
/// Who applied an effect: its handle and lasting id.
const BY: (u64, u64) = (7, 70);
/// The stat id the engine gives `base:stat/speed`.
const SPEED: u32 = 5;

const PROBE: &str = "component Probe {
    var n = 0
    on use(other) {
        for e in other.effects { n += e.level }
        if let b = other.stat_base(@base:stat/speed) { n += 1 }
        if let f = other.stat_fraction(@base:stat/speed) { n += 1 }
        if let m = other.stat_modifier(@base:stat/speed, change: .more, key: \"frost\") { n += 1 }
    }
}
";

fn probe() -> Option<(std::sync::Arc<Backend>, patina_manifold::Linked)> {
    let backend = backend()?;
    let mut a = assets();
    a.add("stat", "base:stat/speed");
    let linked = linked(build_with(&backend, &[("probe.pta", PROBE)], a));
    Some((backend, linked))
}

fn iface(backend: &Backend) -> String {
    format!("{GAMEPLAY}@{}", backend.resolved.version)
}

fn f64_of(v: &Val) -> f64 {
    match v {
        Val::F64(x) => *x,
        other => panic!("an f64 wanted: {other:?}"),
    }
}

/// `stat-id` answering [`SPEED`] for `base:stat/speed`.
fn stat_ids(h: &mut Scripted, backend: &Backend) {
    let t = Types::new(&backend.resolve);
    let (po, ok_ty, _) = t
        .result_payload(&t.result_of(&iface(backend), "stat-id").unwrap())
        .unwrap();
    let (spo, _) = t.option_payload(&ok_ty.unwrap()).unwrap();
    h.on(&format!("{GAMEPLAY}#stat-id"), move |cx, args| {
        assert_eq!(cx.text(args[0], args[1]), "base:stat/speed");
        let rp = args[2].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + po, 1);
        cx.u32(rp + po + spo, SPEED);
        Ok(vec![])
    });
}

/// A run with `base:stat/speed` at [`KEY`] and `frost` at [`NAME`].
fn run_of(linked: &patina_manifold::Linked, h: Scripted) -> Run<'_> {
    let mut run = Run::new(linked, h);
    run.m.mem.ensure(NAME + 64);
    run.m.mem.write(KEY, b"base:stat/speed").unwrap();
    run.m.mem.write(NAME, b"frost").unwrap();
    run
}

/// The effects in force are rows of nine flat values, eight bytes each: the key's
/// text and length, the level, the stacks, `left` (a tag and seconds: the ticks over
/// the world's rate, 40 here) and `by` (a tag, handle and lasting id).
#[test]
fn the_effects_in_force_are_rows_with_the_time_left_in_seconds() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let ret = t.result_of(&iface(&backend), "effects-of").unwrap();
    let (po, ok_ty, _) = t.result_payload(&ret).unwrap();
    let row = t.list_element(&ok_ty.unwrap()).unwrap();
    let size = t.size(&row);
    let at = |f: &str| t.field(&row, f).unwrap();
    let (effect, level, stacks) = (at("effect").0, at("level").0, at("stacks").0);
    let (left, left_ty) = at("remaining-ticks");
    let (left_po, _) = t.option_payload(&left_ty).unwrap();
    let (by, by_ty) = at("source");
    let (by_po, by_ref) = t.option_payload(&by_ty).unwrap();
    let (handle, id) = (
        t.field(&by_ref, "entity").unwrap().0,
        t.field(&by_ref, "id").unwrap().0,
    );
    let mut h = Scripted::new();
    h.on(&format!("{GAMEPLAY}#effects-of"), move |cx, args| {
        let rp = args[1].i32() as u32;
        cx.u8(rp, 0);
        if args[0].i64() != FOE as i64 {
            // A gone entity: nothing in force.
            cx.u32(rp + po, 0);
            cx.u32(rp + po + 4, 0);
            return Ok(vec![]);
        }
        let slow = cx.alloc(b"base:effect/slowness");
        let regen = cx.alloc(b"base:effect/regen");
        let rows = cx.alloc(&vec![0u8; 2 * size as usize]);
        // Slowness: level 2, three stacks, 100 ticks left, applied by BY.
        cx.u32(rows + effect, slow);
        cx.u32(rows + effect + 4, 20);
        cx.u8(rows + level, 2);
        cx.u32(rows + stacks, 3);
        cx.u8(rows + left, 1);
        cx.u64(rows + left + left_po, 100);
        cx.u8(rows + by, 1);
        cx.u64(rows + by + by_po + handle, BY.0);
        cx.u64(rows + by + by_po + id, BY.1);
        // Regeneration: level 1, one stack, endless, the world's.
        let r = rows + size;
        cx.u32(r + effect, regen);
        cx.u32(r + effect + 4, 17);
        cx.u8(r + level, 1);
        cx.u32(r + stacks, 1);
        cx.u32(rp + po, rows);
        cx.u32(rp + po + 4, 2);
        Ok(vec![])
    });
    let mut run = Run::new(&linked, h);
    let got = run
        .call("patina.host.entity.effects", &[Val::I64(FOE as i64)])
        .unwrap();
    assert_eq!(got[1].i32(), 2);
    let base = got[0].i32() as u32;
    let load = |run: &Run<'_>, ty, at: u32| run.m.mem.load(ty, at).unwrap();
    let key = |run: &Run<'_>, row: u32| {
        let (at, len) = (load(run, MemTy::I32, row), load(run, MemTy::I32, row + 8));
        let bytes = run.m.mem.read(at.i32() as u32, len.i32() as u32).unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    };
    assert_eq!(key(&run, base), "base:effect/slowness");
    assert_eq!(load(&run, MemTy::I64, base + 16).i64(), 2, "level");
    assert_eq!(load(&run, MemTy::I64, base + 24).i64(), 3, "stacks");
    assert_eq!(load(&run, MemTy::I32, base + 32).i32(), 1, "a time left");
    assert_eq!(
        f64_of(&load(&run, MemTy::F64, base + 40)),
        2.5,
        "100 ticks at 40"
    );
    assert_eq!(load(&run, MemTy::I32, base + 48).i32(), 1, "a source");
    assert_eq!(load(&run, MemTy::I64, base + 56).i64(), BY.0 as i64);
    assert_eq!(load(&run, MemTy::I64, base + 64).i64(), BY.1 as i64);
    let second = base + 72;
    assert_eq!(key(&run, second), "base:effect/regen");
    assert_eq!(load(&run, MemTy::I64, second + 16).i64(), 1);
    assert_eq!(load(&run, MemTy::I32, second + 32).i32(), 0, "endless");
    assert_eq!(load(&run, MemTy::I32, second + 48).i32(), 0, "the world's");
    let gone = run
        .call("patina.host.entity.effects", &[Val::I64(99)])
        .unwrap();
    assert_eq!(gone[1].i32(), 0, "nothing on a gone entity");
}

/// A part is `read-stat-parts` of the one handle and stat id for that part's case;
/// NaN, or no value given back, is none.
#[test]
fn a_stats_base_and_fraction_read_one_part_each() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let gameplay = iface(&backend);
    let ret = t.result_of(&gameplay, "read-stat-parts").unwrap();
    let (po, _, _) = t.result_payload(&ret).unwrap();
    let part = t.param_of(&gameplay, "read-stat-parts", "part").unwrap();
    let cases = [
        (t.case(&part, "base").unwrap(), 4.5f32),
        (t.case(&part, "fraction").unwrap(), 0.25),
    ];
    let answer: Rc<RefCell<Option<f32>>> = Rc::new(RefCell::new(None));
    let mut h = Scripted::new();
    stat_ids(&mut h, &backend);
    let given = Rc::clone(&answer);
    h.on(&format!("{GAMEPLAY}#read-stat-parts"), move |cx, args| {
        assert_eq!(cx.bytes(args[0], args[1]), FOE.to_le_bytes(), "one handle");
        assert_eq!(args[3].i32(), 1, "one stat");
        assert_eq!(cx.bytes(args[2], Val::I32(4)), SPEED.to_le_bytes());
        let case = args[4].i32() as u32;
        let value = given.borrow().map(|v| v.to_le_bytes().to_vec());
        let value = value.unwrap_or_else(|| {
            let (_, v) = cases
                .iter()
                .find(|c| c.0 == case)
                .expect("base or fraction");
            v.to_le_bytes().to_vec()
        });
        cx.list_at(args[5].i32() as u32, 0, po, &value);
        Ok(vec![])
    });
    let mut run = run_of(&linked, h);
    let args = [Val::I64(FOE as i64), Val::I32(KEY as i32), Val::I32(15)];
    let base = run.call("patina.host.entity.stat_base", &args).unwrap();
    assert_eq!((base[0].i32(), f64_of(&base[1])), (1, 4.5));
    let fraction = run.call("patina.host.entity.stat_fraction", &args).unwrap();
    assert_eq!((fraction[0].i32(), f64_of(&fraction[1])), (1, 0.25));
    *answer.borrow_mut() = Some(f32::NAN);
    let none = run.call("patina.host.entity.stat_base", &args).unwrap();
    assert_eq!(none[0].i32(), 0, "NaN: no such stat, or gone");
}

/// The modifier read names the stat, the change by its case's number (`more`: 2) and
/// the key's 32-bit FNV-1a, as `add_stat_modifier` keyed it.
#[test]
fn a_mods_own_modifier_is_read_by_its_change_and_hashed_key() {
    let Some((backend, linked)) = probe() else {
        return;
    };
    let t = Types::new(&backend.resolve);
    let gameplay = iface(&backend);
    let ret = t.result_of(&gameplay, "stat-modifier").unwrap();
    let (po, ok_ty, _) = t.result_payload(&ret).unwrap();
    let (spo, _) = t.option_payload(&ok_ty.unwrap()).unwrap();
    let change = t.param_of(&gameplay, "stat-modifier", "change").unwrap();
    let more = t.case(&change, "more").unwrap();
    let frost = {
        let mut h: u32 = 0x811c_9dc5;
        for b in b"frost" {
            h = (h ^ u32::from(*b)).wrapping_mul(0x0100_0193);
        }
        h
    };
    let there = Rc::new(RefCell::new(true));
    let mut h = Scripted::new();
    stat_ids(&mut h, &backend);
    let on = Rc::clone(&there);
    h.on(&format!("{GAMEPLAY}#stat-modifier"), move |cx, args| {
        assert_eq!(args[0].i64(), FOE as i64);
        assert_eq!(args[1].i32() as u32, SPEED);
        assert_eq!(args[2].i32() as u32, more, "the change's case");
        assert_eq!(args[3].i32() as u32, frost, "the key's FNV-1a");
        let rp = args[4].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + po, u8::from(*on.borrow()));
        cx.u32(rp + po + spo, (-0.5f32).to_bits());
        Ok(vec![])
    });
    let mut run = run_of(&linked, h);
    let args = [
        Val::I64(FOE as i64),
        Val::I32(KEY as i32),
        Val::I32(15),
        Val::I32(more as i32),
        Val::I32(NAME as i32),
        Val::I32(5),
    ];
    let got = run.call("patina.host.entity.stat_modifier", &args).unwrap();
    assert_eq!((got[0].i32(), f64_of(&got[1])), (1, -0.5));
    *there.borrow_mut() = false;
    let got = run.call("patina.host.entity.stat_modifier", &args).unwrap();
    assert_eq!(got[0].i32(), 0, "none: the mod has no such modifier");
}
