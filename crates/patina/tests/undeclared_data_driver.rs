//! A mod names only its own data and its dependencies' (decisions X1): a memory
//! kind that only a mod it does not list under `[deps]` declares is an error where
//! the script names it, naming that mod and the key, though the build sees the
//! mod's data (`--with`), directly or through another pack that depends on it.
//! Once the mod lists it, the same script checks.

mod review_driver_support;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use patina::disk::{Disk, MemDisk};
use patina::driver::{FixedHost, Outcome, Session};
use review_driver_support::backend;

fn manifest(id: &str, deps: &[&str]) -> String {
    let deps: String = deps.iter().map(|d| format!("{d} = \"^0.1\"\n")).collect();
    format!(
        "[package]\nid = \"{id}\"\nname = \"{id}\"\ndisplay_name = \"{id}\"\nversion = \"0.1.0\"\n\
         sdk = \"0.2\"\nside = \"both\"\nkind = \"game-module\"\nwasm = \"{id}.component.wasm\"\n\
         data_format = 1\n\n[deps]\n{deps}\n[runtime]\nmemory = \"scratch\"\n"
    )
}

/// A creature's script that reads the memory kind `b:friend`.
const WATCHER: &str = "component Watcher {
    needs brain: Brain

    fn look() -> int {
        if let pal = brain.recall(@b:friend) {
            return 1
        }
        return 0
    }
}
";

const MEMORIES: &str = "[\n    MemoryKind(id: \"b:friend\", value: Entity),\n]\n";

fn check(disk: &Rc<MemDisk>, host: &Rc<FixedHost>, with: &[&str]) -> Outcome {
    let with: Vec<PathBuf> = with.iter().map(PathBuf::from).collect();
    let mut s = Session::open(
        Rc::clone(disk) as Rc<dyn Disk>,
        Rc::clone(host) as _,
        Path::new("a"),
        &with,
    )
    .expect("the mod opens");
    s.build(false, false).expect("it builds")
}

#[test]
fn a_memory_kind_of_a_mod_that_is_no_dependency_is_an_error_naming_it() {
    let Some(backend) = backend() else { return };
    let disk = Rc::new(MemDisk::new());
    let host = Rc::new(FixedHost::new(backend.clone()));
    disk.put("b/mod.toml", manifest("b", &[]));
    disk.put("b/data/memories/b.ron", MEMORIES);
    // A pack that depends on `b`, through which the build reaches it too.
    disk.put("c/mod.toml", manifest("c", &["b"]));
    disk.put("c/data/notes/c.ron", "()\n");
    disk.put("a/scripts/watcher.pta", WATCHER);

    for (deps, with) in [
        (&[][..], &["b"][..]),
        (&["c"][..], &["c", "b"][..]),
        (&["c"][..], &["b", "c"][..]),
    ] {
        disk.put("a/mod.toml", manifest("a", deps));
        let out = check(&disk, &host, with);
        assert!(
            !out.built,
            "deps {deps:?}, with {with:?}: {:#?}",
            out.diagnostics
        );
        let errors: Vec<usize> = (0..out.raw.len())
            .filter(|&i| out.raw[i].is_error())
            .collect();
        assert_eq!(errors.len(), 1, "{:#?}", out.diagnostics);
        let i = errors[0];
        assert_eq!(out.raw[i].code, "P0606");
        assert_eq!(
            out.raw[i].message,
            "`@b:friend` is declared by the mod `b`, which this mod does not depend on"
        );
        assert!(
            out.diagnostics[i].contains("add `b = \"*\"` under `[deps]` in mod.toml"),
            "{}",
            out.diagnostics[i]
        );
    }

    // Listed under `[deps]`, the same script checks.
    for (deps, with) in [(&["b"][..], &["b"][..]), (&["c", "b"][..], &["c", "b"][..])] {
        disk.put("a/mod.toml", manifest("a", deps));
        let out = check(&disk, &host, with);
        assert!(
            out.built,
            "deps {deps:?}, with {with:?}: {:#?}",
            out.diagnostics
        );
    }
}
