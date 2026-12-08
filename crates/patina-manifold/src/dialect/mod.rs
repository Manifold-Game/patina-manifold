//! Manifold's checker rules: the [`Dialect`] the Manifold host gives the compiler.
//!
//! The core checks what every host's mods share: types, flow, effects, waiting.
//! What only Manifold's mods have is checked here, through the dialect's hooks:
//!
//! - as each declaration of its kinds is read ([`Dialect::item`]): what a block, an
//!   item, a brush, a gizmo and client code may declare and hear, and the data a
//!   block and an item keep [B1, B2, items-1, E1 to E6, P6];
//! - over the whole mod's signatures ([`Dialect::mod_signatures`]): editor code's
//!   gizmos and brushes [E1 to E5], and brain files against the components both
//!   ways [H2];
//! - at the calls of its host forms ([`Dialect::resolve`], [`forms`]): a request
//!   sent [A7], a loot roll [B7], an analytics event [TIER-2 A4], a spawn's first
//!   values [TIER-2 D6], a screen opened [C5] and a world edit, only waited [B6];
//! - at a wait ([`Dialect::wait_for`], [`jobs`]): a world edit waited for [B6];
//! - at the end of each typed body ([`Dialect::finish_body`]): a block's properties
//!   kept in range [B2];
//! - the bodies the compiler makes ([`Dialect::made_bodies`]): a getter for what a
//!   brain names as a target [H2], and the world check a block timer opens with
//!   [B4];
//! - over every body of the mod ([`Dialect::mod_bodies`]): predicted code [P2, P3],
//!   client code [P6], editor code [E1 to E5], a request's values [A7], brain hooks
//!   [H3, H4], the scripts data files name [Q1], and after the other files, the
//!   platform permissions the code needs [FL C09] and a dependency's amount minted
//!   without its owner's grant [E7].

pub mod block_props;
pub mod blocks;
pub mod body;
pub mod brain_getters;
pub mod brain_names;
pub mod brains;
pub mod calls;
pub mod client;
pub mod codes;
pub mod declarations;
pub mod editor;
pub mod editor_members;
pub mod forms;
pub mod found;
pub mod held;
pub mod hooks;
pub mod jobs;
pub mod marks;
pub mod memories;
pub mod mint_grants;
pub mod names;
pub mod nodes;
pub mod permissions;
pub mod predict;
pub mod ranges;
pub mod realm;
pub mod screen_values;
pub mod scripts;
pub mod timers;

use crate::block_rules::BlockAssets;
use crate::kinds::ManifoldKinds;
use patina_sema::dialect::{
    BodyApi, BodyHead, BodyStart, Dialect, DialectMemory, EffectAtom, HostCallStep, HostProfile,
    ItemApi, ItemStep, MadeIn, MarkedValue, MarksIn, ModBodies, ModOutputs, ModSigs, Offer,
    PlaceAnswer, Query, Summaries, ValueMark, Verdict, WaitFor,
};
use patina_sema::{BodyRef, Diagnostic, TypedBody};
use patina_syntax::TextRange;

use brain_names::BrainNames;

/// Manifold's checker rules (module docs).
#[derive(Clone, Copy, Debug, Default)]
pub struct ManifoldDialect;

/// The Manifold host's profile: its name and the codes its rules raise.
static PROFILE: HostProfile = HostProfile {
    name: "manifold",
    codes: codes::CODES,
    borrows: codes::BORROWED,
};

impl Dialect for ManifoldDialect {
    fn profile(&self) -> &HostProfile {
        &PROFILE
    }

    /// What the last build's brain files named ([`BrainNames`]).
    fn new_memory(&self) -> DialectMemory {
        Box::new(BrainNames::default())
    }

    /// Each kind's declarations as the core reads them ([`declarations`]): blocks [B1, B2],
    /// items [items-1], editor code [E1 to E6] and client code [P6].
    #[inline(never)]
    fn item(&self, cx: &mut ItemApi<'_, '_>, step: ItemStep<'_, '_>) -> bool {
        declarations::item(cx, step)
    }

    #[inline(never)]
    fn mod_signatures(&self, m: &mut ModSigs<'_>, out: &mut Vec<Diagnostic>) {
        // Editor code [E1 to E5]: each gizmo reads its component's settings and vars,
        // and each brush has the shape a stroke runs.
        for (file, d) in editor::gizmo_targets(m.units_mut()) {
            out.push(d.in_file(&file));
        }
        for (file, d) in editor::check_brushes(m.prelude(), m.units()) {
            out.push(d.in_file(&file));
        }
        // The mod's brain files against its components, both ways: each
        // `Script("…")` names something of the shape its place needs, and each
        // component learns its brains and hooks [H2].
        let (prelude, assets, deps) = (m.prelude(), m.assets(), m.deps());
        for (file, d) in brains::check_mod(prelude, assets, m.units_mut(), deps) {
            out.push(d.in_file(&file));
        }
        // A member the last build's brain files named, taken away since (in
        // `patina watch` and the studio, which hold the last build): the script's
        // error too, at its component [H2, open question 10].
        let mut names = std::mem::take(m.memory::<BrainNames>());
        out.extend(names.gone(assets, m.units()));
        *m.memory::<BrainNames>() = names;
    }

    /// Manifold's host forms ([`forms`]): `requests.send`, `Loot.roll`,
    /// `analytics.emit`, `world.spawn`, `open_screen` and the world edits; its names
    /// beyond its kinds' receivers ([`names`]): `team`, and what is no entity; and
    /// its word `realm` ([`realm`]): `realm.report(player, …)`.
    #[inline(never)]
    fn resolve(&self, cx: &mut BodyApi<'_>, q: Query<'_>) -> Option<patina_sema::thir::Expr> {
        match q {
            Query::HostForm(call) => forms::check(cx, call),
            Query::Name(t, range) => {
                names::name(cx, t, range).or_else(|| calls::edit_in_cell(cx, t, range))
            }
            Query::Missing {
                receiver,
                name,
                called,
            } => body::player_only(cx, receiver, name, called),
            Query::Member {
                receiver,
                name,
                call,
                range,
            } => found::member(cx, receiver, name, call, range)
                .or_else(|| held::member(cx, receiver, name, call.is_some(), range))
                .or_else(|| block_props::member(cx, receiver, name, call, range)),
            Query::WordCall {
                word,
                at,
                name,
                args,
                range,
                how,
            } => realm::word_call(cx, word, at, name, args, range, how).or_else(|| {
                calls::cell_edit_set(cx, word, name, args, range);
                None
            }),
        }
    }

    /// Manifold's places: `block.stage = 1` [B2], and client code's refusal to
    /// change game state [P6] ([`block_props::place`]).
    #[inline(never)]
    fn place(
        &self,
        cx: &mut BodyApi<'_>,
        base: patina_syntax::ast::Expr<'_>,
        field: &patina_syntax::SyntaxToken,
        range: TextRange,
    ) -> PlaceAnswer {
        let broken = body::state(cx).broken;
        block_props::place(cx, base, field, range, broken)
    }

    /// A creature's memory, typed by its kind ([`memories::call_member`]) [H6]; and
    /// `world.block_at(p, as: @kind)`: the cell read as that block type, typed by
    /// its definition ([`block_props::call_member`]) [B6; blocks-1].
    #[inline(never)]
    fn call_member(
        &self,
        cx: &mut BodyApi<'_>,
        member: Box<patina_sema::prelude::HostMember>,
        args: &[patina_syntax::ast::Arg<'_>],
    ) -> Option<Box<patina_sema::prelude::HostMember>> {
        let member = memories::call_member(cx, member, args)?;
        block_props::call_member(cx, member, args)
    }

    /// Manifold's checks of a host call ([`calls::host_call`]): `block.near`'s
    /// reach, input actions, and editor code's calls [E4, E5].
    #[inline(never)]
    fn host_call(&self, cx: &mut BodyApi<'_>, step: HostCallStep<'_>) -> Verdict {
        calls::host_call(cx, step)
    }

    /// A world edit waited for: `wait world.fill(area, with: @kind)` [B6;
    /// world-fill] ([`jobs::wait_for`]).
    #[inline(never)]
    fn wait_for(&self, cx: &mut BodyApi<'_>, wait: WaitFor<'_>) -> Option<patina_sema::thir::Expr> {
        jobs::wait_for(cx, wait)
    }

    /// "the roll": the stacks `Loot.roll(table)` gives, which a loop hands on in
    /// its turns [B7; blocks-1b].
    fn list_named(
        &self,
        prelude: &patina_sema::prelude::HostPrelude,
        e: &patina_sema::thir::Expr,
    ) -> Option<&'static str> {
        let rolled = matches!(&e.kind, patina_sema::thir::ExprKind::HostCall { binding, .. }
            if prelude.binding(*binding).and_then(|m| m.target.as_deref()) == Some(forms::LOOT_ROLL));
        rolled.then_some("the roll")
    }

    /// What an editor's completion offers in editor code: a brush's and a gizmo's
    /// members only in their own kind of code, what each sandbox has, and no var
    /// or asset setting in a gizmo [E1 to E5] ([`editor_members::offers`]).
    fn offers(&self, code: Option<&patina_sema::UnitSig>, offer: Offer<'_>) -> bool {
        editor_members::offers(code, offer)
    }

    /// Every `Script("…")` of the mod's brains and state trees that names a member
    /// (not an event's, whose name is the event's) [H2]: a rename follows into them
    /// ([`crate::brains::data_refs`]).
    fn data_refs(&self, assets: &patina_sema::items::Assets) -> Vec<patina_sema::dialect::DataRef> {
        crate::brains::data_refs(assets)
    }

    /// A request's values from a player's screen, until compared with something
    /// [A7] ([`screen_values::marks`]): what P0519 asks of them, shown in the editor.
    fn value_marks(&self, m: &MarksIn<'_>) -> Vec<MarkedValue> {
        let ins: Vec<screen_values::BodyIn<'_>> = m
            .bodies
            .iter()
            .map(|b| screen_values::BodyIn {
                component: b.unit,
                which: match b.which {
                    BodyRef::Handler(h) => screen_values::Which::Handler(h),
                    BodyRef::Fn(f) => screen_values::Which::Fn(f),
                    _ => screen_values::Which::Other,
                },
                body: b.body,
                file: b.file,
            })
            .collect();
        screen_values::marks(m.units, m.prelude, &ins)
            .into_iter()
            .map(|(file, range)| MarkedValue {
                file,
                range,
                mark: ValueMark::Unchecked,
            })
            .collect()
    }

    /// What a block needs: kept on its cell, or the container its cell hosts
    /// ([`crate::block_rules::block_need`]).
    fn handle_need(
        &self,
        prelude: &patina_sema::HostPrelude,
        unit: &patina_sema::UnitSig,
        need: &patina_sema::items::NeedSig,
        held: Option<&patina_sema::UnitSig>,
    ) -> Option<Vec<patina_sema::Diagnostic>> {
        crate::block_rules::block_need(prelude, unit, need, held)
    }

    /// A `pub block`'s type key: its definition's, the one whose name is the block's
    /// (as `block_sig` finds it); none where no definition or two have the name [X5].
    fn handle_key(&self, assets: &patina_sema::items::Assets, name: &str) -> Option<String> {
        let local = patina_sema::items::snake(name);
        let mut found = assets.blocks().filter(|d| d.local_name() == local);
        match (found.next(), found.next()) {
            (Some(d), None) => Some(d.key.clone()),
            _ => None,
        }
    }

    /// What an editor says of Manifold's nodes: a block's properties.
    #[inline(never)]
    fn describe(
        &self,
        node: &patina_sema::thir::HostExpr,
        ty: patina_sema::ty::Ty,
        unit: &patina_sema::items::UnitSig,
        assets: &patina_sema::items::Assets,
        names: &dyn patina_sema::ty::Names,
    ) -> (Option<String>, Option<String>) {
        block_props::describe(node, ty, unit, assets, names).unwrap_or((None, None))
    }

    /// What Manifold keeps of a body ([`body::BodyState`]), and whether its code
    /// may wait.
    #[inline(never)]
    fn enter_body(&self, head: &BodyHead<'_>) -> BodyStart {
        body::enter(head)
    }

    /// Manifold's rules where an effect is written ([`body::effect`]): waits in
    /// predicted, item, `on catch_up`, editor and block timer code, `server { }`,
    /// amounts assigned, a team's members changed and a brain task's ways out.
    #[inline(never)]
    fn effect(&self, cx: &mut BodyApi<'_>, atom: &EffectAtom<'_>, at: TextRange) -> Verdict {
        body::effect(cx, atom, at)
    }

    /// A timer's run, the members only players have, and a block's properties kept
    /// in range ([`body::finish`]).
    #[inline(never)]
    fn finish_body(&self, cx: &mut BodyApi<'_>, stmts: &mut Vec<patina_sema::thir::Stmt>) {
        body::finish(cx, stmts);
    }

    #[inline(never)]
    fn made_bodies(&self, m: &MadeIn<'_>) -> Vec<(usize, BodyRef, TypedBody)> {
        // What the compiler makes for a target a brain names that is a setting or a
        // `var` [H2]: a body of its component, lowered with the others.
        let mut made: Vec<(usize, BodyRef, TypedBody)> =
            brain_getters::target_getters(m.prelude, m.units)
                .into_iter()
                .enumerate()
                .map(|(k, (ci, body))| (ci, BodyRef::Getter(k), body))
                .collect();
        // A block timer whose code opens with a check that reads only the world: the
        // check, a function of its own, which the block system asks once for the
        // type's blocks due in one world in one tick (the engine note of B4).
        for (ci, which, body) in m.bodies {
            let BodyRef::Fn(fi) = which else {
                continue;
            };
            let c = &m.units[*ci];
            let Some(hi) = c.fns.get(*fi).and_then(|f| f.timer) else {
                continue;
            };
            if !c.is_block() {
                continue;
            }
            let Some(h) = c.handlers.get(hi) else {
                continue;
            };
            if let Some(check) = blocks::world_check_body(body, &h.qualified, m.prelude) {
                made.push((*ci, BodyRef::Check(hi), check));
            }
        }
        made
    }

    #[inline(never)]
    fn mod_bodies(&self, m: &ModBodies<'_>, sums: &Summaries<'_>, out: &mut ModOutputs) {
        let (diags, effects, predictable) = predicted(m);
        out.diagnostics.extend(diags);
        out.effects = effects;
        out.marks = predictable
            .into_iter()
            .map(|(k, p)| (k, p.marks()))
            .collect();
        out.diagnostics.extend(client_code(m));
        out.diagnostics.extend(editor_code(m));
        out.diagnostics.extend(screen_values(m));
        // A brain's hooks: a score, a condition and a target compute only; a task
        // neither waits until something is true nor starts a task [H3, H4].
        out.diagnostics
            .extend(hooks::check(m.units, sums.purity, m.texts));
        out.diagnostics.extend(scripts::check_scripts(
            m.scripts,
            m.units,
            m.prelude.script_takes(),
            &sums.purity.computes_only(),
        ));
        out.after_files.extend(permissions(m));
        // Minting a dependency's amount takes its owner's grant [E7; rung 13].
        out.after_files.extend(mint_grants::check(m));
    }
}

/// Predicted code [P2, P3]: its diagnostics, each predicted handler's effects, and
/// which functions predicted code in another mod may call.
fn predicted(m: &ModBodies<'_>) -> predict::Checked {
    let ins: Vec<predict::BodyIn<'_>> = m
        .bodies()
        .iter()
        .map(|b| predict::BodyIn {
            component: b.unit,
            which: match b.which {
                BodyRef::Handler(h) => predict::Which::Handler(h),
                BodyRef::Fn(f) => predict::Which::Fn(f),
                BodyRef::Upgrade
                | BodyRef::Getter(_)
                | BodyRef::Check(_)
                | BodyRef::Instance(..) => predict::Which::Other,
            },
            body: b.body,
            file: b.file,
        })
        .collect();
    predict::check(m.units, m.prelude, m.mod_id, &ins, m.texts)
}

/// Client code only changes how things look [P6; rung 14].
fn client_code(m: &ModBodies<'_>) -> Vec<Diagnostic> {
    let ins: Vec<client::BodyIn<'_>> = m
        .bodies()
        .iter()
        .map(|b| client::BodyIn {
            component: b.unit,
            func: match b.which {
                BodyRef::Fn(f) => Some(f),
                _ => None,
            },
            body: b.body,
            file: b.file,
        })
        .collect();
    client::check(m.units, m.prelude, &ins)
}

/// Editor code paints through its stroke and draws handles; nothing else reaches
/// it, and it reaches nothing else [E1 to E5; rung 16].
fn editor_code(m: &ModBodies<'_>) -> Vec<Diagnostic> {
    let ins: Vec<editor::BodyIn<'_>> = m
        .bodies()
        .iter()
        .map(|b| editor::BodyIn {
            component: b.unit,
            body: b.body,
            file: b.file,
            function: match b.which {
                BodyRef::Fn(fi) => m.units[b.unit].fns.get(fi).map(|f| f.name.as_str()),
                _ => None,
            },
        })
        .collect();
    editor::check(m.units, m.prelude, &ins)
}

/// A request's values came from a player's screen: kept unchecked is P0519 [A7].
fn screen_values(m: &ModBodies<'_>) -> Vec<Diagnostic> {
    let ins: Vec<screen_values::BodyIn<'_>> = m
        .bodies()
        .iter()
        .map(|b| screen_values::BodyIn {
            component: b.unit,
            which: match b.which {
                BodyRef::Handler(h) => screen_values::Which::Handler(h),
                BodyRef::Fn(f) => screen_values::Which::Fn(f),
                _ => screen_values::Which::Other,
            },
            body: b.body,
            file: b.file,
        })
        .collect();
    screen_values::check(m.units, m.prelude, &ins)
}

/// What the mod's calls need of the platform, against what its `mod.toml` asks for
/// in `uses` [FL C09]: in a build that read one (a mod folder's, the language
/// server's). With none there is nothing to hold the calls against.
fn permissions(m: &ModBodies<'_>) -> Vec<Diagnostic> {
    let Some(manifest) = m.manifest else {
        return Vec::new();
    };
    use permissions::Of;
    let ins: Vec<permissions::BodyIn<'_>> = m
        .bodies()
        .iter()
        .map(|b| permissions::BodyIn {
            body: b.body,
            file: b.file,
            component: b.unit,
            of: match b.which {
                BodyRef::Handler(hi) => Of::Handler(hi),
                BodyRef::Fn(fi) | BodyRef::Instance(fi, _) => Of::Fn(fi),
                _ => Of::Other,
            },
        })
        .collect();
    permissions::check(
        m.prelude,
        m.units,
        &ins,
        &permissions::Asked {
            uses: m.uses,
            held: crate::package::held_without_asking(manifest),
            manifest: Some(manifest),
            block_state: crate::blocks::BUILD_STATE,
        },
    )
}
