//! `patina new <path>`: a new mod that builds at once and shows something in game.
//!
//! ```text
//! patina new <path> [--id <id>] [--engine <engine checkout>]
//! ```
//!
//! The mod is the click counter of the engine's first Patina tutorial (`Make your first
//! Patina mod`, `docs/scripting/getting-started.md` in the engine repository): a post
//! that counts every use, with the count on the HUD and every tenth use said in chat. Its
//! files are `templates/new/` in this crate, with the mod's id, name, SDK and component
//! file written in. The test suite builds what `new` makes, so the template can't rot,
//! and compares it with the tutorial's mod in the engine checkout it builds against
//! (`docs/scripting/examples/click-counter`), so the two stay one.
//!
//! - `<path>` is the folder made. It may exist only when empty; its last segment is the
//!   mod's id unless `--id` names one, and the id is checked as the engine checks a
//!   mod's id ([`check_id`]).
//! - `sdk` is the track this program builds for: the engine checkout's when one is named
//!   (`--engine`, or `PATINA_MANIFOLD_ENGINE`), as a build would use it; else the
//!   installed SDK's (the newest, when the install carries several).
//! - It prints the files it made, then the next command, named as the person typed it
//!   ([`crate::host::program`]).

use std::path::{Path, PathBuf};

/// The template's files: `(path in the mod, text)`, with `{{id}}`, `{{name}}`, `{{sdk}}`,
/// `{{wasm}}` and `{{dir}}` to fill in. `scripts/script.pta` is written as
/// `scripts/<id>.pta`, and `gitignore` as `.gitignore`.
const TEMPLATE: &[(&str, &str)] = &[
    ("mod.toml", include_str!("../templates/new/mod.toml")),
    (
        "scripts/script.pta",
        include_str!("../templates/new/scripts/script.pta"),
    ),
    (
        "data/archetypes/post.ron",
        include_str!("../templates/new/data/archetypes/post.ron"),
    ),
    (
        "data/declarations/actions.ron",
        include_str!("../templates/new/data/declarations/actions.ron"),
    ),
    (
        "data/declarations/hud_layers.ron",
        include_str!("../templates/new/data/declarations/hud_layers.ron"),
    ),
    (
        "assets/ui/hud/counter.ui.ron",
        include_str!("../templates/new/assets/ui/hud/counter.ui.ron"),
    ),
    ("README.md", include_str!("../templates/new/README.md")),
    ("gitignore", include_str!("../templates/new/gitignore")),
];

/// `new`'s usage line, after the program's name.
pub const USAGE: &str = "new <path> [--id <id>] [--engine <engine checkout>]";

/// What each made file is, for the list `new` prints.
fn what(path: &str) -> &'static str {
    match path {
        "mod.toml" => "the manifest: id, name, version and SDK",
        "data/archetypes/post.ron" => "the post: an entity type that carries Counter",
        "data/declarations/actions.ron" => "the key that uses the post, E",
        "data/declarations/hud_layers.ron" => "the HUD layer that shows the count",
        "assets/ui/hud/counter.ui.ron" => "what the HUD layer draws",
        "README.md" => "what each file is, and how to build and try the mod",
        ".gitignore" => "the files `patina build` writes",
        script if script.starts_with("scripts/") => "the Counter component: the mod's code",
        _ => "",
    }
}

/// The mod `new` makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Starter {
    /// The mod's id, the namespace of its keys (`my-mod`).
    pub id: String,
    /// The SDK track it is built for (`0.2`).
    pub sdk: String,
    /// The name of its folder, as the README's commands name it (quoted there when it
    /// holds a space).
    pub dir: String,
}

impl Starter {
    /// The name players see: the id's words, capitalized (`my-mod` is `My Mod`).
    pub fn display_name(&self) -> String {
        self.id
            .split('-')
            .map(|word| {
                let mut chars = word.chars();
                chars
                    .next()
                    .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The component file `patina build` writes, as `[package] wasm` names it
    /// (`my_mod.component.wasm`).
    pub fn wasm(&self) -> String {
        format!("{}.component.wasm", self.id.replace('-', "_"))
    }

    /// The mod's files, `(path in the mod, text)`, in the order they are listed.
    pub fn files(&self) -> Vec<(String, String)> {
        let fill = |text: &str| {
            text.replace("{{id}}", &self.id)
                .replace("{{name}}", &self.display_name())
                .replace("{{sdk}}", &self.sdk)
                .replace("{{wasm}}", &self.wasm())
                .replace("{{dir}}", &shell_word(&self.dir))
        };
        TEMPLATE
            .iter()
            .map(|(path, text)| {
                let path = match *path {
                    "scripts/script.pta" => format!("scripts/{}.pta", self.id),
                    "gitignore" => ".gitignore".to_string(),
                    other => other.to_string(),
                };
                (path, fill(text))
            })
            .collect()
    }
}

/// The ids no mod may take: the engine's own namespaces and the platform programs'
/// (`RESERVED_NAMESPACES` of the engine's `manifold-modloader/src/reserved.rs`), which
/// the engine refuses when it loads a mod.
pub const RESERVED_IDS: &[&str] = &[
    "manifold",
    "engine",
    "build",
    "world",
    "physics",
    "animation",
    "entity",
    "gameplay",
    "ai",
    "nav",
    "item",
    "container",
    "dev",
    "team",
    "message",
];

/// What a mod id is, for messages.
pub const ID_RULE: &str = "a mod id is lowercase ASCII letters, digits and single hyphens, starting with a letter and not ending with a hyphen (`my-mod`)";

/// Whether `id` can be a mod's id, as the engine checks it when it loads the mod
/// (`validate_mod_id` and the reserved namespaces of `manifold-modloader`): the reason
/// it can't.
pub fn check_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("it is empty".into());
    }
    if !id.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Err("it must start with a lowercase ASCII letter".into());
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err("it may only contain lowercase ASCII letters, digits and hyphens".into());
    }
    if id.ends_with('-') {
        return Err("it must not end with a hyphen".into());
    }
    if id.contains("--") {
        return Err("it must not contain two hyphens in a row".into());
    }
    if RESERVED_IDS.contains(&id) {
        return Err(format!(
            "`{id}` is a namespace the engine keeps for itself, so no mod may take it"
        ));
    }
    Ok(())
}

/// An id near `name` that [`check_id`] takes, to suggest: lowercase, with each run of
/// other characters a hyphen (`My_Mod` gives `my-mod`). None when there is none.
pub fn suggest_id(name: &str) -> Option<String> {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out
        .trim_start_matches(|c: char| !c.is_ascii_lowercase())
        .trim_end_matches('-')
        .to_string();
    (check_id(&out).is_ok() && out != name).then_some(out)
}

/// The SDK track of the host bundle at `engine` (an engine checkout, or an installed
/// SDK's folder): its contract version's `MAJOR.MINOR`.
pub fn track_of_bundle(engine: &Path) -> Result<String, String> {
    let host = engine.join("crates/manifold-wit/wit/host.json");
    let text = std::fs::read_to_string(&host).map_err(|e| {
        format!(
            "no host bundle at {} ({}: {e}): name an engine checkout",
            engine.display(),
            host.display()
        )
    })?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", host.display()))?;
    json.get("contract_version")
        .and_then(|v| v.as_str())
        .and_then(crate::publish::track_of)
        .ok_or_else(|| format!("{}: no `contract_version`", host.display()))
}

/// The newest of SDK tracks `tracks` (`0.10` is newer than `0.9`).
pub fn newest(tracks: &[String]) -> Option<&String> {
    let key = |t: &String| -> Vec<u64> { t.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    tracks.iter().max_by_key(|t| key(t))
}

/// The SDK track a new mod is built for: the named engine checkout's, else the
/// installed SDK's (the newest of several).
fn sdk_track(engine: Option<&Path>) -> Result<String, String> {
    if let Some(e) = engine {
        return track_of_bundle(e);
    }
    let Some(root) = crate::install::root() else {
        return Err(
            "name the engine checkout with --engine or PATINA_MANIFOLD_ENGINE: the new mod is built for its SDK".into(),
        );
    };
    let tracks = crate::install::sdks(&root);
    newest(&tracks).cloned().ok_or_else(|| {
        format!(
            "no SDK in {}: reinstall patina, or name an engine checkout with --engine",
            root.display()
        )
    })
}

/// `path` made absolute against the current folder, with `.` and `..` taken out by
/// their names, so that its last segment is the folder's own name.
fn absolute(path: &Path) -> PathBuf {
    let joined = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// A path as a shell command names it: quoted when it holds a space.
fn shell_word(text: &str) -> String {
    if text.contains(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text.to_string()
    }
}

/// Make the mod `starter` at `dir`, which must not exist or be empty: the files made,
/// in order.
pub fn make(dir: &Path, starter: &Starter) -> Result<Vec<String>, String> {
    if dir.is_file() {
        return Err(format!(
            "{} is a file: name a new folder for the mod",
            dir.display()
        ));
    }
    if let Ok(mut entries) = std::fs::read_dir(dir)
        && entries.next().is_some()
    {
        return Err(format!(
            "{} already exists and is not empty: name a new folder for the mod, or empty this one",
            dir.display()
        ));
    }
    let mut made = Vec::new();
    for (path, text) in starter.files() {
        let at = dir.join(&path);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("making {}: {e}", parent.display()))?;
        }
        std::fs::write(&at, text).map_err(|e| format!("writing {}: {e}", at.display()))?;
        made.push(path);
    }
    Ok(made)
}

/// What `new`'s arguments name: the path, the id and the engine checkout. None when they
/// don't fit its usage.
fn parse(args: &[String]) -> Option<(String, Option<String>, Option<PathBuf>)> {
    let (mut path, mut id, mut engine) = (None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--id" => id = Some(it.next()?.clone()),
            "--engine" => engine = Some(PathBuf::from(it.next()?)),
            other if other.starts_with('-') => return None,
            other if path.is_none() => path = Some(other.to_string()),
            _ => return None,
        }
    }
    Some((path?, id, engine))
}

/// `patina new <path> [--id <id>] [--engine <engine checkout>]`.
pub fn run(args: &[String]) -> Result<i32, String> {
    let program = crate::host::program();
    let Some((path, id, named_engine)) = parse(args) else {
        eprintln!("usage: {program} {USAGE}");
        return Ok(2);
    };
    let dir = PathBuf::from(&path);
    let folder = absolute(&dir)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{path} names no folder: name the mod's new folder"))?;
    let id = id.unwrap_or_else(|| folder.clone());
    if let Err(why) = check_id(&id) {
        let mut msg = format!("`{id}` can't be a mod's id: {why}\n  = {ID_RULE}");
        let fix = match suggest_id(&id) {
            Some(s) => format!("`--id {s}`"),
            None => "`--id <id>`".into(),
        };
        msg.push_str(&format!(
            "\n  help: name the folder with a mod id, or give the id with {fix}"
        ));
        return Err(msg);
    }
    let engine = named_engine
        .clone()
        .or_else(|| std::env::var_os("PATINA_MANIFOLD_ENGINE").map(PathBuf::from));
    let sdk = sdk_track(engine.as_deref())?;
    let starter = Starter {
        id: id.clone(),
        sdk: sdk.clone(),
        dir: folder,
    };
    let made = make(&dir, &starter)?;
    let width = made.iter().map(String::len).max().unwrap_or(0);
    println!("patina: made mod `{id}` for SDK {sdk} in {path}");
    for file in &made {
        println!("  {file:<width$}  {}", what(file));
    }
    let mut build = format!("{program} build {}", shell_word(&path));
    if let Some(e) = &named_engine {
        build.push_str(&format!(
            " --engine {}",
            shell_word(&e.display().to_string())
        ));
    }
    println!("next: {build}");
    println!(
        "then try it in game: {} says how",
        dir.join("README.md").display()
    );
    Ok(0)
}

#[cfg(test)]
#[path = "../tests/src/new_cmd_test.rs"]
mod tests;
