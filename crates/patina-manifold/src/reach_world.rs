//! Light, chunks, a block's facts, fluids and who sees an entity [stage 30: mod reach,
//! batch 4]: `world.sky_light`, `is_loaded`, `hold_chunks` and a hold's `release`;
//! `Block.solid`, `opaque` and `light`; `world.fluid_at`, `fluid_level`,
//! `is_fluid_source` and `set_fluid`; `entity.show_only_to`, `hide_from`,
//! `show_to_everyone` and `shown_to`.
//!
//! Each is one glue function over the engine's `manifold:world/world-edit`,
//! `block-values`, `block-transaction` or `manifold:entity/visibility`, made only when
//! a mod calls it: [`WorldCall`] names it and the prelude target it lowers, and
//! [`Glue::world_reach_fn`] builds it. A place is read in the run's world, as
//! `world.block_at` reads it: what isn't loaded, or is in no open world, is read as
//! nothing.

use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};

use crate::glue::{Glue, fill};
use crate::glue_ext::FAIL_HERE;

/// `(x, y, z) -> int?`: the sky light at a place, 0 to 15.
pub const SKY_LIGHT: &str = "patina.host.world.sky_light";
/// `(x, y, z) -> bool`: whether a place's chunk is loaded in the run's world.
pub const IS_LOADED: &str = "patina.host.world.is_loaded";
/// `(x, y, z, x, y, z) -> hold`: the chunks of a box kept loaded for the mod.
pub const HOLD_CHUNKS: &str = "patina.host.world.hold_chunks";
/// `(hold)`: let a hold's chunks go.
pub const RELEASE_CHUNKS: &str = "patina.host.chunk_hold.release";
/// `(key, len) -> bool` or `int`: one per fact of a block type,
/// `patina.host.block.<fact>`.
pub const BLOCK_FACT: &str = "patina.host.block.";
/// `(x, y, z) -> Block?`: the fluid at a place, by its type.
pub const FLUID_AT: &str = "patina.host.world.fluid_at";
/// `(x, y, z) -> int`: how full of fluid a place is, in eighths (0 for none).
pub const FLUID_LEVEL: &str = "patina.host.world.fluid_level";
/// `(x, y, z) -> bool`: whether a place holds a fluid's source.
pub const FLUID_SOURCE: &str = "patina.host.world.is_fluid_source";
/// `(x, y, z, key, len, level) -> (status, reason, len)`: a fluid put at a place;
/// status -1, or `EditError`'s case.
pub const SET_FLUID: &str = "patina.host.world.set_fluid";
/// `(entity, players, n)`: show the entity only to these players.
pub const SHOW_ONLY_TO: &str = "patina.host.entity.show_only_to";
/// `(entity, players, n)`: show the entity to every player but these.
pub const HIDE_FROM: &str = "patina.host.entity.hide_from";
/// `(entity)`: show the entity to every player.
pub const SHOW_TO_EVERYONE: &str = "patina.host.entity.show_to_everyone";
/// `(entity, high, low) -> bool`: whether the entity's rule shows it to a player.
pub const SHOWN_TO: &str = "patina.host.entity.shown_to";

/// A block type's fact (`block-values.facts-of` of its default value).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fact {
    Solid,
    Opaque,
    Light,
}

impl Fact {
    const ALL: [Fact; 3] = [Self::Solid, Self::Opaque, Self::Light];

    /// The prelude's word.
    fn word(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Opaque => "opaque",
            Self::Light => "light",
        }
    }

    /// The engine's field of `block-facts`.
    fn field(self) -> &'static str {
        self.word()
    }
}

/// What a fluid read gives of the cell's `fluid-cell`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FluidRead {
    /// The fluid's type, as a `Block?`.
    Kind,
    /// Its level in eighths, 0 for none.
    Level,
    /// Whether it is a source.
    Source,
}

/// Who an entity's rule shows it to, as a write sets it (`visibility.shown-to`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shown {
    Everyone,
    AllBut,
    Only,
}

impl Shown {
    /// The engine's case of `shown-to`.
    fn case(self) -> &'static str {
        match self {
            Self::Everyone => "everyone",
            Self::AllBut => "all-but",
            Self::Only => "only",
        }
    }
}

/// One of the calls this module makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorldCall {
    SkyLight,
    IsLoaded,
    HoldChunks,
    ReleaseChunks,
    Fact(Fact),
    Fluid(FluidRead),
    SetFluid,
    SetShown(Shown),
    ShownTo,
}

impl WorldCall {
    /// The call a prelude binding's target names, if it is one of these: a host
    /// member, or a `guest:` target the backend makes.
    pub fn of_target(target: &str) -> Option<Self> {
        Some(match target {
            "World.sky_light" => Self::SkyLight,
            "guest:world.is_loaded" => Self::IsLoaded,
            "World.hold_chunks" => Self::HoldChunks,
            "World.release_chunks" => Self::ReleaseChunks,
            "guest:world.fluid_at" => Self::Fluid(FluidRead::Kind),
            "guest:world.fluid_level" => Self::Fluid(FluidRead::Level),
            "guest:world.is_fluid_source" => Self::Fluid(FluidRead::Source),
            "guest:world.set_fluid" => Self::SetFluid,
            "guest:entity.show_only_to" => Self::SetShown(Shown::Only),
            "guest:entity.hide_from" => Self::SetShown(Shown::AllBut),
            "guest:entity.show_to_everyone" => Self::SetShown(Shown::Everyone),
            "Entity.shows" => Self::ShownTo,
            t => {
                let word = t.strip_prefix("guest:block.")?;
                Self::Fact(Fact::ALL.into_iter().find(|f| f.word() == word)?)
            }
        })
    }

    /// The glue function's name.
    pub fn glue(self) -> String {
        match self {
            Self::SkyLight => SKY_LIGHT.into(),
            Self::IsLoaded => IS_LOADED.into(),
            Self::HoldChunks => HOLD_CHUNKS.into(),
            Self::ReleaseChunks => RELEASE_CHUNKS.into(),
            Self::Fact(f) => format!("{BLOCK_FACT}{}", f.word()),
            Self::Fluid(FluidRead::Kind) => FLUID_AT.into(),
            Self::Fluid(FluidRead::Level) => FLUID_LEVEL.into(),
            Self::Fluid(FluidRead::Source) => FLUID_SOURCE.into(),
            Self::SetFluid => SET_FLUID.into(),
            Self::SetShown(Shown::Only) => SHOW_ONLY_TO.into(),
            Self::SetShown(Shown::AllBut) => HIDE_FROM.into(),
            Self::SetShown(Shown::Everyone) => SHOW_TO_EVERYONE.into(),
            Self::ShownTo => SHOWN_TO.into(),
        }
    }

    /// The values the glue function takes, of the call's: an entity is its handle
    /// alone, a player its id's two halves (of its peer, halves and body); the rest
    /// as written.
    pub fn args(self, args: Vec<Operand>) -> Vec<Operand> {
        match self {
            Self::SetShown(_) => {
                let mut out: Vec<Operand> = args.iter().take(1).cloned().collect();
                out.extend(args.into_iter().skip(2));
                out
            }
            Self::ShownTo => [0, 3, 4]
                .into_iter()
                .filter_map(|i| args.get(i).cloned())
                .collect(),
            _ => args,
        }
    }

    /// Whether code that computes only may make a `guest:` call of these: a read, in
    /// a mode the host admits for the functions it calls.
    pub fn reads(self, read_mode: &dyn Fn(&str) -> bool) -> bool {
        let edit = |f: &str| read_mode(&format!("manifold:world/world-edit#{f}"));
        let values = |f: &str| read_mode(&format!("manifold:world/block-values#{f}"));
        let entity = |f: &str| read_mode(&format!("manifold:entity/entity#{f}"));
        match self {
            Self::SkyLight => edit("sky-light-at"),
            Self::IsLoaded => edit("block-at"),
            Self::Fact(_) => entity("asset-id") && values("default-value") && values("facts-of"),
            Self::Fluid(FluidRead::Kind) => {
                edit("block-at") && values("fluid-of") && entity("asset-key")
            }
            Self::Fluid(_) => edit("block-at") && values("fluid-of"),
            Self::ShownTo => read_mode("manifold:entity/visibility#shows"),
            _ => false,
        }
    }
}

/// The run fails with these words when a key names no block the game has.
const NO_BLOCK: &str = "the game has no block of the type named";

impl Glue<'_> {
    fn values_iface(&self) -> String {
        format!("manifold:world/block-values@{}", self.resolved.version)
    }

    fn visibility_if(&self) -> String {
        format!("manifold:entity/visibility@{}", self.resolved.version)
    }

    /// The function behind one of this module's lowerings.
    pub fn world_reach_fn(&self, m: &mut Module, call: WorldCall) -> Result<Function, String> {
        match call {
            WorldCall::SkyLight => self.sky_light_fn(m),
            WorldCall::IsLoaded => self.is_loaded_fn(m),
            WorldCall::HoldChunks => self.hold_chunks_fn(m),
            WorldCall::ReleaseChunks => self.release_chunks_fn(m),
            WorldCall::Fact(f) => self.block_fact_fn(m, f),
            WorldCall::Fluid(r) => self.fluid_read_fn(m, r),
            WorldCall::SetFluid => self.set_fluid_fn(m),
            WorldCall::SetShown(s) => self.set_shown_fn(m, s),
            WorldCall::ShownTo => self.shown_to_fn(m),
        }
    }

    /// [`SKY_LIGHT`]: `world-edit.sky-light-at` of the place in the run's world; none
    /// where it isn't loaded or is in no open world, any other refusal the run's
    /// failure.
    fn sky_light_fn(&self, m: &mut Module) -> Result<Function, String> {
        let edit = self.edit_if();
        let (callee, sig) = self.import(m, &edit, "sky-light-at")?;
        let ret = self.types.result_of(&edit, "sky-light-at")?;
        let (po, _, err) = self.types.result_payload(&ret)?;
        let err = err.ok_or("`world-edit.sky-light-at` gives no error")?;
        let quiet = [
            self.types.case(&err, "unloaded")?,
            self.types.case(&err, "unknown-space")?,
        ];
        let mut b = FnBuilder::new(SKY_LIGHT, vec![ValTy::I64; 3], vec![ValTy::I32, ValTy::I64]);
        let (hi, lo) = self.run_space(m, &mut b);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let mut args = vec![l(hi), l(lo)];
        for i in 0..3 {
            args.push(l(b.un(UnOp::Wrap, ValTy::I64, l(b.param(i)))));
        }
        args.push(l(rp));
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let failed = b.load(MemTy::U8, l(rp), 0);
        b.if_(l(failed), |b| {
            let case = b.load(MemTy::U8, l(rp), po);
            for q in quiet {
                let is = b.bin32(BinOp::Eq, l(case), i32c(q as i32));
                b.if_(l(is), |b| b.ret(vec![i32c(0), i64c(0)]));
            }
        });
        let words = self.edit_words(m);
        self.refuse_saying(
            &mut b,
            m,
            &ret,
            rp,
            "the sky light was not read",
            &[],
            words,
        )?;
        let v = b.load(MemTy::U8, l(rp), po);
        let v = b.un(UnOp::ExtendU, ValTy::I32, l(v));
        b.ret(vec![i32c(1), l(v)]);
        Ok(b.finish())
    }

    /// [`IS_LOADED`]: whether `world-edit.block-at` reads the place: not when its
    /// chunk isn't loaded or its world isn't open.
    fn is_loaded_fn(&self, m: &mut Module) -> Result<Function, String> {
        let mut b = FnBuilder::new(IS_LOADED, vec![ValTy::I64; 3], vec![ValTy::I32]);
        let place = [b.param(0), b.param(1), b.param(2)];
        let (read, _) = self.read_cell(m, &mut b, place)?;
        b.ret(vec![l(read)]);
        Ok(b.finish())
    }

    /// [`HOLD_CHUNKS`]: `block-transaction.hold-chunks` of the box between two
    /// places in the run's world, as the mod; the hold, which `release` lets go. A
    /// refusal fails the run.
    fn hold_chunks_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = format!("manifold:world/block-transaction@{}", self.resolved.version);
        let (callee, sig) = self.import(m, &iface, "hold-chunks")?;
        let ret = self.types.result_of(&iface, "hold-chunks")?;
        let (po, _, _) = self.types.result_payload(&ret)?;
        let volume = self.types.param_of(&iface, "hold-chunks", "volume")?;
        let world = self.types.case(&volume, "world")?;
        let actor = self.types.param_of(&iface, "hold-chunks", "actor")?;
        let mod_self = self.types.case(&actor, "mod-self")?;
        let actor_flat = self.types.flat(&actor)?;
        let mut b = FnBuilder::new(HOLD_CHUNKS, vec![ValTy::I64; 6], vec![ValTy::I64]);
        let (hi, lo) = self.run_space(m, &mut b);
        let mut args = vec![i32c(world as i32), l(hi), l(lo)];
        args.extend(fill(vec![i32c(mod_self as i32)], &actor_flat));
        // The box's two corners, each axis's least first.
        let corner = |b: &mut FnBuilder, i: usize| b.un(UnOp::Wrap, ValTy::I64, l(b.param(i)));
        let ends: Vec<(Local, Local)> = (0..3)
            .map(|i| (corner(&mut b, i), corner(&mut b, i + 3)))
            .collect();
        let mut maxes = Vec::new();
        for (a, z) in ends {
            let less = b.bin32(BinOp::LtS, l(a), l(z));
            let (lo, hi) = (
                b.set(ValTy::I32, Expr::Op(l(z))),
                b.set(ValTy::I32, Expr::Op(l(a))),
            );
            b.if_(l(less), |b| {
                b.assign(lo, Expr::Op(l(a)));
                b.assign(hi, Expr::Op(l(z)));
            });
            args.push(l(lo));
            maxes.push(l(hi));
        }
        args.extend(maxes);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        args.push(l(rp));
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(&mut b, m, &ret, rp, "the chunks were not held")?;
        let hold = b.load(MemTy::I64, l(rp), po);
        b.ret(vec![l(hold)]);
        Ok(b.finish())
    }

    /// [`RELEASE_CHUNKS`]: `block-transaction.release-chunks` of the hold; one
    /// already let go, or not the mod's, changes nothing.
    fn release_chunks_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = format!("manifold:world/block-transaction@{}", self.resolved.version);
        let (callee, sig) = self.import(m, &iface, "release-chunks")?;
        let mut b = FnBuilder::new(RELEASE_CHUNKS, vec![ValTy::I64], vec![]);
        let args = vec![l(b.param(0))];
        self.checked(&sig, &args, &b)?;
        let done = b.local(ValTy::I32);
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![done],
        });
        b.ret(vec![]);
        Ok(b.finish())
    }

    /// A block type's default value, by its key (`entity.asset-id` under
    /// `manifold:block`, then `block-values.default-value`); a key the game has no
    /// block of fails the run.
    fn default_value_of(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        key: Local,
        len: Local,
    ) -> Result<(Local, Local), String> {
        let ty = self.type_of_key(m, b, key, len)?;
        let (vp, vpo) = self.value_call(m, b, "default-value", vec![l(ty)], "type")?;
        let value = b.load(MemTy::I32, l(vp), vpo);
        Ok((ty, value))
    }

    /// A block type's id, by its key (`entity.asset-id` under `manifold:block`); a
    /// key the game has no block of fails the run.
    fn type_of_key(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        key: Local,
        len: Local,
    ) -> Result<Local, String> {
        let entity_if = format!("manifold:entity/entity@{}", self.resolved.version);
        let (asset_id, sig) = self.import(m, &entity_if, "asset-id")?;
        let ret = self.types.result_of(&entity_if, "asset-id")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let (some_po, _) = self
            .types
            .option_payload(&ok.ok_or("`entity.asset-id` gives nothing")?)?;
        let (reg, reg_len) = Self::text(m, crate::blocks::BLOCK_REGISTRY);
        let (lacks, lacks_len) = Self::text(m, NO_BLOCK);
        let ip = Self::alloc(b, self.types.size(&ret).max(16), 8);
        let args = vec![reg, reg_len, l(key), l(len), l(ip)];
        self.checked_read(&sig, &args, b)?;
        b.emit(Inst::Call {
            callee: asset_id,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(b, m, &ret, ip, "the block's type was not looked up")?;
        let some = b.load(MemTy::U8, l(ip), po);
        let none = b.un(UnOp::Eqz, ValTy::I32, l(some));
        b.if_(l(none), |b| {
            b.call_fn(FAIL_HERE, vec![lacks.clone(), lacks_len.clone()], &[]);
        });
        Ok(b.load(MemTy::I32, l(ip), po + some_po))
    }

    /// [`BLOCK_FACT`]`<fact>`: `block-values.facts-of` of the type's default value,
    /// the one fact: solid or opaque a `bool`, its light (0 to 15) an `int`.
    fn block_fact_fn(&self, m: &mut Module, fact: Fact) -> Result<Function, String> {
        let values = self.values_iface();
        let ret = self.types.result_of(&values, "facts-of")?;
        let (_, ok, _) = self.types.result_payload(&ret)?;
        let facts = ok.ok_or("`block-values.facts-of` gives nothing")?;
        let (at, _) = self.types.field(&facts, fact.field())?;
        let flat = match fact {
            Fact::Light => ValTy::I64,
            _ => ValTy::I32,
        };
        let name = WorldCall::Fact(fact).glue();
        let mut b = FnBuilder::new(&name, vec![ValTy::I32, ValTy::I32], vec![flat]);
        let (key, len) = (b.param(0), b.param(1));
        let (_, value) = self.default_value_of(m, &mut b, key, len)?;
        let (fp, fpo) = self.value_call(m, &mut b, "facts-of", vec![l(value)], "facts")?;
        let v = b.load(MemTy::U8, l(fp), fpo + at);
        let v = match fact {
            Fact::Light => b.un(UnOp::ExtendU, ValTy::I32, l(v)),
            _ => v,
        };
        b.ret(vec![l(v)]);
        Ok(b.finish())
    }

    /// The fluid at a place: `world-edit.block-at` of it, then `block-values.fluid-of`
    /// of its value. Whether the place holds one (not where nothing was read), and
    /// where its `fluid-cell` is.
    fn fluid_cell(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        place: [Local; 3],
    ) -> Result<(Local, Local), String> {
        let (read, value) = self.read_cell(m, b, place)?;
        let has = b.set(ValTy::I32, Expr::Op(i32c(0)));
        let cell = b.set(ValTy::I32, Expr::Op(i32c(0)));
        let values = self.values_iface();
        let ret = self.types.result_of(&values, "fluid-of")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let (cpo, _) = self
            .types
            .option_payload(&ok.ok_or("`block-values.fluid-of` gives nothing")?)?;
        let mut done: Result<(), String> = Ok(());
        b.if_(l(read), |b| {
            done = (|| {
                let (rp, _) = self.value_call(m, b, "fluid-of", vec![l(value)], "fluid")?;
                let some = b.load(MemTy::U8, l(rp), po);
                b.assign(has, Expr::Op(l(some)));
                b.assign(
                    cell,
                    Expr::Bin(BinOp::Add, ValTy::I32, l(rp), i32c((po + cpo) as i32)),
                );
                Ok(())
            })();
        });
        done?;
        Ok((has, cell))
    }

    /// [`FLUID_AT`], [`FLUID_LEVEL`] or [`FLUID_SOURCE`]: the fluid at the place (its
    /// type's key, a `Block?`), its level in eighths (0 for none), or whether it is
    /// a source.
    fn fluid_read_fn(&self, m: &mut Module, read: FluidRead) -> Result<Function, String> {
        let values = self.values_iface();
        let ret = self.types.result_of(&values, "fluid-of")?;
        let (_, ok, _) = self.types.result_payload(&ret)?;
        let (_, cell_ty) = self
            .types
            .option_payload(&ok.ok_or("`block-values.fluid-of` gives nothing")?)?;
        let field = |name: &str| self.types.field(&cell_ty, name).map(|f| f.0);
        let results = match read {
            FluidRead::Kind => vec![ValTy::I32, ValTy::I32, ValTy::I32],
            FluidRead::Level => vec![ValTy::I64],
            FluidRead::Source => vec![ValTy::I32],
        };
        let name = WorldCall::Fluid(read).glue();
        let mut b = FnBuilder::new(&name, vec![ValTy::I64; 3], results);
        let place = [b.param(0), b.param(1), b.param(2)];
        let (has, cell) = self.fluid_cell(m, &mut b, place)?;
        let none = b.un(UnOp::Eqz, ValTy::I32, l(has));
        match read {
            FluidRead::Kind => {
                b.if_(l(none), |b| b.ret(vec![i32c(0), i32c(0), i32c(0)]));
                let ty = b.load(MemTy::I32, l(cell), field("fluid")?);
                let (p, n) = self.key_of_type(m, &mut b, ty)?;
                b.ret(vec![i32c(1), l(p), l(n)]);
            }
            FluidRead::Level => {
                b.if_(l(none), |b| b.ret(vec![i64c(0)]));
                let v = b.load(MemTy::U8, l(cell), field("level")?);
                let v = b.un(UnOp::ExtendU, ValTy::I32, l(v));
                b.ret(vec![l(v)]);
            }
            FluidRead::Source => {
                b.if_(l(none), |b| b.ret(vec![i32c(0)]));
                let v = b.load(MemTy::U8, l(cell), field("source")?);
                b.ret(vec![l(v)]);
            }
        }
        Ok(b.finish())
    }

    /// A block type's key (`entity.asset-key` under `manifold:block`): where it is
    /// and how long. A type the game names no key for fails the run.
    fn key_of_type(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        ty: Local,
    ) -> Result<(Local, Local), String> {
        let entity_if = format!("manifold:entity/entity@{}", self.resolved.version);
        let (asset_key, sig) = self.import(m, &entity_if, "asset-key")?;
        let ret = self.types.result_of(&entity_if, "asset-key")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let (some_po, _) = self
            .types
            .option_payload(&ok.ok_or("asset-key gives nothing")?)?;
        let (reg, reg_len) = Self::text(m, crate::blocks::BLOCK_REGISTRY);
        let (lacks, lacks_len) = Self::text(m, "the game has no key for the fluid there");
        let kp = Self::alloc(b, self.types.size(&ret).max(16), 8);
        let args = vec![reg, reg_len, l(ty), l(kp)];
        self.checked_read(&sig, &args, b)?;
        b.emit(Inst::Call {
            callee: asset_key,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(b, m, &ret, kp, "the fluid's type was not named")?;
        let some = b.load(MemTy::U8, l(kp), po);
        let missing = b.un(UnOp::Eqz, ValTy::I32, l(some));
        b.if_(l(missing), |b| {
            b.call_fn(FAIL_HERE, vec![lacks.clone(), lacks_len.clone()], &[]);
        });
        let p = b.load(MemTy::I32, l(kp), po + some_po);
        let n = b.load(MemTy::I32, l(kp), po + some_po + 4);
        Ok((p, n))
    }

    /// [`SET_FLUID`]: `block-values.fluid-value` of the fluid's type at the level,
    /// set at the place as `world.set_block` sets a block. A type that is no
    /// fluid's, or a level outside 1 to 8, fails the run.
    fn set_fluid_fn(&self, m: &mut Module) -> Result<Function, String> {
        let values = self.values_iface();
        let (callee, sig) = self.import(m, &values, "fluid-value")?;
        let ret = self.types.result_of(&values, "fluid-value")?;
        let (po, _, _) = self.types.result_payload(&ret)?;
        let set = self.set_value_call(m)?;
        let mut params = vec![ValTy::I64; 3];
        params.extend([ValTy::I32, ValTy::I32, ValTy::I64]);
        let mut b = FnBuilder::new(SET_FLUID, params, vec![ValTy::I32; 3]);
        let place = [b.param(0), b.param(1), b.param(2)];
        let (key, len, level) = (b.param(3), b.param(4), b.param(5));
        let ty = self.type_of_key(m, &mut b, key, len)?;
        // A level past a byte is out of range as any other.
        let wide = b.bin64(BinOp::LtU, i64c(255), l(level));
        let level = b.un(UnOp::Wrap, ValTy::I64, l(level));
        b.if_(l(wide), |b| b.assign(level, Expr::Op(i32c(0))));
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(ty), l(level), l(rp)];
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_saying(
            &mut b,
            m,
            &ret,
            rp,
            "the fluid was not set",
            &[],
            &[
                (
                    "unknown-type",
                    "the block's type is not one the game declares",
                ),
                ("wrong-type", "the block named is no fluid"),
                ("out-of-range", "a fluid's level is 1 to 8"),
                ("unavailable", "the game lends no blocks here"),
            ],
        )?;
        let value = b.load(MemTy::I32, l(rp), po);
        self.emit_set_value(m, &mut b, &set, place, value, "the fluid was not set")?;
        Ok(b.finish())
    }

    /// [`SHOW_ONLY_TO`], [`HIDE_FROM`] or [`SHOW_TO_EVERYONE`]:
    /// `visibility.set-shown-to` of the entity, its players' durable ids out of
    /// Patina's rows, made when the run succeeds. A refusal fails the run.
    fn set_shown_fn(&self, m: &mut Module, shown: Shown) -> Result<Function, String> {
        let iface = self.visibility_if();
        let (callee, sig) = self.import(m, &iface, "set-shown-to")?;
        let ret = self.types.result_of(&iface, "set-shown-to")?;
        let rule = self.types.param_of(&iface, "set-shown-to", "shown")?;
        let case = self.types.case(&rule, shown.case())?;
        let row = patina_ir::lower::list_stride(self.player) as i32;
        let name = WorldCall::SetShown(shown).glue();
        let params = match shown {
            Shown::Everyone => vec![ValTy::I64],
            _ => vec![ValTy::I64, ValTy::I32, ValTy::I32],
        };
        let mut b = FnBuilder::new(&name, params, vec![]);
        let mut args = vec![l(b.param(0)), i32c(case as i32)];
        if shown != Shown::Everyone {
            let (rows, n) = (b.param(1), b.param(2));
            // Each player's `player-id`: its two halves, 16 bytes.
            let bytes = b.bin32(BinOp::Mul, l(n), i32c(16));
            let ids = b.call_fn(
                patina_ir::runtime::ALLOC,
                vec![l(bytes), i32c(8)],
                &[ValTy::I32],
            )[0];
            let i = b.set(ValTy::I32, Expr::Op(i32c(0)));
            b.loop_(|b| {
                let done = b.bin32(BinOp::GeS, l(i), l(n));
                b.emit(Inst::BrIf(l(done), 1));
                let k = b.bin32(BinOp::Mul, l(i), i32c(row));
                let r = b.bin32(BinOp::Add, l(rows), l(k));
                let k = b.bin32(BinOp::Mul, l(i), i32c(16));
                let to = b.bin32(BinOp::Add, l(ids), l(k));
                let high = b.load(MemTy::I64, l(r), 8);
                let low = b.load(MemTy::I64, l(r), 16);
                b.store(MemTy::I64, l(to), 0, l(high));
                b.store(MemTy::I64, l(to), 8, l(low));
                b.assign(i, Expr::Bin(BinOp::Add, ValTy::I32, l(i), i32c(1)));
                b.emit(Inst::Br(0));
            });
            args.extend([l(ids), l(n)]);
        }
        let mut args = fill(args, &sig.params[..sig.params.len().saturating_sub(1)]);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        args.push(l(rp));
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(&mut b, m, &ret, rp, "who sees the entity was not set")?;
        b.ret(vec![]);
        Ok(b.finish())
    }

    /// [`SHOWN_TO`]: `visibility.shows` of the entity and the player's durable id.
    fn shown_to_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = self.visibility_if();
        let (callee, sig) = self.import(m, &iface, "shows")?;
        let mut b = FnBuilder::new(SHOWN_TO, vec![ValTy::I64; 3], vec![ValTy::I32]);
        let args = vec![l(b.param(0)), l(b.param(1)), l(b.param(2))];
        self.checked(&sig, &args, &b)?;
        let shows = b.local(ValTy::I32);
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![shows],
        });
        b.ret(vec![l(shows)]);
        Ok(b.finish())
    }
}
