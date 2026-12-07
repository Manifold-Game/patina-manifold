//! Manifold's rules for one call of a host member, which the core asks before the
//! call's arguments are checked and once they are (`Dialect::host_call`), and for
//! `edit` in a brush's per-cell code.
//!
//! - Before the arguments: `block.near`'s `within` (P0476) [B6], a Local action
//!   read outside client code (P0514) and a button's value (P0515) [P1, D5], the
//!   quick fix a brush's world edit will carry (P0946), and a handle's `sets:`
//!   naming a var (P0948) [E5].
//! - With the arguments checked: in a brush, a change to the world (P0946) [E4];
//!   in a gizmo, a handle's drag whose `sets:` is no setting (P0948, P0952) [E5].
//! - A brush's `cell` and `mask` only work things out: `edit` there is P0947, with
//!   `return block` as the fix for `edit.set` of the cell's own place [E3, E4].

use patina_sema::Diagnostic;
use patina_sema::dialect::{BodyApi, HostCallStep, Verdict};
use patina_sema::kinds::KindClass;
use patina_sema::prelude::HostMember;
use patina_sema::thir::{Expr, ExprKind};
use patina_syntax::ast::{self, ExprKind as AK};
use patina_syntax::{SyntaxKind, SyntaxToken, TextRange};

use super::body::state;

/// The prelude's `edit` (the stroke) [E4].
const EDIT: &str = super::editor_members::EDIT;
/// A handle's drag [E5].
const DRAG: &str = super::editor_members::DRAG;

/// What Manifold says of a host call at `step`.
pub fn host_call(api: &mut BodyApi<'_>, step: HostCallStep<'_>) -> Verdict {
    match step {
        HostCallStep::Before { member, args } => {
            precheck(api, member, args);
            Verdict::Pass
        }
        HostCallStep::Checked {
            receiver,
            member,
            args,
            at,
        } => {
            // Editor code's calls [E4, E5]: s1, a brush's change to the world, and
            // s3, a handle's drag that names no setting.
            if api.unit().on_editor() && editor_call_refused(api, receiver, member, args, at) {
                Verdict::Refused
            } else {
                Verdict::Pass
            }
        }
    }
}

/// What is checked of a host call before its arguments are: `block.near`'s
/// `within` [B6], and a handle's `sets:` in a gizmo, said as s3 before the
/// argument's type is (P0948) [E5].
fn precheck(api: &mut BodyApi<'_>, member: &HostMember, args: &[ast::Arg<'_>]) {
    match member.target.as_deref() {
        Some("guest:block.near") => near_within(api, args),
        Some(t @ ("guest:input.held" | "guest:input.value")) => input_action(api, t, args),
        Some(t @ ("guest:world.set_block" | "guest:world.break_block"))
            if api.unit().is(KindClass::Tool) =>
        {
            let (callee, edits) = brush_edit_fix(t, args);
            state(api).brush_fix = Some((t.to_string(), callee, edits));
        }
        Some(DRAG) if api.unit().is(KindClass::AttachmentFor) => {
            let sets = args
                .iter()
                .find(|a| a.label().is_some_and(|l| l.text == "sets"))
                .and_then(|a| a.value());
            let Some(AK::Name(t)) = sets.map(|v| v.kind()) else {
                return;
            };
            let unit = api.unit();
            let Some((v, _)) = unit.var(&t.text) else {
                return;
            };
            let want = member
                .params
                .iter()
                .find(|p| p.name == "sets")
                .map(|p| p.ty);
            let fix = unit
                .settings
                .iter()
                .find(|s| Some(s.ty) == want)
                .map(|s| s.name.clone());
            let name = unit.vars[v].name.clone();
            let at = t.range;
            api.report(diag(|| {
                let d = Diagnostic::error(
                    "P0948",
                    at,
                    format!("Handles set settings (`let`), and `{name}` is state (`var`)."),
                )
                .help("State belongs to the running game. Handles change what a designer would type in the inspector.");
                match fix {
                    Some(f) => d.fix(format!("Set {f}"), at, f),
                    None => d,
                }
            }));
            api.set_quiet(Some(at));
            state(api).drag_refused = true;
        }
        _ => {}
    }
}

/// `block.near(@kind, within: n)`: `near` looks a fixed distance, from 1 to 16
/// blocks (P0476) [B6].
fn near_within(api: &mut BodyApi<'_>, args: &[ast::Arg<'_>]) {
    let given = args
        .iter()
        .find(|a| a.label().is_some_and(|l| l.text == "within"))
        .or_else(|| args.get(1).filter(|a| a.label().is_none()))
        .and_then(|a| a.value());
    let Some(v) = given else {
        return;
    };
    let said = match patina_sema::blocks::number(v, api.unit()) {
        Some(x) if x.fract() != 0.0 || (1.0..=16.0).contains(&x) => return,
        Some(x) => format!("`near` looks from 1 to 16 blocks away, and this is {x}"),
        None => {
            "`near` looks a fixed distance: a number from 1 to 16, or one of the block's settings"
                .to_string()
        }
    };
    let at = v.range();
    api.report(diag(|| {
        Diagnostic::error("P0476", at, said).help("as in `block.near(@base:water, within: 4)`")
    }));
}

/// `input.held(@a)` and `input.value(@a)` [P1, D5; client-team]: a Local action is
/// client code's alone (P0514), and a button has no value to read (P0515). An
/// action whose declaration says neither is let through.
fn input_action(api: &mut BodyApi<'_>, target: &str, args: &[ast::Arg<'_>]) {
    let Some((key, at)) = args
        .first()
        .and_then(|a| a.value())
        .and_then(|v| match v.kind() {
            AK::Literal(t) if t.kind == SyntaxKind::Asset => {
                Some((t.text.trim_start_matches('@').to_string(), t.range))
            }
            _ => None,
        })
    else {
        return;
    };
    let value = target == "guest:input.value";
    if api.unit().local_side.is_none() && api.assets().has(&key, "action_local") {
        let what = if value { "input.value" } else { "input.held" };
        let d = patina_sema::diag::common::local_action(api.prelude().words(), at, &key, what);
        api.report(d);
    }
    if value && api.assets().has(&key, "action_button") {
        api.report(diag(|| {
            Diagnostic::error(
                "P0515",
                at,
                format!("`@{key}` is a button: it has no value, only whether it is held"),
            )
            .help(format!("write `input.held(@{key})`; `value` reads an axis"))
        }));
    }
}

/// Editor code's host calls refused [E4, E5]: in a brush, s1 (a change to the
/// world, [`brush_world_change`]); in a gizmo, a handle's drag whose `sets:` is no
/// setting ([`drag_sets`]). True when refused (reported).
fn editor_call_refused(
    api: &mut BodyApi<'_>,
    receiver: &Expr,
    member: &HostMember,
    args: &[Expr],
    at: TextRange,
) -> bool {
    if api.unit().is(KindClass::Tool) {
        return brush_world_change(api, receiver, member, at);
    }
    api.set_quiet(None);
    if std::mem::take(&mut state(api).drag_refused) {
        return true;
    }
    member.target.as_deref() == Some(DRAG) && !drag_sets(api, member, args)
}

/// s1: a host member of the world that changes it, in a brush's code: refused,
/// since a brush changes the world through its stroke [E4]. True when refused
/// (reported).
fn brush_world_change(
    api: &mut BodyApi<'_>,
    receiver: &Expr,
    member: &HostMember,
    at: TextRange,
) -> bool {
    if member.reads || Some(member.receiver) != api.prelude().host_ty("World") {
        return false;
    }
    let block_edit = member
        .fails
        .is_some_and(|f| Some(f) == api.prelude().host_ty("EditError"));
    let whole = TextRange::new(receiver.range.start.min(at.start), at.end);
    let name = member.name.clone();
    // The stroke's own form of the call: its callee, then its arguments' labels.
    let (callee, mut edits) = match state(api).brush_fix.take() {
        Some((target, callee, edits)) if member.target.as_deref() == Some(target.as_str()) => {
            (callee, edits)
        }
        _ => ("edit.set", Vec::new()),
    };
    edits.insert(
        0,
        patina_sema::diag::Edit {
            range: whole,
            insert: callee.to_string(),
            file: None,
        },
    );
    api.report(diag(|| {
        if block_edit {
            Diagnostic::error("P0946", at, "In a brush, edits go to the stroke: `edit.`")
                .help("Then the whole stroke previews before you let go, commits as one change, and undoes in one step.")
                .fix_edits(format!("Use {callee}"), edits)
        } else {
            Diagnostic::error(
                "P0946",
                at,
                format!(
                    "a brush changes the world only through its stroke, and `{name}` would change the game"
                ),
            )
            .help("a brush paints with `edit.`: the stroke previews, commits as one change and undoes in one step")
        }
    }));
    true
}

/// `.drag(sets: open_angle, …)`: the setting of the gizmo's component the handle
/// sets, by its bare name. A handle sets what a designer would type in the
/// inspector, never state (s3) [E5]. False when it is refused (reported).
fn drag_sets(api: &mut BodyApi<'_>, member: &HostMember, args: &[Expr]) -> bool {
    let Some(i) = member.params.iter().position(|p| p.name == "sets") else {
        return true;
    };
    let Some(given) = args.get(i) else {
        return true;
    };
    let want = member.params[i].ty;
    let unit = api.unit();
    let fix = unit
        .settings
        .iter()
        .find(|s| s.ty == want)
        .map(|s| s.name.clone());
    let component = unit
        .for_type
        .as_ref()
        .map_or_else(|| unit.name.clone(), |g| g.0.clone());
    let at = given.range;
    match given.kind {
        ExprKind::Setting(_) => true,
        // A mistake in it is said already.
        ExprKind::Error => false,
        ExprKind::Var(v) => {
            let name = unit.vars[v].name.clone();
            api.report(diag(|| {
                let d = Diagnostic::error(
                    "P0948",
                    at,
                    format!("Handles set settings (`let`), and `{name}` is state (`var`)."),
                )
                .help("State belongs to the running game. Handles change what a designer would type in the inspector.");
                match fix {
                    Some(f) => d.fix(format!("Set {f}"), at, f),
                    None => d,
                }
            }));
            false
        }
        _ => {
            api.report(diag(|| {
                let d = Diagnostic::error(
                    "P0952",
                    at,
                    format!("`sets:` names a setting of `{component}`, which the handle sets"),
                );
                match fix {
                    Some(f) => d.fix(format!("Set {f}"), at, f),
                    None => d,
                }
            }));
            false
        }
    }
}

/// The quick fix of a brush's world edit (P0946), from the call as written: the
/// stroke's function that replaces it and the edits to its arguments.
/// `world.set_block(p, to: b)` is `edit.set(p, block: b)`; `world.break_block(p)` is
/// `edit.clear(p)`, which has no `drops:` (a stroke's clear leaves nothing behind).
fn brush_edit_fix(
    target: &str,
    args: &[ast::Arg<'_>],
) -> (&'static str, Vec<patina_sema::diag::Edit>) {
    let mut edits = Vec::new();
    if target == "guest:world.set_block" {
        for l in args
            .iter()
            .filter_map(|a| a.label())
            .filter(|l| l.text == "to")
        {
            edits.push(patina_sema::diag::Edit {
                range: l.range,
                insert: "block".to_string(),
                file: None,
            });
        }
        return ("edit.set", edits);
    }
    for (i, a) in args.iter().enumerate().skip(1) {
        let drops = match a.label() {
            Some(l) => l.text == "drops",
            None => i == 1,
        };
        if drops {
            edits.push(patina_sema::diag::Edit {
                range: TextRange::new(args[i - 1].range().end, a.range().end),
                insert: String::new(),
                file: None,
            });
        }
    }
    ("edit.clear", edits)
}

/// s2: `edit` in a brush's `cell` [E3, E4]: the name, read where the core asks of a
/// name it doesn't know (`Query::Name`). Said already, with its fix, when it is
/// `edit.set` of the cell's own position ([`cell_edit_set`]). `None` anywhere but
/// a brush's `cell` or `mask`.
pub fn edit_in_cell(api: &mut BodyApi<'_>, t: &SyntaxToken, range: TextRange) -> Option<Expr> {
    if !state(api).cell
        || api
            .prelude()
            .global(&t.text)
            .and_then(|g| g.target.as_deref())
            != Some(EDIT)
    {
        return None;
    }
    let at = t.range;
    if api.quiet() == Some(at) {
        api.set_quiet(None);
    } else {
        let mask = state(api).mask;
        api.report(diag(|| cell_edit(at, mask)));
    }
    Some(Expr {
        kind: ExprKind::Error,
        ty: patina_sema::ty::Ty::Error,
        range,
    })
}

/// s2 with its fix: `edit.set(at, block)` in `cell`, where `at` is the cell's own
/// position, is `return block` [E3]. Asked of every call on a bare word
/// (`Query::WordCall`); it says what it finds and leaves the call to the core.
pub fn cell_edit_set(
    api: &mut BodyApi<'_>,
    t: &SyntaxToken,
    name: &SyntaxToken,
    args: &[ast::Arg<'_>],
    range: TextRange,
) {
    if !state(api).cell {
        return;
    }
    let edits = api
        .prelude()
        .global(&t.text)
        .is_some_and(|g| g.target.as_deref() == Some(EDIT));
    if !edits || name.text != "set" || args.len() != 2 {
        return;
    }
    let labelled = |a: &ast::Arg<'_>, want: &str| a.label().is_none_or(|l| l.text == want);
    if !labelled(&args[0], "at") || !labelled(&args[1], "block") {
        return;
    }
    let own = match args[0].value().map(|v| v.kind()) {
        Some(AK::Name(a)) => Some(&a.text) == state(api).cell_at.as_ref(),
        _ => false,
    };
    let Some(block) = args[1].value() else {
        return;
    };
    if !own {
        return;
    }
    let at = t.range;
    let insert = format!("return {}", block.0.text());
    api.report(diag(|| {
        cell_edit(at, false).fix("Return the block", range, insert)
    }));
    api.set_quiet(Some(at));
}

/// s2's words: `edit` in a brush's `cell`, or its `mask` [E3, E4; brush-mask].
fn cell_edit(at: TextRange, mask: bool) -> Diagnostic {
    let message = if mask {
        "`mask` only works things out: return whether the brush paints here instead."
    } else {
        "`cell` only works things out: return the new block instead."
    };
    Diagnostic::error("P0947", at, message).help(
        "It runs on thousands of cells at once, in any order, so it can't change anything itself.",
    )
}

/// A diagnostic, built where it is reported: the messages keep the checker's shape
/// (`report(diag(|| …))`) they were written in.
fn diag(build: impl FnOnce() -> Diagnostic) -> Diagnostic {
    build()
}
