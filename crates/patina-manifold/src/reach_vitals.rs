//! Vitals, effects and stats [stage 29: mod reach, batch 3]: `entity.effects`, the
//! effects in force on an entity; `entity.stat_base` and `stat_fraction`, the parts
//! of a stat beside its final value (`entity.stat`); `entity.stat_modifier`, the
//! value of a modifier the mod added; and the events of a hit stopped and of an
//! effect put on and ended (`vitals.damage_cancelled`, `attack_cancelled`,
//! `effect_applied`, `effect_ended`).
//!
//! Each read is one glue function over the engine's `manifold:entity/gameplay`
//! (`effects-of`, `read-stat-parts`, `stat-modifier`), made only when a mod calls
//! it: [`VitalsCall`] names it and the prelude target it lowers, and
//! [`Glue::vitals_fn`] builds it. Each event is one [`ReachEvent`]: its
//! `EntityEvent` record is read by [`Glue::reach_event`] and handed to the
//! components that hear it, whose handlers take as many of its values as they name.

use patina_host::schema::{Field, Ty as STy};
use patina_host::{BindingId, HostBundle};
use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};
use patina_link::codec::{Skips, read_varint32};

use crate::glue::{DispatchEvent, Frame, Glue, UseDispatch, dispatch_name};

/// `(entity) -> [ActiveEffect]`.
pub const EFFECTS: &str = "patina.host.entity.effects";
/// `(entity, stat) -> float?`: one per part, `patina.host.entity.stat_<part>`.
pub const STAT_PART: &str = "patina.host.entity.stat_";
/// `(entity, stat, change, key) -> float?`.
pub const STAT_MODIFIER: &str = "patina.host.entity.stat_modifier";

/// The prelude's `StatChange`, case for case: the engine's `stat-change` must name
/// the same cases in the same order, so a case's number is the engine's.
pub const STAT_CHANGES: [&str; 5] = ["flat", "increased", "more", "final", "override"];
/// The prelude's `EffectEnd`, case for case, against the engine's `EffectEndCause`.
pub const EFFECT_ENDS: [&str; 6] = [
    "expired", "replaced", "death", "cleansed", "removed", "trigger",
];

/// An `ActiveEffect` row of a Patina list: its flat values, eight bytes each
/// (`effect`'s key two, `level` and `stacks` one each, `left` a tag and seconds, `by`
/// a tag, handle and lasting id).
const EFFECT_ROW: i32 = 8 * 9;

/// A part of a stat beside its final value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatPart {
    /// The entity's own value, before its modifiers and effects.
    Base,
    /// A resource stat's current value over its maximum, 0 to 1.
    Fraction,
}

impl StatPart {
    /// The prelude's word, and the engine's `stat-part` case.
    fn word(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Fraction => "fraction",
        }
    }
}

/// One of the reads this module makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VitalsCall {
    Effects,
    StatPart(StatPart),
    StatModifier,
}

impl VitalsCall {
    /// The call a prelude binding's target names, if it is one of these.
    pub fn of_target(target: &str) -> Option<Self> {
        Some(match target {
            "Entity.effects" => Self::Effects,
            "guest:entity.stat_base" => Self::StatPart(StatPart::Base),
            "guest:entity.stat_fraction" => Self::StatPart(StatPart::Fraction),
            "Entity.stat_modifier" => Self::StatModifier,
            _ => return None,
        })
    }

    /// The glue function's name.
    pub fn glue(self) -> String {
        match self {
            Self::Effects => EFFECTS.into(),
            Self::StatPart(p) => format!("{STAT_PART}{}", p.word()),
            Self::StatModifier => STAT_MODIFIER.into(),
        }
    }

    /// The values the glue function takes, of the call's: the entity's handle alone
    /// (of its handle and lasting id), then the call's values, as written.
    pub fn args(self, args: Vec<Operand>) -> Vec<Operand> {
        let mut out: Vec<Operand> = args.iter().take(1).cloned().collect();
        out.extend(args.into_iter().skip(2));
        out
    }

    /// Whether code that computes only may make a `guest:` call of these: a read, in
    /// a mode the host admits for the functions it calls.
    pub fn reads(self, read_mode: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Self::StatPart(_) => {
                read_mode("manifold:entity/gameplay#read-stat-parts")
                    && read_mode("manifold:entity/gameplay#stat-id")
            }
            _ => false,
        }
    }
}

/// An entity event of this batch, heard by the components of the entity it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReachEvent {
    /// A hit on the entity was stopped before it did damage: the amount it carried,
    /// who dealt it, and why (the cancelling tag).
    DamageCancelled,
    /// A hit the entity dealt was stopped: the target, the amount, and why.
    AttackCancelled,
    /// An effect was put on the entity: which, its level, and who applied it.
    EffectApplied,
    /// An effect instance on the entity ended: which, and why.
    EffectEnded,
    /// An input of the I/O wiring reached a mod's component on the entity: the
    /// input, its value, who set it off and the component's key [stage 31: mod
    /// reach, batch 5].
    IoFired,
}

impl ReachEvent {
    pub const ALL: [Self; 5] = [
        Self::DamageCancelled,
        Self::AttackCancelled,
        Self::EffectApplied,
        Self::EffectEnded,
        Self::IoFired,
    ];

    /// The `host.json` event a prelude `host event` names.
    pub fn target(self) -> &'static str {
        match self {
            Self::DamageCancelled => "Entity.damage_cancelled",
            Self::AttackCancelled => "Entity.attack_cancelled",
            Self::EffectApplied => "Entity.effect_applied",
            Self::EffectEnded => "Entity.effect_ended",
            Self::IoFired => "Entity.io_fired",
        }
    }

    /// The dispatch's word.
    pub fn word(self) -> &'static str {
        self.target().trim_start_matches("Entity.")
    }

    /// Its `EntityEvent` variant.
    fn payload(self) -> &'static str {
        match self {
            Self::DamageCancelled => "DamageCancelled",
            Self::AttackCancelled => "AttackCancelled",
            Self::EffectApplied => "EffectApplied",
            Self::EffectEnded => "EffectEnded",
            Self::IoFired => "IoFired",
        }
    }

    /// The record's field naming the entity whose components hear it.
    fn hearer(self) -> &'static str {
        match self {
            Self::AttackCancelled => "attacker",
            _ => "target",
        }
    }

    /// Each of the handler's values' flat values, in the prelude's order.
    fn values(self) -> &'static [&'static [ValTy]] {
        const FLOAT: &[ValTy] = &[ValTy::F64];
        const INT: &[ValTy] = &[ValTy::I64];
        const KEY: &[ValTy] = &[ValTy::I32, ValTy::I32];
        const ENTITY: &[ValTy] = &[ValTy::I64, ValTy::I64];
        const MAYBE_ENTITY: &[ValTy] = &[ValTy::I32, ValTy::I64, ValTy::I64];
        const CASE: &[ValTy] = &[ValTy::I32];
        const IO_VALUE: &[ValTy] = &crate::reach_io::IO_VALUE;
        match self {
            // (input: string, value: IoValue, from: Entity?, component: string)
            Self::IoFired => &[KEY, IO_VALUE, MAYBE_ENTITY, KEY],
            // (amount: float, by: Entity?, why: Tag)
            Self::DamageCancelled => &[FLOAT, MAYBE_ENTITY, KEY],
            // (target: Entity, amount: float, why: Tag)
            Self::AttackCancelled => &[ENTITY, FLOAT, KEY],
            // (effect: Effect, level: int, by: Entity?)
            Self::EffectApplied => &[KEY, INT, MAYBE_ENTITY],
            // (effect: Effect, why: EffectEnd)
            Self::EffectEnded => &[KEY, CASE],
        }
    }

    /// The dispatch function's values after the entity's: every value's.
    pub fn flats(self) -> Vec<ValTy> {
        self.values()
            .iter()
            .flat_map(|v| v.iter().copied())
            .collect()
    }

    /// How many flat values a handler naming `named` of the values takes.
    pub fn handed(self, named: usize) -> usize {
        self.values().iter().take(named).map(|v| v.len()).sum()
    }
}

/// Each [`ReachEvent`] the prelude binds: its binding, its entity-channel bit and
/// its `EntityEvent` variant. An `effect_ended` binding needs the prelude's
/// `EffectEnd` to be the engine's `EffectEndCause` case for case.
pub fn resolve_events(
    bundle: &HostBundle,
    prelude: &patina_sema::HostPrelude,
) -> Result<Vec<(ReachEvent, BindingId, u32, u32)>, String> {
    let d = &bundle.description;
    let mut out = Vec::new();
    for event in ReachEvent::ALL {
        let Some(g) = prelude
            .events
            .iter()
            .find(|e| e.target.as_deref() == Some(event.target()))
        else {
            continue;
        };
        let ev = d.event("Entity", event.word())?;
        let variant = ev.payload.rsplit("::").next().unwrap_or(&ev.payload);
        if variant != event.payload() {
            return Err(format!(
                "`{}` is the engine's `{}`, not `EntityEvent::{}`",
                event.target(),
                ev.payload,
                event.payload()
            ));
        }
        if event == ReachEvent::EffectEnded {
            check_effect_ends(bundle, prelude)?;
        }
        if event == ReachEvent::IoFired {
            crate::reach_io::check_io_values(bundle, prelude)?;
        }
        out.push((
            event,
            g.id,
            ev.bit,
            bundle.schemas.variant("EntityEvent", variant)?.index,
        ));
    }
    Ok(out)
}

/// The prelude's `EffectEnd` and the engine's `EffectEndCause` name the same cases
/// in the same order, so a variant's number is the case's.
fn check_effect_ends(
    bundle: &HostBundle,
    prelude: &patina_sema::HostPrelude,
) -> Result<(), String> {
    let ours = prelude
        .enums
        .iter()
        .find(|e| e.name == "EffectEnd")
        .ok_or("the prelude has no `EffectEnd`")?;
    let theirs: Vec<String> = bundle
        .schemas
        .variants("EffectEndCause")?
        .iter()
        .map(|v| v.name.clone())
        .collect();
    let want: Vec<String> = ours
        .cases
        .iter()
        .map(|c| crate::bindings::camel(c))
        .collect();
    if theirs != want || ours.cases != EFFECT_ENDS {
        return Err(format!(
            "the engine's `EffectEndCause` is {theirs:?}, not the prelude's `EffectEnd` {:?}",
            ours.cases
        ));
    }
    Ok(())
}

impl Glue<'_> {
    fn gameplay_if(&self) -> String {
        format!("manifold:entity/gameplay@{}", self.resolved.version)
    }

    /// The function behind one of this module's lowerings.
    pub fn vitals_fn(&self, m: &mut Module, call: VitalsCall) -> Result<Function, String> {
        match call {
            VitalsCall::Effects => self.effects_fn(m),
            VitalsCall::StatPart(p) => self.stat_part_fn(m, p),
            VitalsCall::StatModifier => self.stat_modifier_fn(m),
        }
    }

    /// [`EFFECTS`]: `gameplay.effects-of` of the entity, each row turned into an
    /// `ActiveEffect`: its key, level, stacks, the time left in seconds at the world's
    /// tick rate (none: until removed) and its source. A refusal fails the run.
    fn effects_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = self.gameplay_if();
        let (callee, sig) = self.import(m, &iface, "effects-of")?;
        let ret = self.types.result_of(&iface, "effects-of")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let row = self
            .types
            .list_element(&ok.ok_or("`gameplay.effects-of` gives nothing")?)?;
        let entry = self.types.size(&row) as i32;
        let (effect_at, _) = self.types.field(&row, "effect")?;
        let (level_at, _) = self.types.field(&row, "level")?;
        let (stacks_at, _) = self.types.field(&row, "stacks")?;
        let (left_at, left) = self.types.field(&row, "remaining-ticks")?;
        let (left_po, _) = self.types.option_payload(&left)?;
        let (by_at, by) = self.types.field(&row, "source")?;
        let (by_po, by_ref) = self.types.option_payload(&by)?;
        let (handle_at, _) = self.types.field(&by_ref, "entity")?;
        let (id_at, _) = self.types.field(&by_ref, "id")?;
        let clock = format!("manifold:world/world-time@{}", self.resolved.version);
        let (rate_callee, rate_sig) = self.import(m, &clock, "tick-rate")?;

        let mut b = FnBuilder::new(EFFECTS, vec![ValTy::I64], vec![ValTy::I32, ValTy::I32]);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(b.param(0)), l(rp)];
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_read(&mut b, m, &ret, rp, "the effects were not read")?;
        let ptr = b.load(MemTy::I32, l(rp), po);
        let n = b.load(MemTy::I32, l(rp), po + 4);
        self.checked(&rate_sig, &[], &b)?;
        let rate = b.call(rate_callee, vec![], &[ValTy::I32])[0];
        let rate = b.un(UnOp::ExtendU, ValTy::I32, l(rate));
        let rate = b.un(UnOp::I64ToF64, ValTy::I64, l(rate));
        let bytes = b.bin32(BinOp::Mul, l(n), i32c(EFFECT_ROW));
        let out = b.call_fn(
            patina_ir::runtime::ALLOC,
            vec![l(bytes), i32c(8)],
            &[ValTy::I32],
        )[0];
        let i = b.set(ValTy::I32, Expr::Op(i32c(0)));
        b.loop_(|b| {
            let done = b.bin32(BinOp::GeS, l(i), l(n));
            b.emit(Inst::BrIf(l(done), 1));
            let k = b.bin32(BinOp::Mul, l(i), i32c(entry));
            let e = b.bin32(BinOp::Add, l(ptr), l(k));
            let k = b.bin32(BinOp::Mul, l(i), i32c(EFFECT_ROW));
            let r = b.bin32(BinOp::Add, l(out), l(k));
            // `effect`: its key's text and length.
            let at = b.load(MemTy::I32, l(e), effect_at);
            let len = b.load(MemTy::I32, l(e), effect_at + 4);
            b.store(MemTy::I32, l(r), 0, l(at));
            b.store(MemTy::I32, l(r), 8, l(len));
            // `level` (a `u8`) and `stacks` (a `u16`), as `int`s.
            let level = b.load(MemTy::U8, l(e), level_at);
            let level = b.un(UnOp::ExtendU, ValTy::I32, l(level));
            b.store(MemTy::I64, l(r), 16, l(level));
            let stacks = b.load(MemTy::I32, l(e), stacks_at);
            let stacks = b.bin32(BinOp::And, l(stacks), i32c(0xffff));
            let stacks = b.un(UnOp::ExtendU, ValTy::I32, l(stacks));
            b.store(MemTy::I64, l(r), 24, l(stacks));
            // `left`: a `time?`, the ticks over the world's rate.
            let some = b.load(MemTy::U8, l(e), left_at);
            let secs = b.set(ValTy::F64, Expr::Op(Operand::F64(0f64.to_bits())));
            b.if_(l(some), |b| {
                let ticks = b.load(MemTy::I64, l(e), left_at + left_po);
                let ticks = b.un(UnOp::I64ToF64, ValTy::I64, l(ticks));
                b.assign(secs, Expr::Bin(BinOp::DivS, ValTy::F64, l(ticks), l(rate)));
            });
            b.store(MemTy::I32, l(r), 32, l(some));
            b.store(MemTy::F64, l(r), 40, l(secs));
            // `by`: an `Entity?`, its tag, handle and lasting id.
            let some = b.load(MemTy::U8, l(e), by_at);
            let handle = b.set(ValTy::I64, Expr::Op(i64c(0)));
            let id = b.set(ValTy::I64, Expr::Op(i64c(0)));
            b.if_(l(some), |b| {
                b.assign(
                    handle,
                    Expr::Load {
                        ty: MemTy::I64,
                        addr: l(e),
                        offset: by_at + by_po + handle_at,
                    },
                );
                b.assign(
                    id,
                    Expr::Load {
                        ty: MemTy::I64,
                        addr: l(e),
                        offset: by_at + by_po + id_at,
                    },
                );
            });
            b.store(MemTy::I32, l(r), 48, l(some));
            b.store(MemTy::I64, l(r), 56, l(handle));
            b.store(MemTy::I64, l(r), 64, l(id));
            b.assign(i, Expr::Bin(BinOp::Add, ValTy::I32, l(i), i32c(1)));
            b.emit(Inst::Br(0));
        });
        b.ret(vec![l(out), l(n)]);
        Ok(b.finish())
    }

    /// The answer `(found, value)` of a `float?` from an `f32` at `at` that is NaN
    /// for none.
    fn maybe_float(b: &mut FnBuilder, at: Local) -> Vec<Operand> {
        let bits = b.load(MemTy::I32, l(at), 0);
        let v = b.un(UnOp::F32BitsToF64, ValTy::I32, l(bits));
        // NaN is the one value not equal to itself.
        let there = b.set(ValTy::I32, Expr::Bin(BinOp::Eq, ValTy::F64, l(v), l(v)));
        vec![l(there), l(v)]
    }

    /// [`STAT_PART`]`<part>`: the stat's id by its key (a key the game has no stat of
    /// fails the run), then `gameplay.read-stat-parts` of the one entity and stat,
    /// for `part`: none when the entity has no such stat or is gone.
    fn stat_part_fn(&self, m: &mut Module, part: StatPart) -> Result<Function, String> {
        let iface = self.gameplay_if();
        let (callee, sig) = self.import(m, &iface, "read-stat-parts")?;
        let ret = self.types.result_of(&iface, "read-stat-parts")?;
        let (po, _, _) = self.types.result_payload(&ret)?;
        let part_ty = self.types.param_of(&iface, "read-stat-parts", "part")?;
        let case = self.types.case(&part_ty, part.word())?;
        let ids = self.stat_id_parts(m)?;
        let name = VitalsCall::StatPart(part).glue();
        let mut b = FnBuilder::new(
            &name,
            vec![ValTy::I64, ValTy::I32, ValTy::I32],
            vec![ValTy::I32, ValTy::F64],
        );
        let (handle, key, len) = (b.param(0), b.param(1), b.param(2));
        let stat = self.stat_id(m, &mut b, &ids, key, len)?;
        let stat = b.un(UnOp::Wrap, ValTy::I64, l(stat));
        // One handle (eight bytes, little-endian) and one stat id.
        let ents = Self::alloc(&mut b, 8, 8);
        b.store(MemTy::I64, l(ents), 0, l(handle));
        let stats = Self::alloc(&mut b, 4, 4);
        b.store(MemTy::I32, l(stats), 0, l(stat));
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![
            l(ents),
            i32c(8),
            l(stats),
            i32c(1),
            i32c(case as i32),
            l(rp),
        ];
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(&mut b, m, &ret, rp, "the stat was not read")?;
        let at = b.load(MemTy::I32, l(rp), po);
        let n = b.load(MemTy::I32, l(rp), po + 4);
        let short = b.bin32(BinOp::LtU, l(n), i32c(4));
        b.if_(l(short), |b| {
            b.ret(vec![i32c(0), Operand::F64(0f64.to_bits())]);
        });
        let answer = Self::maybe_float(&mut b, at);
        b.ret(answer);
        Ok(b.finish())
    }

    /// [`STAT_MODIFIER`]: the stat's id by its key, then `gameplay.stat-modifier`
    /// of the entity for the stat, the change (a `StatChange` case, the engine's
    /// `stat-change` case of the same number) and the key's number (its 32-bit
    /// FNV-1a, as `add_stat_modifier` keys it): none when the mod has no such
    /// modifier there.
    fn stat_modifier_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = self.gameplay_if();
        let (callee, sig) = self.import(m, &iface, "stat-modifier")?;
        let ret = self.types.result_of(&iface, "stat-modifier")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let (some_po, _) = self
            .types
            .option_payload(&ok.ok_or("`gameplay.stat-modifier` gives nothing")?)?;
        let change_ty = self.types.param_of(&iface, "stat-modifier", "change")?;
        let cases: Vec<String> = self
            .types
            .cases(&change_ty)?
            .into_iter()
            .map(|c| c.0)
            .collect();
        if cases != STAT_CHANGES {
            return Err(format!(
                "the engine's `stat-change` is {cases:?}, not the prelude's `StatChange` {STAT_CHANGES:?}"
            ));
        }
        let ids = self.stat_id_parts(m)?;
        let mut b = FnBuilder::new(
            STAT_MODIFIER,
            vec![
                ValTy::I64,
                ValTy::I32,
                ValTy::I32,
                ValTy::I32,
                ValTy::I32,
                ValTy::I32,
            ],
            vec![ValTy::I32, ValTy::F64],
        );
        let (handle, key, len, change) = (b.param(0), b.param(1), b.param(2), b.param(3));
        let (name, name_len) = (b.param(4), b.param(5));
        let stat = self.stat_id(m, &mut b, &ids, key, len)?;
        let stat = b.un(UnOp::Wrap, ValTy::I64, l(stat));
        let hash = crate::reach_ops::fnv32(&mut b, name, name_len);
        let hash = b.un(UnOp::Wrap, ValTy::I64, l(hash));
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(handle), l(stat), l(change), l(hash), l(rp)];
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(&mut b, m, &ret, rp, "the stat's modifier was not read")?;
        let some = b.load(MemTy::U8, l(rp), po);
        let v = b.set(ValTy::F64, Expr::Op(Operand::F64(0f64.to_bits())));
        b.if_(l(some), |b| {
            let bits = b.load(MemTy::I32, l(rp), po + some_po);
            b.assign(v, Expr::Un(UnOp::F32BitsToF64, ValTy::I32, l(bits)));
        });
        b.ret(vec![l(some), l(v)]);
        Ok(b.finish())
    }

    /// The records of the [`ReachEvent`]s a component hears: each event, its
    /// `EntityEvent` variant and its fields.
    pub(crate) fn reach_records(
        &self,
        dispatches: &[UseDispatch<'_>],
    ) -> Result<Vec<(ReachEvent, u32, Vec<Field>)>, String> {
        let mut out = Vec::new();
        for (event, ..) in &self.resolved.reach_events {
            if !dispatches
                .iter()
                .any(|d| d.event == DispatchEvent::Reach(*event))
            {
                continue;
            }
            let v = self
                .bundle
                .schemas
                .variant("EntityEvent", event.payload())?;
            let patina_host::schema::Payload::Struct(fields) = &v.payload else {
                return Err(format!(
                    "`EntityEvent::{}` carries no fields",
                    event.payload()
                ));
            };
            out.push((*event, v.index, fields.clone()));
        }
        Ok(out)
    }

    /// An `Option<EntityRef>` at `p`: its tag, handle and lasting id (zeros for
    /// none).
    fn maybe_entity(
        &self,
        b: &mut FnBuilder,
        inner: &STy,
        p: Local,
        skips: &mut Skips<'_>,
    ) -> Result<Vec<Local>, String> {
        let STy::Ref(r) = inner else {
            return Err("an optional entity that is not an entity reference".into());
        };
        let tag = b.load(MemTy::U8, l(p), 0);
        b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(1)));
        let h = b.set(ValTy::I64, Expr::Op(i64c(0)));
        let id = b.set(ValTy::I64, Expr::Op(i64c(0)));
        let mut failed = None;
        b.if_(l(tag), |b| match self.entity_ref(b, r, p, skips) {
            Ok((x, y)) => {
                b.assign(h, Expr::Op(l(x)));
                b.assign(id, Expr::Op(l(y)));
            }
            Err(e) => failed = Some(e),
        });
        match failed {
            Some(e) => Err(e),
            None => Ok(vec![tag, h, id]),
        }
    }

    /// A [`ReachEvent`]'s record at `p`: the entity whose components hear it, then
    /// the handler's values in the prelude's order (an `f32` as a `float`, a key's
    /// text and length, an optional entity as its tag, handle and lasting id, a `u8`
    /// level as an `int`, the end's cause by its variant's number); the rest skipped.
    /// Each component's dispatch of the event run on that entity.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn reach_event(
        &self,
        b: &mut FnBuilder,
        event: ReachEvent,
        fields: &[Field],
        p: Local,
        handle: Local,
        dispatches: &[UseDispatch<'_>],
        frames: &[Frame<'_>],
        skips: &mut Skips<'_>,
    ) -> Result<(), String> {
        use ReachEvent as E;
        let mut hearer = None;
        // The values by their place among the handler's.
        let mut values: Vec<Option<Vec<Local>>> = vec![None; event.values().len()];
        for f in fields {
            let place = match (event, f.name.as_str()) {
                (_, n) if n == event.hearer() => {
                    let STy::Ref(r) = &f.ty else {
                        return Err(format!("`{n}` is not an entity reference"));
                    };
                    hearer = Some(self.entity_ref(b, r, p, skips)?);
                    continue;
                }
                (E::DamageCancelled, "amount") | (E::AttackCancelled, "amount") => {
                    let at = usize::from(event == E::AttackCancelled);
                    let bits = b.load(MemTy::I32, l(p), 0);
                    b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(4)));
                    let v = b.un(UnOp::F32BitsToF64, ValTy::I32, l(bits));
                    Some((at, vec![v]))
                }
                (E::DamageCancelled, "attacker") | (E::EffectApplied, "source") => {
                    let STy::Option(inner) = &f.ty else {
                        return Err(format!("`{}` is not optional", f.name));
                    };
                    let at = if event == E::DamageCancelled { 1 } else { 2 };
                    Some((at, self.maybe_entity(b, inner, p, skips)?))
                }
                (E::AttackCancelled, "target") => {
                    let STy::Ref(r) = &f.ty else {
                        return Err("`target` is not an entity reference".into());
                    };
                    let (h, id) = self.entity_ref(b, r, p, skips)?;
                    Some((0, vec![h, id]))
                }
                (E::DamageCancelled | E::AttackCancelled, "reason")
                | (E::EffectApplied | E::EffectEnded, "effect") => {
                    let at = match event {
                        E::DamageCancelled | E::AttackCancelled => 2,
                        _ => 0,
                    };
                    let len = read_varint32(b, p);
                    let text = b.set(ValTy::I32, Expr::Op(l(p)));
                    b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), l(len)));
                    Some((at, vec![text, len]))
                }
                (E::EffectApplied, "level") => {
                    let level = b.load(MemTy::U8, l(p), 0);
                    b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(1)));
                    Some((1, vec![b.un(UnOp::ExtendU, ValTy::I32, l(level))]))
                }
                (E::EffectEnded, "cause") => Some((1, vec![read_varint32(b, p)])),
                (E::IoFired, "input" | "component") => {
                    let at = if f.name == "input" { 0 } else { 3 };
                    let len = read_varint32(b, p);
                    let text = b.set(ValTy::I32, Expr::Op(l(p)));
                    b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), l(len)));
                    Some((at, vec![text, len]))
                }
                (E::IoFired, "value") => Some((1, self.read_io_arg(b, p, skips)?)),
                (E::IoFired, "from") => {
                    let STy::Option(inner) = &f.ty else {
                        return Err("`from` is not optional".into());
                    };
                    Some((2, self.maybe_entity(b, inner, p, skips)?))
                }
                _ => None,
            };
            match place {
                Some((at, v)) => values[at] = Some(v),
                None => skips.skip(b, &f.ty, p),
            }
        }
        let hearer =
            hearer.ok_or_else(|| format!("a `{}` event lacks its entity", event.word()))?;
        let mut args = vec![l(handle), l(hearer.0), l(hearer.1), i64c(0), i64c(0)];
        for v in values {
            let v =
                v.ok_or_else(|| format!("a `{}` event lacks one of its values", event.word()))?;
            args.extend(v.into_iter().map(l));
        }
        for d in dispatches
            .iter()
            .filter(|d| d.event == DispatchEvent::Reach(event))
        {
            b.call_fn(
                &dispatch_name(&frames[d.component], &d.event),
                args.clone(),
                &[],
            );
        }
        Ok(())
    }
}
