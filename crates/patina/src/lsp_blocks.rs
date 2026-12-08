//! The language server over Manifold's block definitions (the files
//! `data/declarations/blocks.ron` lists) [B2; blocks E6]: Manifold's editor plug-in's
//! answer for its own data files ([`patina_lsp::Mods::data_hover`] and the others),
//! in what the checker reads of one ([`patina_manifold::block_rules::BlockDef`]).
//!
//! A property, where it is declared and where a state's or a part's `when` names it,
//! hovers as `block.stage` does in the script (its values, and what switches on it); a
//! `settings` key hovers with the script's setting it gives a value; the key with the
//! script typed from it; a state's loot table with whether the catalog has it.
//! Completion offers a `when`'s properties and their values, the script's settings
//! and the loot tables, and a block read as a kind (`world.block_at(p, as: @kind)`)
//! offers its definition's properties after a `.`.

use patina_db::Analysis;
use patina_lsp::complete::{Item, kind};
use patina_lsp::data::data_assets;
use patina_lsp::nav::{self, Hover, Place, holds};
use patina_manifold::block_rules::{BlockAssets, BlockUnit};
use patina_manifold::block_rules::{BlockDef, PropKind};
use patina_sema::Ty;
use patina_sema::items::UnitSig;
use patina_syntax::TextRange;

/// What the cursor is on in a block definition.
enum Found {
    /// A property, by the definition's key and its index.
    Prop(String, usize),
    /// A setting the definition gives a value, by the definition's key.
    BlockSetting(String, String),
    /// The definition's key.
    Block(String),
    /// A state's loot table.
    Loot(String),
}

/// Whether `rel` is one of the mod's block definitions.
pub fn is_block_file(a: &Analysis, rel: &str) -> bool {
    block_file(a, rel).is_some()
}

/// The mod's block definition in `rel`, as the checker read it.
fn block_file<'a>(a: &'a Analysis, rel: &str) -> Option<&'a BlockDef> {
    a.assets.blocks().find(|b| b.file == rel)
}

/// The block component typed from definition `key`: its script [B1].
fn block_component<'a>(a: &'a Analysis, key: &str) -> Option<&'a UnitSig> {
    a.units.iter().find(|c| {
        c.foreign.is_none()
            && c.block()
                .and_then(|b| b.def.as_ref())
                .is_some_and(|d| d.key == key)
    })
}

/// What the cursor is on in a block definition [B2; blocks E6].
fn in_block(def: &BlockDef, offset: u32) -> Option<(TextRange, Found)> {
    let key = || def.key.clone();
    if holds(def.key_range, offset) {
        return Some((def.key_range, Found::Block(key())));
    }
    if let Some(i) = def.properties.iter().position(|p| holds(p.range, offset)) {
        return Some((def.properties[i].range, Found::Prop(key(), i)));
    }
    let whens = def.states.iter().map(|s| &s.when).chain(&def.parts);
    for w in whens {
        for p in &w.props {
            for r in [p.name_range, p.value_range] {
                if holds(r, offset) {
                    let (i, _) = def.prop(&p.name)?;
                    return Some((r, Found::Prop(key(), i)));
                }
            }
        }
    }
    for st in &def.states {
        if let Some((table, r)) = &st.loot
            && holds(*r, offset)
        {
            return Some((*r, Found::Loot(table.clone())));
        }
    }
    def.settings
        .iter()
        .find(|s| holds(s.name_range, offset))
        .map(|s| (s.name_range, Found::BlockSetting(key(), s.name.clone())))
}

/// The hover in block definition `rel`.
pub fn hover(a: &Analysis, rel: &str, offset: u32) -> Option<Hover> {
    let (range, f) = in_block(block_file(a, rel)?, offset)?;
    let cx = a.names();
    let (sig, doc) = match f {
        Found::Prop(key, i) => {
            let def = a.assets.block_def(&key)?;
            let p = def.properties.get(i)?;
            // As the script reads it: a property that names its values isn't read
            // there (P0463), and says its values instead of a type.
            let ty = match p.kind {
                PropKind::Int { .. } => Ty::Int,
                PropKind::Bool => Ty::Bool,
                PropKind::Enum(_) => Ty::Str,
            };
            let (sig, doc) = patina_manifold::block_rules::prop_sig(def, i, ty, &cx);
            let sig = match &p.kind {
                PropKind::Enum(cases) => format!("block.{}: {}", p.name, cases.join(" | ")),
                _ => sig?,
            };
            let doc = doc.map(|d| format!("{d}\n\nIts default is `{}`.", p.default));
            (sig, doc)
        }
        Found::BlockSetting(key, name) => {
            let Some(c) = block_component(a, &key) else {
                return Some(Hover {
                    range,
                    markdown: format!(
                        "No script is typed from `{key}`: its settings are the engine's to read."
                    ),
                });
            };
            let s = c.settings.iter().find(|s| s.name == name)?;
            let mut doc = format!("A setting of `block {}`.", c.name);
            if let Some(d) = nav::setting_doc(c, s, &a.prelude.surface) {
                doc.push_str("\n\n");
                doc.push_str(&d);
            }
            doc.push_str(&format!(
                "\n\nThis definition gives it its value, in place of the script's `{}`.",
                s.init_text
            ));
            (nav::setting_sig(s, &cx), Some(doc))
        }
        Found::Block(key) => {
            let doc = match block_component(a, &key) {
                Some(c) => format!(
                    "Typed from this definition: `block {}` ({}).",
                    c.name,
                    c.file.rsplit('/').next().unwrap_or(&c.file)
                ),
                None => "No script is typed from this definition.".to_string(),
            };
            (format!("block @{key}"), Some(doc))
        }
        Found::Loot(key) => {
            let said = if a.assets.has(&key, "loot_table") {
                "A `loot_table` the catalog has".to_string()
            } else {
                format!("The catalog has no `loot_table` `{key}`")
            };
            (format!("@{key}"), Some(said))
        }
    };
    let mut markdown = nav::code(&sig);
    if let Some(d) = doc.filter(|d| !d.is_empty()) {
        markdown.push_str("\n\n");
        markdown.push_str(&d);
    }
    Some(Hover { range, markdown })
}

/// The definition of what stands at `offset` in block definition `rel`.
pub fn definition(a: &Analysis, rel: &str, offset: u32) -> Option<Place> {
    let (_, f) = in_block(block_file(a, rel)?, offset)?;
    match f {
        Found::Prop(key, i) => {
            let def = a.assets.block_def(&key)?;
            Some(Place::Mod(def.file.clone(), def.properties.get(i)?.range))
        }
        Found::BlockSetting(key, name) => {
            let c = block_component(a, &key)?;
            let s = c.settings.iter().find(|s| s.name == name)?;
            Some(Place::Mod(c.file.clone(), s.name_range))
        }
        Found::Block(key) => {
            let c = block_component(a, &key)?;
            Some(Place::Mod(c.file.clone(), c.name_range))
        }
        Found::Loot(_) => None,
    }
}

/// What may be typed at `offset` in block definition `rel`.
pub fn completion(a: &Analysis, rel: &str, text: &str, offset: u32) -> Option<(u32, Vec<Item>)> {
    block_completion(a, block_file(a, rel)?, text, offset)
}

/// The properties a block read as the kind keyed `key` offers after a `.`, as the
/// checker types them (a property that names its values isn't built, P0463) [B6;
/// blocks-1].
pub fn keyed_members(a: &Analysis, key: &str) -> Vec<Item> {
    let mut out = Vec::new();
    if let Some(def) = a.assets.block_def(key) {
        for p in &def.properties {
            let pty = match p.kind {
                PropKind::Int { .. } => Ty::Int,
                PropKind::Bool => Ty::Bool,
                PropKind::Enum(_) => continue,
            };
            let (sig, doc) =
                patina_manifold::block_rules::prop_of_sig(&a.assets, key, &p.name, pty, &a.names());
            out.push(Item::new(p.name.clone(), kind::PROPERTY, sig.unwrap_or_default()).doc(doc));
        }
    }
    out
}

/// Where a string being typed in a block definition stands [B2; blocks E6]: the
/// field whose bracket holds it (`props`, `settings`, `loot`), and, in a map, the
/// key its value goes with (none where a key goes).
#[derive(Debug, PartialEq)]
struct InBlock {
    field: Option<String>,
    /// The bracket that holds it: `{`, `(` or `[`.
    bracket: u8,
    /// In a map, after a key's `:`: that key (`None` inside when it isn't a
    /// string). `None` where a key goes, or outside a map.
    key: Option<Option<String>>,
    /// Where the string's content starts.
    from: usize,
}

/// Read `text[..at]` for a string being typed in a block definition. `None` when
/// the cursor isn't in a string, or is in a comment.
fn in_block_string(text: &str, at: usize) -> Option<InBlock> {
    struct Frame {
        bracket: u8,
        field: Option<String>,
        key: Option<String>,
        after_colon: bool,
    }
    let b = text.as_bytes();
    let at = at.min(b.len());
    let mut stack: Vec<Frame> = Vec::new();
    let mut word: Option<String> = None;
    let mut label: Option<String> = None;
    let mut i = 0;
    while i < at {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let end = text[i..].find('\n').map_or(b.len(), |n| i + n);
                if end >= at {
                    return None;
                }
                i = end;
                continue;
            }
            b'"' => {
                let mut j = i + 1;
                while j < at && b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                if j >= at {
                    let top = stack.last()?;
                    // In a map, past a key's `:`: that key's value.
                    let key = (top.bracket == b'{' && top.after_colon).then(|| top.key.clone());
                    return Some(InBlock {
                        field: top.field.clone(),
                        bracket: top.bracket,
                        key,
                        from: i + 1,
                    });
                }
                if let Some(top) = stack.last_mut()
                    && top.bracket == b'{'
                    && !top.after_colon
                {
                    top.key = Some(text[i + 1..j].to_string());
                }
                word = None;
                i = j + 1;
                continue;
            }
            c @ (b'(' | b'[' | b'{') => {
                word = None;
                stack.push(Frame {
                    bracket: c,
                    field: label.take(),
                    key: None,
                    after_colon: false,
                });
            }
            b':' => match stack.last_mut() {
                Some(top) if top.bracket == b'{' => top.after_colon = true,
                _ => label = word.take(),
            },
            b',' => {
                word = None;
                label = None;
                if let Some(top) = stack.last_mut()
                    && top.bracket == b'{'
                {
                    top.after_colon = false;
                    top.key = None;
                }
            }
            b')' | b']' | b'}' => {
                word = None;
                label = None;
                stack.pop();
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < at && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                let w = text[start..i].to_string();
                // `loot: Some(`: the field's label goes on to the bracket `Some` opens.
                if w != "Some" {
                    word = Some(w);
                }
                continue;
            }
            c if c.is_ascii_whitespace() => {}
            _ => word = None,
        }
        i += 1;
    }
    None
}

/// Completion in a block definition [B2; blocks E6]: in a `when`'s `props` a
/// property's name or one of its values, in `settings` a setting of the script
/// typed from it, in a state's `loot` a loot table.
fn block_completion(
    a: &Analysis,
    def: &BlockDef,
    text: &str,
    offset: u32,
) -> Option<(u32, Vec<Item>)> {
    let at = in_block_string(text, offset as usize)?;
    let cx = a.names();
    let items = match (at.field.as_deref(), at.bracket, &at.key) {
        (Some("props"), b'{', None) => def
            .properties
            .iter()
            .map(|p| Item::new(p.name.clone(), kind::PROPERTY, p.kind.words()))
            .collect(),
        (Some("props"), b'{', Some(Some(name))) => {
            let (_, p) = def.prop(name)?;
            match &p.kind {
                PropKind::Bool => vec!["true".to_string(), "false".to_string()],
                // A long range is left to the author past its first 64.
                PropKind::Int { min, max } => {
                    (*min..=*max).take(64).map(|n| n.to_string()).collect()
                }
                PropKind::Enum(cases) => cases.clone(),
            }
            .into_iter()
            .map(|v| Item::new(v, kind::VALUE, format!("{}: {}", p.name, p.kind.words())))
            .collect()
        }
        (Some("settings"), b'{', None) => {
            let c = block_component(a, &def.key)?;
            c.settings
                .iter()
                .filter(|s| !def.settings.iter().any(|g| g.name == s.name))
                .map(|s| {
                    Item::new(s.name.clone(), kind::FIELD, nav::setting_sig(s, &cx))
                        .doc(nav::setting_doc(c, s, &a.prelude.surface))
                })
                .collect()
        }
        (Some("loot"), b'(', _) => data_assets(a, "loot_table"),
        _ => return None,
    };
    Some((at.from as u32, items))
}

#[cfg(test)]
#[path = "../tests/src/lsp_blocks_test.rs"]
mod tests;
