//! The core's fuzzing (`patina_fuzz`, `docs/fuzzing.md` in the core) over Manifold:
//! the same campaign, with Manifold's corpus, front end and backend.
//!
//! - [`corpus`]: every script of `examples/` (the corpus, its mistakes and the
//!   decision examples), of `conformance/` and of `tests/mods/`, and every `patina`
//!   block of the language reference (`docs/reference/`, its error catalogue
//!   included);
//! - [`front`]: the front end over Manifold's prelude, profile and dialect;
//! - [`backend`]: Manifold's backend over the engine checkout's bundle, and the
//!   corpus's catalog, as the conformance ladder builds with.
//!
//! `tests/never_crash.rs` runs the checker, a whole build and the language server.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use patina_backend::HostBackend;
use patina_fuzz::corpus::Corpus;
use patina_manifold::Backend;
use patina_sema::Assets;

/// The top of this repository.
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository")
}

/// Manifold's corpus, read once.
pub fn corpus() -> &'static Corpus {
    static CORPUS: OnceLock<Corpus> = OnceLock::new();
    CORPUS.get_or_init(|| {
        Corpus::read(
            &root(),
            &["examples", "conformance", "tests/mods"],
            &["docs/reference"],
            100,
        )
    })
}

/// The front end the backend-free stage checks with (`patina_interp::front`):
/// Manifold's prelude with no host's fail codes (`Fail`'s one case `other`).
pub fn front() -> patina_interp::front::Front {
    patina_interp::front::Front::new(
        patina_manifold::bindings::prelude_text(&["other".into()]),
        patina_manifold::bindings::surface(),
        Arc::new(patina_manifold::dialect::ManifoldDialect),
    )
}

/// The checker and lowering, with no engine, in Manifold's words.
pub fn check(text: &str) -> Result<(), String> {
    let _ = front().check(text);
    Ok(())
}

/// The engine checkout: `PATINA_MANIFOLD_ENGINE`, else the one linked at `engine/`.
/// With neither a test that needs it fails; `PATINA_SKIP_ENGINE_TESTS=1` skips it,
/// and says so (the rule of every engine test of this repository).
pub fn engine() -> Option<PathBuf> {
    let engine = std::env::var_os("PATINA_MANIFOLD_ENGINE")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("engine"));
    if engine.join("crates/manifold-wit/wit/host.json").exists() {
        return Some(engine);
    }
    if std::env::var_os("PATINA_SKIP_ENGINE_TESTS").is_some_and(|v| v == "1") {
        eprintln!("PATINA_SKIP_ENGINE_TESTS=1: skipped, nothing checked");
        return None;
    }
    panic!(
        "no engine: set PATINA_MANIFOLD_ENGINE to a Manifold checkout (or link one at engine/); \
         PATINA_SKIP_ENGINE_TESTS=1 skips the tests that need it"
    );
}

/// The engine's backend and the corpus's catalog (its assets and the engine's
/// blocks, as the conformance ladder builds with), read once.
pub fn backend() -> Option<(Arc<dyn HostBackend>, Assets)> {
    static ONCE: OnceLock<Option<(Arc<dyn HostBackend>, Assets)>> = OnceLock::new();
    ONCE.get_or_init(|| {
        let engine = engine()?;
        let bundle = patina_manifold::checkout::read_bundle(&engine).expect("the host bundle");
        let backend: Arc<dyn HostBackend> = Arc::new(Backend::new(bundle).expect("the backend"));
        let text = std::fs::read_to_string(root().join("examples/assets.txt"))
            .expect("examples/assets.txt");
        let mut assets = Assets::parse(&text);
        patina_manifold::assets::add_model_sockets(
            &mut assets,
            "assets/base/models/player/default.model.ron",
            "(sockets: { \"hand_r\": (node: \"rightItem\") })",
        );
        let content = patina_manifold::checkout::read_engine_content(&engine)
            .expect("the engine's content list");
        patina_manifold::assets::add_engine(&mut assets, &content);
        patina_manifold::assets::finish(&mut assets);
        Some((backend, assets))
    })
    .clone()
}
