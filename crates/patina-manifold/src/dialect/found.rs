//! What a found block is asked [X5, A6]: `thing.block?.Conveyor` (whether it is that
//! block type), `.position` (its cell's centre) and `.cell` (its cell, a
//! `BlockPos`). The core gives a thing's block as a [`Ty::FoundHandle`], a unit of
//! Manifold's per-handle kind; each answer here is a host node lowered in place
//! ([`NodeLowering::Inline`]) by [`FoundLowering`], from the offer id and cell the
//! found block's values hold.

use crate::block_rules::BlockUnit;
use patina_ir::inline::{Builder, InlineLowering};
use patina_ir::{BinOp, Expr as IrExpr, Operand, UnOp, ValTy};
use patina_sema::Diagnostic;
use patina_sema::dialect::BodyApi;
use patina_sema::kinds::KindClass;
use patina_sema::thir::{Expr, ExprKind, HostExpr, HostImm, HostNode, NodeLowering};
use patina_sema::ty::Ty;
use patina_syntax::ast;
use patina_syntax::{SyntaxToken, TextRange};

/// `found.Conveyor`: the found block when its type is the one keyed by fixed value
/// 0, else none [X5].
pub static FOUND_AS: HostNode = HostNode {
    name: "found.as",
    shown: None,
    steady: false,
    lowering: NodeLowering::Inline,
    reads: None,
};

/// `found.position`: the centre of the found block's cell [X5].
pub static FOUND_CENTRE: HostNode = HostNode {
    name: "found.centre",
    shown: None,
    steady: false,
    lowering: NodeLowering::Inline,
    reads: None,
};

/// `found.cell`: the found block's cell, a `BlockPos` [A6; the owner's decision,
/// 2026-12-05].
pub static FOUND_CELL: HostNode = HostNode {
    name: "found.cell",
    shown: None,
    steady: false,
    lowering: NodeLowering::Inline,
    reads: None,
};

/// A member of a found block (`receiver`, a [`Ty::FoundHandle`]): whether it is a
/// block type, by the type's name (`.Conveyor`, the mod's own or a dependency's
/// `pub block`), `.position` and `.cell`. A dependency's block type is asked by the
/// key its surface names; a name two dependencies share, written bare, is P0609, as
/// a component's is. `None` for any other receiver; anything else asked of a found
/// block is reported here.
pub fn member(
    cx: &mut BodyApi<'_>,
    receiver: &Expr,
    n: &SyntaxToken,
    call: Option<&[ast::Arg<'_>]>,
    range: TextRange,
) -> Option<Expr> {
    if receiver.ty != Ty::FoundHandle {
        return None;
    }
    let called = call.is_some();
    // `thing.block?.beltworks.Conveyor`: the type named by its mod [X1].
    let module = cx.take_member_mod();
    let node = |node: &'static HostNode, ty: Ty, imm: Vec<HostImm>| Expr {
        kind: ExprKind::Host(Box::new(HostExpr {
            node,
            args: vec![receiver.clone()],
            imm,
        })),
        ty,
        range,
    };
    if !called && module.is_none() && n.text == "position" {
        let ty = cx.prelude().host_ty("Vec3");
        return Some(ty.map_or_else(|| error_expr(range), |t| node(&FOUND_CENTRE, t, vec![])));
    }
    // `self.cell`: where it is, the cell `world.set_block` takes [A6; the owner's
    // decision, 2026-12-05].
    if !called && module.is_none() && n.text == "cell" {
        let ty = cx.prelude().host_ty("BlockPos");
        return Some(ty.map_or_else(|| error_expr(range), |t| node(&FOUND_CELL, t, vec![])));
    }
    // The mod's own block type of the name, a dependency's the file imports under
    // it, or the one dependency's that has it [X1]; named by its mod, that mod's.
    let held = match &module {
        Some(m) => cx.prelude().component_name("", Some(m), &n.text),
        None => cx.prelude().component_name(&cx.unit().file, None, &n.text),
    };
    let own = cx.prelude().module.clone();
    let block = cx.units().iter().find(|c| {
        c.is(KindClass::PerHandle)
            && c.name == held
            // Named by its mod, that mod's: a dependency's, or the mod's own.
            && module.as_ref().is_none_or(|m| match &c.foreign {
                Some(f) => f == m,
                None => *m == own,
            })
    });
    if !called && let Some(c) = block {
        // Its type's key: its definition's, or the one its mod's surface names.
        let key = c.block().and_then(|b| b.key.clone());
        let foreign = c.foreign.clone();
        if let Some(key) = key {
            return Some(node(
                &FOUND_AS,
                Ty::opt(Ty::FoundHandle),
                vec![HostImm::Text(key)],
            ));
        }
        if let Some(m) = foreign {
            // A surface written before surfaces named blocks' keys.
            cx.report(
                Diagnostic::error(
                    "P0438",
                    n.range,
                    format!("`{m}` doesn't say which block type its `{}` is.", n.text),
                )
                .help(format!(
                    "its surface was written before surfaces named blocks' keys: build against a release of `{m}` built since"
                )),
            );
        }
        // A block of the mod's own with no definition is reported where it is
        // declared.
        return Some(error_expr(range));
    }
    if let Some(m) = module {
        cx.report(
            Diagnostic::error(
                "P0438",
                n.range,
                format!("`{}` has no block type `{}`.", m.replace('-', "_"), n.text),
            )
            .help("a mod's block type is named by its mod when it is a `pub block` of that mod"),
        );
        return Some(unknown(cx, call, range));
    }
    if !called && let Some((a, b)) = cx.prelude().component_clash(&n.text) {
        let d = patina_sema::items::clash_error(&n.text, "block type", a, b, n.range);
        cx.report(d);
        return Some(unknown(cx, call, range));
    }
    cx.report(
        Diagnostic::error("P0438", n.range, format!("A block has no `{}`.", n.text)).help(
            "ask it whether it is a block type by the type's name (`.Conveyor`), or where it is (`.position`, its centre; `.cell`, its `BlockPos`)",
        ),
    );
    Some(unknown(cx, call, range))
}

/// A member that is nothing: its arguments checked alone, as the core does.
fn unknown(cx: &mut BodyApi<'_>, call: Option<&[ast::Arg<'_>]>, range: TextRange) -> Expr {
    if let Some(args) = call {
        cx.args_alone(args);
    }
    error_expr(range)
}

fn error_expr(range: TextRange) -> Expr {
    Expr {
        kind: ExprKind::Error,
        ty: Ty::Error,
        range,
    }
}

/// Manifold's code for its nodes lowered in place ([`patina_ir::inline`]): a found
/// block's values are its type's offer id, then its cell as the search keeps it
/// (`x` and `y` in the fourth value's halves, `z` in the fifth's low half).
pub struct FoundLowering;

/// The one [`FoundLowering`] the backend gives lowering.
pub static FOUND_LOWERING: FoundLowering = FoundLowering;

impl InlineLowering for FoundLowering {
    fn name(&self) -> &'static str {
        "manifold.found"
    }

    fn lower(
        &self,
        node: &HostExpr,
        v: &[Operand],
        _ty: Ty,
        b: &mut dyn Builder,
    ) -> Option<Vec<Operand>> {
        if std::ptr::eq(node.node, &FOUND_AS) {
            // Whether its offer is the type's (`block_offer_id`, the type id of
            // `<key>#block`), then the same block.
            let key = node.text(0)?;
            let id = patina_host::fnv1a(format!("{key}#block").as_bytes(), patina_host::FNV_OFFSET)
                as i64;
            let is = b.set(
                ValTy::I32,
                IrExpr::Bin(BinOp::Eq, ValTy::I64, v[0].clone(), Operand::I64(id)),
            );
            let mut out = vec![is];
            out.extend(v.iter().cloned());
            return Some(out);
        }
        let centre = std::ptr::eq(node.node, &FOUND_CENTRE);
        if !centre && !std::ptr::eq(node.node, &FOUND_CELL) {
            return None;
        }
        // Its cell: x, y and z as the search keeps them, each a whole number; its
        // centre, each half a block on.
        let (xy, zc) = (v[3].clone(), v[4].clone());
        let y = b.set(
            ValTy::I64,
            IrExpr::Bin(BinOp::ShrU, ValTy::I64, xy.clone(), Operand::I64(32)),
        );
        Some(
            [xy, y, zc]
                .into_iter()
                .map(|w| {
                    let k = b.set(ValTy::I32, IrExpr::Un(UnOp::Wrap, ValTy::I64, w));
                    let k = b.set(ValTy::I64, IrExpr::Un(UnOp::ExtendS, ValTy::I32, k));
                    if !centre {
                        return k;
                    }
                    let at = b.set(ValTy::F64, IrExpr::Un(UnOp::I64ToF64, ValTy::I64, k));
                    b.set(
                        ValTy::F64,
                        IrExpr::Bin(BinOp::Add, ValTy::F64, at, Operand::F64(0.5f64.to_bits())),
                    )
                })
                .collect(),
        )
    }
}

/// Whether `e` is one of the nodes a found block is asked ([`member`]).
pub fn is_found(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Host(h)
        if [&FOUND_AS, &FOUND_CENTRE, &FOUND_CELL].iter().any(|n| std::ptr::eq(h.node, *n)))
}
