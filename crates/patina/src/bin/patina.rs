//! `patina`: the front-end ([`patina_cli::front`]), the command a person types. It works
//! out the host of the project a command names and runs that host's own program,
//! `patina-<id>`: for a mod (a folder with `mod.toml`), `patina-manifold`, installed beside
//! it. It carries no host itself.

fn main() {
    std::process::exit(patina_cli::front::main());
}
