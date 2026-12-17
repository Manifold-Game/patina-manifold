//! Manifold's host, the program `patina-manifold` ([`patina_cli::main_with`]): build,
//! check and watch a Patina mod for Manifold. A person types `patina`, the front-end,
//! which runs this program for a project with a `mod.toml` (the manifest this host owns,
//! [`ManifoldHost::manifests`]) and says so in `PATINA_PROGRAM`, so the messages name
//! `patina`; run on its own, it names itself.
//!
//! ```text
//! patina build [<mod folder>] [--engine <engine checkout>] [--with <mod folder>]... [--emit pir]
//! patina check [<mod folder>] [--engine <engine checkout>] [--with <mod folder>]...
//! patina watch [<mod folder>] [--engine <engine checkout>] [--with <mod folder>]...
//! patina publish [<mod folder>] [--engine <engine checkout>] [--with <mod folder>]... [--cargo-mod <path>] [--allow-uncompared] [--strip-debug]
//! patina fmt [--check] [paths]
//! patina lsp [--engine <engine checkout>] [--with <mod folder>]...
//! patina interface check <file> [--engine <engine checkout>] [--mod <id>]
//! patina new <path> [--id <id>] [--engine <engine checkout>]
//! patina --version
//! ```
//!
//! The mod is the folder named, or, with none, the mod around the current folder: the
//! nearest folder at or above it with a `mod.toml` ([`mod_around`]), as the front-end
//! finds the host. So `patina build` inside a mod's `scripts/` builds that mod.
//!
//! `fmt` formats scripts and needs no engine (`patina_cli::fmt`); `--version` lists
//! what this patina carries ([`crate::install::describe`]); `interface check` reads an
//! interface file another toolchain wrote as a dependent would
//! ([`crate::interface_cmd`]); `new` makes a mod that builds at once, the first
//! tutorial's click counter ([`crate::new_cmd`]).
//!
//! The assets a script names (`@test:brass_key`) are the mod's own and those of the
//! mods named with `--with`: the entries of their `data/` folders and their
//! `assets.txt`.
//!
//! A mod folder holds `mod.toml`, its scripts under `scripts/`, and its data and
//! assets as any Manifold mod does. `build` writes the component named by `mod.toml`
//! (`[package] wasm`) and `contract.toml` beside it, which is what the engine loads
//! with `--dev-mod`; `watch` rebuilds on every save, and the engine's code watch
//! reloads the running game with its state kept. A save that does not compile writes
//! nothing, so the game keeps the last code that compiled.
//!
//! `publish` builds as `build --ship` does, then has the engine's packer make the
//! delivery `<id>.mod` beside `mod.toml`, with its browser form: `cargo mod publish` of
//! the installed `cargo-mod` (or the one `--cargo-mod` names), for the host bundle's SDK.
//! The packer refuses a mod whose parity gate could not compare a case unless
//! `--allow-uncompared` is given, which the published receipt records.
//!
//! The host bundle comes from an engine checkout: `--engine`, or the
//! `PATINA_MANIFOLD_ENGINE` environment variable. An installed `patina` carries the
//! bundle of each SDK it supports and the engine's packer beside it
//! (`patina::install`): with neither named, a mod is checked against its SDK's bundle
//! (`[package] sdk`), and `publish` runs the packer installed beside the binary before
//! the one on the `PATH`. `--version` lists them.
//!
//! What a build does is in [`crate::driver`]; this file parses the arguments,
//! prints what a build says and waits between polls. `main.rs` is
//! `main_with(&[&ManifoldHost])`.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use patina_cli::HostFactory;

use crate::disk::RealDisk;
use crate::driver::{EngineCheckout, Outcome, Session, Watcher};
use crate::publish::CargoMod;

/// The usage message, naming the command as the person typed it ([`program`]), and exit 2.
fn usage() -> ! {
    let name = program();
    let mut lines =
        USAGE
            .lines()
            .chain([crate::new_cmd::USAGE, "fmt [--check] [paths]", "--version"]);
    let mut out = format!("usage: {name} {}\n", lines.next().unwrap_or_default());
    for line in lines {
        out.push_str(&format!("       {name} {line}\n"));
    }
    eprint!("{out}");
    std::process::exit(2)
}

/// The command's name, for its messages: the one the person typed. The front-end says
/// it in `PATINA_PROGRAM` (`patina`); run on its own, this program is called as its
/// binary is (`patina-manifold`), as `patina_cli::main_with` names it.
pub fn program() -> String {
    std::env::var("PATINA_PROGRAM")
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| {
            std::env::args()
                .next()
                .as_deref()
                .map(Path::new)
                .and_then(Path::file_stem)
                .and_then(|s| s.to_str())
                .map_or_else(|| "patina-manifold".into(), str::to_string)
        })
}

/// The mod around `start` (a folder or a file): `start` itself when it holds a
/// `mod.toml`, else the nearest folder above it that holds a project manifest, as the
/// front-end routes a command to its host. A nearer `patina.toml` is another host's
/// project, and is returned so that the build says so ([`crate::driver`]'s `NotAMod`)
/// rather than building a mod further up. `None` when no folder at or above it holds
/// either.
pub fn mod_around(start: &Path) -> Option<PathBuf> {
    if start.join("mod.toml").is_file() {
        return Some(start.to_path_buf());
    }
    let at = absolute(start)?;
    let from = if at.is_file() { at.parent()? } else { &at };
    from.ancestors()
        .find(|d| d.join("mod.toml").is_file() || d.join("patina.toml").is_file())
        .map(Path::to_path_buf)
}

/// `path` made absolute against the current folder, with `.` and `..` taken out by
/// their names, so its ancestors are the folders above it.
fn absolute(path: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// The mod a command works on: the folder named (or the mod around it, for a folder or
/// file inside one), else the mod around the current folder.
fn mod_folder(cmd: &str, named: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(dir) = named {
        // A folder in no mod is named as given: the build says what it is.
        return Ok(mod_around(&dir).unwrap_or(dir));
    }
    let here = std::env::current_dir().map_err(|e| format!("the current folder: {e}"))?;
    mod_around(&here).ok_or_else(|| {
        format!(
            "no mod here: neither {} nor a folder above it has a `mod.toml`\n  help: run `{} {cmd}` inside a mod's folder, or name the folder: `{} {cmd} <mod folder>`",
            here.display(),
            program(),
            program()
        )
    })
}

/// Print what a build said. True when it built.
fn report(out: &Outcome) -> bool {
    for d in &out.diagnostics {
        eprintln!("{d}");
    }
    for n in &out.notes {
        eprintln!("{n}");
    }
    if let Some(pir) = &out.pir {
        print!("{pir}");
    }
    if out.built {
        println!("{}", out.summary);
    } else {
        eprintln!("{}", out.summary);
    }
    out.built
}

fn run(cmd: &str, args: &[String]) -> Result<i32, String> {
    let cmd = cmd.to_string();
    // The language server, on stdin and stdout (`crate::lsp`).
    if cmd == "lsp" {
        return crate::lsp::run(args);
    }
    if cmd == "interface" {
        return crate::interface_cmd::run(args);
    }
    if cmd == "new" {
        return crate::new_cmd::run(args);
    }
    if !matches!(cmd.as_str(), "build" | "check" | "watch" | "publish") {
        usage();
    }
    let mut dir = None;
    let mut engine = std::env::var_os("PATINA_MANIFOLD_ENGINE").map(PathBuf::from);
    let mut emit_pir = false;
    let mut ship = false;
    let mut cargo_mod = None;
    let mut allow_uncompared = false;
    let mut strip_debug = false;
    let mut with: Vec<PathBuf> = Vec::new();
    let mut dependents: Vec<PathBuf> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--engine" => engine = it.next().map(PathBuf::from),
            "--emit" => emit_pir = it.next().is_some_and(|x| x == "pir"),
            "--with" => with.extend(it.next().map(PathBuf::from)),
            // A mod of the session that depends on this one: built again with it,
            // and an edit that breaks it is refused at its call sites [X6; Q40].
            "--dependent" if cmd == "watch" => dependents.extend(it.next().map(PathBuf::from)),
            // The component as it is shipped: without its names. A build's alone:
            // a watched mod keeps them, for the traps in its log.
            "--ship" if cmd == "build" => ship = true,
            // The engine's packer: the installed `cargo-mod` unless named.
            "--cargo-mod" if cmd == "publish" => {
                cargo_mod = Some(it.next().map(PathBuf::from).unwrap_or_else(|| usage()))
            }
            "--allow-uncompared" if cmd == "publish" => allow_uncompared = true,
            // A release without its file names and lines (dec:1790-1791).
            "--strip-debug" if cmd == "publish" => strip_debug = true,
            other if dir.is_none() => dir = Some(PathBuf::from(other)),
            _ => usage(),
        }
    }
    let dir = mod_folder(&cmd, dir)?;
    // A folder that is no mod (another host's project, a bare folder) is said as such
    // before an engine is asked for: it needs none.
    let manifest = dir.join("mod.toml");
    if !manifest.is_file() {
        return Err(crate::driver::no_mod_toml(&RealDisk, &dir, &manifest));
    }
    // Named, or the installed SDK the mod is built for.
    let engine = match engine.or_else(|| crate::install::engine_for_mod(&dir)) {
        Some(e) => e,
        None => {
            let track = crate::install::track_of_mod(&dir);
            return Err(match (crate::install::root(), track) {
                (Some(root), Some(t)) => format!(
                    "this patina carries no SDK {t} (it has: {}): install the patina for SDK {t}, or name an engine checkout with --engine",
                    crate::install::sdks(&root).join(", ")
                ),
                _ => "name the engine checkout with --engine or PATINA_MANIFOLD_ENGINE".into(),
            });
        }
    };
    let started = Instant::now();
    let host = Rc::new(EngineCheckout(engine.clone()));
    let mut session = Session::open(Rc::new(RealDisk), host, &dir, &with)?;
    session.ship = ship;
    session.strip_debug = strip_debug;
    eprintln!(
        "patina: host bundle from {} (contract {}) read in {} ms",
        engine.display(),
        session.db.backend.bundle().description.contract_version,
        started.elapsed().as_millis()
    );
    match cmd.as_str() {
        "build" => Ok(if report(&session.build(true, emit_pir)?) {
            0
        } else {
            1
        }),
        "check" => Ok(if report(&session.build(false, emit_pir)?) {
            0
        } else {
            1
        }),
        "publish" => {
            // Named, else the one installed beside this binary, else the `PATH`'s.
            let mut packer = match cargo_mod
                .or_else(|| crate::install::root().and_then(|r| crate::install::packer(&r)))
            {
                Some(p) => CargoMod::at(p),
                None => CargoMod::installed(),
            };
            packer.allow_uncompared = allow_uncompared;
            let published = session.publish(&packer)?;
            report(&published.build);
            for line in &published.packer {
                eprintln!("{line}");
            }
            if published.archive.is_some() {
                println!("{}", published.summary);
                Ok(0)
            } else {
                eprintln!("{}", published.summary);
                Ok(1)
            }
        }
        "watch" => {
            let mut opened = Vec::new();
            for d in &dependents {
                let mut its_with = vec![dir.clone()];
                its_with.extend(with.iter().cloned());
                opened.push(Session::open(
                    Rc::new(RealDisk),
                    Rc::new(EngineCheckout(engine.clone())),
                    d,
                    &its_with,
                )?);
            }
            report(&session.build_with_dependents(&mut opened)?);
            println!("patina: watching {} (Ctrl+C to stop)", dir.display());
            let mut watcher = Watcher::new(session);
            watcher.dependents = opened;
            let started = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(100));
                match watcher.poll(started.elapsed()) {
                    Some(Ok(out)) => {
                        report(&out);
                    }
                    Some(Err(e)) => eprintln!("patina: {e}"),
                    None => {}
                }
            }
        }
        _ => usage(),
    }
}

/// What the usage line lists of Manifold's commands on a mod, before `new`'s
/// ([`crate::new_cmd::USAGE`]). The mod folder is the one around the current folder when
/// none is named ([`mod_around`]).
const USAGE: &str = "build|check|watch|publish [<mod folder>] [--engine <engine checkout>] [--with <mod folder>]... [--dependent <mod folder>]... [--emit pir] [--ship] [--cargo-mod <path>] [--allow-uncompared] [--strip-debug]\nlsp [--engine <engine checkout>] [--with <mod folder>]...\ninterface check <file> [--engine <engine checkout>] [--mod <id>]";

/// Manifold, as a host of the `patina` command: it claims a mod folder (one with
/// `mod.toml`) and runs `build`, `check`, `watch`, `publish` and `lsp` on it,
/// `interface check` on an interface file, and `new`, which makes a mod.
#[derive(Clone, Copy, Debug, Default)]
pub struct ManifoldHost;

impl HostFactory for ManifoldHost {
    fn id(&self) -> &str {
        "manifold"
    }

    fn claims(&self, dir: &Path) -> bool {
        dir.join("mod.toml").is_file()
    }

    /// A folder with a `mod.toml` is a mod, whatever else is in it: the front-end routes
    /// it here (`patina-manifold --describe` says so).
    fn manifests(&self) -> &[&str] {
        &["mod.toml"]
    }

    fn usage(&self) -> String {
        format!("{USAGE}\n{}\n", crate::new_cmd::USAGE)
    }

    fn version(&self) -> String {
        crate::install::describe()
    }

    fn run(&self, cmd: &str, args: &[String]) -> Result<i32, String> {
        run(cmd, args)
    }
}
