//! Players' names, modes and flight, and bodies' movement settings, stance, velocity
//! and pushes [stage 28: mod reach, batch 2]: `player.name`, `rename`, `mode`,
//! `set_mode`, `flight_sources`, `grant_flight`, `revoke_flight`; `entity.movement`'s
//! settings beside `gravity`, read and set; `entity.on_ground`, `flying`, `eye`,
//! `velocity` and `push`.
//!
//! Each is one glue function over the engine's `manifold:entity/player-state`,
//! `player-names` or `motion`, or the `read-entities` row, made only when a mod calls
//! it: [`BodyCall`] names it and the prelude target it lowers, and [`Glue::body_fn`]
//! builds it. A player is named to the engine by its connection's peer, as
//! `player-body` names one; a body by its entity's handle.

use patina_ir::build::{FnBuilder, i32c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};

use crate::glue::{Glue, fill};

/// `(peer) -> string?`: the name a player shows.
pub const PLAYER_NAME: &str = "patina.host.player.name";
/// `(peer, name) -> string`: the name shown after a rename.
pub const PLAYER_RENAME: &str = "patina.host.player.rename";
/// `(peer) -> PlayerMode?`.
pub const PLAYER_MODE: &str = "patina.host.player.mode";
/// `(peer, mode)`.
pub const PLAYER_SET_MODE: &str = "patina.host.player.set_mode";
/// `(peer) -> [string]`.
pub const FLIGHT_SOURCES: &str = "patina.host.player.flight_sources";
/// `(peer, source)`.
pub const GRANT_FLIGHT: &str = "patina.host.player.grant_flight";
/// `(peer, source)`.
pub const REVOKE_FLIGHT: &str = "patina.host.player.revoke_flight";
/// `(body) -> value?`: one per setting, `patina.host.movement.<setting>`.
pub const MOVEMENT: &str = "patina.host.movement.";
/// `(body, value)`: one per setting, `patina.host.movement.set_<setting>`.
pub const SET_MOVEMENT: &str = "patina.host.movement.set_";
/// `(entity) -> bool`, `bool` or `Vec3?`: one per part of a body's stance,
/// `patina.host.entity.<part>`.
pub const STANCE: &str = "patina.host.entity.";
/// `(entity) -> Vec3`.
pub const VELOCITY: &str = "patina.host.entity.velocity";
/// `(entity, x, y, z)`.
pub const PUSH: &str = "patina.host.entity.push";

/// `read-entities`' velocity field: three `f32`s after the row's header.
const VELOCITY_FIELD: i32 = 1 << 1;
/// The fields of the engine's `movement-change`, in its order: a change names the
/// one a setter sets and leaves the rest as they are.
const CHANGE_FIELDS: [&str; 6] = [
    "fly-speed-scale",
    "no-clip",
    "fly-camera-relative",
    "fly-momentum",
    "gravity-scale",
    "walk-speed-mul",
];

/// A movement setting the prelude reads, and sets where the engine lets a mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Setting {
    FlySpeed,
    NoClip,
    FlyFollowsView,
    FlyMomentum,
    WalkScale,
    JumpScale,
    WalkMultiplier,
}

impl Setting {
    const ALL: [Setting; 7] = [
        Self::FlySpeed,
        Self::NoClip,
        Self::FlyFollowsView,
        Self::FlyMomentum,
        Self::WalkScale,
        Self::JumpScale,
        Self::WalkMultiplier,
    ];

    /// The prelude's word.
    fn word(self) -> &'static str {
        match self {
            Self::FlySpeed => "fly_speed",
            Self::NoClip => "no_clip",
            Self::FlyFollowsView => "fly_follows_view",
            Self::FlyMomentum => "fly_momentum",
            Self::WalkScale => "walk_scale",
            Self::JumpScale => "jump_scale",
            Self::WalkMultiplier => "walk_multiplier",
        }
    }

    fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.word() == word)
    }

    /// The engine's field, in `movement-settings` and (when it can be set)
    /// `movement-change`.
    fn field(self) -> &'static str {
        match self {
            Self::FlySpeed => "fly-speed-scale",
            Self::NoClip => "no-clip",
            Self::FlyFollowsView => "fly-camera-relative",
            Self::FlyMomentum => "fly-momentum",
            Self::WalkScale => "walk-speed-scale",
            Self::JumpScale => "jump-scale",
            Self::WalkMultiplier => "walk-speed-mul",
        }
    }

    /// A `bool` (else a number: a `float`, or the momentum's `time` in seconds).
    fn is_bool(self) -> bool {
        matches!(self, Self::NoClip | Self::FlyFollowsView)
    }

    /// The value's core type in Patina.
    fn flat(self) -> ValTy {
        if self.is_bool() {
            ValTy::I32
        } else {
            ValTy::F64
        }
    }
}

/// A part of a body's stance (`motion.body-state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stance {
    OnGround,
    Flying,
    Eye,
}

impl Stance {
    fn word(self) -> &'static str {
        match self {
            Self::OnGround => "on_ground",
            Self::Flying => "flying",
            Self::Eye => "eye",
        }
    }
}

/// One of the calls this module makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodyCall {
    Name,
    Rename,
    Mode,
    SetMode,
    FlightSources,
    GrantFlight,
    RevokeFlight,
    Movement(Setting),
    SetMovement(Setting),
    Stance(Stance),
    Velocity,
    Push,
}

impl BodyCall {
    /// The call a prelude binding's target names, if it is one of these: a host
    /// member, or a `guest:` target the backend makes.
    pub fn of_target(target: &str) -> Option<Self> {
        Some(match target {
            "Player.display_name" => Self::Name,
            "Player.set_display_name" => Self::Rename,
            "Player.mode" => Self::Mode,
            "Player.set_mode" => Self::SetMode,
            "Player.flight_sources" => Self::FlightSources,
            "Player.grant_flight" => Self::GrantFlight,
            "Player.revoke_flight" => Self::RevokeFlight,
            "guest:entity.on_ground" => Self::Stance(Stance::OnGround),
            "guest:entity.flying" => Self::Stance(Stance::Flying),
            "guest:entity.eye" => Self::Stance(Stance::Eye),
            "guest:entity.velocity" => Self::Velocity,
            "Entity.push" => Self::Push,
            t => {
                let word = t.strip_prefix("guest:movement.")?;
                match word.strip_prefix("set_") {
                    Some(set) => Self::SetMovement(Setting::of(set)?),
                    None => Self::Movement(Setting::of(word)?),
                }
            }
        })
    }

    /// The glue function's name.
    pub fn glue(self) -> String {
        match self {
            Self::Name => PLAYER_NAME.into(),
            Self::Rename => PLAYER_RENAME.into(),
            Self::Mode => PLAYER_MODE.into(),
            Self::SetMode => PLAYER_SET_MODE.into(),
            Self::FlightSources => FLIGHT_SOURCES.into(),
            Self::GrantFlight => GRANT_FLIGHT.into(),
            Self::RevokeFlight => REVOKE_FLIGHT.into(),
            Self::Movement(s) => format!("{MOVEMENT}{}", s.word()),
            Self::SetMovement(s) => format!("{SET_MOVEMENT}{}", s.word()),
            Self::Stance(s) => format!("{STANCE}{}", s.word()),
            Self::Velocity => VELOCITY.into(),
            Self::Push => PUSH.into(),
        }
    }

    /// The values the glue function takes, of the call's: a player is its peer
    /// alone (of its peer, its id's halves and its body), an entity or a movement
    /// its handle alone; then the call's values, as written.
    pub fn args(self, args: Vec<Operand>) -> Vec<Operand> {
        let skip = match self {
            Self::Name
            | Self::Rename
            | Self::Mode
            | Self::SetMode
            | Self::FlightSources
            | Self::GrantFlight
            | Self::RevokeFlight => 5,
            _ => 2,
        };
        let mut out: Vec<Operand> = args.iter().take(1).cloned().collect();
        out.extend(args.into_iter().skip(skip));
        out
    }

    /// Whether code that computes only may make a `guest:` call of these: a read, in
    /// a mode the host admits for the functions it calls.
    pub fn reads(self, read_mode: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Self::Movement(_) => read_mode("manifold:entity/motion#movement-of"),
            Self::Stance(_) => read_mode("manifold:entity/motion#body-state"),
            Self::Velocity => read_mode("manifold:entity/entity#read-entities"),
            _ => false,
        }
    }
}

impl Glue<'_> {
    fn players_if(&self, names: bool) -> String {
        let name = if names {
            "player-names"
        } else {
            "player-state"
        };
        format!("manifold:entity/{name}@{}", self.resolved.version)
    }

    /// The function behind one of this module's lowerings.
    pub fn body_fn(&self, m: &mut Module, call: BodyCall) -> Result<Function, String> {
        match call {
            BodyCall::Name => self.player_text_fn(m, PLAYER_NAME, "display-name"),
            BodyCall::Mode => self.player_text_fn(m, PLAYER_MODE, "mode"),
            BodyCall::Rename => self.rename_fn(m),
            BodyCall::SetMode => self.player_write_fn(m, PLAYER_SET_MODE, "set-mode"),
            BodyCall::GrantFlight => self.player_write_fn(m, GRANT_FLIGHT, "grant-flight"),
            BodyCall::RevokeFlight => self.player_write_fn(m, REVOKE_FLIGHT, "revoke-flight"),
            BodyCall::FlightSources => self.flight_sources_fn(m),
            BodyCall::Movement(s) => self.movement_setting_fn(m, s),
            BodyCall::SetMovement(s) => self.set_movement_setting_fn(m, s),
            BodyCall::Stance(s) => self.stance_fn(m, s),
            BodyCall::Velocity => self.velocity_fn(m),
            BodyCall::Push => self.push_fn(m),
        }
    }

    /// [`PLAYER_NAME`] or [`PLAYER_MODE`]: `player-state.display-name` or `mode` of
    /// the peer, a `string?` (a mode's key is a `PlayerMode`'s).
    fn player_text_fn(&self, m: &mut Module, name: &str, func: &str) -> Result<Function, String> {
        let iface = self.players_if(false);
        let (callee, sig) = self.import(m, &iface, func)?;
        let ret = self.types.result_of(&iface, func)?;
        let (po, _) = self.types.option_payload(&ret)?;
        let mut b = FnBuilder::new(
            name,
            vec![ValTy::I64],
            vec![ValTy::I32, ValTy::I32, ValTy::I32],
        );
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(b.param(0)), l(rp)];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let some = b.load(MemTy::U8, l(rp), 0);
        let ptr = b.set(ValTy::I32, Expr::Op(i32c(0)));
        let len = b.set(ValTy::I32, Expr::Op(i32c(0)));
        b.if_(l(some), |b| {
            b.assign(
                ptr,
                Expr::Load {
                    ty: MemTy::I32,
                    addr: l(rp),
                    offset: po,
                },
            );
            b.assign(
                len,
                Expr::Load {
                    ty: MemTy::I32,
                    addr: l(rp),
                    offset: po + 4,
                },
            );
        });
        b.ret(vec![l(some), l(ptr), l(len)]);
        Ok(b.finish())
    }

    /// Call `func` of `iface` with the peer, a string and the answer's pointer; a
    /// refusal fails the run saying `what`. Where the answer is.
    #[allow(clippy::too_many_arguments)]
    fn peer_text_call(
        &self,
        m: &mut Module,
        b: &mut FnBuilder,
        iface: &str,
        func: &str,
        what: &str,
    ) -> Result<(Local, wit_parser::Type), String> {
        let (callee, sig) = self.import(m, iface, func)?;
        let ret = self.types.result_of(iface, func)?;
        let rp = Self::alloc(b, self.types.size(&ret).max(16), 8);
        let args = vec![l(b.param(0)), l(b.param(1)), l(b.param(2)), l(rp)];
        self.checked_read(&sig, &args, b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        self.refuse_unless_ok(b, m, &ret, rp, what)?;
        Ok((rp, ret))
    }

    /// [`PLAYER_SET_MODE`], [`GRANT_FLIGHT`] or [`REVOKE_FLIGHT`]: the write, made
    /// when the run succeeds. A refusal fails the run in the engine's words (a
    /// player who has left, a mode the game has none of, a source not the mod's).
    fn player_write_fn(&self, m: &mut Module, name: &str, func: &str) -> Result<Function, String> {
        let mut b = FnBuilder::new(name, vec![ValTy::I64, ValTy::I32, ValTy::I32], vec![]);
        let what = match func {
            "set-mode" => "the player's mode was not set",
            "grant-flight" => "the player was not let fly",
            _ => "the player's flight was not taken back",
        };
        self.peer_text_call(m, &mut b, &self.players_if(false), func, what)?;
        b.ret(vec![]);
        Ok(b.finish())
    }

    /// [`PLAYER_RENAME`]: `player-names.set-display-name`, the name shown given
    /// back; a refusal fails the run.
    fn rename_fn(&self, m: &mut Module) -> Result<Function, String> {
        let mut b = FnBuilder::new(
            PLAYER_RENAME,
            vec![ValTy::I64, ValTy::I32, ValTy::I32],
            vec![ValTy::I32, ValTy::I32],
        );
        let (rp, ret) = self.peer_text_call(
            m,
            &mut b,
            &self.players_if(true),
            "set-display-name",
            "the player was not renamed",
        )?;
        let (po, _, _) = self.types.result_payload(&ret)?;
        let ptr = b.load(MemTy::I32, l(rp), po);
        let len = b.load(MemTy::I32, l(rp), po + 4);
        b.ret(vec![l(ptr), l(len)]);
        Ok(b.finish())
    }

    /// [`FLIGHT_SOURCES`]: `player-state.flight-sources` of the peer, as a list of
    /// strings in Patina's rows (a string's pointer and length, eight bytes each).
    fn flight_sources_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = self.players_if(false);
        let (callee, sig) = self.import(m, &iface, "flight-sources")?;
        let ret = self.types.result_of(&iface, "flight-sources")?;
        let entry = self.types.size(&self.types.list_element(&ret)?) as i32;
        let row = patina_ir::lower::list_stride(patina_sema::Ty::Str) as i32;
        let mut b = FnBuilder::new(
            FLIGHT_SOURCES,
            vec![ValTy::I64],
            vec![ValTy::I32, ValTy::I32],
        );
        let rp = Self::alloc(&mut b, 8, 4);
        let args = vec![l(b.param(0)), l(rp)];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let ptr = b.load(MemTy::I32, l(rp), 0);
        let n = b.load(MemTy::I32, l(rp), 4);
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
            let k = b.bin32(BinOp::Mul, l(i), i32c(entry));
            let e = b.bin32(BinOp::Add, l(ptr), l(k));
            let k = b.bin32(BinOp::Mul, l(i), i32c(row));
            let r = b.bin32(BinOp::Add, l(out), l(k));
            let at = b.load(MemTy::I32, l(e), 0);
            let len = b.load(MemTy::I32, l(e), 4);
            b.store(MemTy::I32, l(r), 0, l(at));
            b.store(MemTy::I32, l(r), 8, l(len));
            b.assign(i, Expr::Bin(BinOp::Add, ValTy::I32, l(i), i32c(1)));
            b.emit(Inst::Br(0));
        });
        b.ret(vec![l(out), l(n)]);
        Ok(b.finish())
    }

    /// [`MOVEMENT`]`<setting>`: `motion.movement-of` of the body, the one setting,
    /// none for a body no player controls.
    fn movement_setting_fn(&self, m: &mut Module, s: Setting) -> Result<Function, String> {
        let (iface, func) = self.host_fn("Entity", "movement")?;
        let (callee, sig) = self.import(m, &iface, &func)?;
        let ret = self.types.result_of(&iface, &func)?;
        let (po, settings) = self.types.option_payload(&ret)?;
        let (at, _) = self.types.field(&settings, s.field())?;
        let name = BodyCall::Movement(s).glue();
        let mut b = FnBuilder::new(&name, vec![ValTy::I64], vec![ValTy::I32, s.flat()]);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(b.param(0)), l(rp)];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let some = b.load(MemTy::U8, l(rp), 0);
        let v = match s.is_bool() {
            true => b.set(ValTy::I32, Expr::Op(i32c(0))),
            false => b.set(ValTy::F64, Expr::Op(Operand::F64(0f64.to_bits()))),
        };
        b.if_(l(some), |b| {
            if s.is_bool() {
                let flag = b.load(MemTy::U8, l(rp), po + at);
                b.assign(v, Expr::Op(l(flag)));
            } else {
                let bits = b.load(MemTy::I32, l(rp), po + at);
                b.assign(v, Expr::Un(UnOp::F32BitsToF64, ValTy::I32, l(bits)));
            }
        });
        b.ret(vec![l(some), l(v)]);
        Ok(b.finish())
    }

    /// [`SET_MOVEMENT`]`<setting>`: `motion.set-movement` of the body, a change that
    /// names the one setting, made when the run succeeds. Every refusal fails the
    /// run: a body no player controls, a value out of range, a mod without the node
    /// a setting needs to leave ordinary.
    fn set_movement_setting_fn(&self, m: &mut Module, s: Setting) -> Result<Function, String> {
        if !CHANGE_FIELDS.contains(&s.field()) {
            return Err(format!(
                "`movement.{}` is read only: the engine sets it from the body's stats",
                s.word()
            ));
        }
        let (iface, func) = self.host_fn("Entity", "set_movement")?;
        let (callee, sig) = self.import(m, &iface, &func)?;
        let ret = self.types.result_of(&iface, &func)?;
        let change = self.types.param_of(&iface, &func, "change")?;
        for f in CHANGE_FIELDS {
            self.types.field(&change, f)?;
        }
        let name = BodyCall::SetMovement(s).glue();
        let mut b = FnBuilder::new(&name, vec![ValTy::I64, s.flat()], vec![]);
        let value = b.param(1);
        // The body, then each field's option: named (the setting's) or not.
        let mut values = vec![l(b.param(0))];
        for (k, f) in CHANGE_FIELDS.iter().enumerate() {
            let slot = sig.params.get(2 + 2 * k).copied().unwrap_or(ValTy::I32);
            if *f == s.field() {
                values.push(i32c(1));
                values.push(match slot {
                    ValTy::F32 => l(b.un(UnOp::F64ToF32, ValTy::F64, l(value))),
                    _ => l(value),
                });
            } else {
                values.push(i32c(0));
                values.push(match slot {
                    ValTy::F32 => Operand::F32(0),
                    ValTy::F64 => Operand::F64(0),
                    ValTy::I64 => Operand::I64(0),
                    _ => i32c(0),
                });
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
        self.refuse_saying(
            &mut b,
            m,
            &ret,
            rp,
            "the body's movement wasn't set",
            &[],
            &[("no-body", "the entity is gone")],
        )?;
        b.ret(vec![]);
        Ok(b.finish())
    }

    /// [`STANCE`]`<part>`: `motion.body-state` of the entity: whether it stands on
    /// the ground or flies (false for no body), or its eye (none for no body).
    fn stance_fn(&self, m: &mut Module, s: Stance) -> Result<Function, String> {
        let (iface, func) = self.host_fn("Entity", "body_state")?;
        let (callee, sig) = self.import(m, &iface, &func)?;
        let ret = self.types.result_of(&iface, &func)?;
        let (po, stance) = self.types.option_payload(&ret)?;
        let name = BodyCall::Stance(s).glue();
        let results = match s {
            Stance::Eye => vec![ValTy::I32, ValTy::F64, ValTy::F64, ValTy::F64],
            _ => vec![ValTy::I32],
        };
        let mut b = FnBuilder::new(&name, vec![ValTy::I64], results);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(b.param(0)), l(rp)];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let some = b.load(MemTy::U8, l(rp), 0);
        match s {
            Stance::OnGround | Stance::Flying => {
                let field = if s == Stance::Flying {
                    "flying"
                } else {
                    "on-ground"
                };
                let (at, _) = self.types.field(&stance, field)?;
                let v = b.set(ValTy::I32, Expr::Op(i32c(0)));
                b.if_(l(some), |b| {
                    b.assign(
                        v,
                        Expr::Load {
                            ty: MemTy::U8,
                            addr: l(rp),
                            offset: po + at,
                        },
                    );
                });
                b.ret(vec![l(v)]);
            }
            Stance::Eye => {
                let (eye_at, eye) = self.types.field(&stance, "eye")?;
                let at: Vec<u32> = ["x", "y", "z"]
                    .iter()
                    .map(|f| self.types.field(&eye, f).map(|(o, _)| po + eye_at + o))
                    .collect::<Result<_, _>>()?;
                let zero = Operand::F64(0f64.to_bits());
                let out: Vec<Local> = (0..3)
                    .map(|_| b.set(ValTy::F64, Expr::Op(zero.clone())))
                    .collect();
                b.if_(l(some), |b| {
                    for (&o, &v) in at.iter().zip(&out) {
                        b.assign(
                            v,
                            Expr::Load {
                                ty: MemTy::F64,
                                addr: l(rp),
                                offset: o,
                            },
                        );
                    }
                });
                b.ret(vec![l(some), l(out[0]), l(out[1]), l(out[2])]);
            }
        }
        Ok(b.finish())
    }

    /// [`VELOCITY`]: the entity's row, read for its velocity alone (three `f32`s
    /// after the header); zero for one that has none, or one that is gone.
    fn velocity_fn(&self, m: &mut Module) -> Result<Function, String> {
        let mut b = FnBuilder::new(VELOCITY, vec![ValTy::I64], vec![ValTy::F64; 3]);
        let zero = Operand::F64(0f64.to_bits());
        let nothing = vec![zero.clone(), zero.clone(), zero.clone()];
        let (first, has) = self.field_row(&mut b, m, VELOCITY_FIELD, nothing)?;
        let out: Vec<Local> = (0..3)
            .map(|_| b.set(ValTy::F64, Expr::Op(zero.clone())))
            .collect();
        b.if_(l(has), |b| {
            for (k, &v) in out.iter().enumerate() {
                let bits = b.load(MemTy::I32, l(first), 24 + 4 * k as u32);
                b.assign(v, Expr::Un(UnOp::F32BitsToF64, ValTy::I32, l(bits)));
            }
        });
        b.ret(vec![l(out[0]), l(out[1]), l(out[2])]);
        Ok(b.finish())
    }

    /// [`PUSH`]: `motion.push` of the body by the velocity, made when the run
    /// succeeds. A refusal fails the run: a thing that isn't a player's or a walking
    /// creature's body, a mod without `entity.movement`.
    fn push_fn(&self, m: &mut Module) -> Result<Function, String> {
        let (iface, func) = self.host_fn("Entity", "push")?;
        let (callee, sig) = self.import(m, &iface, &func)?;
        let ret = self.types.result_of(&iface, &func)?;
        let mut b = FnBuilder::new(
            PUSH,
            vec![ValTy::I64, ValTy::F64, ValTy::F64, ValTy::F64],
            vec![],
        );
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let mut args = vec![l(b.param(0))];
        for i in 1..4 {
            let v = b.param(i);
            args.push(l(b.un(UnOp::F64ToF32, ValTy::F64, l(v))));
        }
        args.push(l(rp));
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
            "the body wasn't pushed",
            &[],
            &[("no-body", "the entity isn't a body a push moves")],
        )?;
        b.ret(vec![]);
        Ok(b.finish())
    }
}
