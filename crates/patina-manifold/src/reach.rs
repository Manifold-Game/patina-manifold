//! What the engine's contract offered that scripts could not reach [stage 26: mod
//! reach, D1]: an entity's look, life and kind (`entity.yaw`, `pitch`, `look`,
//! `alive`, `kind`), the world's clock and seed (`world.tick`, `tick_rate`, `seed`,
//! `downtime`, `clock.daylight`), teams' alliances (`player.allied`), an entity sent
//! to another world (`entity.send_to`), a creature's held look (`brain.hold_look`), an
//! inventory's slot count (`inventory.slots`), and particles from server code
//! (`world.play_particles`, `start_particles`, and a loop's `stop`).
//!
//! Each is one glue function over one or two host functions, made only when a mod
//! calls it: [`ReachCall`] names it, says which prelude target it lowers and whether
//! code that only computes may make it, and [`Glue::reach_fn`] builds it.

use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};

use crate::glue::{Glue, fill};

/// `(entity) -> angle`: the way the entity faces about the up axis.
pub const ENTITY_YAW: &str = "patina.host.entity.yaw";
/// `(entity) -> angle`: how far it looks up.
pub const ENTITY_PITCH: &str = "patina.host.entity.pitch";
/// `(entity) -> Vec3`: the way it looks, one long.
pub const ENTITY_LOOK: &str = "patina.host.entity.look";
/// `(entity) -> bool`: whether it is alive.
pub const ENTITY_ALIVE: &str = "patina.host.entity.alive";
/// `(entity) -> Archetype?`: the archetype it was made from.
pub const ENTITY_KIND: &str = "patina.host.entity.kind";
/// `() -> int`: the world's tick.
pub const WORLD_TICK: &str = "patina.host.world.tick";
/// `() -> int`: the world's ticks a second.
pub const WORLD_TICK_RATE: &str = "patina.host.world.tick_rate";
/// `() -> int`: the world's seed.
pub const WORLD_SEED: &str = "patina.host.world.seed";
/// `() -> time`: how long the server was off before this session.
pub const WORLD_DOWNTIME: &str = "patina.host.world.downtime";
/// `() -> float`: the sky's light in the run's world, 0 to 1.
pub const CLOCK_DAYLIGHT: &str = "patina.host.clock.daylight";
/// `(player, player) -> bool`: whether two players share an allied team.
pub const PLAYER_ALLIED: &str = "patina.host.player.allied";
/// `(entity, world, at: Vec3?)`: send the entity to another world.
pub const SEND_ENTITY: &str = "patina.host.entity.send_to";
/// `(brain, at: Vec3?)`: hold a creature's look on a place, or let it go.
pub const HOLD_LOOK: &str = "patina.host.brain.hold_look";
/// `(inventory) -> int`: how many slots `take(slot)` numbers.
pub const INVENTORY_SLOTS: &str = "patina.host.inventory.slots";
/// `(effect, at, scale, follow: Entity?)`: a particle effect played once.
pub const PLAY_PARTICLES: &str = "patina.host.world.play_particles";
/// `(effect, at, scale, follow: Entity?) -> loop`: a looping particle effect.
pub const START_PARTICLES: &str = "patina.host.world.start_particles";
/// `(loop)`: end a looping particle effect.
pub const STOP_PARTICLES: &str = "patina.host.effect_loop.stop";

/// `read-entities`' field bits this module reads: the archetype and the state.
const ARCHETYPE_FIELD: i32 = 1 << 2;
const STATE_FIELD: i32 = 1 << 6;
/// The state flag of an entity that has died (`state_flags::DEAD`).
const DEAD: i64 = 16;

/// One of the calls this module makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReachCall {
    EntityYaw,
    EntityPitch,
    EntityLook,
    EntityAlive,
    EntityKind,
    WorldTick,
    WorldTickRate,
    WorldSeed,
    WorldDowntime,
    ClockDaylight,
    PlayerAllied,
    SendEntity,
    HoldLook,
    InventorySlots,
    PlayParticles,
    StartParticles,
    StopParticles,
}

impl ReachCall {
    /// The call a prelude binding's target names, if it is one of these: a
    /// `guest:` target the backend makes, or the host member it lowers.
    pub fn of_target(target: &str) -> Option<Self> {
        Some(match target {
            "guest:entity.yaw" => Self::EntityYaw,
            "guest:entity.pitch" => Self::EntityPitch,
            "guest:entity.look" => Self::EntityLook,
            "guest:entity.alive" => Self::EntityAlive,
            "guest:entity.kind" => Self::EntityKind,
            "World.tick" => Self::WorldTick,
            "World.tick_rate" => Self::WorldTickRate,
            "World.seed" => Self::WorldSeed,
            "World.downtime" => Self::WorldDowntime,
            "guest:clock.daylight" => Self::ClockDaylight,
            "Player.allied" => Self::PlayerAllied,
            "World.send_entity" => Self::SendEntity,
            "Brain.hold_look" => Self::HoldLook,
            "Inventory.layout" => Self::InventorySlots,
            "Entity.play_effect" => Self::PlayParticles,
            "guest:world.start_particles" => Self::StartParticles,
            "Entity.stop_effect" => Self::StopParticles,
            _ => return None,
        })
    }

    /// The glue function's name.
    pub fn glue(self) -> &'static str {
        match self {
            Self::EntityYaw => ENTITY_YAW,
            Self::EntityPitch => ENTITY_PITCH,
            Self::EntityLook => ENTITY_LOOK,
            Self::EntityAlive => ENTITY_ALIVE,
            Self::EntityKind => ENTITY_KIND,
            Self::WorldTick => WORLD_TICK,
            Self::WorldTickRate => WORLD_TICK_RATE,
            Self::WorldSeed => WORLD_SEED,
            Self::WorldDowntime => WORLD_DOWNTIME,
            Self::ClockDaylight => CLOCK_DAYLIGHT,
            Self::PlayerAllied => PLAYER_ALLIED,
            Self::SendEntity => SEND_ENTITY,
            Self::HoldLook => HOLD_LOOK,
            Self::InventorySlots => INVENTORY_SLOTS,
            Self::PlayParticles => PLAY_PARTICLES,
            Self::StartParticles => START_PARTICLES,
            Self::StopParticles => STOP_PARTICLES,
        }
    }

    /// The values the glue function takes, of the call's: an entity is its handle
    /// alone; a player, its id's two halves; the rest, as written.
    pub fn args(self, args: Vec<Operand>) -> Vec<Operand> {
        let pick = |at: &[usize]| at.iter().filter_map(|&i| args.get(i).cloned()).collect();
        match self {
            Self::EntityYaw
            | Self::EntityPitch
            | Self::EntityLook
            | Self::EntityAlive
            | Self::EntityKind => pick(&[0]),
            // (peer, high, low, body, body id) twice.
            Self::PlayerAllied => pick(&[1, 2, 6, 7]),
            // The entity's handle, then the world and the place.
            Self::SendEntity => {
                let mut a = pick(&[0]);
                a.extend(args.iter().skip(2).cloned());
                a
            }
            // The brain's entity's handle, then the place.
            Self::HoldLook => {
                let mut a = pick(&[0]);
                a.extend(args.iter().skip(2).cloned());
                a
            }
            _ => args,
        }
    }

    /// Whether code that computes only may make a `guest:` call of these: a read, in
    /// a mode the host admits for the functions it calls (`read_mode`). A host
    /// member's is the host's word for it.
    pub fn reads(self, read_mode: &dyn Fn(&str) -> bool) -> bool {
        let entity = |f: &str| read_mode(&format!("manifold:entity/entity#{f}"));
        match self {
            Self::EntityYaw | Self::EntityPitch | Self::EntityLook | Self::EntityAlive => {
                entity("read-entities")
            }
            Self::EntityKind => entity("read-entities") && entity("archetype-key"),
            Self::ClockDaylight => read_mode("manifold:world/world-time#sun-of"),
            _ => false,
        }
    }
}

impl Glue<'_> {
    fn time_if(&self) -> String {
        format!("manifold:world/world-time@{}", self.resolved.version)
    }

    /// The function behind one of this module's lowerings.
    pub fn reach_fn(&self, m: &mut Module, call: ReachCall) -> Result<Function, String> {
        match call {
            ReachCall::EntityYaw => self.pose_angle_fn(m, ENTITY_YAW, 56),
            ReachCall::EntityPitch => self.pose_angle_fn(m, ENTITY_PITCH, 60),
            ReachCall::EntityLook => self.look_fn(m),
            ReachCall::EntityAlive => self.alive_fn(m),
            ReachCall::EntityKind => self.kind_fn(m),
            ReachCall::WorldTick => self.time_count_fn(m, WORLD_TICK, "tick"),
            ReachCall::WorldTickRate => self.time_count_fn(m, WORLD_TICK_RATE, "tick-rate"),
            ReachCall::WorldSeed => self.time_count_fn(m, WORLD_SEED, "seed"),
            ReachCall::WorldDowntime => self.downtime_fn(m),
            ReachCall::ClockDaylight => self.daylight_fn(m),
            ReachCall::PlayerAllied => self.allied_fn(m),
            ReachCall::SendEntity => self.send_entity_fn(m),
            ReachCall::HoldLook => self.hold_look_fn(m),
            ReachCall::InventorySlots => self.inventory_slots_fn(m),
            ReachCall::PlayParticles => self.server_particles_fn(m, false),
            ReachCall::StartParticles => self.server_particles_fn(m, true),
            ReachCall::StopParticles => self.stop_particles_fn(m),
        }
    }

    /// [`ENTITY_YAW`] or [`ENTITY_PITCH`]: the pose's `f32` at `at` in the entity's
    /// row, in radians. A gone entity fails the run, as `position` does.
    fn pose_angle_fn(&self, m: &mut Module, name: &str, at: u32) -> Result<Function, String> {
        let mut b = FnBuilder::new(name, vec![ValTy::I64], vec![ValTy::F64]);
        let first = self.pose_row(&mut b, m)?;
        let bits = b.load(MemTy::I32, l(first), at);
        let angle = b.un(UnOp::F32BitsToF64, ValTy::I32, l(bits));
        b.ret(vec![l(angle)]);
        Ok(b.finish())
    }

    /// [`ENTITY_LOOK`]: the unit vector of the entity's yaw and pitch, as the engine
    /// turns a body (yaw 0 looks along -z, a positive yaw turns left): `(-sin yaw ·
    /// cos pitch, sin pitch, -cos yaw · cos pitch)`. The sine and cosine are the
    /// language's own, the same bits on every host.
    fn look_fn(&self, m: &mut Module) -> Result<Function, String> {
        use patina_ir::maths::{COS, SIN};
        let mut b = FnBuilder::new(
            ENTITY_LOOK,
            vec![ValTy::I64],
            vec![ValTy::F64, ValTy::F64, ValTy::F64],
        );
        let first = self.pose_row(&mut b, m)?;
        let angle = |b: &mut FnBuilder, at: u32| {
            let bits = b.load(MemTy::I32, l(first), at);
            let a = b.un(UnOp::F32BitsToF64, ValTy::I32, l(bits));
            let s = b.call_fn(SIN, vec![l(a)], &[ValTy::F64])[0];
            let c = b.call_fn(COS, vec![l(a)], &[ValTy::F64])[0];
            (s, c)
        };
        let (sy, cy) = angle(&mut b, 56);
        let (sp, cp) = angle(&mut b, 60);
        let mul = |b: &mut FnBuilder, x: Local, y: Local| {
            let p = b.set(ValTy::F64, Expr::Bin(BinOp::Mul, ValTy::F64, l(x), l(y)));
            b.set(ValTy::F64, Expr::Un(UnOp::FNeg, ValTy::F64, l(p)))
        };
        let x = mul(&mut b, sy, cp);
        let z = mul(&mut b, cy, cp);
        b.ret(vec![l(x), l(sp), l(z)]);
        Ok(b.finish())
    }

    /// The first parameter's entity's row, read for `field` alone: where the row is,
    /// and whether it has the field (none for a gone entity). `nothing` is what the
    /// function gives when a timer's tick limits stop it.
    pub(crate) fn field_row(
        &self,
        b: &mut FnBuilder,
        m: &mut Module,
        field: i32,
        nothing: Vec<Operand>,
    ) -> Result<(Local, Local), String> {
        let iface = self.entity_if();
        let (read, sig) = self.import(m, &iface, "read-entities")?;
        let ret = self.types.result_of(&iface, "read-entities")?;
        let (po, _, _) = self.types.result_payload(&ret)?;
        let handles = Self::alloc(b, 8, 8);
        b.store(MemTy::I64, l(handles), 0, l(b.param(0)));
        let rp = Self::alloc(b, self.types.size(&ret).max(16), 8);
        let args = vec![l(handles), i32c(8), i32c(field), l(rp)];
        self.checked_read(&sig, &args, b)?;
        b.emit(Inst::Call {
            callee: read,
            args,
            results: vec![],
        });
        self.tick_limit(b, m, &ret, rp, None, nothing)?;
        self.refuse_saying(
            b,
            m,
            &ret,
            rp,
            "the entity was not read",
            &[],
            &[("too-large", Self::TOO_MUCH)],
        )?;
        let rows = b.load(MemTy::I32, l(rp), po);
        let (first, count) = Self::rows_of(b, rows);
        let has = b.set(ValTy::I32, Expr::Op(i32c(0)));
        b.if_(l(count), |b| {
            let fields = b.load(MemTy::I32, l(first), 16);
            let set = b.bin32(BinOp::And, l(fields), i32c(field));
            let set = b.bin32(BinOp::Ne, l(set), i32c(0));
            b.assign(has, Expr::Op(l(set)));
        });
        Ok((first, has))
    }

    /// [`ENTITY_ALIVE`]: the row's state, read alone, without the dead flag; a gone
    /// entity is not alive.
    fn alive_fn(&self, m: &mut Module) -> Result<Function, String> {
        let mut b = FnBuilder::new(ENTITY_ALIVE, vec![ValTy::I64], vec![ValTy::I32]);
        let (first, has) = self.field_row(&mut b, m, STATE_FIELD, vec![i32c(0)])?;
        let alive = b.set(ValTy::I32, Expr::Op(i32c(0)));
        b.if_(l(has), |b| {
            // The state is the row's one field, after its 24-byte header.
            let state = b.load(MemTy::I64, l(first), 24);
            let dead = b.bin64(BinOp::And, l(state), i64c(DEAD));
            let living = b.un(UnOp::Eqz, ValTy::I64, l(dead));
            b.assign(alive, Expr::Op(l(living)));
        });
        b.ret(vec![l(alive)]);
        Ok(b.finish())
    }

    /// [`ENTITY_KIND`]: the row's archetype, read alone (its dense id, then its
    /// variant), and `archetype-key` of the id: `none` for a gone entity or one made
    /// of no archetype.
    fn kind_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = self.entity_if();
        let (key_of, sig) = self.import(m, &iface, "archetype-key")?;
        let ret = self.types.result_of(&iface, "archetype-key")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let (some_po, _) = self
            .types
            .option_payload(&ok.ok_or("archetype-key gives nothing")?)?;
        let mut b = FnBuilder::new(
            ENTITY_KIND,
            vec![ValTy::I64],
            vec![ValTy::I32, ValTy::I32, ValTy::I32],
        );
        let none = vec![i32c(0), i32c(0), i32c(0)];
        let (first, has) = self.field_row(&mut b, m, ARCHETYPE_FIELD, none.clone())?;
        let absent = b.un(UnOp::Eqz, ValTy::I32, l(has));
        b.if_(l(absent), |b| b.ret(none.clone()));
        let id = b.load(MemTy::I32, l(first), 24);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(id), l(rp)];
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee: key_of,
            args,
            results: vec![],
        });
        self.refuse_read(&mut b, m, &ret, rp, "the entity's kind was not read")?;
        let some = b.load(MemTy::U8, l(rp), po);
        let unnamed = b.un(UnOp::Eqz, ValTy::I32, l(some));
        b.if_(l(unnamed), |b| b.ret(none.clone()));
        let ptr = b.load(MemTy::I32, l(rp), po + some_po);
        let len = b.load(MemTy::I32, l(rp), po + some_po + 4);
        b.ret(vec![i32c(1), l(ptr), l(len)]);
        Ok(b.finish())
    }

    /// [`WORLD_TICK`], [`WORLD_TICK_RATE`] or [`WORLD_SEED`]: `world-time`'s count,
    /// as an `int` (a `u32` widened).
    fn time_count_fn(&self, m: &mut Module, name: &str, func: &str) -> Result<Function, String> {
        let (callee, sig) = self.import(m, &self.time_if(), func)?;
        let mut b = FnBuilder::new(name, vec![], vec![ValTy::I64]);
        self.checked(&sig, &[], &b)?;
        let wide = sig.results.first() == Some(&ValTy::I64);
        let v = b.call(callee, vec![], &sig.results)[0];
        let v = match wide {
            true => v,
            false => b.un(UnOp::ExtendU, ValTy::I32, l(v)),
        };
        b.ret(vec![l(v)]);
        Ok(b.finish())
    }

    /// [`WORLD_DOWNTIME`]: `downtime-ms`, in seconds.
    fn downtime_fn(&self, m: &mut Module) -> Result<Function, String> {
        let (callee, sig) = self.import(m, &self.time_if(), "downtime-ms")?;
        let mut b = FnBuilder::new(WORLD_DOWNTIME, vec![], vec![ValTy::F64]);
        self.checked(&sig, &[], &b)?;
        let ms = b.call(callee, vec![], &[ValTy::I64])[0];
        let ms = b.un(UnOp::I64ToF64, ValTy::I64, l(ms));
        let thousand = Operand::F64(1000f64.to_bits());
        let s = b.set(
            ValTy::F64,
            Expr::Bin(BinOp::DivS, ValTy::F64, l(ms), thousand),
        );
        b.ret(vec![l(s)]);
        Ok(b.finish())
    }

    /// [`CLOCK_DAYLIGHT`]: the sun's light in the run's world (`sun-of`), 1 in a
    /// world with no day.
    fn daylight_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = self.time_if();
        let (sun_of, sig) = self.import(m, &iface, "sun-of")?;
        let ret = self.types.result_of(&iface, "sun-of")?;
        let (spo, sun) = self.types.option_payload(&ret)?;
        let (light_at, _) = self.types.field(&sun, "light")?;
        let mut b = FnBuilder::new(CLOCK_DAYLIGHT, vec![], vec![ValTy::F64]);
        let (hi, lo) = self.run_space(m, &mut b);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(hi), l(lo), l(rp)];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee: sun_of,
            args,
            results: vec![],
        });
        let light = b.set(ValTy::F64, Expr::Op(Operand::F64(1f64.to_bits())));
        let some = b.load(MemTy::U8, l(rp), 0);
        b.if_(l(some), |b| {
            let bits = b.load(MemTy::I32, l(rp), spo + light_at);
            b.assign(light, Expr::Un(UnOp::F32BitsToF64, ValTy::I32, l(bits)));
        });
        b.ret(vec![l(light)]);
        Ok(b.finish())
    }

    /// [`PLAYER_ALLIED`]: `teams.allied` of the two players' ids.
    fn allied_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = format!("manifold:entity/teams@{}", self.resolved.version);
        let (callee, sig) = self.import(m, &iface, "allied")?;
        let mut b = FnBuilder::new(PLAYER_ALLIED, vec![ValTy::I64; 4], vec![ValTy::I32]);
        let args: Vec<Operand> = (0..4).map(|i| l(b.param(i))).collect();
        self.checked(&sig, &args, &b)?;
        let r = b.call(callee, args, &[ValTy::I32])[0];
        b.ret(vec![l(r)]);
        Ok(b.finish())
    }

    /// [`SEND_ENTITY`]: `world-spaces.send-entity` of the entity's handle to the
    /// world, at the place or where its kind says things arrive; it moves when the
    /// run succeeds. A refusal fails the run.
    fn send_entity_fn(&self, m: &mut Module) -> Result<Function, String> {
        let spaces = format!("manifold:world/world-spaces@{}", self.resolved.version);
        let (callee, sig) = self.import(m, &spaces, "send-entity")?;
        let ret = self.types.result_of(&spaces, "send-entity")?;
        let mut b = FnBuilder::new(
            SEND_ENTITY,
            vec![
                ValTy::I64,
                ValTy::I64,
                ValTy::I32,
                ValTy::F64,
                ValTy::F64,
                ValTy::F64,
            ],
            vec![],
        );
        let world = b.param(1);
        let (high, low) = crate::worlds::id_of(&mut b, world);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let mut args = vec![l(b.param(0)), l(high), l(low)];
        args.extend((2..6).map(|i| l(b.param(i))));
        args.push(l(rp));
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(&mut b, m, &ret, rp, "the entity wasn't sent")?;
        b.ret(vec![]);
        Ok(b.finish())
    }

    /// [`HOLD_LOOK`]: `brain.hold-look` of the creature's handle, at the place or
    /// let go. A refusal (no brain) fails the run.
    fn hold_look_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = format!("manifold:entity/brain@{}", self.resolved.version);
        let (callee, sig) = self.import(m, &iface, "hold-look")?;
        let ret = self.types.result_of(&iface, "hold-look")?;
        let mut b = FnBuilder::new(
            HOLD_LOOK,
            vec![ValTy::I64, ValTy::I32, ValTy::F64, ValTy::F64, ValTy::F64],
            vec![],
        );
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let mut args: Vec<Operand> = (0..5).map(|i| l(b.param(i))).collect();
        args.push(l(rp));
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(&mut b, m, &ret, rp, "the creature's look wasn't held")?;
        b.ret(vec![]);
        Ok(b.finish())
    }

    /// [`INVENTORY_SLOTS`]: `containers.layout` of the entity's root container, its
    /// sections' slots added up, a balance section's left out (as `take(slot)`
    /// numbers them). A container the engine can't lay out fails the run in its
    /// words.
    fn inventory_slots_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = format!("manifold:item/containers@{}", self.resolved.version);
        let (layout, sig) = self.import(m, &iface, "layout")?;
        let ret = self.types.result_of(&iface, "layout")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let ok = ok.ok_or("`containers.layout` gives no layout")?;
        let (sections_off, sections) = self.types.field(&ok, "sections")?;
        let section = self.types.list_element(&sections)?;
        let section_size = self.types.size(&section);
        let (slots_off, _) = self.types.field(&section, "slots")?;
        let (balance_off, _) = self.types.field(&section, "balance")?;
        let mut b = FnBuilder::new(
            INVENTORY_SLOTS,
            vec![ValTy::I64, ValTy::I64],
            vec![ValTy::I64],
        );
        let (handle, id) = (b.param(0), b.param(1));
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let mut args = self.root_container("layout", handle, id)?;
        args.push(l(rp));
        self.checked_read(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee: layout,
            args,
            results: vec![],
        });
        self.refuse_read(&mut b, m, &ret, rp, "the inventory's slots were not read")?;
        let list = b.load(MemTy::I32, l(rp), po + sections_off);
        let count = b.load(MemTy::I32, l(rp), po + sections_off + 4);
        let total = b.set(ValTy::I64, Expr::Op(i64c(0)));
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
                let wide = b.un(UnOp::ExtendU, ValTy::I32, l(slots));
                b.assign(total, Expr::Bin(BinOp::Add, ValTy::I64, l(total), l(wide)));
            });
            b.emit(Inst::Br(0));
        });
        b.ret(vec![l(total)]);
        Ok(b.finish())
    }

    /// [`PLAY_PARTICLES`] (`looping` false) or [`START_PARTICLES`]: `effect-cues.play`
    /// of the effect at the place (or riding the entity followed, the place then
    /// from its feet), at the scale, with no socket, the host's seed and no
    /// parameters. A loop's handle is nonzero and the mod's own: its top bit set,
    /// then 23 bits of the mod's namespace's hash, the world's tick (28 bits) and a
    /// count of the loops this instance started (12 bits), so two loops started in
    /// one tick differ.
    fn server_particles_fn(&self, m: &mut Module, looping: bool) -> Result<Function, String> {
        let iface = format!("manifold:render/effect-cues@{}", self.resolved.version);
        let (play, sig) = self.import(m, &iface, "play")?;
        let (name, results) = match looping {
            true => (START_PARTICLES, vec![ValTy::I64]),
            false => (PLAY_PARTICLES, vec![]),
        };
        let mut b = FnBuilder::new(
            name,
            vec![
                ValTy::I32,
                ValTy::I32,
                ValTy::F64,
                ValTy::F64,
                ValTy::F64,
                ValTy::F64,
                ValTy::I32,
                ValTy::I64,
                ValTy::I64,
            ],
            results,
        );
        let handle = match looping {
            false => i64c(0),
            true => {
                let (tick, tick_sig) = self.import(m, &self.time_if(), "tick")?;
                self.checked(&tick_sig, &[], &b)?;
                let count = m.global(0);
                let now = b.call(tick, vec![], &[ValTy::I64])[0];
                let n = b.set(ValTy::I32, Expr::Op(Operand::Global(count)));
                let next = b.bin32(BinOp::Add, l(n), i32c(1));
                b.emit(Inst::SetGlobal(count, l(next)));
                let mod_bits = (crate::decls::type_id(self.key_ns) & 0x7F_FFFF) << 40;
                let fixed = i64c(((1u64 << 63) | mod_bits) as i64);
                let tick28 = b.bin64(BinOp::And, l(now), i64c(0x0FFF_FFFF));
                let tick_at = b.bin64(BinOp::Shl, l(tick28), i64c(12));
                let n = b.bin32(BinOp::And, l(n), i32c(0xFFF));
                let n = b.un(UnOp::ExtendU, ValTy::I32, l(n));
                let low = b.bin64(BinOp::Or, l(tick_at), l(n));
                l(b.bin64(BinOp::Or, l(low), fixed))
            }
        };
        let scale = b.un(UnOp::F64ToF32, ValTy::F64, l(b.param(5)));
        let mut values = vec![l(b.param(0)), l(b.param(1))];
        values.extend((2..5).map(|i| l(b.param(i))));
        // Follow: the entity's handle, when there is one.
        values.extend([l(b.param(6)), l(b.param(7))]);
        // No socket.
        values.extend([i32c(0), i32c(0), i32c(0)]);
        values.push(l(scale));
        // The host's seed, and no parameters.
        values.extend([i32c(0), i32c(0), i32c(0), i32c(0)]);
        values.push(handle.clone());
        let args = fill(values, &sig.params);
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee: play,
            args,
            results: vec![],
        });
        match looping {
            true => b.ret(vec![handle]),
            false => b.ret(vec![]),
        }
        Ok(b.finish())
    }

    /// [`STOP_PARTICLES`]: `effect-cues.stop` of the loop's handle.
    fn stop_particles_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = format!("manifold:render/effect-cues@{}", self.resolved.version);
        let (stop, sig) = self.import(m, &iface, "stop")?;
        let mut b = FnBuilder::new(STOP_PARTICLES, vec![ValTy::I64], vec![]);
        let args = vec![l(b.param(0))];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee: stop,
            args,
            results: vec![],
        });
        b.ret(vec![]);
        Ok(b.finish())
    }
}
