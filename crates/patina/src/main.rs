//! `patina-manifold`: Manifold's host program. It builds, checks and watches a Patina mod
//! for Manifold; [`patina_cli::main_with`] over Manifold's host ([`patina::host`] says
//! what it does). A person types `patina`, the front-end, which runs this program for a
//! project with a `mod.toml`; run on its own, it names itself in its messages.

fn main() {
    std::process::exit(patina_cli::main_with(&[&patina::host::ManifoldHost]));
}
