//! The rules a block's declaration and its needs are checked by [B1 to B3].

use patina_syntax::ast::{self, ExprKind};
use patina_syntax::{SyntaxKind, SyntaxToken, TextRange};

use patina_host::surface::SideRole;
use patina_sema::diag::{Diagnostic, Edit};
use patina_sema::items::{ItemCx, UnitSig};

use super::*;

/// What the checker makes of `block Name { … }`'s header: the definition it is
/// typed from, matched by the key's name (`Nightbloom` is `…:nightbloom`).
pub fn block_sig(
    b: ast::KindItem<'_>,
    name: &SyntaxToken,
    cx: &ItemCx<'_>,
    diags: &mut Vec<Diagnostic>,
) -> BlockSig {
    let keyword = b.word().map_or(b.range(), |t| t.range);
    let words = cx.words();
    // `pub block Conveyor`: other mods can name it [X5]. A side can't stand there:
    // a block's code is the authority's. (A word the host doesn't know is said
    // where every modifier is checked, `surface::check`.)
    let known = b
        .modifiers()
        .filter_map(|m| m.word())
        .find(|w| words.0.modifier(&w.text).is_some());
    if let Some(m) = known {
        let local = words.side(b.modifiers(), SideRole::Local).is_some();
        let kind = b.word().map_or("block", |w| w.text.as_str());
        diags.push(
            Diagnostic::error(
                "P0452",
                m.range,
                if local {
                    format!(
                        "a {kind}'s code is the server's: `{}` is for components",
                        m.text
                    )
                } else {
                    format!("`{}` can't stand before `{kind}`", m.text)
                },
            )
            .fix(format!("Remove `{}`", m.text), m.range, ""),
        );
    }
    let local = patina_sema::items::snake(&name.text);
    let found: Vec<&BlockDef> = cx
        .assets
        .blocks()
        .filter(|d| d.local_name() == local)
        .collect();
    let def = match found.as_slice() {
        [] => {
            diags.push(
                Diagnostic::error(
                    "P0453",
                    name.range,
                    format!("there is no block `{local}` in this mod's definitions ({DECLARED})"),
                )
                .help(format!(
                    "a block's script is typed from its definition: list the block's file in `{DECLARED}`"
                )),
            );
            None
        }
        [one] => Some((*one).clone()),
        [first, second, ..] => {
            diags.push(Diagnostic::error(
                "P0454",
                name.range,
                format!(
                    "two definitions are blocks named `{local}`: `{}` in {} and `{}` in {}",
                    first.key, first.file, second.key, second.file
                ),
            ));
            Some((*first).clone())
        }
    };
    let key = def.as_ref().map(|d| d.key.clone());
    BlockSig { def, key, keyword }
}

/// `var` in a block [B2]: its state belongs in its definition. The help says
/// what to add, and the fix adds it there and takes the `var` out.
pub fn var_in_block(v: ast::VarMember<'_>, sig: &UnitSig, src: &str) -> Diagnostic {
    let at = v.syntax().token_text("var").map_or(v.range(), |t| t.range);
    let mut d = Diagnostic::error(
        "P0455",
        at,
        "Blocks keep their state in their definition, not in the script.",
    );
    let Some(name) = v.name() else { return d };
    let def = sig.block().and_then(|b| b.def.as_ref());
    let file = def.map_or("the block's definition", BlockDef::file_name);
    // What the var holds, as a property: a bool, or a whole number from 0.
    let init = v.init().and_then(|e| match e.kind() {
        ExprKind::Literal(t) if t.text == "true" || t.text == "false" => Some((
            "bool".to_string(),
            format!("(name: \"{}\", kind: Bool, default: {})", name.text, t.text),
        )),
        ExprKind::Literal(t) if t.kind == SyntaxKind::Int => {
            let n: i64 = t.text.replace('_', "").parse().ok()?;
            let max = n.max(1);
            Some((
                format!("0..{max}"),
                format!(
                    "(name: \"{}\", kind: Int(min: 0, max: {max}), default: {n})",
                    name.text
                ),
            ))
        }
        _ => None,
    });
    let Some((kind, entry)) = init else {
        return d.help(
            "a block's properties are whole numbers in a range, bools and names (enums): keep text, floats and references in a component",
        );
    };
    // A name the engine keeps can't be a property (P0477): no fix writes one.
    if RESERVED_NAMES.contains(&name.text.as_str()) {
        return d.help(format!(
            "Add it to the properties in {file} under another name: the engine keeps `{}` for a block's orientation or connections.",
            name.text
        ));
    }
    d = d.help(format!(
        "Add `{}: {kind}` to the properties in {file}, then use `block.{}`.",
        name.text, name.text
    ));
    let Some((def, add_at)) = def.and_then(|d| d.add_at.map(|a| (d, a))) else {
        return d;
    };
    let comma = if def.needs_comma { "," } else { "" };
    let insert = if def.has_properties {
        format!("{comma}\n        {entry},")
    } else {
        format!("{comma}\n    properties: [\n        {entry},\n    ],\n")
    };
    // The `var`'s whole line goes from the script.
    let r = v.range();
    let start = src[..r.start as usize].rfind('\n').map_or(0, |i| i + 1);
    let end = src[r.end as usize..]
        .find('\n')
        .map_or(src.len(), |i| r.end as usize + i + 1);
    d.fix_edits(
        "Add it to the definition",
        vec![
            Edit {
                range: TextRange::new(add_at, add_at),
                insert,
                file: Some(def.file.clone()),
            },
            Edit {
                range: TextRange::new(start as u32, end as u32),
                insert: String::new(),
                file: None,
            },
        ],
    )
}

/// What is said of a block's or a component's `on catch_up` once its members are
/// read: `missed` counts the runs of its own timer, so it needs exactly one [B5].
pub fn check_catch_up(sig: &UnitSig, diags: &mut Vec<Diagnostic>) {
    // With no timer it misses nothing, and with several this compiler can't say
    // which.
    let timers = sig.handlers.iter().filter(|h| h.every.is_some()).count();
    for h in sig.handlers.iter().filter(|h| h.event == "catch_up") {
        let Some(missed) = h.params.first() else {
            continue;
        };
        if timers == 0 {
            diags.push(Diagnostic::error(
                "P0459",
                missed.name_range,
                format!(
                    "`{}` has no `on every`, so `{}` would always be 0",
                    sig.name, missed.name
                ),
            ));
        } else if timers > 1 {
            diags.push(Diagnostic::error(
                "P0459",
                missed.name_range,
                format!(
                    "`{}` has {timers} timers, and `{}` counts one: which one isn't built in this compiler yet",
                    sig.name, missed.name
                ),
            ));
        }
    }
}

/// The trait a block's definition names its container's layout with [B3].
pub const CONTAINER_LAYOUT: &str = "manifold:container_layout";

/// What a block needs [B3]: the core asks Manifold's dialect
/// ([`patina_sema::dialect::Dialect::handle_need`]). A component of its own mod is
/// kept on its cell ([`needed_by_block`]), the container its cell hosts is named by
/// its definition's layout ([`container_need`]; the owner's decision, 2026-12-04),
/// and the engine's parts of an entity are refused (P0456). `None` for any other
/// need, which the core checks as any unit's.
pub fn block_need(
    prelude: &patina_sema::HostPrelude,
    block: &UnitSig,
    need: &patina_sema::items::NeedSig,
    held: Option<&UnitSig>,
) -> Option<Vec<Diagnostic>> {
    if let Some(held) = held {
        return Some(needed_by_block(block, need, held));
    }
    if patina_sema::items::handle_part(prelude, block, &need.component).is_some() {
        return Some(container_need(block, need).into_iter().collect());
    }
    if patina_sema::items::host_part(prelude, &need.component) {
        return Some(vec![Diagnostic::error(
            "P0456",
            need.component_range,
            format!(
                "`{}` is the engine's, kept on an entity: a block needs a component of its own mod, kept on its cell",
                need.component
            ),
        )]);
    }
    None
}

/// What is said of a block's `needs` of the container its cell hosts
/// (`needs storage: Inventory`) [B3; the owner's decision, 2026-12-04]: its
/// definition names the layout, which says its slots.
pub fn container_need(c: &UnitSig, n: &patina_sema::items::NeedSig) -> Option<Diagnostic> {
    let def = c.block()?.def.as_ref()?;
    if def.traits.iter().any(|t| t == CONTAINER_LAYOUT) {
        return None;
    }
    Some(
        Diagnostic::error(
            "P0629",
            n.component_range,
            format!(
                "`{}` names the container the block's cell holds, and the block's definition names no layout for it",
                n.component
            ),
        )
        .help(format!(
            "add `\"{CONTAINER_LAYOUT}\": \"base:chest\"` (or a layout of your own) to `traits` in {}",
            def.file_name()
        )),
    )
}

/// What is said of a block once its members are read: its `use` and its
/// definition's settings [B1]. Its `catch_up`'s count is [`check_catch_up`]'s.
pub fn check_block(sig: &UnitSig, diags: &mut Vec<Diagnostic>) {
    let Some(b) = sig.block() else { return };
    let Some(def) = &b.def else { return };
    // A name the engine keeps for a block's orientation or connections: it would
    // refuse the whole type at boot.
    for p in def
        .properties
        .iter()
        .filter(|p| RESERVED_NAMES.contains(&p.name.as_str()))
    {
        diags.push(
            Diagnostic::error(
                "P0477",
                p.range,
                format!(
                    "`{}` is a name the engine keeps for a block's orientation or connections, so a property can't take it",
                    p.name
                ),
            )
            .help("give the property a name of its own")
            .in_file(&def.file),
        );
    }
    // A use reaches a block's script only when the type is usable, which is the
    // definition's to say (content).
    if let Some(h) = sig.handlers.iter().find(|h| h.event == "use")
        && !def.traits.iter().any(|t| t == "manifold:usable")
    {
        diags.push(
            Diagnostic::warning(
                "P0460",
                h.event_range,
                "`on use` runs only for a block whose definition gives it `manifold:usable` in `traits`",
            )
            .help(format!(
                "add `traits: {{ \"manifold:usable\": true }}` to {}",
                def.file_name()
            )),
        );
    }
    // The values the definition gives the script's settings [B1].
    for v in &def.settings {
        match sig.setting(&v.name) {
            None => diags.push(
                Diagnostic::error(
                    "P0461",
                    v.name_range,
                    format!("`{}` is not a setting of `{}`", v.name, sig.name),
                )
                .in_file(&def.file),
            ),
            Some((_, s)) if !fits(&v.value, s.ty) => diags.push(
                Diagnostic::error(
                    "P0462",
                    v.value_range,
                    format!(
                        "`{}` is {} in `{}`'s script, and `{}` is not one",
                        v.name,
                        s.ty.a(),
                        sig.name,
                        v.value
                    ),
                )
                .in_file(&def.file),
            ),
            Some(_) => {}
        }
    }
}

/// What a block's definition says per state, checked where a script is typed from
/// it [B2; blocks E6]: each `when`, of a state or of a part of its model, names
/// properties of the definition and values they take (P0625), and each state's
/// loot table is one the mod or its dependencies declare (P0615). The rest of a
/// state (its light, model, textures) is the engine's to check, at load.
pub fn check_states(
    sig: &UnitSig,
    assets: &patina_sema::items::Assets,
    diags: &mut Vec<Diagnostic>,
) {
    let Some(def) = sig.block().and_then(|b| b.def.as_ref()) else {
        return;
    };
    for s in &def.states {
        check_when(def, &s.when, true, diags);
        let Some((key, at)) = &s.loot else { continue };
        if assets.has(key, "loot_table") {
            continue;
        }
        let near =
            patina_sema::items::closest(key, assets.keys().filter(|k| assets.has(k, "loot_table")));
        let mut d = Diagnostic::error("P0615", *at, format!("there is no loot_table `{key}`"))
            .in_file(&def.file);
        d = match near {
            Some(c) => d
                .help(format!("did you mean `{c}`?"))
                .fix(format!("Use `{c}`"), *at, c.to_string()),
            None => d.help(
                "a state's `loot` names a loot table the mod or its dependencies declare (`data/loot_tables/`)",
            ),
        };
        diags.push(d);
    }
    for w in &def.parts {
        check_when(def, w, false, diags);
    }
}

/// P0625: what is wrong with `w` against `def`'s properties, said at each part of
/// it. `state` says whether it is a state's (or a part's of a model).
fn check_when(def: &BlockDef, w: &When, state: bool, diags: &mut Vec<Diagnostic>) {
    if w.props.is_empty() {
        let said = if state {
            "this state names no property, so it would apply to every value: give the type itself what every value takes"
        } else {
            "this part's `when` names no property: a part drawn on every value needs no `when`"
        };
        diags.push(
            Diagnostic::error("P0625", w.range, said)
                .help("name a property and a value: `when: (props: {\"stage\": \"4\"})`")
                .in_file(&def.file),
        );
        return;
    }
    for p in &w.props {
        let Some((_, prop)) = def.prop(&p.name) else {
            let names: Vec<String> = def
                .properties
                .iter()
                .map(|q| format!("`{}`", q.name))
                .collect();
            let has = if names.is_empty() {
                "it declares none".to_string()
            } else {
                format!("its properties are {}", names.join(", "))
            };
            let mut d = Diagnostic::error(
                "P0625",
                p.name_range,
                format!("`{}` is not a property of `{}`: {has}", p.name, def.key),
            )
            .in_file(&def.file);
            if let Some(c) =
                patina_sema::items::closest(&p.name, def.properties.iter().map(|q| q.name.as_str()))
            {
                d = d.help(format!("did you mean `{c}`?")).fix(
                    format!("Use `{c}`"),
                    p.name_range,
                    c.to_string(),
                );
            }
            diags.push(d);
            continue;
        };
        match &p.value {
            // `"stage": 4`: the engine reads each value as a string.
            None => diags.push(
                Diagnostic::error(
                    "P0625",
                    p.value_range,
                    format!(
                        "a `when` writes each value as a string: `\"{}\"`, not `{}`",
                        p.written, p.written
                    ),
                )
                .fix(
                    "Write it as a string",
                    p.value_range,
                    format!("\"{}\"", p.written),
                )
                .in_file(&def.file),
            ),
            Some(v) if !takes(&prop.kind, v) => diags.push(
                Diagnostic::error(
                    "P0625",
                    p.value_range,
                    format!(
                        "`{v}` is not a value of `{}`, which is {}",
                        p.name,
                        prop.kind.values()
                    ),
                )
                .in_file(&def.file),
            ),
            Some(_) => {}
        }
    }
}

/// Whether a property of kind `kind` takes the value `v`, as a `when` writes it.
fn takes(kind: &PropKind, v: &str) -> bool {
    match kind {
        PropKind::Bool => v == "true" || v == "false",
        PropKind::Int { min, max } => v.parse::<i64>().is_ok_and(|n| (*min..=*max).contains(&n)),
        PropKind::Enum(cases) => cases.iter().any(|c| c == v),
    }
}

/// Whether a definition's value (RON text) can be a setting of type `ty`: a whole
/// number for an `int`, a number for any quantity, `true` or `false`, a string for
/// text or a key. Anything this cannot tell is left to the engine.
fn fits(value: &str, ty: patina_sema::ty::Ty) -> bool {
    use patina_sema::ty::Ty;
    let v = value.trim();
    let number = v.trim_start_matches('-').replace('_', "");
    let is_int = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
    let is_number = is_int || number.parse::<f64>().is_ok();
    let is_string = v.starts_with('"');
    match ty {
        Ty::Int => is_int,
        Ty::Float
        | Ty::Time
        | Ty::Angle
        | Ty::Distance
        | Ty::Speed
        | Ty::Acceleration
        | Ty::Spin
        | Ty::Rate => is_number,
        Ty::Bool => v == "true" || v == "false",
        Ty::Str | Ty::Text => is_string,
        // A handle or a time of day as any other value is.
        Ty::Host(h) if h.repr.name().is_none() => is_string || !is_number,
        _ => true,
    }
}

/// Whether a var of type `ty` of a component a block needs is kept in the engine's
/// item cells on the block (`manifold-item:cells`), not in its record [B3]: coins,
/// each in its own cell, and a map of items or coins (int keys), each entry's value
/// in a cell of its own while the record keeps the map's rows (what each shows).
pub fn held_in_cells(ty: patina_sema::ty::Ty) -> bool {
    use patina_sema::ty::Ty;
    match ty {
        Ty::Conserved(_) => true,
        Ty::Map(kv) => kv.1.is_unique(),
        _ => false,
    }
}

/// The engine's block component schema kind (`data/block_components/*.ron`) of a var
/// of type `ty`, as the mod's codec writes it: a whole number and the like a zigzag
/// varint (`I64`), a float eight bytes (`F64`), a bool a byte, text a length and its
/// bytes (`String`), a plain enum its case (`U32`), an entity the engine's reference
/// (`EntityRef`), a list of these. `None` for a type the engine's block schema has
/// no kind for (an optional, a struct, a map, an asset, a place) [B3; blocks-1b].
pub fn block_schema_kind(ty: patina_sema::ty::Ty) -> Option<String> {
    use patina_sema::ty::Ty;
    Some(match ty {
        Ty::Int | Ty::Moment => "I64".into(),
        t if t.is_clock() => "I64".into(),
        Ty::Float
        | Ty::Angle
        | Ty::Time
        | Ty::Distance
        | Ty::Speed
        | Ty::Acceleration
        | Ty::Spin
        | Ty::Rate => "F64".into(),
        Ty::Bool => "Bool".into(),
        Ty::Str => "String".into(),
        // Text is its message's bytes, a key and its arguments [C11; screens-text-1].
        Ty::Text => "List(U8)".into(),
        Ty::Enum(_) => "U32".into(),
        t if t.is_carrier() => "EntityRef".into(),
        Ty::List(item) => format!("List({})", block_schema_kind(*item)?),
        _ => return None,
    })
}

/// What is wrong with block `block` needing `held`, a component of its own mod kept
/// on the block's cell [B3; blocks-1b], each at the need (P0456). The component
/// runs only when the block calls it, on its cell's record: it hears nothing, has
/// no settings (a block's are its type's), raises no event and does not wait; each
/// var is of a kind the engine's block schema holds, all of one audience. A block
/// that needs one offers no trait and does not wait: its cell's records are read
/// when one of its runs starts.
pub fn needed_by_block(
    block: &UnitSig,
    need: &patina_sema::items::NeedSig,
    held: &UnitSig,
) -> Vec<Diagnostic> {
    let at = need.component_range;
    let name = &held.name;
    let mut why: Vec<String> = Vec::new();
    if held.local_side.is_some() {
        why.push(format!(
            "`{name}` is client code, which runs on players' machines"
        ));
    }
    if let Some(h) = held.handlers.first() {
        why.push(format!(
            "`{name}` hears `on {}`: a component kept on a block's cell runs only when the block calls it",
            h.event
        ));
    }
    if let Some(s) = held.settings.first() {
        why.push(format!(
            "`{name}` has a setting (`{}`): a block's settings are its type's, `let` in the block",
            s.name
        ));
    }
    if let Some(e) = held.events.first() {
        why.push(format!(
            "`{name}` raises `{}`: a block's events are its own",
            e.name
        ));
    }
    if let Some(f) = held.fns.iter().find(|f| f.waits) {
        why.push(format!(
            "`{name}.{}` waits: a component kept on a block's cell does not, in this compiler",
            f.name
        ));
    }
    if let Some(v) = held
        .vars
        .iter()
        .find(|v| block_schema_kind(v.ty).is_none() && !held_in_cells(v.ty))
    {
        why.push(format!(
            "`{name}.{}` is of a type a block's cell can't hold yet: a number, a bool, text, a plain enum, an entity, a list of them, coins, or a map of items or coins",
            v.name
        ));
    }
    // Coins are kept in the engine's cells on the block, which are not sent: a
    // `sync var` of them would show players nothing [B3].
    if let Some(v) = held.vars.iter().find(|v| {
        matches!(v.ty, patina_sema::ty::Ty::Conserved(_))
            && v.audience != patina_sema::items::Audience::Authority
    }) {
        why.push(format!(
            "`{name}.{}` keeps coins on a block's cell, which players' machines are not sent: write `var`",
            v.name
        ));
    }
    // An amount isn't in the cell's record (it is in the engine's cells), so it has
    // no audience of the record's.
    let mut audiences = held
        .vars
        .iter()
        .filter(|v| !matches!(v.ty, patina_sema::ty::Ty::Conserved(_)))
        .map(|v| v.audience);
    // A cell has no owner's machine and no group: its record is the server's, every
    // player's with its chunk, or its viewers' [C4].
    if let Some(first) = audiences.next()
        && (matches!(
            first,
            patina_sema::items::Audience::Owner | patina_sema::items::Audience::Group(_)
        ) || audiences.any(|a| a != first))
    {
        why.push(format!(
            "`{name}`'s vars are all `sync var`, all `sync(viewers) var` or all `var` on a block's cell: one record has one audience"
        ));
    }
    if !block.offers.is_empty() {
        why.push(format!(
            "`{}` offers a trait: a block that needs a component does not, in this compiler",
            block.name
        ));
    }
    if let Some(f) = block.fns.iter().find(|f| f.waits) {
        why.push(format!(
            "`{}.{}` waits: a block that needs a component does not, in this compiler",
            block.name, f.name
        ));
    }
    // One record a cell for each component: needed once by a block.
    if block
        .needs
        .iter()
        .filter(|n| n.component == need.component)
        .count()
        > 1
    {
        why.push(format!("`{}` needs `{name}` twice", block.name));
    }
    why.into_iter()
        .map(|w| {
            Diagnostic::error("P0456", at, w).help(
                "a block's `needs` keeps a component's vars on its cell, which the block changes through the component's functions",
            )
        })
        .collect()
}

/// What an editor says of a property of a block read as a type (`soil.moisture`):
/// its type and range from the kind's definition, the mod's own or a dependency's [B6; blocks-1].
pub fn prop_of_sig(
    assets: &patina_sema::items::Assets,
    key: &str,
    name: &str,
    ty: patina_sema::ty::Ty,
    cx: &dyn patina_sema::ty::Names,
) -> (Option<String>, Option<String>) {
    let sig = format!("let @{key}.{name}: {}", ty.name(cx));
    let Some(def) = assets.block_def(key) else {
        return (Some(sig), None);
    };
    let range = match def
        .properties
        .iter()
        .find(|p| p.name == name)
        .map(|p| &p.kind)
    {
        Some(PropKind::Int { min, max }) => format!(", from {min} to {max}"),
        _ => String::new(),
    };
    (
        Some(sig),
        Some(format!(
            "A property of `@{key}`{range}, as its definition gives it ({}). It reads as the cell held it when `world.block_at(p, as:)` read it: a read value, not the block.",
            def.file_name()
        )),
    )
}

/// What `block.<name>` is, property `i` of the run's block's definition `def`: its
/// type, its values, and each state and part of its model that switches on it, as
/// the definition gives them [B2; blocks E6]:
///
/// ```text
/// A property of `game:glowcap`, from 0 to 2 (glowcap.block.ron).
///
/// Per state:
/// - `stage 0`: its own model
/// - `stage 2`: light 10 `#40C0FF`, loot `game:glowcap`
///
/// 1 part of its model is drawn only on some of its values.
/// ```
pub fn prop_sig(
    def: &BlockDef,
    i: usize,
    ty: patina_sema::ty::Ty,
    cx: &dyn patina_sema::ty::Names,
) -> (Option<String>, Option<String>) {
    let Some(p) = def.properties.get(i) else {
        return (None, None);
    };
    let sig = format!("block.{}: {}", p.name, ty.name(cx));
    let values = match &p.kind {
        PropKind::Int { min, max } => format!(", from {min} to {max}"),
        PropKind::Bool => String::new(),
        PropKind::Enum(cases) => format!(", one of {}", cases.join(", ")),
    };
    let mut doc = format!("A property of `{}`{values} ({}).", def.key, def.file_name());
    let states: Vec<String> = def
        .states
        .iter()
        .filter(|s| s.when.names(&p.name))
        .map(|s| format!("- `{}`: {}", s.when.words(), s.changes()))
        .collect();
    if !states.is_empty() {
        doc.push_str("\n\nPer state:\n");
        doc.push_str(&states.join("\n"));
    }
    let parts = def.parts.iter().filter(|w| w.names(&p.name)).count();
    if parts > 0 {
        let (n, are) = match parts {
            1 => ("1 part".to_string(), "is"),
            n => (format!("{n} parts"), "are"),
        };
        doc.push_str(&format!(
            "\n\n{n} of its model {are} drawn only on some of its values."
        ));
    }
    (Some(sig), Some(doc))
}
