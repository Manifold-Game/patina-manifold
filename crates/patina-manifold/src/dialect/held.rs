//! `me.Wand` in client code: an item of the mod the local player holds, its synced
//! vars as their machine shows them [items-1, R12.3]. A host node ([`HELD_ITEM`])
//! the backend answers with the item's function ([`held_item_name`]), built by
//! [`crate::glue`]'s `held_item_fn`.

use patina_sema::Diagnostic;
use patina_sema::dialect::BodyApi;
use patina_sema::items::{Audience, UnitSig};
use patina_sema::kinds::KindClass;
use patina_sema::thir::{Expr, ExprKind, HostExpr, HostImm, HostNode, NodeLowering};
use patina_sema::ty::{StructTy, Ty};
use patina_syntax::{SyntaxToken, TextRange};

/// `me.Wand`: a call of the backend's function for the item ([`held_item_name`],
/// fixed value 0), answering the item's `T?` ([`held_view`]).
pub static HELD_ITEM: HostNode = HostNode {
    name: "held",
    shown: None,
    steady: false,
    lowering: NodeLowering::Call { carrier_at: None },
    reads: None,
};

/// The backend's function answering `me.<item>` for item component `c` (its `T?`,
/// flat) [items-1, R12.3].
pub fn held_item_name(c: usize) -> String {
    format!("patina.held.{c}")
}

/// What client code reads of item `c` the local player holds (`me.Wand`): its
/// synced vars, in their order, as a struct named after the item [items-1, R12.3].
pub fn held_view(c: &UnitSig) -> Ty {
    Ty::strukt(StructTy {
        name: c.name.clone(),
        fields: c
            .vars
            .iter()
            .filter(|v| v.audience != Audience::Authority)
            .map(|v| (v.name.clone(), v.ty))
            .collect(),
        unique: false,
        host: false,
    })
}

/// Whether `e` reads an item the local player holds.
pub fn is_held(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Host(h) if std::ptr::eq(h.node, &HELD_ITEM))
}

/// `receiver.n` when it is a held item: `me.Wand` (P0883 off `me` or outside
/// client code), or one of a held item's plain vars (P0884). `None` for the
/// core's.
pub fn member(
    api: &mut BodyApi<'_>,
    receiver: &Expr,
    n: &SyntaxToken,
    called: bool,
    range: TextRange,
) -> Option<Expr> {
    if called {
        return None;
    }
    if let Ty::Struct(s) = receiver.ty {
        return (s.field(&n.text).is_none() && plain_var(api, &s.name, n))
            .then(|| Expr::error(range));
    }
    // The core's member of a world (`world.Waves`) first: a narrowed value that
    // is a world's carrier names its components.
    if !receiver.ty.is_narrowed() || api.prelude().member(receiver.ty, "carrier").is_some() {
        return None;
    }
    let ci = api
        .units()
        .iter()
        .position(|c| c.is(KindClass::PerHandleWithState) && c.name == n.text)?;
    Some(held(api, receiver, ci, n, range))
}

/// P0884 when a struct named `item` is a held item's view (`me.Wand`) and `n` one
/// of that item's plain vars, which never leave the server: whether it was.
fn plain_var(api: &mut BodyApi<'_>, item: &str, n: &SyntaxToken) -> bool {
    let Some(unit) = api
        .units()
        .iter()
        .find(|c| c.is(KindClass::PerHandleWithState) && c.name == item)
    else {
        return false;
    };
    let Some(var) = unit
        .vars
        .iter()
        .find(|v| v.name == n.text && v.audience == Audience::Authority)
    else {
        return false;
    };
    let (item_name, var_name) = (unit.name.clone(), var.name.clone());
    api.report(
        Diagnostic::error(
            "P0884",
            n.range,
            format!("`{var_name}` is a plain `var` of `{item_name}`: it never leaves the server"),
        )
        .help("make it `sync var` for the player's machine to see it"),
    );
    true
}

/// `me.Item` (`receiver.Item` for item `ci`): the item's synced vars as the local
/// player's machine shows them, which only client code reads, on `me` alone
/// (P0883) [items-1, R12.3].
fn held(
    api: &mut BodyApi<'_>,
    receiver: &Expr,
    ci: usize,
    n: &SyntaxToken,
    range: TextRange,
) -> Expr {
    let on_me = matches!(&receiver.kind, ExprKind::HostCall { binding, .. }
        if api.prelude().binding(*binding).and_then(|m| m.target.as_deref()) == Some("guest:me"));
    if api.unit().local_side.is_some() && on_me {
        return Expr {
            kind: ExprKind::Host(Box::new(HostExpr {
                node: &HELD_ITEM,
                args: Vec::new(),
                imm: vec![HostImm::Text(held_item_name(ci))],
            })),
            ty: Ty::opt(held_view(&api.units()[ci])),
            range,
        };
    }
    let name = api.units()[ci].name.clone();
    api.report(
        Diagnostic::error(
            "P0883",
            n.range,
            format!("`me.{name}` is client code's: the items the player at this machine holds"),
        )
        .help("an item's own code reads its vars; another player's items are theirs"),
    );
    Expr::error(range)
}
