//! Where a creature can stand and go, who draws or sees a place, a creature's home,
//! and game rules [stage 27: mod reach, batch 1]: `world.can_stand`,
//! `nearest_standable`, `reachable`, `entity.home`, `leash`, `world.watchers`,
//! `seen_by`, and `world.rule_on`/`rule_int`/`rule_float`/`rule_text` with their
//! `set_rule_…` and `reset_rule`.
//!
//! Each is one glue function over the engine's `manifold:entity/nav`, `entity`,
//! `manifold:world/game-rules` or `game-rule-writes`, made only when a mod calls it:
//! [`NavCall`] names it and the prelude target it lowers, and [`Glue::nav_fn`] builds
//! it. A navigation read names a prefab: the glue asks the engine which locomotion
//! profile the prefab moves with, so a script says "a walker could stand here", not a
//! profile's key. Every read is the run's world's.

use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};

use crate::glue::{Glue, fill};
use crate::glue_ext::FAIL_HERE;

/// `(x, y, z, prefab) -> bool`.
pub const CAN_STAND: &str = "patina.host.world.can_stand";
/// `(x, y, z, prefab, within) -> Vec3?`.
pub const NEAREST_STANDABLE: &str = "patina.host.world.nearest_standable";
/// `(from, to, prefab) -> Reach`.
pub const REACHABLE: &str = "patina.host.world.reachable";
/// `(entity) -> Vec3?`: the home's anchor.
pub const ENTITY_HOME: &str = "patina.host.entity.home";
/// `(entity) -> int`: the home's radius, 0 for none.
pub const ENTITY_LEASH: &str = "patina.host.entity.leash";
/// `(x, y, z, within) -> [Player]`.
pub const WATCHERS: &str = "patina.host.world.watchers";
/// `(x, y, z, cone: angle?) -> [Player]`.
pub const SEEN_BY: &str = "patina.host.world.seen_by";
/// `(key) -> value`: one per kind, `patina.host.world.rule.<kind>`.
pub const RULE: &str = "patina.host.world.rule.";
/// `(key, value)`: one per kind, `patina.host.world.set_rule.<kind>`.
pub const SET_RULE: &str = "patina.host.world.set_rule.";
/// `(key)`.
pub const RESET_RULE: &str = "patina.host.world.reset_rule";

/// Which of a rule's values a read or a write takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleKind {
    /// A `Bool` rule: `bool`.
    On,
    /// An `Int` rule: `int`.
    Int,
    /// A `Float` rule: `float` (an `Int` rule reads as one too).
    Float,
    /// A `String`, `Key` or `Enum` rule: `string`.
    Text,
}

impl RuleKind {
    fn word(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Int => "int",
            Self::Float => "float",
            Self::Text => "text",
        }
    }

    fn of(word: &str) -> Option<Self> {
        Some(match word {
            "on" => Self::On,
            "int" => Self::Int,
            "float" => Self::Float,
            "text" => Self::Text,
            _ => return None,
        })
    }

    /// The value's core values.
    fn flat(self) -> Vec<ValTy> {
        match self {
            Self::On => vec![ValTy::I32],
            Self::Int => vec![ValTy::I64],
            Self::Float => vec![ValTy::F64],
            Self::Text => vec![ValTy::I32, ValTy::I32],
        }
    }
}

/// One of the calls this module makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavCall {
    CanStand,
    NearestStandable,
    Reachable,
    Home,
    Leash,
    Watchers,
    SeenBy,
    Rule(RuleKind),
    SetRule(RuleKind),
    ResetRule,
}

impl NavCall {
    /// The call a prelude binding's target names, if it is one of these.
    pub fn of_target(target: &str) -> Option<Self> {
        Some(match target {
            "World.can_stand" => Self::CanStand,
            "World.nearest_standable" => Self::NearestStandable,
            "World.reachable" => Self::Reachable,
            "Entity.home" => Self::Home,
            "guest:entity.leash" => Self::Leash,
            "World.watchers" => Self::Watchers,
            "World.seen_by" => Self::SeenBy,
            "World.reset_rule" => Self::ResetRule,
            t => {
                if let Some(kind) = t.strip_prefix("guest:world.rule_") {
                    Self::Rule(RuleKind::of(kind)?)
                } else {
                    Self::SetRule(RuleKind::of(t.strip_prefix("guest:world.set_rule_")?)?)
                }
            }
        })
    }

    /// The glue function's name.
    pub fn glue(self) -> String {
        match self {
            Self::CanStand => CAN_STAND.into(),
            Self::NearestStandable => NEAREST_STANDABLE.into(),
            Self::Reachable => REACHABLE.into(),
            Self::Home => ENTITY_HOME.into(),
            Self::Leash => ENTITY_LEASH.into(),
            Self::Watchers => WATCHERS.into(),
            Self::SeenBy => SEEN_BY.into(),
            Self::Rule(k) => format!("{RULE}{}", k.word()),
            Self::SetRule(k) => format!("{SET_RULE}{}", k.word()),
            Self::ResetRule => RESET_RULE.into(),
        }
    }

    /// The values the glue function takes, of the call's: an entity is its handle
    /// alone; the world is nothing; the rest, as written.
    pub fn args(self, args: Vec<Operand>) -> Vec<Operand> {
        match self {
            Self::Home | Self::Leash => args.into_iter().take(1).collect(),
            _ => args,
        }
    }

    /// Whether code that computes only may make a `guest:` call of these: a read, in
    /// a mode the host admits for the functions it calls.
    pub fn reads(self, read_mode: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Self::Leash => read_mode("manifold:entity/nav#home-of"),
            Self::Rule(_) => read_mode("manifold:world/game-rules#rule"),
            _ => false,
        }
    }
}

/// A navigation read's error words where a run fails.
const NO_PREFAB: &str = "this world has no such prefab";
const NO_PROFILE: &str = "the prefab moves under no locomotion profile";

impl Glue<'_> {
    fn nav_if(&self) -> String {
        format!("manifold:entity/nav@{}", self.resolved.version)
    }

    fn rules_if(&self, writes: bool) -> String {
        let name = if writes {
            "game-rule-writes"
        } else {
            "game-rules"
        };
        format!("manifold:world/{name}@{}", self.resolved.version)
    }

    /// The function behind one of this module's lowerings.
    pub fn nav_fn(&self, m: &mut Module, call: NavCall) -> Result<Function, String> {
        match call {
            NavCall::CanStand => self.can_stand_fn(m),
            NavCall::NearestStandable => self.nearest_standable_fn(m),
            NavCall::Reachable => self.reachable_fn(m),
            NavCall::Home => self.home_fn(m, false),
            NavCall::Leash => self.home_fn(m, true),
            NavCall::Watchers => self.watchers_fn(m, false),
            NavCall::SeenBy => self.watchers_fn(m, true),
            NavCall::Rule(kind) => self.rule_fn(m, kind),
            NavCall::SetRule(kind) => self.set_rule_fn(m, Some(kind)),
            NavCall::ResetRule => self.set_rule_fn(m, None),
        }
    }

    /// Fail the run with `why` when `cond` holds.
    fn fail_when(m: &mut Module, b: &mut FnBuilder, cond: Local, why: &str) {
        let (at, len) = Self::text(m, why);
        b.if_(l(cond), |b| {
            b.call_fn(FAIL_HERE, vec![at, len], &[]);
        });
    }

    /// The locomotion profile prefab `key` moves with, as a string's pointer and
    /// length: `entity.archetype-id`, then `nav.profile-of`. A prefab this world
    /// hasn't, or one that moves under no profile, fails the run.
    fn prefab_profile(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        key: Local,
        len: Local,
    ) -> Result<(Local, Local), String> {
        let entity = self.entity_if();
        let (archetype, archetype_sig) = self.import(m, &entity, "archetype-id")?;
        let aret = self.types.result_of(&entity, "archetype-id")?;
        let (apo, aok, _) = self.types.result_payload(&aret)?;
        let (aopt_po, _) = self
            .types
            .option_payload(&aok.ok_or("archetype-id gives nothing")?)?;
        let ar = Self::alloc(b, self.types.size(&aret).max(16), 8);
        let args = vec![l(key), l(len), l(ar)];
        self.checked_read(&archetype_sig, &args, b)?;
        b.emit(Inst::Call {
            callee: archetype,
            args,
            results: vec![],
        });
        let bad = b.load(MemTy::U8, l(ar), 0);
        let some = b.load(MemTy::U8, l(ar), apo);
        let fine = b.un(UnOp::Eqz, ValTy::I32, l(bad));
        let known = b.bin32(BinOp::And, l(fine), l(some));
        let unknown = b.un(UnOp::Eqz, ValTy::I32, l(known));
        Self::fail_when(m, b, unknown, NO_PREFAB);
        let dense = b.load(MemTy::I32, l(ar), apo + aopt_po);
        let nav = self.nav_if();
        let (profile_of, sig) = self.import(m, &nav, "profile-of")?;
        let pret = self.types.result_of(&nav, "profile-of")?;
        let (spo, _) = self.types.option_payload(&pret)?;
        let rp = Self::alloc(b, self.types.size(&pret).max(16), 8);
        let args = vec![l(dense), l(rp)];
        self.checked(&sig, &args, b)?;
        b.emit(Inst::Call {
            callee: profile_of,
            args,
            results: vec![],
        });
        let some = b.load(MemTy::U8, l(rp), 0);
        let none = b.un(UnOp::Eqz, ValTy::I32, l(some));
        Self::fail_when(m, b, none, NO_PROFILE);
        let ptr = b.load(MemTy::I32, l(rp), spo);
        let plen = b.load(MemTy::I32, l(rp), spo + 4);
        Ok((ptr, plen))
    }

    /// A place's cell: each coordinate rounded down, as an `s32`.
    fn cell_of(b: &mut FnBuilder, v: Local) -> Local {
        let down = b.un(UnOp::FFloor, ValTy::F64, l(v));
        let wide = b.un(UnOp::F64ToI64, ValTy::F64, l(down));
        b.un(UnOp::Wrap, ValTy::I64, l(wide))
    }

    /// Call `func` of `iface` with `args` and the answer's pointer, read as a
    /// reading: past a tick's limit in a timer's run, `nothing`; any other refusal
    /// fails the run saying `what`. Where the answer's payload starts.
    #[allow(clippy::too_many_arguments)]
    fn read_call(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        iface: &str,
        func: &str,
        mut args: Vec<Operand>,
        what: &str,
        nothing: Vec<Operand>,
    ) -> Result<(Local, wit_parser::Type), String> {
        let (callee, sig) = self.import(m, iface, func)?;
        let ret = self.types.result_of(iface, func)?;
        let rp = Self::alloc(b, self.types.size(&ret).max(16), 8);
        args.push(l(rp));
        self.checked_read(&sig, &args, b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.tick_limit(b, m, &ret, rp, None, nothing)?;
        self.refuse_read(b, m, &ret, rp, what)?;
        Ok((rp, ret))
    }

    /// [`CAN_STAND`]: `nav.is-standable` of the place's cell, for the prefab's
    /// profile.
    fn can_stand_fn(&self, m: &mut Module) -> Result<Function, String> {
        let mut b = FnBuilder::new(
            CAN_STAND,
            vec![ValTy::F64, ValTy::F64, ValTy::F64, ValTy::I32, ValTy::I32],
            vec![ValTy::I32],
        );
        let (key, len) = (b.param(3), b.param(4));
        let (ptr, plen) = self.prefab_profile(m, &mut b, key, len)?;
        let (hi, lo) = self.run_space(m, &mut b);
        let mut args = vec![l(hi), l(lo)];
        for i in 0..3 {
            let v = b.param(i);
            args.push(l(Self::cell_of(&mut b, v)));
        }
        args.extend([l(ptr), l(plen)]);
        let (rp, ret) = self.read_call(
            m,
            &mut b,
            &self.nav_if(),
            "is-standable",
            args,
            "whether a body can stand there was not read",
            vec![i32c(0)],
        )?;
        let (po, _, _) = self.types.result_payload(&ret)?;
        let v = b.load(MemTy::U8, l(rp), po);
        b.ret(vec![l(v)]);
        Ok(b.finish())
    }

    /// [`NEAREST_STANDABLE`]: `nav.nearest-standable` around the place, `within`
    /// cells (0 to 255 asked; the engine takes at most 4): the cell's middle at its
    /// floor, or none.
    fn nearest_standable_fn(&self, m: &mut Module) -> Result<Function, String> {
        let mut b = FnBuilder::new(
            NEAREST_STANDABLE,
            vec![
                ValTy::F64,
                ValTy::F64,
                ValTy::F64,
                ValTy::I32,
                ValTy::I32,
                ValTy::I64,
            ],
            vec![ValTy::I32, ValTy::F64, ValTy::F64, ValTy::F64],
        );
        let (key, len) = (b.param(3), b.param(4));
        let (ptr, plen) = self.prefab_profile(m, &mut b, key, len)?;
        let (hi, lo) = self.run_space(m, &mut b);
        let within = b.set(ValTy::I64, Expr::Op(l(b.param(5))));
        let below = b.bin64(BinOp::LtS, l(within), i64c(0));
        b.if_(l(below), |b| b.assign(within, Expr::Op(i64c(0))));
        let above = b.bin64(BinOp::GtS, l(within), i64c(255));
        b.if_(l(above), |b| b.assign(within, Expr::Op(i64c(255))));
        let radius = b.un(UnOp::Wrap, ValTy::I64, l(within));
        let mut args = vec![l(hi), l(lo)];
        args.extend((0..3).map(|i| l(b.param(i))));
        args.extend([l(ptr), l(plen), l(radius)]);
        let zero = Operand::F64(0f64.to_bits());
        let nothing = vec![i32c(0), zero.clone(), zero.clone(), zero.clone()];
        let (rp, ret) = self.read_call(
            m,
            &mut b,
            &self.nav_if(),
            "nearest-standable",
            args,
            "the nearest standing place was not read",
            nothing,
        )?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let (opo, cell) = self
            .types
            .option_payload(&ok.ok_or("nearest-standable gives nothing")?)?;
        let at: Vec<u32> = ["x", "y", "z"]
            .iter()
            .map(|f| self.types.field(&cell, f).map(|(o, _)| po + opo + o))
            .collect::<Result<_, _>>()?;
        let some = b.load(MemTy::U8, l(rp), po);
        let out: Vec<Local> = (0..3)
            .map(|_| b.set(ValTy::F64, Expr::Op(zero.clone())))
            .collect();
        b.if_(l(some), |b| {
            for (k, (&o, &v)) in at.iter().zip(&out).enumerate() {
                let c = b.load(MemTy::I32, l(rp), o);
                let c = b.un(UnOp::ExtendS, ValTy::I32, l(c));
                let c = b.un(UnOp::I64ToF64, ValTy::I64, l(c));
                // The middle of the cell across, its floor up.
                let half = if k == 1 { 0.0 } else { 0.5 };
                b.assign(
                    v,
                    Expr::Bin(
                        BinOp::Add,
                        ValTy::F64,
                        l(c),
                        Operand::F64(f64::to_bits(half)),
                    ),
                );
            }
        });
        b.ret(vec![l(some), l(out[0]), l(out[1]), l(out[2])]);
        Ok(b.finish())
    }

    /// [`REACHABLE`]: `nav.reachable` between the two places, for the prefab's
    /// profile: the prelude's `Reach` case, which names the engine's in its order.
    fn reachable_fn(&self, m: &mut Module) -> Result<Function, String> {
        let nav = self.nav_if();
        let ret = self.types.result_of(&nav, "reachable")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let reach = ok.ok_or("reachable gives nothing")?;
        for (i, case) in ["yes", "no", "unknown"].iter().enumerate() {
            if self.types.case(&reach, case)? != i as u32 {
                return Err(format!(
                    "the engine's `reach` puts `{case}` elsewhere than the prelude's `Reach`"
                ));
            }
        }
        let mut params = vec![ValTy::F64; 6];
        params.extend([ValTy::I32, ValTy::I32]);
        let mut b = FnBuilder::new(REACHABLE, params, vec![ValTy::I32]);
        let (key, len) = (b.param(6), b.param(7));
        let (ptr, plen) = self.prefab_profile(m, &mut b, key, len)?;
        let (hi, lo) = self.run_space(m, &mut b);
        let mut args = vec![l(hi), l(lo)];
        args.extend((0..6).map(|i| l(b.param(i))));
        args.extend([l(ptr), l(plen)]);
        // Past a timer's tick limit, not known.
        let (rp, _) = self.read_call(
            m,
            &mut b,
            &nav,
            "reachable",
            args,
            "whether the way is open was not read",
            vec![i32c(2)],
        )?;
        let v = b.load(MemTy::U8, l(rp), po);
        b.ret(vec![l(v)]);
        Ok(b.finish())
    }

    /// [`ENTITY_HOME`] (`radius` false: the anchor cell's middle at its floor, or
    /// none) or [`ENTITY_LEASH`] (its radius, 0 for none): `nav.home-of`.
    fn home_fn(&self, m: &mut Module, radius: bool) -> Result<Function, String> {
        let nav = self.nav_if();
        let (home_of, sig) = self.import(m, &nav, "home-of")?;
        let ret = self.types.result_of(&nav, "home-of")?;
        let (hpo, home) = self.types.option_payload(&ret)?;
        let (anchor_at, anchor) = self.types.field(&home, "anchor")?;
        let (radius_at, _) = self.types.field(&home, "radius")?;
        let (name, results) = match radius {
            true => (ENTITY_LEASH, vec![ValTy::I64]),
            false => (
                ENTITY_HOME,
                vec![ValTy::I32, ValTy::F64, ValTy::F64, ValTy::F64],
            ),
        };
        let mut b = FnBuilder::new(name, vec![ValTy::I64], results);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(b.param(0)), l(rp)];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee: home_of,
            args,
            results: vec![],
        });
        let some = b.load(MemTy::U8, l(rp), 0);
        if radius {
            let r = b.set(ValTy::I64, Expr::Op(i64c(0)));
            b.if_(l(some), |b| {
                let v = b.load(MemTy::I32, l(rp), hpo + radius_at);
                let v = b.bin32(BinOp::And, l(v), i32c(0xFFFF));
                b.assign(r, Expr::Un(UnOp::ExtendU, ValTy::I32, l(v)));
            });
            b.ret(vec![l(r)]);
            return Ok(b.finish());
        }
        let zero = Operand::F64(0f64.to_bits());
        let out: Vec<Local> = (0..3)
            .map(|_| b.set(ValTy::F64, Expr::Op(zero.clone())))
            .collect();
        let at: Vec<u32> = ["x", "y", "z"]
            .iter()
            .map(|f| {
                self.types
                    .field(&anchor, f)
                    .map(|(o, _)| hpo + anchor_at + o)
            })
            .collect::<Result<_, _>>()?;
        b.if_(l(some), |b| {
            for (k, (&o, &v)) in at.iter().zip(&out).enumerate() {
                let c = b.load(MemTy::I32, l(rp), o);
                let c = b.un(UnOp::ExtendS, ValTy::I32, l(c));
                let c = b.un(UnOp::I64ToF64, ValTy::I64, l(c));
                let half = if k == 1 { 0.0 } else { 0.5 };
                b.assign(
                    v,
                    Expr::Bin(
                        BinOp::Add,
                        ValTy::F64,
                        l(c),
                        Operand::F64(f64::to_bits(half)),
                    ),
                );
            }
        });
        b.ret(vec![l(some), l(out[0]), l(out[1]), l(out[2])]);
        Ok(b.finish())
    }

    /// An `f32` for a core slot of type `slot`: itself, or its bits where the
    /// canonical ABI joins it with an integer.
    fn f32_slot(b: &mut FnBuilder, v: Local, slot: ValTy) -> Operand {
        match slot {
            ValTy::F32 => l(b.un(UnOp::F64ToF32, ValTy::F64, l(v))),
            ValTy::I32 => l(b.un(UnOp::F64ToF32Bits, ValTy::F64, l(v))),
            ValTy::I64 => {
                let bits = b.un(UnOp::F64ToF32Bits, ValTy::F64, l(v));
                l(b.un(UnOp::ExtendU, ValTy::I32, l(bits)))
            }
            _ => l(v),
        }
    }

    /// [`WATCHERS`] (`seen` false: the players whose clients draw a sphere of
    /// `within` around the place) or [`SEEN_BY`] (those who see the place, in their
    /// view cone or one of the angle given): `entity.watchers` or `entity.seen-by`
    /// in the run's world, as a list of players (each body 0 for a player without
    /// one).
    fn watchers_fn(&self, m: &mut Module, seen: bool) -> Result<Function, String> {
        let iface = self.entity_if();
        let func = if seen { "seen-by" } else { "watchers" };
        let (callee, sig) = self.import(m, &iface, func)?;
        let ret = self.types.result_of(&iface, func)?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let entry = self
            .types
            .list_element(&ok.ok_or("watchers gives nothing")?)?;
        let entry_size = self.types.size(&entry) as i32;
        let at = self.entry_at(&entry)?;
        let row = patina_ir::lower::list_stride(self.player) as i32;
        let params = match seen {
            true => vec![ValTy::F64, ValTy::F64, ValTy::F64, ValTy::I32, ValTy::F64],
            false => vec![ValTy::F64; 4],
        };
        let name = if seen { SEEN_BY } else { WATCHERS };
        let mut b = FnBuilder::new(name, params, vec![ValTy::I32, ValTy::I32]);
        let (hi, lo) = self.run_space(m, &mut b);
        let mut values = vec![l(hi), l(lo)];
        if seen {
            values.extend((0..3).map(|i| l(b.param(i))));
            // The cone, in degrees, when one is given.
            values.push(l(b.param(3)));
            let degrees = b.set(
                ValTy::F64,
                Expr::Bin(
                    BinOp::Mul,
                    ValTy::F64,
                    l(b.param(4)),
                    Operand::F64((180.0 / std::f64::consts::PI).to_bits()),
                ),
            );
            let slot = sig.params.get(6).copied().unwrap_or(ValTy::F32);
            values.push(Self::f32_slot(&mut b, degrees, slot));
        } else {
            let shape = self.types.param_of(&iface, func, "shape")?;
            let sphere = self.types.case(&shape, "sphere")?;
            values.push(i32c(sphere as i32));
            values.extend((0..3).map(|i| l(b.param(i))));
            let slot = sig.params.get(6).copied().unwrap_or(ValTy::F32);
            let within = b.param(3);
            values.push(Self::f32_slot(&mut b, within, slot));
        }
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let mut args = fill(values, &sig.params[..sig.params.len().saturating_sub(1)]);
        args.push(l(rp));
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.tick_limit(&mut b, m, &ret, rp, None, vec![i32c(0), i32c(0)])?;
        let what = match seen {
            true => "who sees the place was not read",
            false => "who draws the place was not read",
        };
        self.refuse_read(&mut b, m, &ret, rp, what)?;
        let ptr = b.load(MemTy::I32, l(rp), po);
        let n = b.load(MemTy::I32, l(rp), po + 4);
        let bytes = b.bin32(BinOp::Mul, l(n), i32c(row));
        let out = b.call_fn(
            patina_ir::runtime::ALLOC,
            vec![l(bytes), i32c(8)],
            &[ValTy::I32],
        )[0];
        let i = b.set(ValTy::I32, Expr::Op(i32c(0)));
        b.loop_(|b| {
            let done = b.bin32(BinOp::GeS, l(i), l(n));
            b.emit(Inst::BrIf(l(done), 1));
            let k = b.bin32(BinOp::Mul, l(i), i32c(entry_size));
            let e = b.bin32(BinOp::Add, l(ptr), l(k));
            let k = b.bin32(BinOp::Mul, l(i), i32c(row));
            let r = b.bin32(BinOp::Add, l(out), l(k));
            let (ent, eid) = crate::world::body_of_entry(b, e, at);
            let vals = [
                b.load(MemTy::I64, l(e), at.peer),
                b.load(MemTy::I64, l(e), at.high),
                b.load(MemTy::I64, l(e), at.low),
                ent,
                eid,
            ];
            for (k, v) in vals.into_iter().enumerate() {
                b.store(MemTy::I64, l(r), 8 * k as u32, l(v));
            }
            b.assign(i, Expr::Bin(BinOp::Add, ValTy::I32, l(i), i32c(1)));
            b.emit(Inst::Br(0));
        });
        b.ret(vec![l(out), l(n)]);
        Ok(b.finish())
    }

    /// The rule's world value `game-rules.rule` answers, as `kind` reads it: a
    /// value of another kind, or none, reads as false, 0, 0.0 or "" (an `Int`
    /// rule reads as a `float` too).
    fn rule_fn(&self, m: &mut Module, kind: RuleKind) -> Result<Function, String> {
        let iface = self.rules_if(false);
        let (callee, sig) = self.import(m, &iface, "rule")?;
        let ret = self.types.result_of(&iface, "rule")?;
        let (vpo, value) = self.types.option_payload(&ret)?;
        let payload = vpo + self.types.variant_payload(&value)?;
        let case = |name: &str| self.types.case(&value, name).map(|c| i32c(c as i32));
        let name = NavCall::Rule(kind).glue();
        let mut b = FnBuilder::new(&name, vec![ValTy::I32, ValTy::I32], kind.flat());
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        // The world's value: no space.
        let values = vec![i32c(0), i64c(0), i64c(0), l(b.param(0)), l(b.param(1))];
        let mut args = fill(values, &sig.params[..sig.params.len().saturating_sub(1)]);
        args.push(l(rp));
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let some = b.load(MemTy::U8, l(rp), 0);
        let tag = b.load(MemTy::U8, l(rp), vpo);
        let is = |b: &mut FnBuilder, c: Operand| {
            let same = b.bin32(BinOp::Eq, l(tag), c);
            b.bin32(BinOp::And, l(same), l(some))
        };
        match kind {
            RuleKind::On => {
                let v = b.set(ValTy::I32, Expr::Op(i32c(0)));
                let yes = is(&mut b, case("bool")?);
                b.if_(l(yes), |b| {
                    b.assign(
                        v,
                        Expr::Load {
                            ty: MemTy::U8,
                            addr: l(rp),
                            offset: payload,
                        },
                    );
                });
                b.ret(vec![l(v)]);
            }
            RuleKind::Int => {
                let v = b.set(ValTy::I64, Expr::Op(i64c(0)));
                let yes = is(&mut b, case("int")?);
                b.if_(l(yes), |b| {
                    b.assign(
                        v,
                        Expr::Load {
                            ty: MemTy::I64,
                            addr: l(rp),
                            offset: payload,
                        },
                    );
                });
                b.ret(vec![l(v)]);
            }
            RuleKind::Float => {
                let v = b.set(ValTy::F64, Expr::Op(Operand::F64(0f64.to_bits())));
                let float = is(&mut b, case("float")?);
                b.if_(l(float), |b| {
                    let bits = b.load(MemTy::I32, l(rp), payload);
                    b.assign(v, Expr::Un(UnOp::F32BitsToF64, ValTy::I32, l(bits)));
                });
                let int = is(&mut b, case("int")?);
                b.if_(l(int), |b| {
                    let n = b.load(MemTy::I64, l(rp), payload);
                    b.assign(v, Expr::Un(UnOp::I64ToF64, ValTy::I64, l(n)));
                });
                b.ret(vec![l(v)]);
            }
            RuleKind::Text => {
                let ptr = b.set(ValTy::I32, Expr::Op(i32c(0)));
                let len = b.set(ValTy::I32, Expr::Op(i32c(0)));
                for word in ["text", "key"] {
                    let yes = is(&mut b, case(word)?);
                    b.if_(l(yes), |b| {
                        let p = b.load(MemTy::I32, l(rp), payload);
                        let n = b.load(MemTy::I32, l(rp), payload + 4);
                        b.assign(ptr, Expr::Op(l(p)));
                        b.assign(len, Expr::Op(l(n)));
                    });
                }
                b.ret(vec![l(ptr), l(len)]);
            }
        }
        Ok(b.finish())
    }

    /// The mod's write of its own rule's world value (`kind`: the value given), or
    /// its reset (none): `game-rule-writes.set-rule` or `reset-rule`, made when the
    /// run succeeds. A rule not the mod's own, one the game doesn't declare, or a
    /// value its declaration refuses fails the run in the engine's words.
    fn set_rule_fn(&self, m: &mut Module, kind: Option<RuleKind>) -> Result<Function, String> {
        let iface = self.rules_if(true);
        let func = if kind.is_some() {
            "set-rule"
        } else {
            "reset-rule"
        };
        let (callee, sig) = self.import(m, &iface, func)?;
        let ret = self.types.result_of(&iface, func)?;
        let name = match kind {
            Some(k) => NavCall::SetRule(k).glue(),
            None => RESET_RULE.to_string(),
        };
        let mut params = vec![ValTy::I32, ValTy::I32];
        params.extend(kind.map(RuleKind::flat).unwrap_or_default());
        let mut b = FnBuilder::new(&name, params, vec![]);
        // The world's value: no space; then the key.
        let mut values = vec![i32c(0), i64c(0), i64c(0), l(b.param(0)), l(b.param(1))];
        if let Some(kind) = kind {
            let value = self.types.param_of(&iface, func, "value")?;
            let word = match kind {
                RuleKind::On => "bool",
                RuleKind::Int => "int",
                RuleKind::Float => "float",
                RuleKind::Text => "text",
            };
            values.push(i32c(self.types.case(&value, word)? as i32));
            // The value in the variant's joined slots: the first as wide as any
            // case's first, a text's length after it.
            let first = sig.params.get(6).copied().unwrap_or(ValTy::I64);
            let v = b.param(2);
            values.push(match (kind, first) {
                (RuleKind::On, ValTy::I64) => l(b.un(UnOp::ExtendU, ValTy::I32, l(v))),
                (RuleKind::Float, slot) => Self::f32_slot(&mut b, v, slot),
                (RuleKind::Text, ValTy::I64) => l(b.un(UnOp::ExtendU, ValTy::I32, l(v))),
                _ => l(v),
            });
            if kind == RuleKind::Text {
                values.push(l(b.param(3)));
            }
        }
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let mut args = fill(values, &sig.params[..sig.params.len().saturating_sub(1)]);
        args.push(l(rp));
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let what = match kind {
            Some(_) => "the rule was not set",
            None => "the rule was not reset",
        };
        self.refuse_unless_ok(&mut b, m, &ret, rp, what)?;
        b.ret(vec![]);
        Ok(b.finish())
    }
}
