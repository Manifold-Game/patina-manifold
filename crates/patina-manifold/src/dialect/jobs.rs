//! Manifold's world edits, waited as host jobs [B6; world-fill; TIER-2 A6].
//!
//! `wait world.fill(area, with: @kind)`, `wait world.replace(@a, with: @b, in: area)`
//! and `wait edit.revert()` change the world over ticks: each is a job the code
//! waits for (the profile's lowering says `job`), which gives how many cells
//! changed, or with `undo: true` the `Edit` to revert, or fails with `FillError`.
//! The core asks the dialect about the wait ([`wait_for`],
//! `Dialect::wait_for`), and about the call wherever it stands, since the profile
//! lists the edits as host forms ([`edit_form`]): standing anywhere but in its
//! wait it is P0824.

use patina_sema::Diagnostic;
use patina_sema::dialect::{BodyApi, HostFormCall, WaitFor};
use patina_sema::thir::{Expr, ExprKind, Wait, WaitKind};
use patina_sema::ty::Ty;
use patina_syntax::TextRange;
use patina_syntax::ast::{self, ExprKind as AK};

use super::body::state;

/// `world.fill(area, with:)`'s target: only waited [B6; world-fill].
pub const WORLD_FILL: &str = "guest:world.fill";
/// `world.replace(@a, with: @b, in: area)` and `edit.revert()`: edits waited as a
/// fill is [TIER-2 A6].
pub const WORLD_REPLACE: &str = "guest:world.replace";
pub const EDIT_REVERT: &str = "guest:edit.revert";

/// Whether `target` is an edit of the world a script waits for: a fill, a replace or
/// a revert [B6; world-fill; TIER-2 A6].
pub fn is_world_edit(target: &str) -> bool {
    matches!(target, WORLD_FILL | WORLD_REPLACE | EDIT_REVERT)
}

/// `wait world.fill(area, with: @kind)` [B6; world-fill]: the call checked where
/// it may stand, handled when the wait is. Its failure must be handled (P0703).
/// `None` for a wait of anything but a call of a member named as an edit is.
pub fn wait_for(api: &mut BodyApi<'_>, w: WaitFor<'_>) -> Option<Expr> {
    let e = w.what;
    let AK::Call {
        callee: Some(callee),
        ..
    } = e.kind()
    else {
        return None;
    };
    if !matches!(callee.kind(), AK::Field { name: Some(n), .. }
        if matches!(n.text.as_str(), "fill" | "replace" | "revert"))
    {
        return None;
    }
    Some(edit_wait(api, e, w))
}

/// [`wait_for`]'s wait of an edit, checked.
fn edit_wait(api: &mut BodyApi<'_>, e: ast::Expr<'_>, w: WaitFor<'_>) -> Expr {
    let range = w.range;
    state(api).fill_at = Some(e.range());
    let call = api.expr_handled(e);
    state(api).fill_at = None;
    let target = match &call.kind {
        ExprKind::HostCall { binding, .. } => api
            .prelude()
            .binding(*binding)
            .and_then(|m| m.target.clone()),
        _ => None,
    };
    let fills = target.as_deref().is_some_and(is_world_edit);
    if !fills {
        // Some other `fill`: a time is wanted, as for any `wait`.
        if !call.ty.is_error() {
            let what = call.ty.a_named(&api.names());
            api.report(diag(|| {
                Diagnostic::error(
                    "P0808",
                    call.range,
                    format!("`wait` takes a time, but this is {what}"),
                )
                .help("wait for a time (`wait 7s`), a condition (`wait until done`) or the first of several (`wait first { … }`)")
            }));
        }
        return error_expr(range);
    }
    // `undo: true`: the edit, to revert; written at the call [TIER-2 A6].
    let ty = if undoes(api, &call) {
        api.prelude().host_ty("Edit").unwrap_or(Ty::Int)
    } else {
        Ty::Int
    };
    let name = match target.as_deref() {
        Some(WORLD_REPLACE) => "world.replace",
        Some(EDIT_REVERT) => "revert",
        _ => "world.fill",
    };
    let out = Expr {
        kind: ExprKind::Wait(Box::new(Wait {
            kind: WaitKind::Job(Box::new(call)),
            site: api.wait_site(w.wait),
        })),
        ty,
        range,
    };
    if !w.handled {
        api.unhandled(&out, name);
    }
    out
}

/// A world edit's call, wherever it stands: in its wait, a host call as any other;
/// anywhere else P0824, its arguments checked alone. `world.fill(…)` takes ticks:
/// only waited [B6; world-fill].
pub fn edit_form(api: &mut BodyApi<'_>, call: HostFormCall<'_>) -> Expr {
    let range = call.form.range;
    if state(api).fill_at.take() != Some(range) {
        return fill_not_waited(api, &call.member.name, call.args, range);
    }
    let Some(f) = api.host_fn(call.member, call.args) else {
        return error_expr(range);
    };
    let (name, params, defaults) = (f.member().name.clone(), f.params(), f.defaults());
    let (params, defaults) = (params.to_vec(), defaults.to_vec());
    let checked = api.args(&name, &params, &defaults, call.args, range);
    api.host_call(call.receiver, call.form, f, checked)
}

/// `world.fill(…)` called without `wait` (P0824), its arguments checked alone.
fn fill_not_waited(
    api: &mut BodyApi<'_>,
    name: &str,
    args: &[ast::Arg<'_>],
    range: TextRange,
) -> Expr {
    let name = name.to_string();
    api.report(diag(|| {
        Diagnostic::error(
            "P0824",
            range,
            format!("`{name}` edits the world over ticks: it is waited for, and gives how many cells changed"),
        )
        .help(format!("write `wait {name}(…) ?? 0`, as `wait world.fill(area, with: @base:stone) ?? 0`"))
    }));
    api.args_alone(args);
    error_expr(range)
}

/// Whether a fill's or a replace's `undo:` is `true`, written so at the call: it
/// says what the wait gives, so a value worked out at run time is P0889 [TIER-2
/// A6]. The last argument, as the prelude has it.
fn undoes(api: &mut BodyApi<'_>, call: &Expr) -> bool {
    let ExprKind::HostCall { binding, args, .. } = &call.kind else {
        return false;
    };
    let undo_last = api
        .prelude()
        .binding(*binding)
        .is_some_and(|m| m.target.as_deref() != Some(EDIT_REVERT));
    let Some(undo) = args.last().filter(|_| undo_last) else {
        return false;
    };
    match undo.kind {
        ExprKind::Bool(b) => b,
        _ if undo.ty.is_error() => false,
        _ => {
            let at = undo.range;
            api.report(diag(|| {
                Diagnostic::error(
                    "P0889",
                    at,
                    "`undo:` says what the edit gives, so it is written `true` or `false` at the call",
                )
                .help("write `undo: true` to get the `Edit` back, to revert it")
            }));
            false
        }
    }
}

/// An expression of no type, for a mistake already reported.
fn error_expr(range: TextRange) -> Expr {
    Expr {
        kind: ExprKind::Error,
        ty: Ty::Error,
        range,
    }
}

/// A diagnostic, built where it is reported: the messages keep the checker's shape
/// (`report(diag(|| …))`) they were written in.
fn diag(build: impl FnOnce() -> Diagnostic) -> Diagnostic {
    build()
}
