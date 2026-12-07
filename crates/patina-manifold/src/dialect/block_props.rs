//! A block's properties in code [B2, B6; blocks-1]: `block.stage`, a property of
//! the block a run is about, read and assigned; and `soil.moisture`, a property of a
//! block read as a type (`world.block_at(p, as: @base:farmland)`). Each is a host
//! node ([`PROP_GET`], [`PROP_OF`]) or a host place ([`PROP_SET`]) the backend
//! lowers through the block's slot ([`crate::glue`]).

use crate::block_rules::PropKind;
use crate::block_rules::{BlockAssets, BlockUnit};
use patina_sema::Diagnostic;
use patina_sema::dialect::{BodyApi, PlaceAnswer};
use patina_sema::items::{UnitSig, closest};
use patina_sema::kinds::KindClass;
use patina_sema::thir::{
    Expr, ExprKind, HostExpr, HostImm, HostNode, HostPlace, NodeLowering, Place,
};
use patina_sema::ty::Ty;
use patina_syntax::ast::{self, ExprKind as AK};
use patina_syntax::{SyntaxToken, TextRange};

/// `block.stage`: a property of the run's block, by its name (fixed value 0): a
/// whole number (`i64`), or a bool as an `i32` [B2].
pub static PROP_GET: HostNode = HostNode {
    name: "prop.get",
    shown: None,
    steady: false,
    lowering: NodeLowering::Op,
    reads: Some("block"),
};

/// `block.stage = …`: that property (fixed value 0) set to the arg, as the mod
/// [B2]. The write of the place [`place`] makes.
pub static PROP_SET: HostNode = HostNode {
    name: "prop.set",
    shown: None,
    steady: false,
    lowering: NodeLowering::Op,
    reads: Some("block"),
};

/// `soil.moisture`: property `name` (fixed value 1) of the arg, a block read as
/// type `key` (fixed value 0) [B6; blocks-1].
pub static PROP_OF: HostNode = HostNode {
    name: "prop.of",
    shown: None,
    steady: false,
    lowering: NodeLowering::Op,
    reads: Some("block"),
};

/// Whether `place` is a property of the run's block.
pub fn is_place(place: &Place) -> bool {
    matches!(place, Place::Host(p) if std::ptr::eq(p.write, &PROP_SET))
}

/// Whether `e` reads a block's property: the run's, or one read as a type.
pub fn is_read(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Host(h)
        if std::ptr::eq(h.node, &PROP_GET) || std::ptr::eq(h.node, &PROP_OF))
}

/// `receiver.n` when it is a block's property: `block.stage` in a block's code
/// (`receiver` the host's bare `block`), or `soil.moisture` of a block read as a
/// type. `None` for the core's.
pub fn member(
    api: &mut BodyApi<'_>,
    receiver: &Expr,
    n: &SyntaxToken,
    call: Option<&[ast::Arg<'_>]>,
    range: TextRange,
) -> Option<Expr> {
    if let Ty::Keyed(key) = receiver.ty {
        return Some(block_of(api, receiver, (*key).clone(), n, call, range));
    }
    if call.is_none() && api.unit().is(KindClass::PerHandle) && is_own_block(api, receiver) {
        return property(api, n, range);
    }
    None
}

/// Whether `receiver` is the host's bare `block` (the run's own block), not a
/// local or a member of that name.
fn is_own_block(api: &BodyApi<'_>, receiver: &Expr) -> bool {
    let Some(g) = api.prelude().global("block") else {
        return false;
    };
    matches!(&receiver.kind, ExprKind::HostCall { binding, receiver: inner, .. }
        if *binding == g.id && matches!(inner.kind, ExprKind::Error))
}

/// `block.stage`: a property of the block this run is about, typed from its
/// definition [B2]. `None` for a member of the block that is no property
/// (`position`, `near`); an error expression for neither.
fn property(api: &mut BodyApi<'_>, n: &SyntaxToken, range: TextRange) -> Option<Expr> {
    let comp = api.unit();
    let def = comp.block().and_then(|b| b.def.as_ref());
    let Some((_, p)) = comp.property(&n.text) else {
        if api
            .prelude()
            .host_ty("ThisBlock")
            .is_some_and(|ty| api.prelude().member(ty, &n.text).is_some())
        {
            return None;
        }
        let file = def.map_or("its definition", |d| d.file_name()).to_string();
        let names: Vec<&str> = def
            .map(|d| d.properties.iter().map(|p| p.name.as_str()).collect())
            .unwrap_or_default();
        let close = closest(&n.text, names.iter().copied()).map(str::to_string);
        let listed = if names.is_empty() {
            String::new()
        } else {
            format!(" ({})", names.join(", "))
        };
        let d = Diagnostic::error(
            "P0464",
            n.range,
            format!(
                "`block` has no `{}`: its properties are those of {file}{listed}",
                n.text
            ),
        );
        api.report(match close {
            Some(c) => d.help(format!("did you mean `{c}`?")).fix(
                format!("change it to `{c}`"),
                n.range,
                c,
            ),
            None => d.help(format!("add `{}` to the properties in {file}", n.text)),
        });
        return Some(Expr::error(range));
    };
    let ty = match &p.kind {
        PropKind::Int { .. } => Ty::Int,
        PropKind::Bool => Ty::Bool,
        PropKind::Enum(cases) => {
            let cases = cases.join(", ");
            api.report(Diagnostic::error(
                "P0463",
                n.range,
                format!(
                    "a property that names its values (`{}`: {cases}) isn't built in this compiler yet",
                    n.text
                ),
            ));
            return Some(Expr::error(range));
        }
    };
    Some(Expr {
        kind: ExprKind::Host(Box::new(HostExpr {
            node: &PROP_GET,
            args: Vec::new(),
            imm: vec![HostImm::Text(n.text.clone())],
        })),
        ty,
        range,
    })
}

/// `soil.moisture`: a property of a block read as a type, typed from that type's
/// definition as `block.stage` is from the run's [B6; blocks-1].
fn block_of(
    api: &mut BodyApi<'_>,
    receiver: &Expr,
    key: String,
    n: &SyntaxToken,
    call: Option<&[ast::Arg<'_>]>,
    range: TextRange,
) -> Expr {
    let Some(def) = api.assets().block_def(&key) else {
        return Expr::error(range);
    };
    let file = def.file_name().to_string();
    let found = def
        .properties
        .iter()
        .find(|p| p.name == n.text)
        .map(|p| p.kind.clone());
    let names: Vec<String> = def.properties.iter().map(|p| p.name.clone()).collect();
    if let Some(args) = call {
        api.args_alone(args);
        let at = n.range;
        api.report(Diagnostic::error(
            "P0464",
            at,
            format!("`{key}`'s `{}` is a property, read without `()`", n.text),
        ));
        return Expr::error(range);
    }
    let ty = match found {
        Some(PropKind::Int { .. }) => Ty::Int,
        Some(PropKind::Bool) => Ty::Bool,
        Some(PropKind::Enum(cases)) => {
            let cases = cases.join(", ");
            api.report(Diagnostic::error(
                "P0463",
                n.range,
                format!(
                    "a property that names its values (`{}`: {cases}) isn't built in this compiler yet",
                    n.text
                ),
            ));
            return Expr::error(range);
        }
        None => {
            let close = closest(&n.text, names.iter().map(String::as_str)).map(str::to_string);
            let listed = if names.is_empty() {
                String::new()
            } else {
                format!(" ({})", names.join(", "))
            };
            let d = Diagnostic::error(
                "P0464",
                n.range,
                format!(
                    "`{key}` has no `{}`: its properties are those of {file}{listed}",
                    n.text
                ),
            );
            api.report(match close {
                Some(c) => d.help(format!("did you mean `{c}`?")).fix(
                    format!("change it to `{c}`"),
                    n.range,
                    c,
                ),
                None => d,
            });
            return Expr::error(range);
        }
    };
    Expr {
        kind: ExprKind::Host(Box::new(HostExpr {
            node: &PROP_OF,
            args: vec![receiver.clone()],
            imm: vec![HostImm::Text(key), HostImm::Text(n.text.clone())],
        })),
        ty,
        range,
    }
}

/// An assignment to `base.field`, when it is Manifold's: client code changing
/// another component's var (P0850) [P6], and `block.stage = 1` in a block's code
/// [B2]. `broken`: the body is the block's `on broken`.
pub fn place(
    api: &mut BodyApi<'_>,
    base: ast::Expr<'_>,
    field: &SyntaxToken,
    range: TextRange,
    broken: bool,
) -> PlaceAnswer {
    let AK::Name(t) = base.kind() else {
        return PlaceAnswer::Pass;
    };
    // Client code changes only looks: another component's var is game state
    // (designed: examples/scripts/08-grapple/mistakes/q3) [P6].
    if api.unit().local_side.is_some() && api.unit().need(&t.text).is_some() {
        api.report(Diagnostic::error("P0850", field.range, "Client code can only change how things look.")
                .help(format!(
                    "`{}` is game state: only the server (or predicted code) changes it. To ask the server for something, send a `request` (A7).",
                    field.text
                )));
        return PlaceAnswer::Refused;
    }
    // `block.stage = 1`: the block's own state, made as the mod [B2].
    if !(api.unit().is(KindClass::PerHandle) && t.text == "block" && !api.is_local("block")) {
        return PlaceAnswer::Pass;
    }
    if api.unit().property(&field.text).is_none() {
        let is_member = api
            .prelude()
            .host_ty("ThisBlock")
            .is_some_and(|ty| api.prelude().member(ty, &field.text).is_some());
        if is_member {
            api.report(
                Diagnostic::error(
                    "P0466",
                    field.range,
                    format!(
                        "`block.{}` can't change: it is where the block is, not its state",
                        field.text
                    ),
                )
                .help("a block's state is its definition's properties"),
            );
        } else {
            property(api, field, range);
        }
        return PlaceAnswer::Refused;
    }
    let Some(x) = property(api, field, range) else {
        return PlaceAnswer::Refused;
    };
    if !matches!(&x.kind, ExprKind::Host(_)) {
        return PlaceAnswer::Refused;
    }
    if broken {
        api.report(
            Diagnostic::error(
                "P0498",
                field.range,
                format!(
                    "the block is broken: `block.{}` reads as it was, and its cell holds what replaced it",
                    field.text
                ),
            )
            .help("to put a block back, set it: `world.set_block(block.position, to: …)`"),
        );
        return PlaceAnswer::Refused;
    }
    PlaceAnswer::Place {
        place: HostPlace {
            read: &PROP_GET,
            write: &PROP_SET,
            key: patina_sema::ty::intern_name(&field.text),
            ty: x.ty,
        },
        name: format!("block.{}", field.text),
    }
}

/// What an editor's hover says of a property node: `block.stage`'s from the run's
/// block's definition, `soil.moisture`'s from its type's [B2, B6; blocks E6].
pub fn describe(
    h: &HostExpr,
    ty: Ty,
    unit: &UnitSig,
    assets: &patina_sema::items::Assets,
    names: &dyn patina_sema::ty::Names,
) -> Option<(Option<String>, Option<String>)> {
    if std::ptr::eq(h.node, &PROP_OF) {
        let (key, name) = (h.text(0)?, h.text(1)?);
        return Some(crate::block_rules::prop_of_sig(
            assets, key, name, ty, names,
        ));
    }
    if std::ptr::eq(h.node, &PROP_GET) {
        let def = unit.block().and_then(|b| b.def.as_ref());
        return Some(match (def, unit.property(h.text(0)?)) {
            (Some(def), Some((i, _))) => crate::block_rules::prop_sig(def, i, ty, names),
            _ => (None, None),
        });
    }
    None
}

/// `world.block_at(p, as: @kind)`: the cell read as that type, typed by the kind's
/// definition (the binding `World.block_as`, its answer a [`Ty::Keyed`])
/// [B6; blocks-1]. Any other member as it is. `None`, reported, when the kind is
/// not written out (P0450) or no definition of it is known (P0499).
pub fn call_member(
    cx: &mut BodyApi<'_>,
    member: Box<patina_sema::prelude::HostMember>,
    args: &[ast::Arg<'_>],
) -> Option<Box<patina_sema::prelude::HostMember>> {
    let world = cx.prelude().global("world").map(|w| w.result);
    if world != Some(member.receiver) {
        return Some(member);
    }
    let as_arg = args
        .iter()
        .find(|a| a.label().is_some_and(|t| t.text == "as"));
    let name = member.name.clone();
    let member = match (name.as_str(), as_arg.is_some()) {
        ("block_at", true) => match cx.prelude().member(member.receiver, "block_as") {
            Some(m) => Box::new(m.clone()),
            None => return Some(member),
        },
        ("block_as", true) => member,
        _ => return Some(member),
    };
    if member.name != "block_as" {
        return Some(member);
    }
    let value = as_arg.and_then(|a| a.value())?;
    let AK::Literal(t) = value.kind() else {
        cx.report(Diagnostic::error(
            "P0450",
            value.range(),
            "the type a block is read as is written out here, so its properties are known: `as: @base:farmland`",
        ));
        return None;
    };
    if t.kind != patina_syntax::SyntaxKind::Asset {
        // Not a type of block at all: the argument's own check says so.
        return Some(member);
    }
    let key = t.text.trim_start_matches('@').to_string();
    if cx.assets().block_def(&key).is_none() {
        if !cx.assets().has(&key, "block") {
            // No such block: the argument's own check says so.
            return Some(member);
        }
        cx.report(
            Diagnostic::error(
                "P0499",
                t.range,
                format!(
                    "no definition of `{key}` is known, so its properties can't be read: it is neither this mod's nor a dependency's"
                ),
            )
            .help(format!(
                "a block's properties are read from its definition, listed in {}",
                crate::block_rules::DECLARED
            )),
        );
        return None;
    }
    let mut member = member;
    member.result = Ty::opt(Ty::keyed(&key));
    Some(member)
}
