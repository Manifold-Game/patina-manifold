//! The entity ops the contract offered that scripts could not reach [stage 26: mod
//! reach, D2]: a stat's base and modifiers (`entity.set_stat_base`,
//! `add_stat_modifier`, `remove_stat_modifiers`), a revival (`entity.revive`), and
//! presentation fields (`entity.set_presentation`, `bump_presentation`); and [stage 27:
//! mod reach, batch 1] a creature's home (`entity.set_home`), a walk to a goal
//! (`entity.walk_to`), and a placed spawner's control (`entity.run_spawner`,
//! `configure_spawner`); and [stage 28: mod reach, batch 2] a creature put down at a
//! place (`entity.place`); and [stage 31: mod reach, batch 5] the I/O wiring's inputs
//! and outputs (`entity.send_input`, `fire_output`) and an entity made usable or
//! touchable, or used (`entity.set_usable`, `set_touch`, `interact`), which
//! [`crate::reach_use`] writes.
//!
//! Each is one op of the engine's `EntityOp`, on the entity by its handle, checked at
//! the call and submitted as the mod (`[u32 length][postcard op]`), as a despawn is.
//! [`ReachOp`] carries every number the bundle gives an op (its variant, the target's,
//! a modifier's combinations), checked against the engine's records when the backend
//! is built; [`Glue::reach_op_fn`] writes it.

use patina_host::HostBundle;
use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};

use crate::glue::Glue;
use crate::glue_ext::{FAIL_HERE, SUBMIT_CHECKED};
use patina_link::codec::VARINT_WRITE;
use patina_link::tasks::{Round, ticks};

/// `(entity, stat key, value)`.
pub const SET_STAT_BASE: &str = "patina.host.entity.set_stat_base";
/// `(entity, stat key, change, value, key)`.
pub const ADD_STAT_MODIFIER: &str = "patina.host.entity.add_stat_modifier";
/// `(entity, key)`.
pub const REMOVE_STAT_MODIFIERS: &str = "patina.host.entity.remove_stat_modifiers";
/// `(entity, health, at: Vec3?, facing)`.
pub const REVIVE: &str = "patina.host.entity.revive";
/// `(entity, field, value)`.
pub const SET_PRESENTATION: &str = "patina.host.entity.set_presentation";
/// `(entity, field)`.
pub const BUMP_PRESENTATION: &str = "patina.host.entity.bump_presentation";
/// `(entity, at: Vec3?, leash)`.
pub const SET_HOME: &str = "patina.host.entity.set_home";
/// `(entity, goal: Vec3?, speed)`.
pub const WALK_TO: &str = "patina.host.entity.walk_to";
/// `(entity, run: SpawnerRun)`.
pub const RUN_SPAWNER: &str = "patina.host.entity.run_spawner";
/// `(entity, max_alive: int?, every: time?, leash: int?)`.
pub const CONFIGURE_SPAWNER: &str = "patina.host.entity.configure_spawner";
/// `(entity, at: Vec3, facing: angle?)`.
pub const PLACE: &str = "patina.host.entity.place";
/// `(entity, port, value: IoValue)`.
pub const SEND_INPUT: &str = "patina.host.entity.send_input";
/// `(entity, port, value: IoValue)`.
pub const FIRE_OUTPUT: &str = "patina.host.entity.fire_output";
/// `(entity, action, prompt, size: Vec3, reach, hold)`.
pub const SET_USABLE: &str = "patina.host.entity.set_usable";
/// `(entity)`.
pub const CLEAR_USABLE: &str = "patina.host.entity.clear_usable";
/// `(entity, size: Vec3, by: TouchBy)`.
pub const SET_TOUCH: &str = "patina.host.entity.set_touch";
/// `(entity)`.
pub const CLEAR_TOUCH: &str = "patina.host.entity.clear_touch";
/// `(entity, user: Entity)`.
pub const INTERACT: &str = "patina.host.entity.interact";

/// Which op.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpCall {
    SetStatBase,
    AddStatModifier,
    RemoveStatModifiers,
    Revive,
    SetPresentation,
    BumpPresentation,
    SetHome,
    WalkTo,
    RunSpawner,
    ConfigureSpawner,
    Place,
    SendInput,
    FireOutput,
    SetUsable,
    ClearUsable,
    SetTouch,
    ClearTouch,
    Interact,
}

impl OpCall {
    /// The op a prelude binding's target names, if it is one of these.
    pub fn of_target(target: &str) -> Option<Self> {
        Some(match target {
            "Entity.set_stat_base" => Self::SetStatBase,
            "Entity.add_stat_modifier" => Self::AddStatModifier,
            "Entity.remove_stat_modifiers" => Self::RemoveStatModifiers,
            "Entity.revive" => Self::Revive,
            "Entity.set_presentation" => Self::SetPresentation,
            "Entity.bump_presentation" => Self::BumpPresentation,
            "Entity.set_home" => Self::SetHome,
            "Entity.walk_to" => Self::WalkTo,
            "Entity.control_spawner" => Self::RunSpawner,
            "guest:entity.configure_spawner" => Self::ConfigureSpawner,
            "Entity.place" => Self::Place,
            "Entity.send_input" => Self::SendInput,
            "Entity.fire_output" => Self::FireOutput,
            "Entity.set_usable" => Self::SetUsable,
            "guest:entity.clear_usable" => Self::ClearUsable,
            "Entity.set_touch" => Self::SetTouch,
            "guest:entity.clear_touch" => Self::ClearTouch,
            "Entity.interact" => Self::Interact,
            _ => return None,
        })
    }

    /// The host member, and the `EntityOp` variant it names.
    fn member(self) -> (&'static str, &'static str) {
        match self {
            Self::SetStatBase => ("set_stat_base", "SetStatBase"),
            Self::AddStatModifier => ("add_stat_modifier", "AddStatModifier"),
            Self::RemoveStatModifiers => ("remove_stat_modifiers", "RemoveStatModifiers"),
            Self::Revive => ("revive", "Revive"),
            Self::SetPresentation => ("set_presentation", "SetPresentation"),
            Self::BumpPresentation => ("bump_presentation", "BumpPresentation"),
            Self::SetHome => ("set_home", "SetHome"),
            Self::WalkTo => ("walk_to", "WalkTo"),
            Self::RunSpawner | Self::ConfigureSpawner => ("control_spawner", "ControlSpawner"),
            Self::Place => ("place", "Place"),
            Self::SendInput => ("send_input", "IoInput"),
            Self::FireOutput => ("fire_output", "IoOutput"),
            Self::SetUsable | Self::ClearUsable => ("set_usable", "SetUsable"),
            Self::SetTouch | Self::ClearTouch => ("set_touch", "SetTouch"),
            Self::Interact => ("interact", "Interact"),
        }
    }

    /// The record the op's variant carries: its own name, or the I/O ops' shared
    /// `IoSend`.
    fn record(self) -> &'static str {
        match self {
            Self::SendInput | Self::FireOutput => "IoSend",
            _ => self.member().1,
        }
    }

    /// The fields the engine's op carries, in order, as this module writes them.
    fn fields(self) -> &'static [&'static str] {
        match self {
            Self::SetStatBase => &["target", "stat", "value"],
            Self::AddStatModifier => &["target", "stat", "op", "value", "key"],
            Self::RemoveStatModifiers => &["target", "key"],
            Self::Revive => &["target", "health", "at"],
            Self::SetPresentation => &["target", "field", "value"],
            Self::BumpPresentation => &["target", "field"],
            Self::SetHome => &["target", "home"],
            Self::WalkTo => &["target", "goal", "speed_percent"],
            Self::RunSpawner | Self::ConfigureSpawner => &["target", "control"],
            Self::Place => &["target", "at", "yaw"],
            Self::SendInput | Self::FireOutput => &["target", "port", "value"],
            Self::SetUsable | Self::ClearUsable => &["target", "usable"],
            Self::SetTouch | Self::ClearTouch => &["target", "touch"],
            Self::Interact => &["user", "target", "volume", "kind"],
        }
    }

    /// The glue function's name.
    pub fn glue(self) -> &'static str {
        match self {
            Self::SetStatBase => SET_STAT_BASE,
            Self::AddStatModifier => ADD_STAT_MODIFIER,
            Self::RemoveStatModifiers => REMOVE_STAT_MODIFIERS,
            Self::Revive => REVIVE,
            Self::SetPresentation => SET_PRESENTATION,
            Self::BumpPresentation => BUMP_PRESENTATION,
            Self::SetHome => SET_HOME,
            Self::WalkTo => WALK_TO,
            Self::RunSpawner => RUN_SPAWNER,
            Self::ConfigureSpawner => CONFIGURE_SPAWNER,
            Self::Place => PLACE,
            Self::SendInput => SEND_INPUT,
            Self::FireOutput => FIRE_OUTPUT,
            Self::SetUsable => SET_USABLE,
            Self::ClearUsable => CLEAR_USABLE,
            Self::SetTouch => SET_TOUCH,
            Self::ClearTouch => CLEAR_TOUCH,
            Self::Interact => INTERACT,
        }
    }

    /// The glue function's parameters: the entity's handle, then the call's values.
    pub(crate) fn params(self) -> Vec<ValTy> {
        let mut p = vec![ValTy::I64];
        p.extend(match self {
            Self::SetStatBase => vec![ValTy::I32, ValTy::I32, ValTy::F64],
            Self::AddStatModifier => vec![
                ValTy::I32,
                ValTy::I32,
                ValTy::I32,
                ValTy::F64,
                ValTy::I32,
                ValTy::I32,
            ],
            Self::RemoveStatModifiers | Self::BumpPresentation => vec![ValTy::I32, ValTy::I32],
            Self::Revive => vec![
                ValTy::F64,
                ValTy::I32,
                ValTy::F64,
                ValTy::F64,
                ValTy::F64,
                ValTy::F64,
            ],
            Self::SetPresentation => vec![ValTy::I32, ValTy::I32, ValTy::F64],
            Self::SetHome => vec![ValTy::I32, ValTy::F64, ValTy::F64, ValTy::F64, ValTy::I64],
            Self::WalkTo => vec![ValTy::I32, ValTy::F64, ValTy::F64, ValTy::F64, ValTy::F64],
            Self::RunSpawner => vec![ValTy::I32],
            Self::Place => vec![ValTy::F64, ValTy::F64, ValTy::F64, ValTy::I32, ValTy::F64],
            Self::ConfigureSpawner => vec![
                ValTy::I32,
                ValTy::I64,
                ValTy::I32,
                ValTy::F64,
                ValTy::I32,
                ValTy::I64,
            ],
            Self::SendInput | Self::FireOutput => {
                let mut v = vec![ValTy::I32, ValTy::I32];
                v.extend(crate::reach_io::IO_VALUE);
                v
            }
            Self::SetUsable => {
                let mut v = vec![ValTy::I32; 4];
                v.extend([ValTy::F64; 5]);
                v
            }
            Self::SetTouch => vec![ValTy::F64, ValTy::F64, ValTy::F64, ValTy::I32],
            Self::ClearUsable | Self::ClearTouch => vec![],
            Self::Interact => vec![ValTy::I64, ValTy::I64],
        });
        p
    }
}

/// An op's numbers, from the bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReachOp {
    pub call: OpCall,
    /// The op's `EntityOp` variant.
    pub op: u32,
    /// `Target::Entity`.
    pub target_entity: u32,
    /// The engine's variant of each case of the prelude enum the call takes, in the
    /// prelude's order (a modifier's `StatChange`: `StatModOp`; a spawner's
    /// `SpawnerRun`: `SpawnerControl`), or the one variant it writes
    /// (`SpawnerControl::Configure`).
    pub changes: Vec<u32>,
}

impl ReachOp {
    /// The op's numbers for `call`, its record checked against the engine's: an
    /// engine whose op carries other fields builds no mod that uses it.
    pub fn resolve(
        bundle: &HostBundle,
        prelude: &patina_sema::HostPrelude,
        call: OpCall,
    ) -> Result<Self, String> {
        let d = &bundle.description;
        let s = &bundle.schemas;
        let (member, record) = call.member();
        let m = d.member("Entity", member)?;
        if m.record != format!("EntityOp::{record}") {
            return Err(format!(
                "`Entity.{member}` is `{}`, not `EntityOp::{record}`",
                m.record
            ));
        }
        d.member("Entity", "check_ops")?;
        let v = s.variant("EntityOp", record)?;
        let have: Vec<String> = match &v.payload {
            patina_host::schema::Payload::Struct(fields) => {
                fields.iter().map(|f| f.name.clone()).collect()
            }
            _ => s
                .fields(call.record())?
                .iter()
                .map(|f| f.name.clone())
                .collect(),
        };
        if have != call.fields() {
            return Err(format!(
                "the engine's `EntityOp::{record}` carries {have:?}, which this compiler does not write"
            ));
        }
        if call == OpCall::Revive {
            let pose: Vec<String> = s
                .fields("RevivePose")?
                .iter()
                .map(|f| f.name.clone())
                .collect();
            if pose != ["position", "yaw"] {
                return Err(format!(
                    "the engine's `RevivePose` carries {pose:?}, not a position and a yaw"
                ));
            }
        }
        check_fields(s, call)?;
        check_no_text(prelude, call)?;
        let cases = |name: &str, variant: &str| -> Result<Vec<u32>, String> {
            let cases = prelude
                .enums
                .iter()
                .find(|e| e.name == name)
                .ok_or(format!("the prelude has no `{name}`"))?;
            let mut out = Vec::new();
            for case in &cases.cases {
                out.push(s.variant(variant, &crate::bindings::camel(case))?.index);
            }
            Ok(out)
        };
        let changes = match call {
            OpCall::AddStatModifier => cases("StatChange", "StatModOp")?,
            OpCall::RunSpawner => cases("SpawnerRun", "SpawnerControl")?,
            OpCall::ConfigureSpawner => vec![s.variant("SpawnerControl", "Configure")?.index],
            OpCall::SetTouch => cases("TouchBy", "TouchWho")?,
            OpCall::Interact => vec![s.variant("InteractKind", "Used")?.index],
            OpCall::SendInput | OpCall::FireOutput => {
                crate::reach_io::check_io_values(bundle, prelude)?;
                Vec::new()
            }
            _ => Vec::new(),
        };
        Ok(ReachOp {
            call,
            op: v.index,
            target_entity: s.variant("Target", "Entity")?.index,
            changes,
        })
    }
}

/// The records an op's fields carry, as this module writes them: an engine whose
/// home, cell or spawner settings carry other fields builds no mod that uses them.
fn check_fields(s: &patina_host::schema::Schemas, call: OpCall) -> Result<(), String> {
    let want: &[(&str, &[&str])] = match call {
        OpCall::SetHome => &[
            ("HomeArea", &["anchor", "radius"]),
            ("BlockPos", &["x", "y", "z"]),
        ],
        OpCall::ConfigureSpawner => {
            &[("SpawnerSettings", &["max_alive", "cadence_ticks", "leash"])]
        }
        OpCall::SetUsable => &[(
            "UseVolumeSpec",
            &["min", "max", "hold_ticks", "reach", "prompt", "from_inside"],
        )],
        _ => &[],
    };
    for (record, fields) in want {
        let have: Vec<String> = s.fields(record)?.iter().map(|f| f.name.clone()).collect();
        if have != *fields {
            return Err(format!(
                "the engine's `{record}` carries {have:?}, which this compiler does not write"
            ));
        }
    }
    Ok(())
}

/// Every words parameter of these ops is a `string`: the ops write a text value's
/// bytes as the engine's `String`, and `text` for each reader is a message (a key
/// and its arguments, in the host's wire form), whose bytes are no words. A number
/// in one (`"${price}"`) is a byte past ASCII, which the engine's decode refuses as
/// a malformed op, so a prelude that gives one `text` builds no mod that uses it.
fn check_no_text(prelude: &patina_sema::HostPrelude, call: OpCall) -> Result<(), String> {
    for m in &prelude.members {
        let Some(target) = m.target.as_deref() else {
            continue;
        };
        if OpCall::of_target(target) != Some(call) {
            continue;
        }
        if let Some(p) = m
            .params
            .iter()
            .find(|p| p.ty.inner().unwrap_or(p.ty) == patina_sema::Ty::Text)
        {
            return Err(format!(
                "`{}`'s `{}` is `text`, which this compiler writes as a message, not the words the engine's op holds: the prelude must give it `string`",
                m.name, p.name
            ));
        }
    }
    Ok(())
}

impl Glue<'_> {
    /// The function behind one of this module's lowerings.
    pub fn reach_op_fn(&self, m: &mut Module, op: &ReachOp) -> Result<Function, String> {
        let call = op.call;
        if matches!(
            call,
            OpCall::SetHome
                | OpCall::WalkTo
                | OpCall::RunSpawner
                | OpCall::ConfigureSpawner
                | OpCall::Place
        ) {
            return self.nav_op_fn(m, op);
        }
        if matches!(
            call,
            OpCall::SendInput
                | OpCall::FireOutput
                | OpCall::SetUsable
                | OpCall::ClearUsable
                | OpCall::SetTouch
                | OpCall::ClearTouch
                | OpCall::Interact
        ) {
            return self.use_op_fn(m, op);
        }
        let stat = match call {
            OpCall::SetStatBase | OpCall::AddStatModifier => Some(self.stat_id_parts(m)?),
            _ => None,
        };
        let n = call.params().len();
        let mut b = FnBuilder::new(call.glue(), call.params(), vec![]);
        let a: Vec<Local> = (0..n).map(|i| b.param(i)).collect();
        // The stat's dense id, by its key: a key the game has no stat of fails the run.
        let stat_id = match stat {
            Some(parts) => Some(self.stat_id(m, &mut b, &parts, a[1], a[2])?),
            None => None,
        };
        // A key's or a field's bytes go after the op's fixed fields.
        let text_len = match call {
            OpCall::AddStatModifier => Some(a[6]),
            OpCall::RemoveStatModifiers | OpCall::SetPresentation | OpCall::BumpPresentation => {
                Some(a[2])
            }
            _ => None,
        };
        let size = b.set(ValTy::I32, Expr::Op(i32c(96)));
        if let Some(n) = text_len {
            b.assign(size, Expr::Bin(BinOp::Add, ValTy::I32, l(size), l(n)));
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
        let f32_at = |b: &mut FnBuilder, v: Local| {
            let bits = b.un(UnOp::F64ToF32Bits, ValTy::F64, l(v));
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
        // The op, then the target: the entity, by its handle.
        varint(&mut b, i64c(i64::from(op.op)));
        varint(&mut b, i64c(i64::from(op.target_entity)));
        varint(&mut b, l(a[0]));
        match call {
            OpCall::SetStatBase => {
                varint(&mut b, l(stat_id.expect("a stat")));
                f32_at(&mut b, a[3]);
            }
            OpCall::AddStatModifier => {
                varint(&mut b, l(stat_id.expect("a stat")));
                // The change: the prelude's case, the engine's variant.
                let change = self.case_table(m, &mut b, &op.changes, a[3]);
                varint(&mut b, l(change));
                f32_at(&mut b, a[4]);
                let key = fnv32(&mut b, a[5], a[6]);
                varint(&mut b, l(key));
            }
            OpCall::RemoveStatModifiers => {
                let key = fnv32(&mut b, a[1], a[2]);
                varint(&mut b, l(key));
            }
            OpCall::Revive => {
                f32_at(&mut b, a[1]);
                // `at`: the feet and the yaw, when a place is given.
                let given = a[2];
                b.store(MemTy::U8, l(p), 0, l(given));
                b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(1)));
                b.if_(l(given), |b| {
                    for (k, i) in [3usize, 4, 5].into_iter().enumerate() {
                        b.store(MemTy::F64, l(p), 8 * k as u32, l(a[i]));
                    }
                    b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(24)));
                    f32_at(b, a[6]);
                });
            }
            OpCall::SetPresentation => {
                text(&mut b, a[1], a[2]);
                f32_at(&mut b, a[3]);
            }
            OpCall::BumpPresentation => text(&mut b, a[1], a[2]),
            _ => unreachable!("written by nav_op_fn"),
        }
        let total = b.bin32(BinOp::Sub, l(p), l(buf));
        let body = b.bin32(BinOp::Sub, l(total), i32c(4));
        b.store(MemTy::I32, l(buf), 0, l(body));
        b.call_fn(SUBMIT_CHECKED, vec![l(buf), l(total)], &[]);
        b.ret(vec![]);
        Ok(b.finish())
    }

    /// [`SET_HOME`], [`WALK_TO`], [`RUN_SPAWNER`], [`CONFIGURE_SPAWNER`] or
    /// [`PLACE`]: the op, submitted as the mod.
    fn nav_op_fn(&self, m: &mut Module, op: &ReachOp) -> Result<Function, String> {
        let call = op.call;
        // A spawner's cadence is ticks at the world's rate.
        let rate = match call {
            OpCall::ConfigureSpawner => {
                let iface = format!("manifold:world/world-time@{}", self.resolved.version);
                Some(self.import(m, &iface, "tick-rate")?)
            }
            _ => None,
        };
        let params = call.params();
        let mut b = FnBuilder::new(call.glue(), params.clone(), vec![]);
        let a: Vec<Local> = (0..params.len()).map(|i| b.param(i)).collect();
        let buf = b.call_fn(
            patina_ir::runtime::ALLOC,
            vec![i32c(96), i32c(4)],
            &[ValTy::I32],
        )[0];
        let p = b.bin32(BinOp::Add, l(buf), i32c(4));
        let p = b.set(ValTy::I32, Expr::Op(l(p)));
        let varint = |b: &mut FnBuilder, v: Operand| {
            let next = b.call_fn(VARINT_WRITE, vec![l(p), v], &[ValTy::I32])[0];
            b.assign(p, Expr::Op(l(next)));
        };
        // An option's tag: one byte.
        let tag = |b: &mut FnBuilder, given: Local| {
            b.store(MemTy::U8, l(p), 0, l(given));
            b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(1)));
        };
        varint(&mut b, i64c(i64::from(op.op)));
        varint(&mut b, i64c(i64::from(op.target_entity)));
        varint(&mut b, l(a[0]));
        match call {
            // `home`: the place's cell and the leash, when a place is given.
            OpCall::SetHome => {
                tag(&mut b, a[1]);
                b.if_(l(a[1]), |b| {
                    for &v in &a[2..5] {
                        let down = b.un(UnOp::FFloor, ValTy::F64, l(v));
                        let cell = b.un(UnOp::F64ToI64, ValTy::F64, l(down));
                        patina_link::codec::write_zigzag(b, p, cell);
                    }
                    let leash = clamp(b, a[5], 0, i64::from(u16::MAX));
                    let next = b.call_fn(VARINT_WRITE, vec![l(p), l(leash)], &[ValTy::I32])[0];
                    b.assign(p, Expr::Op(l(next)));
                });
            }
            // `goal`, then the speed: a percent of the walk speed, 1 to 100.
            OpCall::WalkTo => {
                tag(&mut b, a[1]);
                b.if_(l(a[1]), |b| {
                    for (k, &v) in a[2..5].iter().enumerate() {
                        b.store(MemTy::F64, l(p), 8 * k as u32, l(v));
                    }
                    b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(24)));
                });
                let percent = ticks(&mut b, l(a[5]), i32c(100), Round::Nearest, 1, 100);
                let byte = b.un(UnOp::Wrap, ValTy::I64, l(percent));
                b.store(MemTy::U8, l(p), 0, l(byte));
                b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(1)));
            }
            // The prelude's case, the engine's variant.
            OpCall::RunSpawner => {
                let control = self.case_table(m, &mut b, &op.changes, a[1]);
                varint(&mut b, l(control));
            }
            // `Configure`: each setting when given (none keeps the spawner's).
            OpCall::ConfigureSpawner => {
                varint(&mut b, i64c(i64::from(op.changes[0])));
                let (rate, sig) = rate.expect("the tick rate");
                self.checked(&sig, &[], &b)?;
                let rate = b.call(rate, vec![], &[ValTy::I32])[0];
                let cadence = ticks(&mut b, l(a[4]), l(rate), Round::Up, 0, u32::MAX.into());
                let settings = [
                    (a[1], a[2], i64::from(u16::MAX)),
                    (a[3], cadence, i64::from(u32::MAX)),
                    (a[5], a[6], i64::from(u16::MAX)),
                ];
                for (given, v, max) in settings {
                    tag(&mut b, given);
                    b.if_(l(given), |b| {
                        let v = clamp(b, v, 0, max);
                        let next = b.call_fn(VARINT_WRITE, vec![l(p), l(v)], &[ValTy::I32])[0];
                        b.assign(p, Expr::Op(l(next)));
                    });
                }
            }
            // `at`, the feet; then the facing, a yaw in radians, when one is given.
            OpCall::Place => {
                for (k, &v) in a[1..4].iter().enumerate() {
                    b.store(MemTy::F64, l(p), 8 * k as u32, l(v));
                }
                b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(24)));
                tag(&mut b, a[4]);
                b.if_(l(a[4]), |b| {
                    let bits = b.un(UnOp::F64ToF32Bits, ValTy::F64, l(a[5]));
                    b.store(MemTy::I32, l(p), 0, l(bits));
                    b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(4)));
                });
            }
            _ => unreachable!("written by reach_op_fn"),
        }
        let total = b.bin32(BinOp::Sub, l(p), l(buf));
        let body = b.bin32(BinOp::Sub, l(total), i32c(4));
        b.store(MemTy::I32, l(buf), 0, l(body));
        b.call_fn(SUBMIT_CHECKED, vec![l(buf), l(total)], &[]);
        b.ret(vec![]);
        Ok(b.finish())
    }

    /// `gameplay.stat-id`'s callee, signature and answer's shape.
    pub(crate) fn stat_id_parts(&self, m: &mut Module) -> Result<StatId, String> {
        let iface = format!("manifold:entity/gameplay@{}", self.resolved.version);
        let (callee, sig) = self.import(m, &iface, "stat-id")?;
        let ret = self.types.result_of(&iface, "stat-id")?;
        let (po, ok, _) = self.types.result_payload(&ret)?;
        let (some_po, _) = self
            .types
            .option_payload(&ok.ok_or("`gameplay.stat-id` gives nothing")?)?;
        let lacks = Self::text(m, "the game has no stat of that key");
        Ok(StatId {
            callee,
            sig,
            ret,
            po,
            some_po,
            lacks,
        })
    }

    /// The stat's dense id, by its key (`key`, `len`), widened; a refusal, or a key
    /// the game has no stat of, fails the run.
    pub(crate) fn stat_id(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        s: &StatId,
        key: Local,
        len: Local,
    ) -> Result<Local, String> {
        let ip = Self::alloc(b, self.types.size(&s.ret).max(16), 8);
        let args = vec![l(key), l(len), l(ip)];
        self.checked_read(&s.sig, &args, b)?;
        b.emit(Inst::Call {
            callee: s.callee.clone(),
            args,
            results: vec![],
        });
        self.refuse_unless_ok(b, m, &s.ret, ip, "the stat was not looked up")?;
        let some = b.load(MemTy::U8, l(ip), s.po);
        let none = b.un(UnOp::Eqz, ValTy::I32, l(some));
        b.if_(l(none), |b| {
            b.call_fn(FAIL_HERE, vec![s.lacks.0.clone(), s.lacks.1.clone()], &[]);
        });
        let id = b.load(MemTy::I32, l(ip), s.po + s.some_po);
        Ok(b.un(UnOp::ExtendU, ValTy::I32, l(id)))
    }

    /// The engine's variant of a prelude enum's case `case`, from `table` (the
    /// variants in the cases' order), widened: a table of words in the module's data.
    pub(crate) fn case_table(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        table: &[u32],
        case: Local,
    ) -> Local {
        let bytes: Vec<u8> = table.iter().flat_map(|v| v.to_le_bytes()).collect();
        let d = m.data(bytes);
        let at = b.bin32(BinOp::Mul, l(case), i32c(4));
        let base = b.set(ValTy::I32, Expr::Op(Operand::Data(d)));
        let at = b.bin32(BinOp::Add, l(base), l(at));
        let v = b.load(MemTy::I32, l(at), 0);
        b.un(UnOp::ExtendU, ValTy::I32, l(v))
    }
}

/// `gameplay.stat-id`, as [`Glue::stat_id`] calls it.
pub(crate) struct StatId {
    callee: patina_ir::Callee,
    sig: patina_wasm::abi::CoreSig,
    ret: wit_parser::Type,
    po: u32,
    some_po: u32,
    lacks: (Operand, Operand),
}

/// `v` within `min..=max`: a number past what the op's field holds is its most, which
/// the engine's check then judges (a leash of 65,535 is past any home's).
fn clamp(b: &mut FnBuilder, v: Local, min: i64, max: i64) -> Local {
    let out = b.set(ValTy::I64, Expr::Op(l(v)));
    let low = b.bin64(BinOp::LtS, l(out), i64c(min));
    b.if_(l(low), |b| b.assign(out, Expr::Op(i64c(min))));
    let high = b.bin64(BinOp::GtS, l(out), i64c(max));
    b.if_(l(high), |b| b.assign(out, Expr::Op(i64c(max))));
    out
}

/// A modifier key's number: the 32-bit FNV-1a of its words, so a mod names its key
/// (`"frost"`) and the engine keeps a number. Keys are the mod's own, so two of its
/// words alike in their hash are the one collision that matters, one in four billion.
pub(crate) fn fnv32(b: &mut FnBuilder, ptr: Local, len: Local) -> Local {
    const OFFSET: i64 = 0x811c_9dc5;
    const PRIME: i64 = 0x0100_0193;
    let h = b.set(ValTy::I64, Expr::Op(i64c(OFFSET)));
    let i = b.set(ValTy::I32, Expr::Op(i32c(0)));
    b.loop_(|b| {
        let done = b.bin32(BinOp::GeS, l(i), l(len));
        b.emit(Inst::BrIf(l(done), 1));
        let at = b.bin32(BinOp::Add, l(ptr), l(i));
        let byte = b.load(MemTy::U8, l(at), 0);
        let byte = b.un(UnOp::ExtendU, ValTy::I32, l(byte));
        let x = b.bin64(BinOp::Xor, l(h), l(byte));
        let x = b.bin64(BinOp::Mul, l(x), i64c(PRIME));
        b.assign(
            h,
            Expr::Bin(BinOp::And, ValTy::I64, l(x), i64c(0xffff_ffff)),
        );
        b.assign(i, Expr::Bin(BinOp::Add, ValTy::I32, l(i), i32c(1)));
        b.emit(Inst::Br(0));
    });
    h
}
