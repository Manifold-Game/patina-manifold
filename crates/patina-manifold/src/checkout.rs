//! Manifold's host bundle read from an engine checkout: the contract's files
//! (`crates/manifold-wit/wit`, `crates/manifold-contract/signatures.txt`) and the
//! engine's content list (`docs/engine-content`), which says the keys it ships.

use std::path::Path;

use patina_host::HostBundle;

/// Where an engine checkout keeps its content list.
pub const ENGINE_CONTENT_DIR: &str = "docs/engine-content";

/// Manifold's bundle, from an engine checkout: its contract's files and its
/// content list.
pub fn read_bundle(engine: &Path) -> Result<HostBundle, String> {
    let bundle = HostBundle::read_dir(
        &engine.join("crates/manifold-wit/wit"),
        &engine.join("crates/manifold-contract/signatures.txt"),
    )?;
    Ok(bundle.with_engine_content(read_engine_content(engine)?))
}

/// The `.ron` files of an engine checkout's content list, by name.
pub fn read_engine_content(engine: &Path) -> Result<Vec<(String, String)>, String> {
    let dir = engine.join(ENGINE_CONTENT_DIR);
    let entries = std::fs::read_dir(&dir).map_err(|e| {
        format!(
            "{}: {e}: the engine's content list, which says which keys the engine ships",
            dir.display()
        )
    })?;
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "ron"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            Ok((p.file_name().unwrap().to_string_lossy().into_owned(), text))
        })
        .collect()
}
