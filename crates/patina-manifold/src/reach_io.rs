//! The I/O wiring's values, as a script holds them [stage 31: mod reach, batch 5]:
//! the prelude's `IoValue`, read out of an `io_fired` record and written into a
//! `send_input` or `fire_output` op as the engine's `IoArg`.
//!
//! `IoValue`'s cases are `IoArg`'s, in its order: `none`, `flag` (`Bool`), `count`
//! (`Int`), `number` (`Fixed`, thousandths: a number is rounded to the nearest
//! thousandth), `entity`, `tag` and `words` (`Text`). [`check_io_values`] holds the
//! two to it when the backend is built. A value's flat values are its case, then
//! every case's own: a flag, a count, a number, an entity's handle and lasting id,
//! a tag's key and a text, each its bytes and length.

use patina_host::HostBundle;
use patina_host::schema::Ty as STy;
use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Local, MemTy, Operand, UnOp, ValTy};
use patina_link::codec::{Skips, VARINT_WRITE, read_varint, read_varint32};

use crate::glue::Glue;

/// An `IoValue`'s flat values.
pub const IO_VALUE: [ValTy; 10] = [
    ValTy::I32,
    ValTy::I32,
    ValTy::I64,
    ValTy::F64,
    ValTy::I64,
    ValTy::I64,
    ValTy::I32,
    ValTy::I32,
    ValTy::I32,
    ValTy::I32,
];

/// The prelude's cases, and the engine's `IoArg` variant each is, in order.
const CASES: [(&str, &str); 7] = [
    ("none", "None"),
    ("flag", "Bool"),
    ("count", "Int"),
    ("number", "Fixed"),
    ("entity", "Entity"),
    ("tag", "Tag"),
    ("words", "Text"),
];

/// The prelude's `IoValue` and the engine's `IoArg` name the same cases in the same
/// order, numbered from 0, so a case's number is its variant's.
pub fn check_io_values(
    bundle: &HostBundle,
    prelude: &patina_sema::HostPrelude,
) -> Result<(), String> {
    let ours: Vec<&str> = prelude
        .payloads
        .iter()
        .find_map(|t| match t {
            patina_sema::Ty::Payload(p) if p.name == "IoValue" => {
                Some(p.cases.iter().map(|(c, _)| c.as_str()).collect())
            }
            _ => None,
        })
        .ok_or("the prelude has no `IoValue`")?;
    let theirs: Vec<(String, u32)> = bundle
        .schemas
        .variants("IoArg")?
        .iter()
        .map(|v| (v.name.clone(), v.index))
        .collect();
    let want: Vec<(String, u32)> = CASES
        .iter()
        .enumerate()
        .map(|(i, (_, v))| ((*v).to_string(), i as u32))
        .collect();
    let named: Vec<&str> = CASES.iter().map(|(c, _)| *c).collect();
    if theirs != want || ours != named {
        return Err(format!(
            "the engine's `IoArg` is {theirs:?}, not the prelude's `IoValue` {ours:?}"
        ));
    }
    Ok(())
}

impl Glue<'_> {
    /// An `IoArg` at `p`, advancing `p`, as an `IoValue`'s flat values.
    pub(crate) fn read_io_arg(
        &self,
        b: &mut FnBuilder,
        p: Local,
        skips: &mut Skips<'_>,
    ) -> Result<Vec<Local>, String> {
        let out: Vec<Local> = IO_VALUE
            .iter()
            .map(|t| {
                let zero = match t {
                    ValTy::I64 => i64c(0),
                    ValTy::F64 => Operand::F64(0),
                    _ => i32c(0),
                };
                b.set(*t, Expr::Op(zero))
            })
            .collect();
        let entity = match self
            .bundle
            .schemas
            .variant("IoArg", "Entity")?
            .payload
            .clone()
        {
            patina_host::schema::Payload::Tuple(t) => match t.as_slice() {
                [STy::Ref(r)] => r.clone(),
                _ => return Err("`IoArg::Entity` is not one entity reference".into()),
            },
            _ => return Err("`IoArg::Entity` is not one entity reference".into()),
        };
        let case = read_varint32(b, p);
        b.assign(out[0], Expr::Op(l(case)));
        let is = |b: &mut FnBuilder, c: i32| b.bin32(BinOp::Eq, l(case), i32c(c));
        let flag = is(b, 1);
        b.if_(l(flag), |b| {
            let v = b.load(MemTy::U8, l(p), 0);
            b.assign(out[1], Expr::Op(l(v)));
            b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(1)));
        });
        for c in [2, 3] {
            let whole = is(b, c);
            b.if_(l(whole), |b| {
                let n = read_zigzag(b, p);
                if c == 2 {
                    b.assign(out[2], Expr::Op(l(n)));
                } else {
                    let x = b.un(UnOp::I64ToF64, ValTy::I64, l(n));
                    b.assign(
                        out[3],
                        Expr::Bin(
                            BinOp::DivS,
                            ValTy::F64,
                            l(x),
                            Operand::F64(1000f64.to_bits()),
                        ),
                    );
                }
            });
        }
        let is_entity = is(b, 4);
        let mut failed = Ok(());
        b.if_(l(is_entity), |b| {
            match self.entity_ref(b, &entity, p, skips) {
                Ok((h, id)) => {
                    b.assign(out[4], Expr::Op(l(h)));
                    b.assign(out[5], Expr::Op(l(id)));
                }
                Err(e) => failed = Err(e),
            }
        });
        failed?;
        for (c, at) in [(5, 6), (6, 8)] {
            let text = is(b, c);
            b.if_(l(text), |b| {
                let len = read_varint32(b, p);
                b.assign(out[at], Expr::Op(l(p)));
                b.assign(out[at + 1], Expr::Op(l(len)));
                b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), l(len)));
            });
        }
        Ok(out)
    }
}

/// A zigzag varint at `p`, advancing `p`: the signed number it holds.
fn read_zigzag(b: &mut FnBuilder, p: Local) -> Local {
    let v = read_varint(b, p);
    let half = b.bin64(BinOp::ShrU, l(v), i64c(1));
    let low = b.bin64(BinOp::And, l(v), i64c(1));
    let sign = b.bin64(BinOp::Sub, i64c(0), l(low));
    b.bin64(BinOp::Xor, l(half), l(sign))
}

/// Write an `IoValue` (`v`: its flat values) at `p` as the engine's `IoArg`,
/// advancing `p`; the bytes it needs past its case are at most 10 and a text's.
pub(crate) fn write_io_arg(b: &mut FnBuilder, p: Local, v: &[Local]) {
    let varint = |b: &mut FnBuilder, x: Operand| {
        let next = b.call_fn(VARINT_WRITE, vec![l(p), x], &[ValTy::I32])[0];
        b.assign(p, Expr::Op(l(next)));
    };
    let case = b.un(UnOp::ExtendU, ValTy::I32, l(v[0]));
    varint(b, l(case));
    let is = |b: &mut FnBuilder, c: i32| b.bin32(BinOp::Eq, l(v[0]), i32c(c));
    let flag = is(b, 1);
    b.if_(l(flag), |b| {
        b.store(MemTy::U8, l(p), 0, l(v[1]));
        b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(1)));
    });
    let count = is(b, 2);
    b.if_(l(count), |b| patina_link::codec::write_zigzag(b, p, v[2]));
    // Thousandths, to the nearest.
    let number = is(b, 3);
    b.if_(l(number), |b| {
        let x = b.set(
            ValTy::F64,
            Expr::Bin(
                BinOp::Mul,
                ValTy::F64,
                l(v[3]),
                Operand::F64(1000f64.to_bits()),
            ),
        );
        let x = b.set(
            ValTy::F64,
            Expr::Bin(BinOp::Add, ValTy::F64, l(x), Operand::F64(0.5f64.to_bits())),
        );
        let x = b.un(UnOp::FFloor, ValTy::F64, l(x));
        let n = b.un(UnOp::F64ToI64, ValTy::F64, l(x));
        patina_link::codec::write_zigzag(b, p, n);
    });
    let entity = is(b, 4);
    b.if_(l(entity), |b| {
        varint(b, l(v[4]));
        varint(b, l(v[5]));
    });
    for (c, at) in [(5, 6), (6, 8)] {
        let text = is(b, c);
        b.if_(l(text), |b| {
            let len = b.un(UnOp::ExtendU, ValTy::I32, l(v[at + 1]));
            varint(b, l(len));
            b.emit(patina_ir::Inst::Copy {
                dst: l(p),
                src: l(v[at]),
                len: l(v[at + 1]),
            });
            b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), l(v[at + 1])));
        });
    }
}
