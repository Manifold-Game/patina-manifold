//! The ops of the I/O wiring and of using and touching [stage 31: mod reach, batch
//! 5], written as [`crate::reach_ops`] writes every op (the entity by its handle,
//! checked at the call, submitted as the mod):
//!
//! - `entity.send_input(port, value:)` and `fire_output(port, value:)`:
//!   `EntityOp::IoInput` and `IoOutput`, an `IoSend` of the port and the value
//!   ([`crate::reach_io`]);
//! - `entity.set_usable(action, prompt:, size:, reach:, hold:)` and
//!   `clear_usable()`: `EntityOp::SetUsable`, one use volume, a box of `size`
//!   standing on the entity's feet, held `hold` (in ticks at the world's rate);
//! - `entity.set_touch(size:, by:)` and `clear_touch()`: `EntityOp::SetTouch`, one
//!   touch box of `size` standing on its feet;
//! - `entity.interact(user)`: `EntityOp::Interact`, the user pressing the entity's
//!   first use volume.

use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};
use patina_link::codec::VARINT_WRITE;
use patina_link::tasks::{Round, ticks};

use crate::glue::Glue;
use crate::glue_ext::SUBMIT_CHECKED;
use crate::reach_ops::{OpCall, ReachOp};

impl Glue<'_> {
    /// [`crate::reach_ops::SEND_INPUT`], `FIRE_OUTPUT`, `SET_USABLE`,
    /// `CLEAR_USABLE`, `SET_TOUCH`, `CLEAR_TOUCH` or `INTERACT`: the op, submitted
    /// as the mod.
    pub(crate) fn use_op_fn(&self, m: &mut Module, op: &ReachOp) -> Result<Function, String> {
        let call = op.call;
        // A hold is ticks at the world's rate.
        let rate = match call {
            OpCall::SetUsable => {
                let iface = format!("manifold:world/world-time@{}", self.resolved.version);
                Some(self.import(m, &iface, "tick-rate")?)
            }
            _ => None,
        };
        let params = call.params();
        let mut b = FnBuilder::new(call.glue(), params.clone(), vec![]);
        let a: Vec<Local> = (0..params.len()).map(|i| b.param(i)).collect();
        // The op's fixed bytes, then the port's or the prompt's and the action's, and
        // a value's text.
        let size = b.set(ValTy::I32, Expr::Op(i32c(128)));
        let texts: &[usize] = match call {
            OpCall::SendInput | OpCall::FireOutput => &[2, 10, 12],
            OpCall::SetUsable => &[2, 4],
            _ => &[],
        };
        for &k in texts {
            b.assign(size, Expr::Bin(BinOp::Add, ValTy::I32, l(size), l(a[k])));
        }
        let buf = b.call_fn(
            patina_ir::runtime::ALLOC,
            vec![l(size), i32c(4)],
            &[ValTy::I32],
        )[0];
        let p = b.bin32(BinOp::Add, l(buf), i32c(4));
        let p = b.set(ValTy::I32, Expr::Op(l(p)));
        let varint = |b: &mut FnBuilder, v: Operand| {
            let next = b.call_fn(VARINT_WRITE, vec![l(p), v], &[ValTy::I32])[0];
            b.assign(p, Expr::Op(l(next)));
        };
        let byte = |b: &mut FnBuilder, v: Operand| {
            b.store(MemTy::U8, l(p), 0, v);
            b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(1)));
        };
        let f32_at = |b: &mut FnBuilder, v: Operand| {
            let bits = b.un(UnOp::F64ToF32Bits, ValTy::F64, v);
            b.store(MemTy::I32, l(p), 0, l(bits));
            b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(4)));
        };
        let text = |b: &mut FnBuilder, ptr: Local, len: Local| {
            let wide = b.un(UnOp::ExtendU, ValTy::I32, l(len));
            let next = b.call_fn(VARINT_WRITE, vec![l(p), l(wide)], &[ValTy::I32])[0];
            b.assign(p, Expr::Op(l(next)));
            b.emit(Inst::Copy {
                dst: l(p),
                src: l(ptr),
                len: l(len),
            });
            b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), l(len)));
        };
        // A box standing on the feet: `(-x/2, 0, -z/2)` to `(x/2, y, z/2)`.
        let feet_box = |b: &mut FnBuilder, size: &[Local]| {
            let half = |b: &mut FnBuilder, v: Local, sign: f64| {
                b.set(
                    ValTy::F64,
                    Expr::Bin(
                        BinOp::Mul,
                        ValTy::F64,
                        l(v),
                        Operand::F64((0.5 * sign).to_bits()),
                    ),
                )
            };
            let (x0, z0) = (half(b, size[0], -1.0), half(b, size[2], -1.0));
            let (x1, z1) = (half(b, size[0], 1.0), half(b, size[2], 1.0));
            for v in [l(x0), Operand::F64(0), l(z0), l(x1), l(size[1]), l(z1)] {
                f32_at(b, v);
            }
        };
        let target = |b: &mut FnBuilder, handle: Local| {
            varint(b, i64c(i64::from(op.target_entity)));
            varint(b, l(handle));
        };
        varint(&mut b, i64c(i64::from(op.op)));
        match call {
            // The user first, then the entity it uses: its first volume, pressed.
            OpCall::Interact => {
                target(&mut b, a[1]);
                target(&mut b, a[0]);
                byte(&mut b, i32c(0));
                varint(&mut b, i64c(i64::from(op.changes[0])));
            }
            _ => target(&mut b, a[0]),
        }
        match call {
            OpCall::SendInput | OpCall::FireOutput => {
                text(&mut b, a[1], a[2]);
                crate::reach_io::write_io_arg(&mut b, p, &a[3..13]);
            }
            OpCall::ClearUsable | OpCall::ClearTouch => byte(&mut b, i32c(0)),
            OpCall::SetUsable => {
                // `Some((action, [volume]))`.
                byte(&mut b, i32c(1));
                text(&mut b, a[1], a[2]);
                varint(&mut b, i64c(1));
                feet_box(&mut b, &a[5..8]);
                let (rate, sig) = rate.expect("the tick rate");
                self.checked(&sig, &[], &b)?;
                let rate = b.call(rate, vec![], &[ValTy::I32])[0];
                let hold = ticks(&mut b, l(a[9]), l(rate), Round::Up, 0, u16::MAX.into());
                varint(&mut b, l(hold));
                f32_at(&mut b, l(a[8]));
                text(&mut b, a[3], a[4]);
                // A press from inside the box meets it.
                byte(&mut b, i32c(1));
            }
            OpCall::SetTouch => {
                // `Some(([box], who))`.
                byte(&mut b, i32c(1));
                varint(&mut b, i64c(1));
                feet_box(&mut b, &a[1..4]);
                let who = self.case_table(m, &mut b, &op.changes, a[4]);
                varint(&mut b, l(who));
            }
            OpCall::Interact => {}
            _ => unreachable!("written by reach_op_fn or nav_op_fn"),
        }
        let total = b.bin32(BinOp::Sub, l(p), l(buf));
        let body = b.bin32(BinOp::Sub, l(total), i32c(4));
        b.store(MemTy::I32, l(buf), 0, l(body));
        b.call_fn(SUBMIT_CHECKED, vec![l(buf), l(total)], &[]);
        b.ret(vec![]);
        Ok(b.finish())
    }
}
