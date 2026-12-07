//! `patina interface check <file>`: an interface file checked as a Manifold mod that
//! depends on it would read it ([`patina_db::check_interface`]).
//!
//! ```text
//! patina interface check <file> [--engine <engine checkout>] [--mod <id>]
//! ```
//!
//! Another toolchain (a Rust mod's `cargo mod`) writes its mod's interface in the
//! core's format (the core's `docs/reference/interfaces.md`), as `interface.pta`
//! beside its `mod.toml`, and runs this in its tests. The mod's id is `--mod`'s, else
//! the `mod.toml` beside the file's, else the file's name. The host bundle is the
//! engine checkout's (`--engine` or `PATINA_MANIFOLD_ENGINE`), else the installed SDK
//! the mod beside the file is built for.

use std::path::{Path, PathBuf};

use patina_syntax::LineIndex;

use crate::driver::{EngineCheckout, Host, package_of_mod_toml};

/// Run `interface <args>`: 0 when the interface reads clean, 1 when it has errors
/// (each printed), or why it couldn't run.
pub fn run(args: &[String]) -> Result<i32, String> {
    let (sub, rest) = args
        .split_first()
        .ok_or("`interface` needs a command: `interface check <file>`")?;
    if sub != "check" {
        return Err(format!("`interface` has no command `{sub}`: it has check"));
    }
    let mut file = None;
    let mut module = None;
    let mut engine = std::env::var_os("PATINA_MANIFOLD_ENGINE").map(PathBuf::from);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--mod" => module = Some(it.next().ok_or("`--mod` needs a mod's id")?.clone()),
            "--engine" => engine = it.next().map(PathBuf::from),
            other if file.is_none() => file = Some(PathBuf::from(other)),
            other => return Err(format!("`interface check` doesn't take `{other}`")),
        }
    }
    let file = file.ok_or("`interface check` needs an interface file")?;
    let data = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    let module = module
        .or_else(|| {
            let toml = std::fs::read_to_string(dir.join("mod.toml")).ok()?;
            package_of_mod_toml(&toml).0
        })
        .unwrap_or_else(|| {
            file.file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        });
    let engine = engine
        .or_else(|| crate::install::engine_for_mod(&dir))
        .ok_or("name the engine checkout with --engine or PATINA_MANIFOLD_ENGINE")?;
    let backend = EngineCheckout(engine).backend()?;
    let path = file.to_string_lossy().replace('\\', "/");
    let diags = patina_db::check_interface(backend, &path, &module, &data);
    let text = String::from_utf8_lossy(&data).into_owned();
    let lines = LineIndex::new(&text);
    for d in &diags {
        eprintln!(
            "{}",
            d.render_with(&lines, &|f| (f == path).then(|| text.clone()))
        );
    }
    let errors = diags.iter().filter(|d| d.is_error()).count();
    if errors == 0 {
        println!("{path}: the interface of `{module}` reads clean");
    }
    Ok(i32::from(errors > 0))
}
