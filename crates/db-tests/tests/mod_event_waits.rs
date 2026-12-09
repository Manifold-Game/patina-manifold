//! Stage 36: waiting for another mod's event on Manifold. A dependency's `pub` event
//! is waited for as the mod's own (`wait hinge.opened` of a need, `wait d.Hinge.opened`
//! of an entity value, an arm of `wait first`): the paused call pauses on the raise's
//! key in the dependency's namespace (`tasks.pause-on`), and the engine wakes it on
//! the dependency's raise as it hands the raise to the dependent's handlers
//! (crossmod-1 E1). Built against Manifold's real host bundle; the run goes on the
//! scripted host as the engine's task system drives it. Fails without an engine.

mod review_backend_support;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use patina_db::Db;
use patina_interp::Val;
use patina_manifold::Backend;
use patina_manifold_interp::scripted::Scripted;
use review_backend_support::*;

/// The dependency: a hinge whose `pub event opened` says which swing it was, and a
/// private event no other mod hears.
const DOORS: &str = "pub component Hinge {
    var open = false
    pub var swings = 0
    pub event opened(swing: int)
    event creaked

    pub fn toggle() {
        open = !open
        swings += 1
        if open { emit opened(swing: swings) }
        emit creaked
    }
}
";

/// The dependent: it waits for the hinge's event every way a wait names one.
const WATCH: &str = "component Watch {
    needs hinge: Hinge
    sync var swing = 0
    sync var raced = 0
    sync var seen = 0
    sync var late = false

    on use(user: Entity) {
        start listen()
    }

    fn listen() {
        swing = wait hinge.opened
    }

    fn race() {
        raced = wait first {
            hinge.opened => 1
            30s => 2
        }
    }

    fn limited() {
        let came = wait hinge.opened, at_most: 2s
        late = came == none
    }

    fn other(d: Entity with Hinge) {
        let came = wait d.Hinge.opened
        if let s = came {
            seen = s
        }
    }
}
";

/// The dependency built (keyed in `namespace` when it has one), and the dependent
/// `src` built against its interface.
fn dependent(backend: &Arc<Backend>, namespace: Option<&str>, src: &str) -> patina_db::Build {
    let mut db = Db::new(backend.clone());
    db.set_assets(assets());
    db.set_namespace(namespace.map(str::to_string));
    db.set_file("scripts/doors.pta", DOORS.to_string());
    let b = db.build("doors", &Default::default());
    assert!(!b.has_errors(), "the door mod builds: {:?}", b.diagnostics);
    let surface = db.interface("doors");
    let mut db = Db::new(backend.clone());
    db.set_assets(assets());
    db.set_file("scripts/watch.pta", src.to_string());
    db.set_interfaces(vec![surface]);
    db.build(MOD, &Default::default())
}

/// The engine's key of event `name`: FNV-1a 64 of it.
fn key(name: &str) -> i64 {
    patina_host::fnv1a(name.as_bytes(), patina_host::FNV_OFFSET) as i64
}

/// Each wait pauses on the raise's key in the dependency's namespace, decodes its
/// values with a decoder of the dependency's event, and an entity value's wait also
/// ends when that entity goes. Keyed in the dependency's namespace, not its id.
#[test]
fn a_wait_for_a_dependencys_event_pauses_on_its_raise() {
    let Some(backend) = backend() else { return };
    for (namespace, ns) in [(None, "doors"), (Some("base"), "base")] {
        let b = dependent(&backend, namespace, WATCH);
        assert!(!b.has_errors(), "{:?}", b.diagnostics);
        let linked = linked(b);
        let name = format!("{ns}:hinge.opened");
        let body = |f: &str| {
            let f = linked
                .pir
                .functions
                .iter()
                .find(|x| x.name == f)
                .unwrap_or_else(|| panic!("no function {f}"));
            format!("{:?}", f.body)
        };
        for f in ["Watch.listen", "Watch.race", "Watch.limited", "Watch.other"] {
            let text = body(f);
            assert!(
                text.contains("\"patina.task.on_event\"")
                    && text.contains(&format!("I64({})", key(&name))),
                "{f} pauses on {name}"
            );
        }
        assert!(body("Watch.other").contains("\"patina.task.gone_on\""));
        let has = |n: &str| linked.pir.functions.iter().any(|f| f.name == n);
        assert!(
            has(&format!("patina.event.take.{name}")),
            "{name}'s decoder"
        );
    }
}

/// Only a dependency's `pub` event is another mod's to wait for: its private one is
/// no event the dependent can name (its interface doesn't list it), so the wait is
/// refused as any unknown member is, not as an event not built.
#[test]
fn a_dependencys_private_event_is_not_waited_for() {
    let Some(backend) = backend() else { return };
    let b = dependent(
        &backend,
        None,
        "component Watch {
    needs hinge: Hinge
    fn listen() {
        wait hinge.creaked
    }
}
",
    );
    assert!(b.has_errors(), "a private event is refused");
    let (code, said) = first_error(&b);
    assert_ne!(code, "P0820", "{said}");
}

// ---- the run, as the engine's task system drives it --------------------------------

/// The watcher's entity: its handle and its lasting id.
const POST: (u64, u64) = (4, 40);
/// Who used it.
const USER: (u64, u64) = (5, 50);
/// The task's id.
const TASK: u64 = 31;

fn varint(bytes: &[u8], at: &mut usize) -> u64 {
    let (mut v, mut shift) = (0u64, 0);
    loop {
        let b = bytes[*at];
        *at += 1;
        v |= u64::from(b & 0x7f) << shift;
        shift += 7;
        if b & 0x80 == 0 {
            return v;
        }
    }
}

/// The watcher's parts, and the engine's answers a run of its tasks asks for.
fn host(decls: &patina_host::Value, ns: &str) -> Scripted {
    let mut h = Scripted::new();
    h.server = true;
    h.parts
        .insert((POST.0, part("watch")), default_of(decls, "watch"));
    h.parts.insert(
        (POST.0, part("watch--public")),
        default_of(decls, "watch--public"),
    );
    h.parts.insert(
        (POST.0, patina_manifold::xcalls::component_type(ns, "Hinge")),
        Vec::new(),
    );
    h.on("manifold:world/world-time#tick", |_, _| {
        Ok(vec![Val::I64(1000)])
    });
    h.on("manifold:entity/entity#resolve-id", |cx, args| {
        let rp = args[args.len() - 1].i32() as u32;
        cx.u8(rp, 0);
        cx.u8(rp + 8, 1);
        cx.u64(rp + 16, POST.0);
        Ok(vec![])
    });
    h
}

/// The `TaskSpawn` a run hands the engine: its owner's bytes and its stack's.
fn capture_start(h: &mut Scripted) -> Rc<RefCell<Vec<u8>>> {
    let spawn: Rc<RefCell<Vec<u8>>> = Rc::default();
    let into = Rc::clone(&spawn);
    h.on("manifold:core/tasks#start", move |cx, args| {
        *into.borrow_mut() = cx.bytes(args[0], args[1]);
        let rp = args[2].i32() as u32;
        cx.u8(rp, 0);
        cx.u64(rp + 8, TASK);
        Ok(vec![])
    });
    spawn
}

/// The task system with the task due: `owner` and `stack` as its start or its pause
/// gave them, woken by `woke` (a postcard `WokeBy`).
fn due(h: &mut Scripted, owner: &[u8], stack: &[u8], woke: &[u8]) {
    let mut due = vec![1];
    due.push(TASK as u8);
    due.extend_from_slice(owner);
    due.extend_from_slice(stack);
    due.extend_from_slice(woke);
    h.on("manifold:core/tasks#take-due", move |cx, args| {
        let rp = args[args.len() - 1].i32() as u32;
        let at = cx.alloc(&due);
        cx.u32(rp, at);
        cx.u32(rp + 4, due.len() as u32);
        Ok(vec![])
    });
}

/// What a resume did: the pause it asked for (its `TaskPause` and the events it
/// waits on), or whether it finished.
#[derive(Default)]
struct Resumed {
    pause: Option<(Vec<u8>, Vec<u8>)>,
    finished: bool,
}

fn capture_resume(h: &mut Scripted) -> Rc<RefCell<Resumed>> {
    let seen: Rc<RefCell<Resumed>> = Rc::default();
    let into = Rc::clone(&seen);
    h.on("manifold:core/tasks#pause-on", move |cx, args| {
        into.borrow_mut().pause = Some((cx.bytes(args[1], args[2]), cx.bytes(args[3], args[4])));
        ok(cx, args)
    });
    let into = Rc::clone(&seen);
    h.on("manifold:core/tasks#finish", move |cx, args| {
        into.borrow_mut().finished = true;
        ok(cx, args)
    });
    seen
}

/// `TaskSpawn { owner { entity, component }, stack }`: the owner's bytes, the stack's.
fn split_spawn(spawn: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut at = 0;
    varint(spawn, &mut at);
    varint(spawn, &mut at);
    (spawn[..at].to_vec(), spawn[at..].to_vec())
}

/// A `Vec<TaskEvent>`: each event's entity and key.
fn task_events(bytes: &[u8]) -> Vec<(u64, u64)> {
    let mut at = 0;
    let n = varint(bytes, &mut at);
    (0..n)
        .map(|_| (varint(bytes, &mut at), varint(bytes, &mut at)))
        .collect()
}

/// `WokeBy::Event { key, payload }` (case 7) of the dependency's raise of `name` about
/// the entity whose lasting id is `id`, its values `args`: the payload a
/// `HostEventRecord { tick, event: ScriptEvent { entity, id, key, args, public } }`,
/// as the engine hands a raise to a task waiting on it.
fn raised(backend: &Backend, name: &str, id: u64, args: &[u8]) -> Vec<u8> {
    let s = &backend.bundle.schemas;
    let variant = s.variant("HostEvent", "ScriptEvent").unwrap();
    let patina_host::schema::Payload::Struct(fields) = &variant.payload else {
        panic!("`ScriptEvent` carries fields");
    };
    let mut record = Bytes::default().uint(1000).uint(variant.index as u64);
    for f in fields {
        record = match f.name.as_str() {
            "entity" => record.uint(POST.0),
            "id" => record.uint(id),
            "key" => record.text(name),
            "args" => {
                let mut r = record.uint(args.len() as u64);
                r.0.extend_from_slice(args);
                r
            }
            "public" => record.byte(1),
            other => panic!("a `ScriptEvent` field this test doesn't write: {other}"),
        };
    }
    let record = record.done();
    let mut woke = Bytes::default()
        .uint(7)
        .uint(key(name) as u64)
        .uint(record.len() as u64);
    woke.0.extend_from_slice(&record);
    woke.done()
}

/// The watcher's synced vars, in order: swing, raced, seen, late.
fn synced(run: &mut Run<'_>) -> Vec<u8> {
    run.host().parts[&(POST.0, part("watch--public"))].clone()
}

/// A use starts the wait; its first resume pauses on the dependency's raise about the
/// watcher's own entity; the raise the engine hands it wakes it with the event's
/// value, decoded as the dependency encoded it, and the call ends. A resume of
/// another event pauses again.
#[test]
fn a_task_waits_for_a_dependencys_event_and_gets_its_value() {
    let Some(backend) = backend() else { return };
    let (ns, name) = ("base", "base:hinge.opened");
    let linked = linked(dependent(&backend, Some(ns), WATCH));
    let decls = declared(&backend, &linked);

    let mut h = host(&decls, ns);
    let spawn = capture_start(&mut h);
    let mut run = Run::new(&linked, h);
    run.dispatch("Watch", "use", POST, USER)
        .expect("the use runs");
    let (owner, stack) = split_spawn(&spawn.borrow());
    assert!(!stack.is_empty(), "the use started the call");

    // Started: it pauses on the hinge's raise about its own entity.
    let mut h = host(&decls, ns);
    due(&mut h, &owner, &stack, &[0]);
    let resumed = capture_resume(&mut h);
    let mut run = Run::new(&linked, h);
    run.call("patina.sys.tasks", &[Val::I32(1)])
        .expect("the tasks run");
    let (pause, events) = resumed.borrow().pause.clone().expect("it paused on events");
    assert!(!resumed.borrow().finished);
    assert_eq!(task_events(&events), [(POST.1, key(name) as u64)]);
    let stack = pause[..frames_end(&pause)].to_vec();

    // Another event (the dependency's private one, about the same entity) is no
    // event it waits for: it pauses again, on the same raise.
    let mut h = host(&decls, ns);
    due(
        &mut h,
        &owner,
        &stack,
        &raised(&backend, "base:hinge.creaked", POST.1, &[]),
    );
    let resumed = capture_resume(&mut h);
    let mut run = Run::new(&linked, h);
    run.call("patina.sys.tasks", &[Val::I32(1)])
        .expect("the tasks run");
    let (_, events) = resumed.borrow().pause.clone().expect("it paused again");
    assert_eq!(task_events(&events), [(POST.1, key(name) as u64)]);
    assert_eq!(synced(&mut run), default_of(&decls, "watch--public"));

    // The hinge opened, its third swing: the call takes the value and ends.
    let swing = Bytes::default().int(3).done();
    let mut h = host(&decls, ns);
    due(
        &mut h,
        &owner,
        &stack,
        &raised(&backend, name, POST.1, &swing),
    );
    let resumed = capture_resume(&mut h);
    let mut run = Run::new(&linked, h);
    run.call("patina.sys.tasks", &[Val::I32(1)])
        .expect("the tasks run");
    assert!(resumed.borrow().finished, "the call ended");
    assert!(resumed.borrow().pause.is_none());
    let after = synced(&mut run);
    let mut want = default_of(&decls, "watch--public");
    let first = Bytes::default().int(0).done();
    assert_eq!(&want[..first.len()], first.as_slice());
    want.splice(..first.len(), swing.iter().copied());
    assert_eq!(after, want, "swing is 3");
}

/// Where a `TaskPause`'s stack (`Vec<TaskFrame>`) ends: what a due task hands back.
fn frames_end(bytes: &[u8]) -> usize {
    let mut at = 0;
    let n = varint(bytes, &mut at);
    for _ in 0..n {
        varint(bytes, &mut at);
        varint(bytes, &mut at);
        varint(bytes, &mut at);
        let len = varint(bytes, &mut at) as usize;
        at += len;
    }
    at
}
