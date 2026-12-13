//! The event of a trait without `pub` [X3; crossmod-1 E1]: the mod's own handlers of
//! it (`on Rings.rang(r, loud)`) hear whatever of the mod's own components offers the
//! trait raise it, given the thing that raised it, as of a `pub` trait's; and it never
//! goes by the trait, which any mod naming the trait's key may hear. Its handler hears
//! each offerer's own event, as the mod hears its own events. The core's sema accepts
//! such a handler since patina-lang #13; before, it was P0501. Fails without an
//! engine.

mod review_backend_support;

use patina_interp::Val;
use patina_manifold::Linked;
use patina_manifold_interp::scripted::Scripted;
use review_backend_support::*;

/// A trait only this mod can name, two components offering it, and an `Ear` that
/// hears its event, calling the thing that raised it back through the trait.
const SRC: &str = "trait Rings {
    event rang(loud: int)

    fn weight() -> int
}

component Bell: Rings {
    var w = 7

    fn weight() -> int => w

    pub fn ring() {
        emit rang(loud: 2)
    }
}

component Gong: Rings {
    fn weight() -> int => 100

    pub fn strike() {
        emit rang(loud: 5)
    }
}

component Ear {
    var heard = 0

    on Rings.rang(r, loud) {
        heard += loud * 1000 + r.weight()
    }
}
";

/// The entity everything is on: the raiser's, which the handler hears on.
const ON: (u64, u64) = (3, 30);

fn built() -> Option<Linked> {
    let backend = backend()?;
    let b = build(&backend, &[("rings.pta", SRC)]);
    let errors: Vec<_> = b
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| (d.code, d.message.clone()))
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    Some(linked(b))
}

/// A `HostEvent::ScriptEvent` record of the mod's own event `key` on [`ON`], its
/// values `args`, laid out by the engine's schema, after its tick.
fn script_record(backend: &patina_manifold::Backend, key: &str, args: &[u8]) -> Vec<u8> {
    let variant = backend
        .bundle
        .schemas
        .variant("HostEvent", "ScriptEvent")
        .unwrap();
    let patina_host::schema::Payload::Struct(fields) = &variant.payload else {
        panic!("`ScriptEvent` carries fields");
    };
    let mut record = Bytes::default().uint(1).uint(variant.index as u64);
    for f in fields {
        record = match f.name.as_str() {
            "entity" => record.uint(ON.0),
            "id" => record.uint(ON.1),
            "key" => record.text(key),
            "args" => {
                let mut r = record.uint(args.len() as u64);
                r.0.extend_from_slice(args);
                r
            }
            "public" => record.byte(0),
            other => panic!("a `ScriptEvent` field this test doesn't write: {other}"),
        };
    }
    record.done()
}

/// One run of the mod's entity handler system on `records`, [`ON`] carrying every
/// part of the mod: the ear's part after it.
fn heard_after(linked: &Linked, records: &[Vec<u8>]) -> Vec<u8> {
    let backend = backend().expect("an engine");
    let decls = declared(&backend, linked);
    let mut h = Scripted::new();
    fresh(&mut h, &decls, ON.0, false);
    let mut batch = Bytes::default().uint(records.len() as u64);
    for r in records {
        batch.0.extend_from_slice(r);
    }
    let batch = batch.done();
    h.on("manifold:core/host-events#take-events", move |cx, args| {
        let rp = args[args.len() - 1].i32() as u32;
        let at = cx.alloc(&batch);
        cx.u32(rp, at);
        cx.u32(rp + 4, batch.len() as u32);
        Ok(vec![])
    });
    h.on("manifold:core/host-events#handled", |_, _| Ok(vec![]));
    for import in [
        "manifold:entity/entity#take-results",
        "manifold:core/tasks#take-due",
        "manifold:core/tasks#take-lost",
    ] {
        h.on(import, |cx, args| {
            let rp = args[args.len() - 1].i32() as u32;
            let at = cx.alloc(&[0]);
            cx.u32(rp, at);
            cx.u32(rp + 4, 1);
            Ok(vec![])
        });
    }
    let mut run = Run::new(linked, h);
    run.call("patina.sys.entity", &[Val::I32(1)]).unwrap();
    run.call("patina.rt.post", &[Val::I32(0)]).unwrap();
    run.host().parts[&(ON.0, part("ear"))].clone()
}

/// The bell's raise reaches the ear with its value and the bell as the thing; the
/// gong's, with the gong; and an event of another name, nothing.
#[test]
fn an_own_traits_event_reaches_the_mods_own_handlers() {
    let Some(linked) = built() else { return };
    let backend = backend().expect("an engine");
    let loud = |n: i64| Bytes::default().int(n).done();
    let bell = script_record(&backend, &format!("{MOD}:bell.rang"), &loud(2));
    assert_eq!(
        heard_after(&linked, std::slice::from_ref(&bell)),
        Bytes::default().int(2007).done(),
        "the bell's raise, its weight through the trait"
    );
    let gong = script_record(&backend, &format!("{MOD}:gong.rang"), &loud(5));
    assert_eq!(
        heard_after(&linked, &[bell, gong]),
        Bytes::default().int(2007 + 5100).done(),
        "each offerer's raise, each the thing that raised it"
    );
    let other = script_record(&backend, &format!("{MOD}:ear.rang"), &loud(9));
    assert_eq!(
        heard_after(&linked, &[other]),
        Bytes::default().int(0).done(),
        "no offerer's raise: not heard"
    );
}

/// The handler's scope names the offerers' own events, never the trait's key; the
/// mod declares no offer of the trait and raises nothing by it, so no other mod can
/// hear its event, whatever it depends on or names.
#[test]
fn an_own_traits_event_never_goes_by_the_trait() {
    let Some(linked) = built() else { return };
    let backend = backend().expect("an engine");
    let decls = declared(&backend, &linked);
    let names: Vec<&str> = linked
        .pir
        .functions
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    assert!(
        !names.iter().any(|n| n.starts_with("patina.emit_trait.")),
        "nothing raised by the trait: {names:#?}"
    );
    let decls = format!("{decls:?}");
    for key in [format!("{MOD}:bell.rang"), format!("{MOD}:gong.rang")] {
        assert!(
            decls.contains(&format!("Str(\"{key}\")")),
            "the scope names `{key}`: {decls}"
        );
    }
    assert!(
        !decls.contains("Rings"),
        "no declaration names the trait, nor a scope its key: {decls}"
    );
}
