//! The base packs' `pub` surfaces, built from their scripts as the driver builds a
//! dependency it has the source of. A pack's committed `.patina/interface.pta` is its
//! last release's surface, kept to grade its next release; a dependent never reads it.

use std::path::Path;
use std::sync::Arc;

use patina_db::Db;
use patina_manifold::Backend;
use patina_sema::{Assets, Interface};

/// The `namespace` a `mod.toml` names, if it names one.
pub fn namespace_of(toml: &str) -> Option<String> {
    toml.lines().find_map(|l| {
        l.trim()
            .strip_prefix("namespace")
            .and_then(|r| r.trim().strip_prefix('='))
            .map(|v| v.trim().trim_matches('"').to_string())
    })
}

/// The surface of the pack `id` in `dir`, built from its scripts on `assets` against
/// the surfaces `before` of the packs it depends on; `None` for a pack with no
/// scripts (a data pack).
pub fn built(
    backend: &Arc<Backend>,
    assets: &Assets,
    dir: &Path,
    id: &str,
    before: &[Interface],
) -> Option<Interface> {
    let mut scripts = Vec::new();
    for e in std::fs::read_dir(dir.join("scripts")).ok()?.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "pta") {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            scripts.push((
                format!("scripts/{name}"),
                std::fs::read_to_string(&p).unwrap(),
            ));
        }
    }
    if scripts.is_empty() {
        return None;
    }
    let toml = std::fs::read_to_string(dir.join("mod.toml")).unwrap();
    let mut db = Db::new(backend.clone());
    db.set_assets(assets.clone());
    db.set_interfaces(before.to_vec());
    db.set_namespace(namespace_of(&toml));
    for (path, text) in scripts {
        db.set_file(&path, text);
    }
    Some(db.interface(id))
}
