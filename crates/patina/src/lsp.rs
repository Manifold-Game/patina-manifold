//! `patina lsp`: the language server's mods, as the command line finds them on disk
//! (spec `specs/tools-lsp.md`, section 2).
//!
//! Each mod folder an editor has files of is a driver [`Session`], checked through
//! an [`Overlay`] disk that answers an open file with the editor's buffer: the editor
//! checks what `patina check` would if every buffer were saved. The host bundle is
//! read once and shared by every session ([`SharedHost`]).
//!
//! - A file's mod is the nearest folder above it with a `mod.toml`.
//! - The host bundle: `--engine`, the client's `initializationOptions.engine`,
//!   `PATINA_MANIFOLD_ENGINE`, or an `engine/` checkout in a folder above the mod, or the
//!   SDK an installed `patina` carries for the mod's `[package] sdk` (`crate::install`).
//! - A mod's `--with` folders: those given to `patina lsp` or in
//!   `initializationOptions.with`, and its folder's siblings whose `mod.toml` id it
//!   lists under `[deps]` (spec C-L4).
//! - A file in no mod gets its syntax errors, and a notice of what its folder is and
//!   how to go on ([`Noticing`]): a toy project opened by mistake, or a loose file,
//!   would otherwise show nothing, and look like a broken editor.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use patina_backend::HostBackend;
use patina_lsp::{Checked, Mods, Server, convert, rpc};
use serde_json::{Value, json};

use crate::disk::{Disk, RealDisk, Stamp};
use crate::driver::{
    EditorCheck, EngineCheckout, Host, NotAMod, Session, deps_of_mod_toml, package_of_mod_toml,
};

/// The file system with the editor's open buffers laid over it. Writes are refused:
/// the language server builds nothing.
#[derive(Default)]
pub struct Overlay {
    open: RefCell<BTreeMap<PathBuf, (String, u128)>>,
    edits: Cell<u128>,
}

impl Overlay {
    pub fn set(&self, path: &Path, text: Option<String>) {
        let mut open = self.open.borrow_mut();
        match text {
            Some(t) => {
                self.edits.set(self.edits.get() + 1);
                open.insert(path.to_path_buf(), (t, self.edits.get()));
            }
            None => {
                open.remove(path);
            }
        }
    }
}

impl Disk for Overlay {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self.open.borrow().get(path) {
            Some((t, _)) => Ok(t.clone().into_bytes()),
            None => RealDisk.read(path),
        }
    }

    fn list(&self, dir: &Path) -> Vec<(String, bool)> {
        let mut entries = RealDisk.list(dir);
        // A file the editor has made and not saved yet is in its folder too.
        for p in self.open.borrow().keys() {
            if p.parent() == Some(dir)
                && let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned())
                && !entries.iter().any(|(n, _)| *n == name)
            {
                entries.push((name, false));
            }
        }
        entries
    }

    fn stamp(&self, path: &Path) -> Option<Stamp> {
        match self.open.borrow().get(path) {
            Some((t, edit)) => Some(Stamp {
                modified: *edit,
                len: t.len() as u64,
            }),
            None => RealDisk.stamp(path),
        }
    }

    fn write(&self, path: &Path, _bytes: &[u8]) -> Result<(), String> {
        Err(format!(
            "{}: the language server writes nothing",
            path.display()
        ))
    }

    fn delete(&self, path: &Path) -> Result<(), String> {
        Err(format!(
            "{}: the language server writes nothing",
            path.display()
        ))
    }
}

/// One engine checkout's bundle, read once for every session and again only when
/// its files change, looked at no more than once a second (as `patina watch` does).
pub struct SharedHost {
    checkout: EngineCheckout,
    looked: Cell<Option<(Instant, u64)>>,
    backend: RefCell<Option<(u64, Arc<dyn HostBackend>)>>,
}

impl SharedHost {
    pub fn new(engine: PathBuf) -> Self {
        SharedHost {
            checkout: EngineCheckout(engine),
            looked: Cell::new(None),
            backend: RefCell::new(None),
        }
    }
}

const HOST_LOOK: Duration = Duration::from_secs(1);

impl Host for SharedHost {
    fn stamp(&self) -> u64 {
        if let Some((at, stamp)) = self.looked.get()
            && at.elapsed() < HOST_LOOK
        {
            return stamp;
        }
        let stamp = self.checkout.stamp();
        self.looked.set(Some((Instant::now(), stamp)));
        stamp
    }

    fn backend(&self) -> Result<Arc<dyn HostBackend>, String> {
        let stamp = self.stamp();
        if let Some((s, b)) = &*self.backend.borrow()
            && *s == stamp
        {
            return Ok(Arc::clone(b));
        }
        let b = self.checkout.backend()?;
        *self.backend.borrow_mut() = Some((stamp, Arc::clone(&b)));
        Ok(b)
    }
}

/// A session and the `--with` folders it was opened with.
struct Opened {
    session: Session,
    with: Vec<PathBuf>,
}

/// The mods of the folders an editor has files in.
pub struct FolderMods {
    overlay: Rc<Overlay>,
    /// `--engine`, or the client's `engine`.
    engine: Option<PathBuf>,
    /// `--with`, and the client's `with`.
    with: Vec<PathBuf>,
    hosts: BTreeMap<PathBuf, Rc<SharedHost>>,
    sessions: BTreeMap<PathBuf, Opened>,
}

impl FolderMods {
    pub fn new(engine: Option<PathBuf>, with: Vec<PathBuf>) -> Self {
        FolderMods {
            overlay: Rc::new(Overlay::default()),
            engine,
            with,
            hosts: BTreeMap::new(),
            sessions: BTreeMap::new(),
        }
    }

    fn text_at(&self, path: &Path) -> Option<String> {
        String::from_utf8(self.overlay.read(path).ok()?).ok()
    }

    /// The engine checkout whose bundle checks the mod in `root`.
    fn engine_for(&self, root: &Path) -> Option<PathBuf> {
        if let Some(e) = &self.engine {
            return Some(e.clone());
        }
        if let Some(e) = std::env::var_os("PATINA_MANIFOLD_ENGINE") {
            return Some(PathBuf::from(e));
        }
        root.ancestors()
            .map(|a| a.join("engine"))
            .find(|e| e.join("crates/manifold-contract").is_dir())
            // An installed patina's own SDK for the mod (`patina::install`).
            .or_else(|| {
                let install = crate::install::root()?;
                let track = self
                    .text_at(&root.join("mod.toml"))
                    .and_then(|t| crate::install::package_value(&t, "sdk"));
                crate::install::sdk(&install, track.as_deref())
            })
    }

    /// The `--with` folders of the mod in `root`: those given, then its siblings
    /// whose id it lists under `[deps]`.
    fn with_for(&self, root: &Path) -> Vec<PathBuf> {
        let mut with = self.with.clone();
        let Some(toml) = self.text_at(&root.join("mod.toml")) else {
            return with;
        };
        let deps: Vec<String> = deps_of_mod_toml(&toml)
            .into_iter()
            .map(|(d, _)| d)
            .collect();
        let Some(parent) = root.parent() else {
            return with;
        };
        let mut siblings: Vec<(String, bool)> = self.overlay.list(parent);
        siblings.sort();
        for (name, is_dir) in siblings {
            let dir = parent.join(&name);
            if !is_dir || dir == root || with.contains(&dir) {
                continue;
            }
            let id = self
                .text_at(&dir.join("mod.toml"))
                .and_then(|t| package_of_mod_toml(&t).0);
            if id.is_some_and(|id| deps.contains(&id)) {
                with.push(dir);
            }
        }
        with
    }

    fn session(&mut self, root: &Path) -> Result<&mut Session, String> {
        let with = self.with_for(root);
        let reopen = self.sessions.get(root).is_none_or(|o| o.with != with);
        if reopen {
            let engine = self.engine_for(root).ok_or(
                "no host bundle: start `patina lsp --engine <Manifold checkout>`, set PATINA_MANIFOLD_ENGINE, give the client's initializationOptions.engine, or install patina with the mod's SDK",
            )?;
            let host = Rc::clone(
                self.hosts
                    .entry(engine.clone())
                    .or_insert_with(|| Rc::new(SharedHost::new(engine))),
            );
            let session =
                Session::open(Rc::clone(&self.overlay) as Rc<dyn Disk>, host, root, &with)?;
            self.sessions
                .insert(root.to_path_buf(), Opened { session, with });
        }
        Ok(&mut self.sessions.get_mut(root).expect("opened above").session)
    }
}

impl Mods for FolderMods {
    fn configure(&mut self, options: &Value) {
        if let Some(e) = options.get("engine").and_then(Value::as_str) {
            self.engine.get_or_insert_with(|| PathBuf::from(e));
        }
        if let Some(list) = options.get("with").and_then(Value::as_array) {
            self.with
                .extend(list.iter().filter_map(Value::as_str).map(PathBuf::from));
        }
    }

    fn mod_of(&mut self, file: &Path) -> Option<PathBuf> {
        mod_folder(&*self.overlay, file)
    }

    fn set_buffer(&mut self, file: &Path, text: Option<String>) {
        self.overlay.set(file, text);
    }

    fn check(&mut self, root: &Path, full: bool) -> Result<Checked, String> {
        let started = Instant::now();
        let session = self.session(root)?;
        let out = session.check_for_editor(if full {
            EditorCheck::Full
        } else {
            EditorCheck::Front
        })?;
        Ok(Checked {
            diagnostics: out.raw,
            analysis: out.analysis,
            notes: out.notes,
            took: started.elapsed(),
        })
    }

    fn text(&mut self, file: &Path) -> Option<String> {
        self.text_at(file)
    }

    fn version_of(&mut self, root: &Path, module: &str) -> Option<String> {
        let dir = self.folder_of(root, module)?;
        version_of_mod_toml(&self.text_at(&dir.join("mod.toml"))?)
    }

    fn prelude(&mut self, root: &Path) -> Option<patina_backend::PreludeSource> {
        let engine = self.engine_for(root)?;
        let host = self
            .hosts
            .entry(engine.clone())
            .or_insert_with(|| Rc::new(SharedHost::new(engine)));
        let backend = host.backend().ok()?;
        Some(backend.prelude_source())
    }

    fn folder_of(&mut self, root: &Path, module: &str) -> Option<PathBuf> {
        self.with_for(root).into_iter().find(|dir| {
            self.text_at(&dir.join("mod.toml"))
                .and_then(|t| package_of_mod_toml(&t).0)
                .as_deref()
                == Some(module)
        })
    }

    fn keep(&mut self, name: &str, text: &str) -> Option<PathBuf> {
        keep_file(&std::env::temp_dir(), name, text)
    }

    fn data_file_is_own(&mut self, a: &patina_db::Analysis, rel: &str) -> bool {
        crate::lsp_blocks::is_block_file(a, rel)
    }

    fn data_hover(
        &mut self,
        a: &patina_db::Analysis,
        rel: &str,
        _text: &str,
        offset: u32,
    ) -> Option<patina_lsp::nav::Hover> {
        crate::lsp_blocks::hover(a, rel, offset)
    }

    fn data_definition(
        &mut self,
        a: &patina_db::Analysis,
        rel: &str,
        _text: &str,
        offset: u32,
    ) -> Option<patina_lsp::nav::Place> {
        crate::lsp_blocks::definition(a, rel, offset)
    }

    fn data_completion(
        &mut self,
        a: &patina_db::Analysis,
        rel: &str,
        text: &str,
        offset: u32,
    ) -> Option<(u32, Vec<patina_lsp::complete::Item>)> {
        crate::lsp_blocks::completion(a, rel, text, offset)
    }

    fn keyed_members(
        &mut self,
        a: &patina_db::Analysis,
        key: &str,
    ) -> Vec<patina_lsp::complete::Item> {
        crate::lsp_blocks::keyed_members(a, key)
    }

    fn collect_types(&mut self) -> bool {
        // Everything here that holds the compiler's types: the sessions (their
        // databases, the dependencies' surfaces, what the game runs) and the hosts'
        // preludes. The next check of each mod opens it again.
        self.sessions.clear();
        self.hosts.clear();
        // SAFETY: `patina lsp` checks on this thread alone and keeps types nowhere
        // else: the sessions and hosts are dropped above, the server has dropped its
        // analyses, and it collects between messages, when no check is running.
        unsafe { patina_sema::ty::collect() };
        true
    }
}

/// The folder of the mod holding `file`: the nearest above it with a `mod.toml`.
fn mod_folder(disk: &dyn Disk, file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|d| disk.stamp(&d.join("mod.toml")).is_some())
        .map(Path::to_path_buf)
}

/// Why a file is in no Manifold mod, as the editor is told it: what `patina check`
/// says of its folder ([`NotAMod`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The project's folder (its `patina.toml`'s), or a bare file's own: the
    /// notice is shown once a session for each.
    pub folder: PathBuf,
    not: NotAMod,
}

impl Notice {
    /// The diagnostic on the file, at its start: information for another host's
    /// project, a warning for a file in no project at all.
    pub fn diagnostic(&self) -> Value {
        let at = json!({ "line": 0, "character": 0 });
        let message = match self.not.what() {
            Some(what) => format!(
                "the folder `{}` has a `patina.toml`: {what}\nhelp: {}",
                self.folder.file_name().map_or_else(
                    || self.folder.display().to_string(),
                    |n| n.to_string_lossy().into_owned()
                ),
                self.not.help()
            ),
            None => format!(
                "this file is in no Manifold mod: no folder above it has a `mod.toml`\nhelp: {}",
                self.not.help()
            ),
        };
        json!({
            "range": { "start": at, "end": at },
            "severity": if self.not == NotAMod::Bare { 2 } else { 3 },
            "source": "patina",
            "message": message,
        })
    }

    /// The `window/showMessage` (information) for the folder.
    pub fn shown(&self) -> Value {
        let message = match self.not.what() {
            Some(what) => format!(
                "patina: {} has a `patina.toml`: {what}; {}",
                self.folder.display(),
                self.not.help()
            ),
            None => format!(
                "patina: the files in {} are in no Manifold mod (no folder above them has a \
                 `mod.toml`); {}",
                self.folder.display(),
                self.not.help()
            ),
        };
        rpc::notification(
            "window/showMessage",
            json!({ "type": 3, "message": message }),
        )
    }
}

/// What to tell of `file`: `None` when it is in a mod, or is a copy the server keeps
/// ([`keep_file`]: the host's prelude, a dependency's surface).
pub fn notice_of(disk: &dyn Disk, file: &Path) -> Option<Notice> {
    if mod_folder(disk, file).is_some() || is_kept(file) {
        return None;
    }
    let dir = file.parent()?;
    Some(
        match dir
            .ancestors()
            .find(|a| disk.stamp(&a.join("patina.toml")).is_some())
        {
            Some(project) => Notice {
                folder: project.to_path_buf(),
                not: NotAMod::of(disk, project),
            },
            None => Notice {
                folder: dir.to_path_buf(),
                not: NotAMod::Bare,
            },
        },
    )
}

/// Whether `file` is one of [`keep_file`]'s copies: in a folder named
/// `patina-lsp-<hash>`.
fn is_kept(file: &Path) -> bool {
    file.parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("patina-lsp-"))
        .is_some_and(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A document the editor has open, as [`Noticing`] follows it.
struct Open {
    path: Option<PathBuf>,
    version: i64,
    /// It was in no mod when it was opened: the server gives it its syntax errors
    /// alone, and [`Noticing`] adds its notice.
    outside: bool,
}

/// The server, and what it says besides of the files in no mod: each is published
/// with its [`Notice`], and each notice's folder is shown once a session. When a
/// `mod.toml` appears above such a file (a watched file, or the next open or edit),
/// the file is opened again in the server, which then checks it in its mod.
pub struct Noticing {
    server: Server,
    overlay: Rc<Overlay>,
    open: BTreeMap<String, Open>,
    /// What the server last published of each file outside a mod, and the notice
    /// published with it.
    said: BTreeMap<String, (Vec<Value>, Option<Notice>)>,
    /// The folders whose notice has been shown.
    shown: BTreeSet<PathBuf>,
}

impl Noticing {
    pub fn new(mods: FolderMods) -> Self {
        Noticing {
            overlay: Rc::clone(&mods.overlay),
            server: Server::new(Box::new(mods)),
            open: BTreeMap::new(),
            said: BTreeMap::new(),
            shown: BTreeSet::new(),
        }
    }

    pub fn exited(&self) -> bool {
        self.server.exited()
    }

    pub fn exit_code(&self) -> i32 {
        self.server.exit_code()
    }

    pub fn has_idle_work(&self) -> bool {
        self.server.has_idle_work()
    }

    pub fn idle(&mut self) -> Vec<Value> {
        let out = self.server.idle();
        self.tell(out, &BTreeSet::new())
    }

    /// [`Server::handle`], with the notices.
    pub fn handle(&mut self, batch: Vec<Value>) -> Vec<Value> {
        let mut look = BTreeSet::new();
        for m in &batch {
            self.follow(m, &mut look);
        }
        let mut out = self.server.handle(batch);
        // A file in no mod that is in one now: opened again, into its mod.
        let mut again = Vec::new();
        for uri in &look {
            let Some(o) = self.open.get_mut(uri) else {
                continue;
            };
            let Some(path) = o.path.as_deref().filter(|_| o.outside) else {
                continue;
            };
            if mod_folder(&*self.overlay, path).is_none() {
                continue;
            }
            let Some(text) = self
                .overlay
                .read(path)
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
            else {
                continue;
            };
            o.outside = false;
            self.said.remove(uri);
            let doc = json!({ "uri": uri });
            again.push(rpc::notification(
                "textDocument/didClose",
                json!({ "textDocument": doc }),
            ));
            again.push(rpc::notification(
                "textDocument/didOpen",
                json!({ "textDocument": {
                    "uri": uri, "languageId": "patina", "version": o.version, "text": text,
                } }),
            ));
        }
        if !again.is_empty() {
            out.extend(self.server.handle(again));
        }
        self.tell(out, &look)
    }

    /// Follow the documents a message opens, changes and closes; `look` gets those
    /// whose notice may have changed.
    fn follow(&mut self, m: &Value, look: &mut BTreeSet<String>) {
        let uri = m
            .pointer("/params/textDocument/uri")
            .and_then(Value::as_str)
            .map(str::to_string);
        match (m.get("method").and_then(Value::as_str), uri) {
            (Some("textDocument/didOpen"), Some(uri)) => {
                let path = convert::uri_to_path(&uri);
                // As the server will place it (`Mods::mod_of`).
                let outside = path
                    .as_deref()
                    .is_none_or(|p| mod_folder(&*self.overlay, p).is_none());
                let version = m
                    .pointer("/params/textDocument/version")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                self.said.remove(&uri);
                self.open.insert(
                    uri.clone(),
                    Open {
                        path,
                        version,
                        outside,
                    },
                );
                look.insert(uri);
            }
            (Some("textDocument/didChange"), Some(uri)) => {
                if let Some(o) = self.open.get_mut(&uri) {
                    if let Some(v) = m
                        .pointer("/params/textDocument/version")
                        .and_then(Value::as_i64)
                    {
                        o.version = v;
                    }
                    look.insert(uri);
                }
            }
            (Some("textDocument/didSave"), Some(uri)) => {
                look.insert(uri);
            }
            (Some("textDocument/didClose"), Some(uri)) => {
                self.open.remove(&uri);
                self.said.remove(&uri);
                look.remove(&uri);
            }
            (Some("workspace/didChangeWatchedFiles"), _) => {
                // A `mod.toml` or `patina.toml` made, changed or deleted: every file
                // outside a mod is looked at again.
                let names_one = m
                    .pointer("/params/changes")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c.get("uri").and_then(Value::as_str))
                    .filter_map(convert::uri_to_path)
                    .any(|p| {
                        p.file_name()
                            .is_some_and(|n| n == "mod.toml" || n == "patina.toml")
                    });
                if names_one {
                    look.extend(
                        self.open
                            .iter()
                            .filter(|(_, o)| o.outside)
                            .map(|(u, _)| u.clone()),
                    );
                }
            }
            _ => {}
        }
    }

    /// `out` with each file outside a mod published with its notice, and each new
    /// folder's notice shown; then the files of `look` whose notice changed and that
    /// `out` said nothing of, published again.
    fn tell(&mut self, out: Vec<Value>, look: &BTreeSet<String>) -> Vec<Value> {
        let mut told = BTreeSet::new();
        let mut said = Vec::with_capacity(out.len());
        for mut v in out {
            let uri = (v.get("method").and_then(Value::as_str)
                == Some("textDocument/publishDiagnostics"))
            .then(|| v.pointer("/params/uri").and_then(Value::as_str))
            .flatten()
            .filter(|u| self.open.get(*u).is_some_and(|o| o.outside))
            .map(str::to_string);
            let Some(uri) = uri else {
                said.push(v);
                continue;
            };
            let diagnostics = v
                .pointer("/params/diagnostics")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let notice = self.notice(&uri);
            if let Some(n) = &notice {
                v["params"]["diagnostics"] = Value::Array(with_notice(&diagnostics, n));
            }
            said.push(v);
            self.show(notice.as_ref(), &mut said);
            self.said.insert(uri.clone(), (diagnostics, notice));
            told.insert(uri);
        }
        for uri in look.difference(&told) {
            let Some(o) = self.open.get(uri).filter(|o| o.outside) else {
                continue;
            };
            let version = o.version;
            let notice = self.notice(uri);
            let Some((diagnostics, before)) = self.said.get_mut(uri) else {
                continue;
            };
            if *before == notice {
                continue;
            }
            before.clone_from(&notice);
            let list = match &notice {
                Some(n) => with_notice(diagnostics, n),
                None => diagnostics.clone(),
            };
            said.push(rpc::notification(
                "textDocument/publishDiagnostics",
                json!({ "uri": uri, "version": version, "diagnostics": list }),
            ));
            self.show(notice.as_ref(), &mut said);
        }
        said
    }

    fn notice(&self, uri: &str) -> Option<Notice> {
        let path = self.open.get(uri)?.path.as_deref()?;
        notice_of(&*self.overlay, path)
    }

    /// Show `notice`'s folder, the first time.
    fn show(&mut self, notice: Option<&Notice>, out: &mut Vec<Value>) {
        if let Some(n) = notice
            && self.shown.insert(n.folder.clone())
        {
            out.push(n.shown());
        }
    }
}

/// A file's diagnostics, with its notice first.
fn with_notice(diagnostics: &[Value], notice: &Notice) -> Vec<Value> {
    let mut list = vec![notice.diagnostic()];
    list.extend(diagnostics.iter().cloned());
    list
}

/// What the reader thread hands the server.
enum Input {
    Message(Value),
    /// A frame that is not JSON: answered with a parse error, and the stream goes on.
    NotJson(String),
    /// The stream can't be read any more (its framing is lost, or it ended).
    Broken(String),
}

/// [`patina_lsp::serve`]'s loop, around [`Noticing`]: a reader thread takes frames
/// off `input`; this thread owns every document and check and is the only writer.
/// Everything waiting is one batch; with nothing waiting, the full checks that follow
/// edits run. Returns the exit code.
fn serve(
    input: impl BufRead + Send + 'static,
    mut output: impl Write,
    mut server: Noticing,
) -> i32 {
    let (tx, rx) = std::sync::mpsc::channel::<Input>();
    let reader = std::thread::Builder::new()
        .name("patina-lsp-read".into())
        .spawn(move || {
            let mut input = input;
            loop {
                let msg = match rpc::read_frame(&mut input) {
                    Ok(Some(f)) => match serde_json::from_slice::<Value>(&f) {
                        Ok(v) => Input::Message(v),
                        Err(e) => Input::NotJson(e.to_string()),
                    },
                    Ok(None) => Input::Broken("the input ended".into()),
                    Err(e) => Input::Broken(format!("the input could not be read: {e}")),
                };
                let last = matches!(msg, Input::Broken(_));
                if tx.send(msg).is_err() || last {
                    break;
                }
            }
        });
    if reader.is_err() {
        return 1;
    }
    loop {
        let first = if server.has_idle_work() {
            match rx.try_recv() {
                Ok(m) => m,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    for out in server.idle() {
                        if rpc::write_frame(&mut output, &out).is_err() {
                            return 1;
                        }
                    }
                    continue;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return server.exit_code(),
            }
        } else {
            match rx.recv() {
                Ok(m) => m,
                Err(_) => return server.exit_code(),
            }
        };
        let mut batch = vec![first];
        while let Ok(m) = rx.try_recv() {
            batch.push(m);
        }
        let mut broken = None;
        let mut messages = Vec::with_capacity(batch.len());
        let mut answers = Vec::new();
        for m in batch {
            match m {
                Input::Message(v) => messages.push(v),
                Input::NotJson(why) => answers.push(rpc::error(
                    &Value::Null,
                    rpc::code::PARSE_ERROR,
                    &format!("a message that is not JSON: {why}"),
                )),
                Input::Broken(why) => broken = Some(why),
            }
        }
        answers.extend(server.handle(messages));
        for out in answers {
            if rpc::write_frame(&mut output, &out).is_err() {
                return 1;
            }
        }
        if server.exited() {
            return server.exit_code();
        }
        if let Some(why) = broken {
            if why != "the input ended" {
                eprintln!("patina lsp: {why}");
            }
            return server.exit_code();
        }
    }
}

/// A read-only copy of `text` named `name`, in a folder under `dir` named for the
/// text's hash (so a copy never changes once written): what a definition in the
/// host's prelude or a dependency's surface opens.
pub fn keep_file(dir: &Path, name: &str, text: &str) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    text.hash(&mut h);
    let folder = dir.join(format!("patina-lsp-{:016x}", h.finish()));
    let path = folder.join(name);
    if std::fs::read_to_string(&path).ok().as_deref() == Some(text) {
        return Some(path);
    }
    std::fs::create_dir_all(&folder).ok()?;
    let tmp = folder.join(format!(".{name}.{}", std::process::id()));
    std::fs::write(&tmp, text).ok()?;
    let mut perms = std::fs::metadata(&tmp).ok()?.permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&tmp, perms).ok()?;
    // Another server may have written the same copy meanwhile: either is it.
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    path.exists().then_some(path)
}

/// `[package] version` of a `mod.toml`.
pub fn version_of_mod_toml(text: &str) -> Option<String> {
    let mut in_package = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_package = l == "[package]";
            continue;
        }
        if in_package
            && let Some((k, v)) = l.split_once('=')
            && k.trim() == "version"
        {
            return Some(v.trim().trim_matches('"').to_string());
        }
    }
    None
}

/// `patina lsp [--engine <checkout>] [--with <folder>]...`: serve on stdin and
/// stdout until the client says `exit`. Returns the exit code.
pub fn run(args: &[String]) -> Result<i32, String> {
    let mut engine = None;
    let mut with = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--engine" => engine = it.next().map(PathBuf::from),
            "--with" => with.extend(it.next().map(PathBuf::from)),
            // Clients pass `--stdio`; stdio is the only transport.
            "--stdio" => {}
            other => return Err(format!("patina lsp: unknown argument `{other}`")),
        }
    }
    let mods = FolderMods::new(engine, with);
    Ok(serve(
        io::BufReader::new(io::stdin()),
        io::stdout(),
        Noticing::new(mods),
    ))
}

#[cfg(test)]
#[path = "../tests/src/lsp_test.rs"]
mod tests;
