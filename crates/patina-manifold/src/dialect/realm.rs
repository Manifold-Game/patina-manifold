//! `realm.report(player, …)`: a call on the realm a player is in [K7; base-lib-4,
//! PROVISIONAL].
//!
//! `realm` is a word of Manifold's, not a value: a call on it is a function of the
//! realm component that declares it (the mod's, or a dependency's `pub fn`), made
//! on the carrier of the realm its first argument, a player, is in. The core asks
//! about every call on a bare word (`Query::WordCall`); this answers the ones on
//! `realm` that nothing of the code's own takes, and leaves the prelude's own
//! `realm` functions (`realm.open_world`) to the core.

use patina_sema::Diagnostic;
use patina_sema::dialect::{BodyApi, CallHow};
use patina_sema::thir::{Expr, ExprKind};
use patina_sema::ty::Ty;
use patina_syntax::ast::{self, ExprKind as AK};
use patina_syntax::{SyntaxToken, TextRange};

/// The word a script names its realm by: `realm.report(player, …)`, and a
/// handler's `on realm.happened`.
pub const REALM: &str = "realm";

/// `word.name(…)` when `word` is the realm's: the call, checked; `None` for any
/// other word, and for the prelude's own functions of `Realm`.
pub fn word_call(
    api: &mut BodyApi<'_>,
    word: &SyntaxToken,
    at: TextRange,
    n: &SyntaxToken,
    args: &[ast::Arg<'_>],
    range: TextRange,
    how: CallHow,
) -> Option<Expr> {
    if word.text != REALM || !bare_realm(api) || realm_member(api, &n.text) {
        return None;
    }
    Some(realm_call(api, at, n, args, range, how))
}

/// Whether `name` is a function of the prelude's `Realm` (`realm.open_world`),
/// called as any host function is, not a realm component's [O8;
/// experience-worlds].
fn realm_member(api: &BodyApi<'_>, name: &str) -> bool {
    let prelude = api.prelude();
    prelude
        .host_ty("Realm")
        .is_some_and(|r| prelude.member(r, name).is_some())
}

/// Whether `realm` is the realm's word here: no local, member or host value
/// takes the name.
fn bare_realm(api: &BodyApi<'_>) -> bool {
    let r = REALM;
    let unit = api.unit();
    let prelude = api.prelude();
    !api.is_local(r)
        && unit.var(r).is_none()
        && unit.setting(r).is_none()
        && unit.need(r).is_none()
        && prelude.global(r).is_none_or(|g| {
            // The prelude's own `realm` (`realm.open_world`) leaves the word its
            // other calls to the realm's components [O8; experience-worlds].
            Some(g.result) == prelude.host_ty("Realm")
        })
}

/// `realm.report(player, …)`: the function of the realm component that declares
/// it (the mod's, or a dependency's `pub fn`), on the carrier of the realm the
/// call's first argument, a player, is in [K7; base-lib-4, PROVISIONAL]. The
/// player is named by a name, so reading it for its realm and passing it read the
/// same player once each.
fn realm_call(
    api: &mut BodyApi<'_>,
    at: TextRange,
    n: &SyntaxToken,
    args: &[ast::Arg<'_>],
    range: TextRange,
    how: CallHow,
) -> Expr {
    let by: Vec<usize> = api
        .units()
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            c.is_attached()
                && c.func(&n.text)
                    .is_some_and(|(_, f)| f.public || c.foreign.is_none())
        })
        .map(|(i, _)| i)
        .collect();
    let ci = match by.as_slice() {
        [one] => *one,
        [] => {
            let name = n.text.clone();
            api.report(diag(|| {
                Diagnostic::error(
                    "P0208",
                    n.range,
                    format!("no realm component has a function `{name}`"),
                )
                .help(format!(
                    "`realm.{name}(player, …)` calls `{name}` of the realm component that declares it, the mod's or a dependency's `pub fn`"
                ))
            }));
            api.args_alone(args);
            return error_expr(range);
        }
        many => {
            let names: Vec<String> = many
                .iter()
                .map(|i| format!("`{}`", api.units()[*i].name))
                .collect();
            let name = n.text.clone();
            api.report(diag(|| {
                Diagnostic::error(
                    "P0208",
                    n.range,
                    format!("`realm.{name}` could be {}'s", names.join(" or ")),
                )
                .help("call it through the player's realm: `player.realm.Happenings.report(…)`")
            }));
            api.args_alone(args);
            return error_expr(range);
        }
    };
    let first = args
        .first()
        .filter(|a| a.label().is_none())
        .and_then(|a| a.value())
        .filter(|e| matches!(e.kind(), AK::Name(_)));
    let Some(first) = first else {
        let name = n.text.clone();
        api.report(diag(|| {
            Diagnostic::error(
                "P0228",
                n.range,
                format!(
                    "`realm.{name}` is given the player whose realm it is first, by a name: `realm.{name}(player, …)`"
                ),
            )
        }));
        api.args_alone(args);
        return error_expr(range);
    };
    let narrowed = api.prelude().narrowed();
    let player = api.expr(first, Some(narrowed));
    if player.ty.is_error() {
        api.args_alone(args);
        return error_expr(range);
    }
    if !player.ty.is_narrowed() {
        let what = player.ty.a_named(&api.names());
        let name = n.text.clone();
        api.report(diag(|| {
            Diagnostic::error(
                "P0228",
                player.range,
                format!(
                    "`realm.{name}` is given the player whose realm it is first, but this is {what}"
                ),
            )
        }));
        api.args_alone(args);
        return error_expr(range);
    }
    let Some(realm) = api.prelude().member(narrowed, REALM).cloned() else {
        api.report(diag(|| {
            Diagnostic::error(
                "P0905",
                at,
                "a player's realm can't be reached on this host",
            )
        }));
        api.args_alone(args);
        return error_expr(range);
    };
    let missing = api.missing(&realm, at);
    let carrier = Expr {
        kind: ExprKind::HostCall {
            binding: realm.id,
            receiver: Box::new(player),
            args: Vec::new(),
            missing,
        },
        ty: api.prelude().carrier(),
        range: at,
    };
    api.remote_call(carrier, ci, n, args, range, how)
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
