//! A build reads each `--with` folder, and checks each dependency, once: a
//! dependency that several of the build's mods depend on is not made again for
//! each of them, nor are its own dependencies (a tree of sessions read the deepest
//! pack of eight, each depending on all before it, 2^7 times). What the build
//! reports is the same as when each dependency is made for its dependent alone.

mod review_driver_support;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use patina::disk::{Disk, MemDisk, Stamp};
use patina::driver::{FixedHost, Outcome, Session};
use review_driver_support::backend;

/// A disk in memory that counts the reads of each file.
#[derive(Default)]
struct Counting {
    inner: MemDisk,
    reads: RefCell<BTreeMap<String, usize>>,
}

fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl Counting {
    fn reads_of(&self, path: &str) -> usize {
        self.reads.borrow().get(path).copied().unwrap_or(0)
    }
}

impl Disk for Counting {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        *self.reads.borrow_mut().entry(slashed(path)).or_default() += 1;
        self.inner.read(path)
    }

    fn list(&self, dir: &Path) -> Vec<(String, bool)> {
        self.inner.list(dir)
    }

    fn stamp(&self, path: &Path) -> Option<Stamp> {
        self.inner.stamp(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        self.inner.write(path, bytes)
    }

    fn delete(&self, path: &Path) -> Result<(), String> {
        self.inner.delete(path)
    }
}

fn manifest(id: &str, deps: &[String]) -> String {
    let deps: String = deps.iter().map(|d| format!("{d} = \"^0.1\"\n")).collect();
    format!(
        "[package]\nid = \"{id}\"\nname = \"{id}\"\ndisplay_name = \"{id}\"\nversion = \"0.1.0\"\n\
         sdk = \"0.2\"\nside = \"both\"\nkind = \"game-module\"\nwasm = \"{}.component.wasm\"\n\
         data_format = 1\n\n[deps]\n{deps}\n[runtime]\nmemory = \"scratch\"\n",
        id.replace('-', "_")
    )
}

/// A pack's script: one `pub` component of its own name.
fn pack_script(name: &str) -> String {
    format!(
        "pub component {name} {{\n    var n = 0\n\n    pub fn count() -> int {{\n        return n\n    }}\n}}\n"
    )
}

/// Packs `p0` to `p<n-1>`, each depending on all before it and holding a script
/// and a data file, and a mod `top` depending on all of them.
fn ladder(disk: &Counting, n: usize) -> Vec<PathBuf> {
    let mut with = Vec::new();
    for i in 0..n {
        let id = format!("p{i}");
        let deps: Vec<String> = (0..i).map(|j| format!("p{j}")).collect();
        disk.inner
            .put(format!("{id}/mod.toml"), manifest(&id, &deps));
        disk.inner.put(
            format!("{id}/scripts/{id}.pta"),
            pack_script(&format!("P{i}")),
        );
        disk.inner.put(format!("{id}/data/notes/{id}.ron"), "()\n");
        with.push(PathBuf::from(&id));
    }
    let deps: Vec<String> = (0..n).map(|j| format!("p{j}")).collect();
    disk.inner.put("top/mod.toml", manifest("top", &deps));
    disk.inner
        .put("top/scripts/top.pta", "component Top {\n    var n = 0\n}\n");
    disk.inner.put("top/data/notes/top.ron", "()\n");
    with
}

/// The reads of each pack's script and data file in one `patina check` of `top`
/// over a ladder of `n` packs.
fn ladder_reads(n: usize) -> Option<Vec<(usize, usize)>> {
    let backend = backend()?;
    let disk = Rc::new(Counting::default());
    let with = ladder(&disk, n);
    let host = Rc::new(FixedHost::new(backend.clone()));
    let mut top = Session::open(
        Rc::clone(&disk) as Rc<dyn Disk>,
        host as _,
        Path::new("top"),
        &with,
    )
    .expect("the mod opens");
    let out = top.build(false, false).expect("it builds");
    assert!(out.built, "{:#?}", out.diagnostics);
    assert_eq!(disk.reads_of("top/data/notes/top.ron"), 1);
    Some(
        (0..n)
            .map(|i| {
                (
                    disk.reads_of(&format!("p{i}/scripts/p{i}.pta")),
                    disk.reads_of(&format!("p{i}/data/notes/p{i}.ron")),
                )
            })
            .collect(),
    )
}

/// Red arm: without the build's shared surfaces (`Shared::surfaces` in the
/// driver), `p0`'s script is read once for each path to it, 2^7 times at eight
/// packs, and this fails.
#[test]
fn each_pack_is_read_once_however_many_mods_depend_on_it() {
    let Some(reads) = ladder_reads(8) else { return };
    for (i, (script, data)) in reads.iter().enumerate() {
        assert_eq!(*script, 1, "p{i}'s script, read {script} times: {reads:?}");
        // Once as its own folder, while it is checked; once as a folder another
        // mod of the build sees.
        assert!(*data <= 2, "p{i}'s data, read {data} times: {reads:?}");
    }
}

#[test]
fn the_reads_of_a_pack_do_not_grow_with_the_packs_above_it() {
    let Some(four) = ladder_reads(4) else { return };
    let Some(eight) = ladder_reads(8) else { return };
    assert_eq!(
        &four[..],
        &eight[..4],
        "at four packs {four:?}, at eight {eight:?}"
    );
}

const TALLY: &str = "pub enum Kind { small, large }

pub component Tally {
    var n = 0

    pub fn count() -> int {
        return n
    }

    pub fn add(k: Kind) {
        n += 1
    }

    fn broken() -> int {
        return nothing_here
    }
}
";

const CLERK: &str = "component Clerk {
    needs tally: Tally
    var seen = 0

    on use(by: Player) {
        tally.add(Kind.large)
        seen = tally.count()
    }

    fn broken() -> int {
        return nothing_there
    }
}
";

fn check(disk: &Rc<Counting>, host: &Rc<FixedHost>, dir: &str, with: &[&str]) -> Outcome {
    let with: Vec<PathBuf> = with.iter().map(PathBuf::from).collect();
    let mut s = Session::open(
        Rc::clone(disk) as Rc<dyn Disk>,
        Rc::clone(host) as _,
        Path::new(dir),
        &with,
    )
    .expect("the mod opens");
    s.build(false, false).expect("it builds")
}

/// What a build says, to compare: each diagnostic as printed, with its code.
fn said(out: &Outcome) -> (bool, Vec<&'static str>, Vec<String>) {
    (out.built, out.codes(), out.diagnostics.clone())
}

/// A dependency with an error, which two of the mod's dependencies depend on too:
/// the mod hears what it hears when that dependency is its only one, whichever
/// path reaches it first, and again after a save of it.
#[test]
fn a_shared_dependency_with_an_error_is_said_as_before() {
    let Some(backend) = backend() else { return };
    let disk = Rc::new(Counting::default());
    let host = Rc::new(FixedHost::new(backend.clone()));
    disk.inner.put("core/mod.toml", manifest("core", &[]));
    disk.inner.put("core/scripts/tally.pta", TALLY);
    disk.inner.put("core/data/notes/core.ron", "()\n");
    for side in ["left", "right"] {
        disk.inner
            .put(format!("{side}/mod.toml"), manifest(side, &["core".into()]));
        disk.inner.put(
            format!("{side}/scripts/{side}.pta"),
            pack_script(if side == "left" { "Left" } else { "Right" }),
        );
    }
    let deps = ["left".to_string(), "right".into(), "core".into()];
    disk.inner.put("game/mod.toml", manifest("game", &deps));
    disk.inner.put("game/scripts/clerk.pta", CLERK);

    // The dependency as the mod's only one: made for it alone.
    let alone = check(&disk, &host, "game", &["core"]);
    assert!(
        alone.errors() > 0,
        "the mod's own error: {:#?}",
        alone.diagnostics
    );
    let expected = said(&alone);

    let shared = check(&disk, &host, "game", &["left", "right", "core"]);
    assert_eq!(said(&shared), expected);
    let reversed = check(&disk, &host, "game", &["core", "right", "left"]);
    assert_eq!(said(&reversed), expected);

    // A save of the shared dependency: made again, and said the same.
    let mut game = Session::open(
        Rc::clone(&disk) as Rc<dyn Disk>,
        Rc::clone(&host) as _,
        Path::new("game"),
        &[
            PathBuf::from("left"),
            PathBuf::from("right"),
            PathBuf::from("core"),
        ],
    )
    .unwrap();
    assert_eq!(said(&game.build(false, false).unwrap()), expected);
    let before = disk.reads_of("core/scripts/tally.pta");
    disk.inner.put("core/scripts/tally.pta", TALLY);
    assert_eq!(said(&game.build(false, false).unwrap()), expected);
    assert_eq!(
        disk.reads_of("core/scripts/tally.pta"),
        before + 1,
        "a save is read once, not once for each path to it"
    );
}

/// Two packs that depend on each other: the build ends, and says what it says
/// when the dependency leaves the loop out.
#[test]
fn a_loop_of_dependencies_ends_and_is_said_as_before() {
    let Some(backend) = backend() else { return };
    let disk = Rc::new(Counting::default());
    let host = Rc::new(FixedHost::new(backend.clone()));
    disk.inner.put("a/mod.toml", manifest("a", &["b".into()]));
    disk.inner.put("a/scripts/clerk.pta", CLERK);
    disk.inner.put("b/mod.toml", manifest("b", &["a".into()]));
    disk.inner.put("b/scripts/tally.pta", TALLY);
    // The same `b` without the loop.
    disk.inner.put("b2/mod.toml", manifest("b", &[]));
    disk.inner.put("b2/scripts/tally.pta", TALLY);

    let expected = said(&check(&disk, &host, "a", &["b2"]));
    assert_eq!(said(&check(&disk, &host, "a", &["b"])), expected);

    // A mod over both: each is made with the other, which leaves it out.
    disk.inner
        .put("top/mod.toml", manifest("top", &["a".into(), "b".into()]));
    disk.inner
        .put("top/scripts/top.pta", "component Top {\n    var n = 0\n}\n");
    let first = said(&check(&disk, &host, "top", &["a", "b"]));
    assert_eq!(said(&check(&disk, &host, "top", &["b", "a"])), first);
    let mut top = Session::open(
        Rc::clone(&disk) as Rc<dyn Disk>,
        Rc::clone(&host) as _,
        Path::new("top"),
        &[PathBuf::from("a"), PathBuf::from("b")],
    )
    .unwrap();
    assert_eq!(said(&top.build(false, false).unwrap()), first);
    assert_eq!(said(&top.build(false, false).unwrap()), first);
}
