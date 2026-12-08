//! Creatures [H1, H2]: what Manifold's checker knows of a mod's brain files, and
//! where it keeps it.
//!
//! A creature's brain stays data: its senses, memories, activities and state
//! trees. A brain file names script code with `Script("name")`, and each place it
//! can stand expects a shape: a consideration's input a score, a target a setting,
//! `var` or function giving an entity or a place, a condition a function giving
//! `bool`, a task a function giving `Outcome`, an impulse an event [H2]. The
//! compiler reads the brain files ([`crate::brain_defs`]) and checks both ways
//! ([`crate::dialect::brains`]).
//!
//! Of a brain file the checker reads its brains' keys, memories, senses' writes and
//! activities, its state trees' keys, every `Script(…)` with its shape, and the memory
//! kinds the mod declares; the engine is the authority on everything else in the file.
//!
//! The core knows none of it (the agnostic core's stage 25). What the files hold is
//! the mod's asset data ([`Brains`], on its [`Assets`], [`BrainAssets`]); what each
//! unit learns of them is its kind data ([`BrainUse`], on its [`UnitSig`],
//! [`BrainUnit`]); and the places they name a unit's members are the dialect's
//! `data_refs`, which the language server's rename follows.

use std::collections::BTreeMap;

use patina_sema::{Assets, UnitSig};
use patina_syntax::TextRange;

/// What a `Script("…")` stands for, by where it stands [H2].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SlotShape {
    /// A consideration's input: computes only, gives a plain number.
    Score,
    /// A condition: computes only, gives `bool`.
    Condition,
    /// A target: a setting, `var` or function giving an entity or a place.
    Target,
    /// A step of a state: a function giving `Outcome`, which may wait.
    Task,
    /// An impulse's or a transition's event: an `event` the unit declares.
    Event,
}

impl SlotShape {
    /// How a message names it: "a consideration", "a task".
    pub fn a(self) -> &'static str {
        match self {
            SlotShape::Score => "a consideration",
            SlotShape::Condition => "a condition",
            SlotShape::Target => "a target",
            SlotShape::Task => "a task",
            SlotShape::Event => "an event",
        }
    }
}

/// One `Script("…")` of a brain file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    /// As written: `shininess`, `Magpie.shininess`, `base-logic:flee_score`,
    /// `world.Seasons.grazing_factor`.
    pub name: String,
    pub shape: SlotShape,
    /// The name's text, inside its quotes.
    pub range: TextRange,
    /// Its line in the file, from 1: how a script's message names the place.
    pub line: u32,
    /// The activity it belongs to, by key: a consideration's, or an activity's
    /// `targets`. None in a state tree.
    pub activity: Option<String>,
    /// Where it stands in its brain, as a child brain's merge reads it: the
    /// brain's field (`kind`, `impulses`), the field of the brain's kind
    /// (`activities`) when that is `kind`, and its activity's field
    /// (`considerations`, `targets`) when it is in one. Empty in a state tree.
    pub field: String,
    pub kind_field: Option<String>,
    pub activity_field: Option<String>,
}

/// Where an activity's candidate targets come from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TargetSource {
    /// No target.
    None,
    /// The agent's owner.
    Owner,
    /// A memory's entity, by kind.
    Memory(String),
    /// What script code gives, by name.
    Script(String),
    /// Anything else (`Knowledge`, `SmartObjects`, …), by its name: entities.
    Other(String),
}

/// One activity of a full brain: its key, the state tree it runs, and where its
/// candidates come from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ActivityDef {
    pub id: String,
    pub tree: String,
    pub targets: TargetSource,
    /// The fields it writes: a child brain's activity patches its parent's field
    /// by field.
    pub fields: Vec<String>,
}

/// One `Brain(…)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BrainDef {
    pub key: String,
    /// The file, as the mod names it (`data/brains/magpie.ron`, or a corpus
    /// folder's `magpie.brain.ron`).
    pub file: String,
    pub key_range: TextRange,
    /// The memory kinds it lists, each with where.
    pub memories: Vec<(String, TextRange)>,
    /// The memory kinds an `Items` sense writes: each holds a drop.
    pub drop_memories: Vec<String>,
    pub activities: Vec<ActivityDef>,
    pub slots: Vec<Slot>,
    /// The brain it extends (`parent: "game:bird"`), and where the key is written.
    pub parent: Option<(String, TextRange)>,
    /// `abstract: true`: no creature runs it but through a brain that extends it.
    pub is_abstract: bool,
    /// The fields it writes, as a merge over its parent reads them.
    pub fields: Vec<String>,
    /// Its kind's variant (`Full`), and the fields that kind writes.
    pub kind: Option<String>,
    pub kind_fields: Vec<String>,
    /// The activities it removes from its parent's (`"-game:roost"`).
    pub removed_activities: Vec<String>,
}

/// One `StateTree(…)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TreeDef {
    pub key: String,
    pub file: String,
    pub key_range: TextRange,
    pub slots: Vec<Slot>,
}

/// A memory kind's value type, as data declares it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MemoryType {
    Flag,
    Int,
    Tick,
    Number,
    Tag,
    Position,
    Entity,
    /// Up to this many entities.
    EntityList(u8),
    /// A name this compiler does not know: the engine's to refuse.
    Unknown(String),
}

/// One `MemoryKind(…)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MemoryKindDef {
    pub key: String,
    /// The file, as the mod names it; empty for the engine's own kinds.
    pub file: String,
    pub key_range: TextRange,
    pub value: MemoryType,
    pub persist: bool,
}

/// What one brain file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BrainData {
    pub brains: Vec<BrainDef>,
    pub trees: Vec<TreeDef>,
    pub memory_kinds: Vec<MemoryKindDef>,
}

pub use patina_sema::diag::file_name;

impl BrainDef {
    pub fn file_name(&self) -> &str {
        file_name(&self.file)
    }

    pub fn activity(&self, id: &str) -> Option<&ActivityDef> {
        self.activities.iter().find(|a| a.id == id)
    }
}

impl TreeDef {
    pub fn file_name(&self) -> &str {
        file_name(&self.file)
    }
}

// ---- Parent brains, merged as the engine merges them [H2] ----------------------------

/// A brain as the creatures that run it have it: its own and its parents' fields,
/// merged root first as the engine's inheritance step merges them (`manifold-ai`'s
/// `inherit_brains`): a child's activity patches its parent's field by field, an
/// activity written `"-key"` is removed, memories merge by key, a kind of another
/// variant replaces the parent's, and any other field the child writes replaces the
/// parent's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergedBrain<'a> {
    pub key: String,
    pub is_abstract: bool,
    pub memories: Vec<String>,
    pub drop_memories: Vec<String>,
    pub activities: Vec<ActivityDef>,
    /// Every `Script` it has, each with the file it is written in.
    pub slots: Vec<(&'a str, &'a Slot)>,
    /// Its kind's variant, after the merge.
    kind: Option<String>,
}

impl MergedBrain<'_> {
    pub fn activity(&self, id: &str) -> Option<&ActivityDef> {
        self.activities.iter().find(|a| a.id == id)
    }
}

/// The brains `key` extends, root first, ending with `key`'s own: as far as the
/// chain is the mod's own brains and has no circle (the engine reports either).
fn chain<'a>(assets: &'a Assets, key: &str) -> Vec<&'a BrainDef> {
    let mut out: Vec<&BrainDef> = Vec::new();
    let mut at = assets.brain(key);
    while let Some(b) = at {
        if out.iter().any(|o| o.key == b.key) {
            break;
        }
        out.push(b);
        at = b.parent.as_ref().and_then(|(p, _)| assets.brain(p));
    }
    out.reverse();
    out
}

/// Whether a slot of the merge so far stays once `child` is merged over it.
fn slot_stays(slot: &Slot, kind_now: Option<&str>, child: &BrainDef) -> bool {
    if slot.field == "kind" {
        if !child.fields.iter().any(|f| f == "kind") {
            return true;
        }
        // A kind of another variant replaces the parent's whole.
        if child.kind.is_none() || child.kind.as_deref() != kind_now {
            return false;
        }
        return match slot.kind_field.as_deref() {
            Some("activities") => {
                let Some(id) = slot.activity.as_deref() else {
                    return true;
                };
                if child.removed_activities.iter().any(|r| r == id) {
                    return false;
                }
                match child.activity(id) {
                    // The child's activity patches its parent's field by field.
                    Some(a) => !slot
                        .activity_field
                        .as_ref()
                        .is_some_and(|f| a.fields.contains(f)),
                    None => true,
                }
            }
            // Merged by key: the parent's stay beside the child's.
            Some("behaviours") => true,
            Some(f) => !child.kind_fields.iter().any(|k| k == f),
            None => true,
        };
    }
    // Merged by key.
    if matches!(slot.field.as_str(), "params" | "senses" | "memories") {
        return true;
    }
    !child.fields.contains(&slot.field)
}

/// Brain `key` merged over the brains it extends ([`MergedBrain`]); none when the
/// mod has no brain `key`.
pub fn merged<'a>(assets: &'a Assets, key: &str) -> Option<MergedBrain<'a>> {
    let chain = chain(assets, key);
    let (root, rest) = chain.split_first()?;
    let mut m = MergedBrain {
        key: root.key.clone(),
        is_abstract: root.is_abstract,
        memories: root
            .memories
            .iter()
            .map(|(k, _)| k.clone())
            .filter(|k| !k.starts_with('-'))
            .collect(),
        drop_memories: root.drop_memories.clone(),
        activities: root.activities.clone(),
        slots: root.slots.iter().map(|s| (root.file.as_str(), s)).collect(),
        kind: root.kind.clone(),
    };
    for c in rest {
        let writes = |f: &str| c.fields.iter().any(|w| w == f);
        m.slots.retain(|(_, s)| slot_stays(s, m.kind.as_deref(), c));
        m.slots.extend(c.slots.iter().map(|s| (c.file.as_str(), s)));
        if writes("memories") {
            for (k, _) in &c.memories {
                match k.strip_prefix('-') {
                    Some(gone) => m.memories.retain(|have| have != gone),
                    None if !m.memories.contains(k) => m.memories.push(k.clone()),
                    None => {}
                }
            }
        }
        if writes("senses") && !c.drop_memories.is_empty() {
            m.drop_memories = c.drop_memories.clone();
        }
        if writes("kind") {
            if c.kind.is_none() || c.kind != m.kind {
                m.activities = c.activities.clone();
            } else {
                m.activities
                    .retain(|a| !c.removed_activities.contains(&a.id));
                for a in &c.activities {
                    match m.activities.iter_mut().find(|have| have.id == a.id) {
                        Some(have) => {
                            if a.fields.iter().any(|f| f == "tree") {
                                have.tree = a.tree.clone();
                            }
                            if a.fields.iter().any(|f| f == "targets") {
                                have.targets = a.targets.clone();
                            }
                            for f in &a.fields {
                                if !have.fields.contains(f) {
                                    have.fields.push(f.clone());
                                }
                            }
                        }
                        None => m.activities.push(a.clone()),
                    }
                }
            }
            m.kind = c.kind.clone();
        }
        m.key = c.key.clone();
        m.is_abstract = c.is_abstract;
    }
    Some(m)
}

/// The memory kinds brain `key` lists, its parents' merged in [H6].
pub fn memories_of(assets: &Assets, key: &str) -> Vec<String> {
    merged(assets, key).map(|m| m.memories).unwrap_or_default()
}

/// The archetypes that run brain `key` (their `manifold-ai:brain` names it, a patch's
/// over the archetype's own), by key, in key order.
pub fn archetypes_running(assets: &Assets, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let patched: Vec<(&str, &str)> = assets
        .iter()
        .filter(|(_, k)| *k == ARCHETYPE_BRAIN_PATCH)
        .filter_map(|(v, _)| v.split_once('#'))
        .collect();
    for (v, kind) in assets.iter() {
        let Some((owner, brain)) = v.split_once('#') else {
            continue;
        };
        let runs = match kind {
            ARCHETYPE_BRAIN => brain == key && !patched.iter().any(|(o, _)| *o == owner),
            ARCHETYPE_BRAIN_PATCH => brain == key,
            _ => false,
        };
        if runs && !out.iter().any(|o: &String| o == owner) {
            out.push(owner.to_string());
        }
    }
    out.sort();
    out
}

/// The bookkeeping kind of an archetype's brain, `"<archetype>#<brain>"`, as its
/// own data names it; and as a patch of it (`.update.ron`) does, which wins.
pub const ARCHETYPE_BRAIN: &str = "archetype_brain";
pub const ARCHETYPE_BRAIN_PATCH: &str = "archetype_brain_patch";

// ---- What a unit learns of the brain files [H2] -------------------------------

/// The member of a unit a brain file names [H2].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HookMember {
    Fn(usize),
    Setting(usize),
    Var(usize),
}

/// What a hook at a place is given, from the brain: its activity's target, or the
/// context's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Candidate {
    /// Nothing: the activity has no targets, or the place gives the candidates.
    None,
    /// An entity.
    Entity,
    /// A drop an `Items` sense noticed: an `ItemDrop`, or any `Entity`.
    Drop,
}

/// One place a brain file names a member of a unit [H2].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HookUse {
    /// The name as the brain file writes it: `shininess`, `Magpie.shininess`.
    pub written: String,
    pub member: HookMember,
    pub shape: SlotShape,
    /// The brain file, as the mod names it.
    pub file: String,
    /// The brain it serves, by key; none for a state tree no brain of the mod runs.
    pub brain: Option<String>,
    pub candidate: Candidate,
    /// Its line in the brain file.
    pub line: u32,
    /// A world unit's function, named `world.Seasons.grazing_factor`: the
    /// brain's hook runs on the creature and calls it on the world's carrier, as
    /// `world.Seasons.grazing_factor()` would [H2].
    pub world: bool,
}

impl HookUse {
    /// The brain file's name without its folders, as messages name it.
    pub fn file_name(&self) -> &str {
        file_name(&self.file)
    }
}

// ---- Where the checker keeps it -------------------------------------------------

/// What a mod's brain files hold, by key: asset data
/// ([`patina_sema::asset_ext::AssetData`]) on its [`Assets`] ([`BrainAssets`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Brains {
    /// The mod's own brains and state trees [H2]: what its hooks are checked
    /// against, both ways. A dependency's are not here.
    brains: BTreeMap<String, BrainDef>,
    trees: BTreeMap<String, TreeDef>,
    /// The memory kinds the mod, its dependencies and the engine declare [H6]: what
    /// `brain.recall` and `remember` are typed by.
    memory_kinds: BTreeMap<String, MemoryKindDef>,
}

impl patina_sema::asset_ext::AssetData for Brains {
    fn merge(&mut self, other: &Self) {
        for def in other.brains.values() {
            self.brains.insert(def.key.clone(), def.clone());
        }
        for def in other.trees.values() {
            self.trees.insert(def.key.clone(), def.clone());
        }
        for def in other.memory_kinds.values() {
            self.memory_kinds.insert(def.key.clone(), def.clone());
        }
    }
}

/// A mod's brain files, on its [`Assets`].
pub trait BrainAssets {
    /// What one brain file holds: its brains and trees as the mod's own (each
    /// brain's activities also `activity` assets [H6]), its memory kinds (also
    /// `memory` assets).
    fn add_brain_data(&mut self, data: BrainData);
    /// A memory kind, from any mod's data or the engine's; its key is a `memory`
    /// asset too.
    fn add_memory_kind(&mut self, def: MemoryKindDef);
    /// The mod's own brains, in key order.
    fn brains(&self) -> impl Iterator<Item = &BrainDef>;
    /// The mod's own brain `key`, as its file writes it.
    fn brain(&self, key: &str) -> Option<&BrainDef>;
    /// The mod's own state trees, in key order.
    fn trees(&self) -> impl Iterator<Item = &TreeDef>;
    /// The memory kind `key`, when one is declared.
    fn memory_kind(&self, key: &str) -> Option<&MemoryKindDef>;
    /// Every memory kind's value type, by key: how the glue writes and reads a
    /// memory of each [H6; creatures-1].
    fn memory_types(&self) -> BTreeMap<String, MemoryType>;
}

impl BrainAssets for Assets {
    fn add_brain_data(&mut self, data: BrainData) {
        for b in &data.brains {
            for a in &b.activities {
                self.add("activity", a.id.clone());
            }
        }
        for k in &data.memory_kinds {
            self.add("memory", k.key.clone());
        }
        let store = self.data_mut::<Brains>();
        for b in data.brains {
            store.brains.insert(b.key.clone(), b);
        }
        for t in data.trees {
            store.trees.insert(t.key.clone(), t);
        }
        for k in data.memory_kinds {
            store.memory_kinds.insert(k.key.clone(), k);
        }
    }

    fn add_memory_kind(&mut self, def: MemoryKindDef) {
        self.add("memory", def.key.clone());
        self.data_mut::<Brains>()
            .memory_kinds
            .insert(def.key.clone(), def);
    }

    fn brains(&self) -> impl Iterator<Item = &BrainDef> {
        self.data::<Brains>()
            .into_iter()
            .flat_map(|d| d.brains.values())
    }

    fn brain(&self, key: &str) -> Option<&BrainDef> {
        self.data::<Brains>()?.brains.get(key)
    }

    fn trees(&self) -> impl Iterator<Item = &TreeDef> {
        self.data::<Brains>()
            .into_iter()
            .flat_map(|d| d.trees.values())
    }

    fn memory_kind(&self, key: &str) -> Option<&MemoryKindDef> {
        self.data::<Brains>()?.memory_kinds.get(key)
    }

    fn memory_types(&self) -> BTreeMap<String, MemoryType> {
        self.data::<Brains>()
            .into_iter()
            .flat_map(|d| d.memory_kinds.iter())
            .map(|(k, d)| (k.clone(), d.value.clone()))
            .collect()
    }
}

/// What one unit learns of the brain files (its kind data,
/// [`patina_sema::kinds::KindData`]): set for the whole mod by the brain rules
/// ([`crate::dialect::brains::check_mod`]), read through [`BrainUnit`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BrainUse {
    /// The mod's brains that name one of its members, by key [H2]: what its
    /// `brain.recall` and `remember` are checked against.
    pub brains: Vec<String>,
    /// Each place a brain file names one of its members, in the files' order [H2].
    pub hooks: Vec<HookUse>,
    /// Its events a brain hears (`Event([Script("spooked")])`, H6): each by its
    /// index in the unit's events, with the name as the brain file writes it, which
    /// the brain's signal is.
    pub events: Vec<(usize, String)>,
}

impl patina_sema::kinds::KindData for BrainUse {
    fn shape(&self, what: &mut dyn std::hash::Hasher, _places: &mut dyn std::hash::Hasher) {
        use std::hash::Hash;
        let mut what = what;
        // A hook's place in its file is part of what the brain check says, so it is
        // what, not a place: a brain file is no script whose text reruns a check.
        self.hash(&mut what);
    }

    fn names_fn(&self, func: usize) -> bool {
        self.hooks.iter().any(|h| h.member == HookMember::Fn(func))
    }
}

/// What a unit keeps of the brain files ([`BrainUse`]).
pub trait BrainUnit {
    /// What it learnt, or nothing when no brain names it.
    fn brain_use(&self) -> &BrainUse;
    /// What it learns, to change: kept on it from now on.
    fn brain_use_mut(&mut self) -> &mut BrainUse;
    /// The mod's brains that name one of its members, by key [H2].
    fn brains(&self) -> &[String] {
        &self.brain_use().brains
    }
    /// Each place a brain file names one of its members [H2].
    fn hooks(&self) -> &[HookUse] {
        &self.brain_use().hooks
    }
    /// Its events a brain hears, by index, with the name the file writes [H6].
    fn brain_events(&self) -> &[(usize, String)] {
        &self.brain_use().events
    }
}

impl BrainUnit for UnitSig {
    fn brain_use(&self) -> &BrainUse {
        static NONE: BrainUse = BrainUse {
            brains: Vec::new(),
            hooks: Vec::new(),
            events: Vec::new(),
        };
        self.ext.get::<BrainUse>().unwrap_or(&NONE)
    }

    fn brain_use_mut(&mut self) -> &mut BrainUse {
        if self.ext.get::<BrainUse>().is_none() {
            self.ext.insert(BrainUse::default());
        }
        self.ext.get_mut::<BrainUse>().expect("stored just above")
    }
}

/// Every `Script("…")` of the mod's brains and state trees, with its file, that names
/// a member: an event's name is the event's [H2]. The dialect's `data_refs`, which the
/// language server's rename follows into.
pub fn data_refs(assets: &Assets) -> Vec<patina_sema::dialect::DataRef> {
    let brains = assets
        .brains()
        .flat_map(|b| b.slots.iter().map(move |s| (b.file.as_str(), s)));
    let trees = assets
        .trees()
        .flat_map(|t| t.slots.iter().map(move |s| (t.file.as_str(), s)));
    brains
        .chain(trees)
        .filter(|(_, s)| s.shape != SlotShape::Event)
        .map(|(file, s)| patina_sema::dialect::DataRef {
            file: file.to_string(),
            name: s.name.clone(),
            range: s.range,
        })
        .collect()
}

// ---- What the engine says of brain hooks ----------------------------------------

/// The engine's tables for brain hooks [H2, H4] (its host description's
/// `exports.brain_hooks`, E10, E12): where a brain file may name script code and the
/// shape each place expects, and the codes a task's failure and its stop are
/// numbered by. The compiler keeps no list of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrainHooks {
    /// The fail codes' names, in code order (`full` is 12).
    pub fail_codes: Vec<String>,
    /// Why a task stops (`ExitCode`), in code order.
    pub exit_codes: Vec<String>,
    /// Each place a `Script(…)` may stand: its path in the brain's schema
    /// (`Task.MoveTo.target`, `Cond.All`) and the shape it expects (`score`,
    /// `condition`, `target`, `task`, `event`).
    pub slots: Vec<(Vec<String>, String)>,
}

impl BrainHooks {
    /// The tables of a host description (`exports.brain_hooks`); `None` from a host
    /// that publishes none.
    pub fn of(description: &patina_host::HostDescription) -> Option<BrainHooks> {
        let hooks = description.exports.get("brain_hooks")?;
        if !hooks["fail_codes"].is_array() && !hooks["slots"].is_array() {
            return None;
        }
        let slots = hooks["slots"]
            .as_array()
            .map(|a| {
                a.iter()
                    .flat_map(|row| {
                        let shape = row["shape"].as_str().unwrap_or("").to_string();
                        row["at"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|at| at.as_str())
                            .map(move |at| {
                                (at.split('.').map(str::to_string).collect(), shape.clone())
                            })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(BrainHooks {
            fail_codes: code_names(&hooks["fail_codes"]),
            exit_codes: code_names(&hooks["exit_codes"]),
            slots,
        })
    }
}

/// A table of `{ code, name }` rows' names, in code order.
fn code_names(j: &patina_host::description::Json) -> Vec<String> {
    let mut rows: Vec<(u64, String)> = j
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| Some((r["code"].as_u64()?, r["name"].as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    rows.sort();
    rows.into_iter().map(|(_, n)| n).collect()
}
