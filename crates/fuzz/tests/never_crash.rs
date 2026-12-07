//! No stage of the compiler panics, hangs or overflows its stack on any text made
//! from Manifold's corpus: the lexer, the parsers and the formatter, the checker with
//! Manifold's dialect, a whole build against the engine's host bundle, and the
//! language server over it. The core runs the same campaign on the toy host's.
//! Each test runs a bounded number of seeded cases (`PATINA_FUZZ_CASES` for more,
//! `PATINA_FUZZ_SEED` for others).

use std::time::Duration;

use patina_fuzz::campaign::{fnv, fuzz};
use patina_fuzz::stages;
use patina_manifold_fuzz::{backend, check, corpus};

#[test]
fn the_lexer_and_parsers_never_crash() {
    fuzz("parse", 4000, Duration::from_secs(20), corpus(), |t| {
        stages::lex(t)?;
        stages::parse(t)
    });
}

#[test]
fn the_formatter_never_crashes() {
    fuzz(
        "format",
        2500,
        Duration::from_secs(20),
        corpus(),
        stages::format,
    );
}

#[test]
fn the_checker_and_lowering_never_crash() {
    fuzz("check", 2000, Duration::from_secs(30), corpus(), check);
}

#[test]
fn a_whole_build_never_crashes() {
    let Some((backend, assets)) = backend() else {
        return;
    };
    fuzz("build", 400, Duration::from_secs(60), corpus(), move |t| {
        stages::build(&backend, &assets, &[("a.pta".to_string(), t.to_string())])
    });
}

#[test]
fn the_language_server_never_crashes() {
    let Some((backend, assets)) = backend() else {
        return;
    };
    let words = &corpus().words;
    fuzz("lsp", 150, Duration::from_secs(90), corpus(), move |t| {
        patina_fuzz::lsp::session(&backend, &assets, t, &[], words, fnv(t))
    });
}
