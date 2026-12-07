//! A block type's definition as the checker reads it, and what a block's unit keeps
//! of it ([`BlockSig`]).

use patina_sema::items::{Assets, UnitSig};
use patina_syntax::TextRange;

/// Where a mod lists its blocks, as messages name it.
pub const DECLARED: &str = "data/declarations/blocks.ron";

/// The property names the engine keeps for a block's own state, which it refuses
/// in a definition at boot: the engine's `RESERVED_NAMES`
/// (`manifold-block-model/src/props.rs`), checked against it by
/// `e2e/manifold/tests/engine_limits.rs`.
pub const RESERVED_NAMES: &[&str] = &[
    "o",
    "lock",
    "facing",
    "axis",
    "half",
    "rotation",
    "north",
    "east",
    "south",
    "west",
    "up",
    "down",
    "shape",
    "connections",
    "waterlogged",
];

/// One block type's definition, as the checker needs it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BlockDef {
    /// The block type's key: `game:nightbloom`.
    pub key: String,
    /// The definition's file, as the mod names it (`assets/blocks/nightbloom.ron`).
    pub file: String,
    /// Where the key is written in the file.
    pub key_range: TextRange,
    pub properties: Vec<PropDef>,
    /// Where a new property is written: just inside the `properties` list's closing
    /// bracket, or, with no list, just inside the definition's closing parenthesis.
    pub add_at: Option<u32>,
    /// Whether the file has a `properties` list (a new property goes in it) or not
    /// (a new list is written).
    pub has_properties: bool,
    /// Whether what stands before [`Self::add_at`] needs a `,` before something new.
    pub needs_comma: bool,
    /// The values its `settings: { … }` gives the script's settings.
    pub settings: Vec<SettingValue>,
    /// The traits it gives the type, by key (`manifold:usable`).
    pub traits: Vec<String>,
    /// Its per-state overrides, `states: [(when: (props: {…}), …)]`, in order
    /// [B2; blocks E6].
    pub states: Vec<StateDef>,
    /// The `when` of each element of its model, and of each state's model, that has
    /// one: parts drawn only on some values [blocks E6.1].
    pub parts: Vec<When>,
}

/// The values a state or a model's part applies to: `when: (props: {"stage": "4"})`
/// [blocks E6].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct When {
    /// Each property it names, with its value, in the order written.
    pub props: Vec<WhenProp>,
    /// Where the `when` is written: its name, to its value's closing bracket.
    pub range: TextRange,
}

/// One `"stage": "4"` of a [`When`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WhenProp {
    pub name: String,
    pub name_range: TextRange,
    /// The value as text (a string's, without its quotes), or `None` when it is
    /// written as something other than a string.
    pub value: Option<String>,
    /// The value as written (a number's digits), and where.
    pub written: String,
    pub value_range: TextRange,
}

/// One of a definition's `states`: what applies to the values its `when` names
/// [blocks E6]. Only what the hover says and the checker reads is kept; the
/// engine reads the rest.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StateDef {
    pub when: When,
    /// `light_level: Some(7)`, as written.
    pub light_level: Option<String>,
    /// `light_color: Some("#9DB8FF")`.
    pub light_color: Option<String>,
    /// Whether it gives those values a whole model of their own (`shape: Some(…)`).
    pub shape: bool,
    /// Whether it gives those values textures of their own (`textures: Some(…)`).
    pub textures: bool,
    /// The loot table a break of those values rolls (`loot: Some("game:ripe")`), and
    /// where its key is written.
    pub loot: Option<(String, TextRange)>,
}

impl When {
    /// How a message or a hover names the values: `stage 4, lit true`.
    pub fn words(&self) -> String {
        self.props
            .iter()
            .map(|p| format!("{} {}", p.name, p.value.as_deref().unwrap_or(&p.written)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Whether it names property `name`.
    pub fn names(&self, name: &str) -> bool {
        self.props.iter().any(|p| p.name == name)
    }
}

impl StateDef {
    /// What it changes, as a hover says it: `light 7 #9DB8FF, its own model, loot
    /// game:ripe`.
    pub fn changes(&self) -> String {
        let mut out = Vec::new();
        match (&self.light_level, &self.light_color) {
            (Some(l), Some(c)) => out.push(format!("light {l} `{c}`")),
            (Some(l), None) => out.push(format!("light {l}")),
            (None, Some(c)) => out.push(format!("light `{c}`")),
            (None, None) => {}
        }
        if self.shape {
            out.push("its own model".into());
        }
        if self.textures {
            out.push("its own textures".into());
        }
        if let Some((t, _)) = &self.loot {
            out.push(format!("loot `{t}`"));
        }
        if out.is_empty() {
            "nothing the compiler reads".into()
        } else {
            out.join(", ")
        }
    }
}

impl BlockDef {
    /// The part of the key after its namespace: `nightbloom`.
    pub fn local_name(&self) -> &str {
        self.key.split_once(':').map_or(&self.key, |(_, n)| n)
    }

    /// The namespace of the key: `game`.
    pub fn namespace(&self) -> &str {
        self.key.split_once(':').map_or("", |(ns, _)| ns)
    }

    pub fn prop(&self, name: &str) -> Option<(usize, &PropDef)> {
        self.properties
            .iter()
            .enumerate()
            .find(|(_, p)| p.name == name)
    }

    /// The file's name alone: `nightbloom.block.ron`, as messages name it.
    pub fn file_name(&self) -> &str {
        self.file.rsplit('/').next().unwrap_or(&self.file)
    }
}

/// One stored property: `(name: "stage", kind: Int(min: 0, max: 4), default: 0)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PropDef {
    pub name: String,
    pub kind: PropKind,
    /// Its default as written: `0`, `false`, `"red"`.
    pub default: String,
    /// Where its entry is written in the file.
    pub range: TextRange,
}

/// A property's kind, as the engine's definitions declare it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PropKind {
    Bool,
    /// Whole numbers from `min` to `max`, both ends included.
    Int {
        min: i64,
        max: i64,
    },
    /// The listed names, in order.
    Enum(Vec<String>),
}

impl PropKind {
    /// How a message names it: `0..4`, `bool`, `red, green`.
    pub fn words(&self) -> String {
        match self {
            PropKind::Bool => "bool".into(),
            PropKind::Int { min, max } => format!("{min}..{max}"),
            PropKind::Enum(cases) => cases.join(", "),
        }
    }

    /// The values it takes, as a sentence ends with them: `a whole number from 0 to
    /// 4`, `true or false`, `one of "red", "green"`.
    pub fn values(&self) -> String {
        match self {
            PropKind::Bool => "`true` or `false`".into(),
            PropKind::Int { min, max } => format!("a whole number from {min} to {max}"),
            PropKind::Enum(cases) => {
                let quoted: Vec<String> = cases.iter().map(|c| format!("`{c}`")).collect();
                format!("one of {}", quoted.join(", "))
            }
        }
    }
}

/// A value a definition gives one of its script's settings: `"grow_time": 480.0`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SettingValue {
    pub name: String,
    /// The value as written (RON text): `480.0`, `"game:night_petal"`, `true`.
    pub value: String,
    pub name_range: TextRange,
    pub value_range: TextRange,
}

/// What a block's holder knows of its block type [B1, B2]: kind data on a block's
/// unit ([`UnitSig::ext`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockSig {
    /// Its definition, when the mod has one for it.
    pub def: Option<BlockDef>,
    /// Its type's key: its definition's, or, for a dependency's `pub block`, the key
    /// its surface names [X5]. What a found block is asked whether it is one by.
    pub key: Option<String>,
    /// The `block` word.
    pub keyword: TextRange,
}

impl patina_sema::kinds::KindData for BlockSig {
    fn handle_key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    fn for_dependent(&mut self, key: Option<&str>) {
        self.def = None;
        self.key = key.map(str::to_string);
    }

    fn shape(&self, what: &mut dyn std::hash::Hasher, places: &mut dyn std::hash::Hasher) {
        use std::hash::Hash;
        let (mut what, mut places) = (what, places);
        self.key.hash(&mut what);
        self.keyword.hash(&mut places);
        if let Some(d) = &self.def {
            (&d.key, &d.file, &d.traits, d.has_properties, d.needs_comma).hash(&mut what);
            (d.key_range, d.add_at).hash(&mut places);
            for p in &d.properties {
                (&p.name, &p.kind, &p.default).hash(&mut what);
                p.range.hash(&mut places);
            }
            for v in &d.settings {
                (&v.name, &v.value).hash(&mut what);
                (v.name_range, v.value_range).hash(&mut places);
            }
        }
    }
}

/// The block definitions a mod's assets hold, by key: asset data
/// ([`patina_sema::asset_ext::AssetData`]) on its [`Assets`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlockDefs {
    /// The mod's own [B2]: what its `block`s are typed from. A dependency's are not
    /// here: a block script serves only its own mod's blocks.
    own: std::collections::BTreeMap<String, BlockDef>,
    /// A dependency's: what a block read as one of its types
    /// (`world.block_at(p, as: @base:farmland)`) is typed from [B6; blocks-1]. No
    /// script of this mod serves them.
    other: std::collections::BTreeMap<String, BlockDef>,
}

impl patina_sema::asset_ext::AssetData for BlockDefs {
    fn merge(&mut self, other: &Self) {
        for def in other.own.values() {
            self.own.insert(def.key.clone(), def.clone());
        }
        for def in other.other.values() {
            self.other.insert(def.key.clone(), def.clone());
        }
    }
}

/// A mod's block definitions, on its [`Assets`].
pub trait BlockAssets {
    /// A block definition of the mod's own; its key is a `block` asset too.
    fn add_block(&mut self, def: BlockDef);
    /// The mod's own block definitions, in key order.
    fn blocks(&self) -> impl Iterator<Item = &BlockDef>;
    /// A dependency's block definition (`key` is also a `block`) [B6; blocks-1].
    fn add_other_block(&mut self, def: BlockDef);
    /// The definition of block type `key`: the mod's own, else a dependency's.
    fn block_def(&self, key: &str) -> Option<&BlockDef>;
}

impl BlockAssets for Assets {
    fn add_block(&mut self, def: BlockDef) {
        self.add("block", def.key.clone());
        self.data_mut::<BlockDefs>()
            .own
            .insert(def.key.clone(), def);
    }

    fn blocks(&self) -> impl Iterator<Item = &BlockDef> {
        self.data::<BlockDefs>()
            .into_iter()
            .flat_map(|d| d.own.values())
    }

    fn add_other_block(&mut self, def: BlockDef) {
        self.add("block", def.key.clone());
        self.data_mut::<BlockDefs>()
            .other
            .insert(def.key.clone(), def);
    }

    fn block_def(&self, key: &str) -> Option<&BlockDef> {
        let d = self.data::<BlockDefs>()?;
        d.own.get(key).or_else(|| d.other.get(key))
    }
}

/// What a block's unit keeps of its block type ([`BlockSig`], its kind data).
pub trait BlockUnit {
    /// Its block type's data, if it is a block [B1, B2].
    fn block(&self) -> Option<&BlockSig>;
    /// The property `name` of its block type's definition [B2].
    fn property(&self, name: &str) -> Option<(usize, &PropDef)>;
}

impl BlockUnit for UnitSig {
    fn block(&self) -> Option<&BlockSig> {
        self.ext.get()
    }

    fn property(&self, name: &str) -> Option<(usize, &PropDef)> {
        self.block()?.def.as_ref()?.prop(name)
    }
}
