//! Players' chat and the mod's own commands [stage 31: mod reach, batch 5]:
//! `on chat(player, line)`, `on command(name, run, by)`, and a run's values and
//! answer (`run.word`, `integer`, `number`, `flag`, `place`, `given`, `reply`).
//!
//! - **Chat** is the engine's `chat-line` host event, sent only to a mod that links
//!   `manifold:net/chat`, which the operator allows (operator consent): a mod hears
//!   what the server broadcast, and cannot change or stop it.
//! - **Commands** are declared as data (`data/commands/<name>.ron`: the path, the
//!   argument syntax, whether only admins may run it, the help line). The engine
//!   parses and checks a run's words before the mod hears it as `command-run`, and
//!   the run is good for the walk it arrives in. A run's values are read by the
//!   names its syntax gives them (`manifold:net/commands`' `value`, `given`); its
//!   answer (`reply`) goes to its runner's console when the run succeeds.
//!
//! Both events are heard on the experience's carrier, as a world's closing is: a
//! line and a command are the experience's, not one world's. [`NetEvent`] decodes
//! each record ([`Glue::net_events`]); [`CommandCall`] names each call of a run and
//! [`Glue::command_fn`] builds it.

use patina_host::schema::Schemas;
use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};
use patina_link::codec::{read_varint, read_varint32};

use crate::glue::Glue;

/// What [`Glue::net_events`] calls for each component that hears an event: the
/// builder, the carrier's handle and lasting id, the event's variant and the
/// dispatch's values after them.
pub(crate) type Dispatch<'a> = dyn Fn(&mut FnBuilder, Local, Local, u32, &[Operand]) + 'a;

/// `(run, name, len) -> string?`: a word, an entity as typed, or the rest of the
/// line.
pub const WORD: &str = "patina.host.command.word";
/// `(run, name, len) -> int?`.
pub const INTEGER: &str = "patina.host.command.integer";
/// `(run, name, len) -> float?`: a number, or a whole one.
pub const NUMBER: &str = "patina.host.command.number";
/// `(run, name, len) -> bool?`.
pub const FLAG: &str = "patina.host.command.flag";
/// `(run, name, len) -> Vec3?`: three numbers, made absolute from the runner.
pub const PLACE: &str = "patina.host.command.place";
/// `(run, name, len) -> bool`: whether the run gave a value, option or word.
pub const GIVEN: &str = "patina.host.command.given";
/// `(run, text, len, failed)`: answer the runner.
pub const REPLY: &str = "patina.host.command.reply";

/// What a value read takes of `command-value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueRead {
    Word,
    Integer,
    Number,
    Flag,
    Place,
}

impl ValueRead {
    /// The glue function's results: whether there is one, then its values.
    fn results(self) -> Vec<ValTy> {
        let mut out = vec![ValTy::I32];
        out.extend(match self {
            Self::Word => vec![ValTy::I32, ValTy::I32],
            Self::Integer => vec![ValTy::I64],
            Self::Number => vec![ValTy::F64],
            Self::Flag => vec![ValTy::I32],
            Self::Place => vec![ValTy::F64; 3],
        });
        out
    }
}

/// One of a run's calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandCall {
    Value(ValueRead),
    Given,
    Reply,
}

impl CommandCall {
    /// The call a prelude binding's target names, if it is one of these.
    pub fn of_target(target: &str) -> Option<Self> {
        Some(match target {
            "CommandRun.value" => Self::Value(ValueRead::Word),
            "guest:command.integer" => Self::Value(ValueRead::Integer),
            "guest:command.number" => Self::Value(ValueRead::Number),
            "guest:command.flag" => Self::Value(ValueRead::Flag),
            "guest:command.place" => Self::Value(ValueRead::Place),
            "CommandRun.given" => Self::Given,
            "CommandRun.reply" => Self::Reply,
            _ => return None,
        })
    }

    /// The glue function's name.
    pub fn glue(self) -> &'static str {
        match self {
            Self::Value(ValueRead::Word) => WORD,
            Self::Value(ValueRead::Integer) => INTEGER,
            Self::Value(ValueRead::Number) => NUMBER,
            Self::Value(ValueRead::Flag) => FLAG,
            Self::Value(ValueRead::Place) => PLACE,
            Self::Given => GIVEN,
            Self::Reply => REPLY,
        }
    }

    /// Whether code that computes only may make this call: a run's reads, in a mode
    /// the host admits for the functions it calls; never its answer.
    pub fn reads(self, read_mode: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Self::Value(_) => read_mode("manifold:net/commands#value"),
            Self::Given => read_mode("manifold:net/commands#given"),
            Self::Reply => false,
        }
    }
}

/// A world event of this module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NetEvent {
    /// `HostEvent::ChatLine { peer, player, name, text }`: `on chat(player, line)`.
    Chat,
    /// `HostEvent::CommandRun { run, path, peer, player, admin }`:
    /// `on command(name, run, by)`.
    Command,
}

impl NetEvent {
    const ALL: [Self; 2] = [Self::Chat, Self::Command];

    /// The `HostEvent` variant, and the fields this module reads, in order.
    fn record(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Chat => ("ChatLine", &["peer", "player", "name", "text"]),
            Self::Command => ("CommandRun", &["run", "path", "peer", "player", "admin"]),
        }
    }

    /// The events among `variants` (the world events a mod hears), each by its
    /// variant: an engine whose records carry other fields builds no mod that hears
    /// them.
    pub fn among(schemas: &Schemas, variants: &[u32]) -> Result<Vec<(u32, Self)>, String> {
        let mut out = Vec::new();
        for event in Self::ALL {
            let (name, fields) = event.record();
            let Ok(v) = schemas.variant("HostEvent", name) else {
                continue;
            };
            if !variants.contains(&v.index) {
                continue;
            }
            let patina_host::schema::Payload::Struct(have) = &v.payload else {
                return Err(format!("`HostEvent::{name}` carries no fields"));
            };
            let have: Vec<&str> = have.iter().map(|f| f.name.as_str()).collect();
            if have != fields {
                return Err(format!(
                    "the engine's `HostEvent::{name}` carries {have:?}, which this compiler does not read"
                ));
            }
            out.push((v.index, event));
        }
        Ok(out)
    }

    /// The event `variant` names, if it is one of these.
    pub fn of_variant(schemas: &Schemas, variant: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|e| {
            schemas
                .variant("HostEvent", e.record().0)
                .is_ok_and(|v| v.index == variant)
        })
    }

    /// A dispatch's values after the player's five: a chat line's text; a
    /// command's name, its run, and whether a player ran it.
    pub fn extra_params(self) -> Vec<ValTy> {
        match self {
            Self::Chat => vec![ValTy::I32, ValTy::I32],
            Self::Command => vec![ValTy::I32, ValTy::I32, ValTy::I64, ValTy::I32],
        }
    }

    /// The handler's values, as many as it names (`named`), from the player's
    /// (`player`) and the event's own (`extra`, as [`Self::extra_params`] orders
    /// them).
    pub fn handler_args(
        self,
        named: usize,
        player: Vec<Operand>,
        extra: &[Operand],
    ) -> Vec<Operand> {
        let mut out = Vec::new();
        match self {
            // (player: Player, line: string)
            Self::Chat => {
                if named >= 1 {
                    out.extend(player);
                }
                if named >= 2 {
                    out.extend(extra[..2].iter().cloned());
                }
            }
            // (name: string, run: CommandRun, by: Player?)
            Self::Command => {
                if named >= 1 {
                    out.extend(extra[..2].iter().cloned());
                }
                if named >= 2 {
                    out.push(extra[2].clone());
                }
                if named >= 3 {
                    out.push(extra[3].clone());
                    out.extend(player);
                }
            }
        }
        out
    }
}

/// A string at `p`, advancing `p`: where its bytes are, and how many.
fn read_text(b: &mut FnBuilder, p: Local) -> (Local, Local) {
    let len = read_varint32(b, p);
    let at = b.set(ValTy::I32, Expr::Op(l(p)));
    b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), l(len)));
    (at, len)
}

impl Glue<'_> {
    /// Each of `nets`' records at `p` (whose variant is `tag`), decoded and handed to
    /// the components on the experience's carrier that hear it (`dispatch`: the
    /// carrier's handle and lasting id, the variant, the dispatch's values after
    /// them). The player is found by their connection; a command run at the server's
    /// console has none.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn net_events(
        &self,
        b: &mut FnBuilder,
        tag: Local,
        p: Local,
        nets: &[(u32, NetEvent)],
        carrier: &crate::tasks::CarrierCall<'_>,
        experience: u32,
        dispatch: &Dispatch<'_>,
    ) -> Result<(), String> {
        let mut failed = Ok(());
        for &(variant, event) in nets {
            let is = b.bin32(BinOp::Eq, l(tag), i32c(variant as i32));
            b.if_(l(is), |b| {
                let (peer, extra) = match event {
                    NetEvent::Chat => {
                        let peer = read_varint(b, p);
                        b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(16)));
                        let _name = read_text(b, p);
                        let (text, len) = read_text(b, p);
                        (peer, vec![l(text), l(len)])
                    }
                    NetEvent::Command => {
                        let run = read_varint(b, p);
                        let (path, len) = read_text(b, p);
                        let peer = read_varint(b, p);
                        b.assign(p, Expr::Bin(BinOp::Add, ValTy::I32, l(p), i32c(17)));
                        let by = b.bin64(BinOp::Ne, l(peer), i64c(0));
                        (peer, vec![l(path), l(len), l(run), l(by)])
                    }
                };
                match self.carrier_call(b, carrier, vec![i32c(experience as i32)]) {
                    Ok((has, target, tid)) => b.if_(l(has), |b| {
                        let found = b.call_fn(
                            crate::tasks::FIND_BODY,
                            vec![l(peer)],
                            &[ValTy::I32, ValTy::I64, ValTy::I64, ValTy::I64, ValTy::I64],
                        );
                        let mut tail =
                            vec![l(peer), l(found[1]), l(found[2]), l(found[3]), l(found[4])];
                        tail.extend(extra);
                        dispatch(b, target, tid, variant, &tail);
                    }),
                    Err(e) => failed = Err(e),
                }
            });
        }
        failed
    }

    fn commands_if(&self) -> String {
        format!("manifold:net/commands@{}", self.resolved.version)
    }

    /// The function behind one of a run's calls.
    pub fn command_fn(&self, m: &mut Module, call: CommandCall) -> Result<Function, String> {
        match call {
            CommandCall::Value(read) => self.command_value_fn(m, read),
            CommandCall::Given => self.command_given_fn(m),
            CommandCall::Reply => self.command_reply_fn(m),
        }
    }

    /// [`WORD`], [`INTEGER`], [`NUMBER`], [`FLAG`] or [`PLACE`]: `commands.value` of
    /// the run and the name; none when the run gave no such value or gave one of
    /// another kind.
    fn command_value_fn(&self, m: &mut Module, read: ValueRead) -> Result<Function, String> {
        let iface = self.commands_if();
        let (callee, sig) = self.import(m, &iface, "value")?;
        let ret = self.types.result_of(&iface, "value")?;
        let (vpo, value) = self.types.option_payload(&ret)?;
        let at = vpo + self.types.variant_payload(&value)?;
        let case = |name: &str| self.types.case(&value, name).map(|c| c as i32);
        let results = read.results();
        let none: Vec<Operand> = results
            .iter()
            .map(|t| match t {
                ValTy::I64 => i64c(0),
                ValTy::F64 => Operand::F64(0),
                _ => i32c(0),
            })
            .collect();
        let name = CommandCall::Value(read).glue();
        let mut b = FnBuilder::new(name, vec![ValTy::I64, ValTy::I32, ValTy::I32], results);
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![l(b.param(0)), l(b.param(1)), l(b.param(2)), l(rp)];
        self.checked(&sig, &args, &b)?;
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![],
        });
        let some = b.load(MemTy::U8, l(rp), 0);
        let absent = b.un(UnOp::Eqz, ValTy::I32, l(some));
        b.if_(l(absent), |b| b.ret(none.clone()));
        let tag = b.load(MemTy::U8, l(rp), vpo);
        let is = |b: &mut FnBuilder, c: i32| b.bin32(BinOp::Eq, l(tag), i32c(c));
        match read {
            ValueRead::Word => {
                for c in [case("word")?, case("entity")?, case("text")?] {
                    let yes = is(&mut b, c);
                    b.if_(l(yes), |b| {
                        let p = b.load(MemTy::I32, l(rp), at);
                        let n = b.load(MemTy::I32, l(rp), at + 4);
                        b.ret(vec![i32c(1), l(p), l(n)]);
                    });
                }
            }
            ValueRead::Integer => {
                let yes = is(&mut b, case("int")?);
                b.if_(l(yes), |b| {
                    let v = b.load(MemTy::I64, l(rp), at);
                    b.ret(vec![i32c(1), l(v)]);
                });
            }
            ValueRead::Number => {
                let yes = is(&mut b, case("float")?);
                b.if_(l(yes), |b| {
                    let v = b.load(MemTy::F64, l(rp), at);
                    b.ret(vec![i32c(1), l(v)]);
                });
                let whole = is(&mut b, case("int")?);
                b.if_(l(whole), |b| {
                    let v = b.load(MemTy::I64, l(rp), at);
                    let v = b.un(UnOp::I64ToF64, ValTy::I64, l(v));
                    b.ret(vec![i32c(1), l(v)]);
                });
            }
            ValueRead::Flag => {
                let yes = is(&mut b, case("bool")?);
                b.if_(l(yes), |b| {
                    let v = b.load(MemTy::U8, l(rp), at);
                    b.ret(vec![i32c(1), l(v)]);
                });
            }
            ValueRead::Place => {
                let yes = is(&mut b, case("coords")?);
                b.if_(l(yes), |b| {
                    let xyz: Vec<Operand> = (0..3)
                        .map(|k| l(b.load(MemTy::F64, l(rp), at + 8 * k)))
                        .collect();
                    let mut out = vec![i32c(1)];
                    out.extend(xyz);
                    b.ret(out);
                });
            }
        }
        b.ret(none);
        Ok(b.finish())
    }

    /// [`GIVEN`]: `commands.given` of the run and the name.
    fn command_given_fn(&self, m: &mut Module) -> Result<Function, String> {
        let (callee, sig) = self.import(m, &self.commands_if(), "given")?;
        let mut b = FnBuilder::new(
            GIVEN,
            vec![ValTy::I64, ValTy::I32, ValTy::I32],
            vec![ValTy::I32],
        );
        let args = vec![l(b.param(0)), l(b.param(1)), l(b.param(2))];
        self.checked(&sig, &args, &b)?;
        let given = b.local(ValTy::I32);
        b.emit(Inst::Call {
            callee,
            args,
            results: vec![given],
        });
        b.ret(vec![l(given)]);
        Ok(b.finish())
    }

    /// [`REPLY`]: `commands.reply` of the run, the message as the engine's text, and
    /// whether it shows as an error; sent when the run succeeds. A run no longer held
    /// (one answered after a wait into a later tick) fails the run.
    fn command_reply_fn(&self, m: &mut Module) -> Result<Function, String> {
        let iface = self.commands_if();
        let (callee, sig) = self.import(m, &iface, "reply")?;
        let ret = self.types.result_of(&iface, "reply")?;
        let mut b = FnBuilder::new(
            REPLY,
            vec![ValTy::I64, ValTy::I32, ValTy::I32, ValTy::I32],
            vec![],
        );
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        let args = vec![
            l(b.param(0)),
            l(b.param(1)),
            l(b.param(2)),
            l(b.param(3)),
            l(rp),
        ];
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
            "the command was not answered",
            &[],
            &[
                (
                    "gone",
                    "the run is over: a command is answered in the tick it arrives",
                ),
                ("bad-text", "the message is not the engine's text"),
            ],
        )?;
        b.ret(vec![]);
        Ok(b.finish())
    }
}
