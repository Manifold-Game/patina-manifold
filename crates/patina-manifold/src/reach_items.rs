//! A slot's contents read without taking them, and what an item kind is [stage 31:
//! mod reach, batch 5]: `inventory.item_in(slot)` and `count_in(slot)`;
//! `Item.max_stack` and `unique`.
//!
//! - A slot is numbered as `inventory.take` numbers it (the bag's layout: its
//!   sections in order, balance sections left out), and read with
//!   `containers.read-slot`, whose slot reference goes in memory. It only looks: the
//!   stack stays in the bag, and the mod needs no `item.edit`.
//! - A kind's facts are `items.kind`'s registry record: the same on the server and
//!   every client. A key no item kind has fails the run.
//!
//! [`ItemCall`] names each call and the prelude target it lowers;
//! [`Glue::item_reach_fn`] builds it.

use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};

use crate::glue::Glue;
use crate::glue_ext::FAIL_HERE;

/// `(handle, id, slot) -> Item?`: the kind in a slot of the bag.
pub const ITEM_IN: &str = "patina.host.inventory.item_in";
/// `(handle, id, slot) -> int`: how many items a slot of the bag holds.
pub const COUNT_IN: &str = "patina.host.inventory.count_in";
/// `(key, len) -> int`: an item kind's largest stack.
pub const MAX_STACK: &str = "patina.host.item.max_stack";
/// `(key, len) -> bool`: whether an item kind's stacks are each one unique item.
pub const UNIQUE: &str = "patina.host.item.unique";

/// One of the calls this module makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemCall {
    /// The kind in a slot, or none for an empty one.
    ItemIn,
    /// The count in a slot, 0 for an empty one.
    CountIn,
    /// A kind's largest stack.
    MaxStack,
    /// Whether a kind is unique.
    Unique,
}

impl ItemCall {
    /// The call a prelude binding's target names, if it is one of these.
    pub fn of_target(target: &str) -> Option<Self> {
        Some(match target {
            "Inventory.read_slot" => Self::ItemIn,
            "guest:inventory.count_in" => Self::CountIn,
            "Item.info" => Self::MaxStack,
            "guest:item.unique" => Self::Unique,
            _ => return None,
        })
    }

    /// The glue function's name.
    pub fn glue(self) -> &'static str {
        match self {
            Self::ItemIn => ITEM_IN,
            Self::CountIn => COUNT_IN,
            Self::MaxStack => MAX_STACK,
            Self::Unique => UNIQUE,
        }
    }

    /// Whether code that computes only may make this call: each is a read, in a
    /// mode the host admits for the functions it calls.
    pub fn reads(self, read_mode: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Self::ItemIn | Self::CountIn => {
                read_mode("manifold:item/containers#layout")
                    && read_mode("manifold:item/containers#read-slot")
            }
            Self::MaxStack | Self::Unique => read_mode("manifold:item/items#kind"),
        }
    }
}

impl Glue<'_> {
    /// The function behind one of this module's lowerings.
    pub fn item_reach_fn(&self, m: &mut Module, call: ItemCall) -> Result<Function, String> {
        match call {
            ItemCall::ItemIn | ItemCall::CountIn => self.read_slot_fn(m, call),
            ItemCall::MaxStack | ItemCall::Unique => self.kind_fact_fn(m, call),
        }
    }

    /// [`ITEM_IN`] or [`COUNT_IN`]: the slot's section and index by the bag's layout,
    /// then `containers.read-slot` of it, its reference in memory. A slot past the
    /// bag's is empty; a bag the mod can't read fails the run.
    fn read_slot_fn(&self, m: &mut Module, call: ItemCall) -> Result<Function, String> {
        let iface = format!("manifold:item/containers@{}", self.resolved.version);
        let layout = self.import(m, &iface, "layout")?;
        let layout_ret = self.types.result_of(&iface, "layout")?;
        let (read, sig) = self.import(m, &iface, "read-slot")?;
        if !sig.indirect_params || sig.params != [ValTy::I32, ValTy::I32] {
            return Err(
                "containers.read-slot no longer takes its slot in memory: update the Manifold backend"
                    .into(),
            );
        }
        let no_bag = Self::text(m, "the player carries no bag this mod can reach");
        let ret = self.types.result_of(&iface, "read-slot")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let (stack_po, stack) = self
            .types
            .option_payload(&ok.ok_or("`containers.read-slot` gives nothing")?)?;
        let (kind_at, _) = self.types.field(&stack, "kind")?;
        let (count_at, _) = self.types.field(&stack, "count")?;
        let slot_ref = self.types.param_of(&iface, "read-slot", "slot")?;
        let at = SlotRefAt::of(self, &slot_ref)?;

        let results = match call {
            ItemCall::ItemIn => vec![ValTy::I32, ValTy::I32, ValTy::I32],
            _ => vec![ValTy::I64],
        };
        let none = match call {
            ItemCall::ItemIn => vec![i32c(0), i32c(0), i32c(0)],
            _ => vec![i64c(0)],
        };
        let mut b = FnBuilder::new(call.glue(), vec![ValTy::I64; 3], results);
        let (handle, id, slot) = (b.param(0), b.param(1), b.param(2));
        let (name, name_len, index) = self.find_slot(
            &mut b,
            &layout,
            &layout_ret,
            &no_bag,
            [handle, id, slot],
            &none,
        )?;
        // The reference: the bag (the entity's root container, no bag inside it, no
        // player's partition), the section by name, the slot by index.
        let args = Self::alloc(&mut b, at.size, 8);
        b.emit(Inst::Zero {
            dst: l(args),
            len: i32c(at.size as i32),
        });
        b.store(MemTy::U8, l(args), at.host, i32c(at.entity_case as i32));
        b.store(MemTy::I64, l(args), at.entity, l(handle));
        b.store(MemTy::I64, l(args), at.entity + 8, l(id));
        b.store(MemTy::I32, l(args), at.section, l(name));
        b.store(MemTy::I32, l(args), at.section + 4, l(name_len));
        b.store(MemTy::U8, l(args), at.slot, i32c(at.index_case as i32));
        b.store(MemTy::I32, l(args), at.index, l(index));
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        b.emit(Inst::Call {
            callee: read,
            args: vec![l(args), l(rp)],
            results: vec![],
        });
        self.refuse_read(&mut b, m, &ret, rp, "the slot was not read")?;
        let some = b.load(MemTy::U8, l(rp), po);
        let empty = b.un(UnOp::Eqz, ValTy::I32, l(some));
        b.if_(l(empty), |b| b.ret(none.clone()));
        let s = po + stack_po;
        match call {
            ItemCall::ItemIn => {
                let p = b.load(MemTy::I32, l(rp), s + kind_at);
                let n = b.load(MemTy::I32, l(rp), s + kind_at + 4);
                b.ret(vec![i32c(1), l(p), l(n)]);
            }
            _ => {
                let n = b.load(MemTy::I32, l(rp), s + count_at);
                let n = b.un(UnOp::ExtendU, ValTy::I32, l(n));
                b.ret(vec![l(n)]);
            }
        }
        Ok(b.finish())
    }

    /// The section's name and the index within it of slot number `slot` of the
    /// entity's bag (`values`: its handle, its lasting id, the slot), counting the
    /// sections of `containers.layout` in order, balance sections left out, as
    /// `inventory.take` counts them. A number that is no slot returns `none`.
    fn find_slot(
        &self,
        b: &mut FnBuilder,
        layout: &(patina_ir::Callee, patina_wasm::abi::CoreSig),
        ret: &wit_parser::Type,
        no_bag: &(Operand, Operand),
        values: [Local; 3],
        none: &[Operand],
    ) -> Result<(Local, Local, Local), String> {
        let [handle, id, slot] = values;
        let (po, ok, _) = self.types.result_payload(ret)?;
        let ok = ok.ok_or("`containers.layout` gives no layout")?;
        let (sections_off, sections) = self.types.field(&ok, "sections")?;
        let section = self.types.list_element(&sections)?;
        let section_size = self.types.size(&section);
        let (name_off, _) = self.types.field(&section, "name")?;
        let (slots_off, _) = self.types.field(&section, "slots")?;
        let (balance_off, _) = self.types.field(&section, "balance")?;
        // A slot number below zero, or past what an `u32` counts, is no slot.
        let negative = b.bin64(BinOp::LtS, l(slot), i64c(0));
        let huge = b.bin64(BinOp::GtS, l(slot), i64c(i64::from(u32::MAX)));
        let out_of = b.bin32(BinOp::Or, l(negative), l(huge));
        b.if_(l(out_of), |b| b.ret(none.to_vec()));
        let rp = Self::alloc(b, self.types.size(ret).max(16), 8);
        let mut args = self.root_container("layout", handle, id)?;
        args.push(l(rp));
        self.checked_read(&layout.1, &args, b)?;
        b.emit(Inst::Call {
            callee: layout.0.clone(),
            args,
            results: vec![],
        });
        let failed = b.load(MemTy::U8, l(rp), 0);
        b.if_(l(failed), |b| {
            b.call_fn(FAIL_HERE, vec![no_bag.0.clone(), no_bag.1.clone()], &[]);
        });
        let list = b.load(MemTy::I32, l(rp), po + sections_off);
        let count = b.load(MemTy::I32, l(rp), po + sections_off + 4);
        let left = b.un(UnOp::Wrap, ValTy::I64, l(slot));
        let left = b.set(ValTy::I32, Expr::Op(l(left)));
        let (name, name_len) = (b.local(ValTy::I32), b.local(ValTy::I32));
        let found = b.set(ValTy::I32, Expr::Op(i32c(0)));
        let i = b.set(ValTy::I32, Expr::Op(i32c(0)));
        b.loop_(|b| {
            let done = b.bin32(BinOp::GeS, l(i), l(count));
            b.emit(Inst::BrIf(l(done), 1));
            let at = b.bin32(BinOp::Mul, l(i), i32c(section_size as i32));
            let e = b.bin32(BinOp::Add, l(list), l(at));
            b.assign(i, Expr::Bin(BinOp::Add, ValTy::I32, l(i), i32c(1)));
            let balance = b.load(MemTy::U8, l(e), balance_off);
            let counted = b.un(UnOp::Eqz, ValTy::I32, l(balance));
            b.if_(l(counted), |b| {
                let slots = b.load(MemTy::I32, l(e), slots_off);
                let within = b.bin32(BinOp::LtU, l(left), l(slots));
                b.if_else(
                    l(within),
                    |b| {
                        let p = b.load(MemTy::I32, l(e), name_off);
                        let n = b.load(MemTy::I32, l(e), name_off + 4);
                        b.assign(name, Expr::Op(l(p)));
                        b.assign(name_len, Expr::Op(l(n)));
                        b.assign(found, Expr::Op(i32c(1)));
                        b.emit(Inst::Br(3));
                    },
                    |b| b.assign(left, Expr::Bin(BinOp::Sub, ValTy::I32, l(left), l(slots))),
                );
            });
            b.emit(Inst::Br(0));
        });
        let missing = b.un(UnOp::Eqz, ValTy::I32, l(found));
        b.if_(l(missing), |b| b.ret(none.to_vec()));
        Ok((name, name_len, left))
    }

    /// [`MAX_STACK`] or [`UNIQUE`]: `items.kind` of the key, one fact of its record.
    fn kind_fact_fn(&self, m: &mut Module, call: ItemCall) -> Result<Function, String> {
        let iface = format!("manifold:item/items@{}", self.resolved.version);
        let (callee, sig) = self.import(m, &iface, "kind")?;
        let ret = self.types.result_of(&iface, "kind")?;
        let (info_po, info) = self.types.option_payload(&ret)?;
        let (max_at, _) = self.types.field(&info, "max-stack")?;
        let (identity_at, identity) = self.types.field(&info, "identity")?;
        let unique = self.types.case(&identity, "unique")?;
        let lacks = Self::text(m, "the game has no item of that kind");
        let results = match call {
            ItemCall::MaxStack => vec![ValTy::I64],
            _ => vec![ValTy::I32],
        };
        let mut b = FnBuilder::new(call.glue(), vec![ValTy::I32, ValTy::I32], results);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(b.param(0)), l(b.param(1)), l(rp)];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let some = b.load(MemTy::U8, l(rp), 0);
        let none = b.un(UnOp::Eqz, ValTy::I32, l(some));
        b.if_(l(none), |b| {
            b.call_fn(FAIL_HERE, vec![lacks.0.clone(), lacks.1.clone()], &[]);
        });
        match call {
            ItemCall::MaxStack => {
                let n = b.load(MemTy::I32, l(rp), info_po + max_at);
                let n = b.un(UnOp::ExtendU, ValTy::I32, l(n));
                b.ret(vec![l(n)]);
            }
            _ => {
                let case = b.load(MemTy::U8, l(rp), info_po + identity_at);
                let is = b.bin32(BinOp::Eq, l(case), i32c(unique as i32));
                b.ret(vec![l(is)]);
            }
        }
        Ok(b.finish())
    }
}

/// Where `containers.read-slot`'s slot reference keeps what this module writes, in
/// the memory its arguments go in.
struct SlotRefAt {
    /// The record's size.
    size: u32,
    /// The container's host's case, and `entity`'s number.
    host: u32,
    entity_case: u32,
    /// The entity reference: its handle, then its lasting id.
    entity: u32,
    /// The section's name: where its text is, then its length.
    section: u32,
    /// The slot's address's case, and `index`'s number.
    slot: u32,
    index_case: u32,
    /// The index.
    index: u32,
}

impl SlotRefAt {
    fn of(g: &Glue<'_>, slot_ref: &wit_parser::Type) -> Result<Self, String> {
        let t = &g.types;
        let (container_at, container) = t.field(slot_ref, "container")?;
        let (host_at, host) = t.field(&container, "host")?;
        let (section, _) = t.field(slot_ref, "section")?;
        let (slot_at, slot) = t.field(slot_ref, "slot")?;
        let host = (container_at + host_at, host);
        Ok(Self {
            size: t.size(slot_ref).next_multiple_of(8),
            host: host.0,
            entity_case: t.case(&host.1, "entity")?,
            entity: host.0 + t.variant_payload(&host.1)?,
            section,
            slot: slot_at,
            index_case: t.case(&slot, "index")?,
            index: slot_at + t.variant_payload(&slot)?,
        })
    }
}
