//! The physics bodies a shape touches, and what a shape swept through the world
//! meets first [stage 31: mod reach, batch 5]: `world.overlap(shape, at:, max:)` and
//! `world.sweep(shape, from:, to:)`.
//!
//! Each is `manifold:physics/physics`'s query (`overlap`, `shape-cast`) in the run's
//! world, its arguments in memory. They see the physics bodies (dynamic, kinematic,
//! fixed and props; a sweep terrain too), never sensors, and never creatures or
//! players, which move under the character integrator and are no bodies. A system
//! that calls one declares the `Physics` domain to read
//! ([`crate::decls`]), which the engine asks of every physics query. Each counts
//! against the walk's queries of its kind; past them, or on a client, the run fails.
//!
//! [`PhysicsCall`] names each call and the prelude target it lowers;
//! [`Glue::physics_fn`] builds it.

use patina_ir::build::{FnBuilder, i32c, i64c, l};
use patina_ir::{BinOp, Expr, Function, Inst, Local, MemTy, Module, Operand, UnOp, ValTy};

use crate::glue::Glue;

/// `(shape, x, y, z, max) -> [Entity]`: the bodies a shape at a place touches.
pub const OVERLAP: &str = "patina.host.world.overlap";
/// `(shape, from, to) -> Hit?`: what a shape swept from one place to another meets
/// first.
pub const SWEEP: &str = "patina.host.world.sweep";

/// The most bodies one overlap answers (the engine's own limit).
const MOST_FOUND: i64 = 1024;

/// One of the calls this module makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhysicsCall {
    Overlap,
    Sweep,
}

impl PhysicsCall {
    /// The call a prelude binding's target names, if it is one of these.
    pub fn of_target(target: &str) -> Option<Self> {
        match target {
            "World.overlap" => Some(Self::Overlap),
            "World.shape_cast" => Some(Self::Sweep),
            _ => None,
        }
    }

    /// The glue function's name.
    pub fn glue(self) -> &'static str {
        match self {
            Self::Overlap => OVERLAP,
            Self::Sweep => SWEEP,
        }
    }

    /// Whether code that computes only may make this call: never, since the engine
    /// answers a physics query only in a system that declared the domain.
    pub fn reads(self, _read_mode: &dyn Fn(&str) -> bool) -> bool {
        false
    }
}

/// A `QueryShape`'s flat values: its case, then each case's own (a box's three half
/// extents, a sphere's radius, a capsule's radius and half height).
const SHAPE_FLAT: usize = 7;

impl Glue<'_> {
    fn physics_if(&self) -> String {
        format!("manifold:physics/physics@{}", self.resolved.version)
    }

    /// The function behind one of this module's lowerings.
    pub fn physics_fn(&self, m: &mut Module, call: PhysicsCall) -> Result<Function, String> {
        let iface = self.physics_if();
        let func = match call {
            PhysicsCall::Overlap => "overlap",
            PhysicsCall::Sweep => "shape-cast",
        };
        let (callee, sig) = self.import(m, &iface, func)?;
        if !sig.indirect_params || sig.params != [ValTy::I32, ValTy::I32] {
            return Err(format!(
                "physics.{func} no longer takes its arguments in memory: update the Manifold backend"
            ));
        }
        let ret = self.types.result_of(&iface, func)?;
        let at = QueryAt::of(self, &iface, func)?;
        let mut params = vec![ValTy::I32];
        params.extend([ValTy::F64; SHAPE_FLAT - 1]);
        params.extend([ValTy::F64; 3]);
        let results = match call {
            PhysicsCall::Overlap => {
                params.push(ValTy::I64);
                vec![ValTy::I32, ValTy::I32]
            }
            PhysicsCall::Sweep => {
                params.extend([ValTy::F64; 3]);
                crate::predicted::trace_results()
            }
        };
        let mut b = FnBuilder::new(call.glue(), params, results);
        let shape: Vec<Local> = (0..SHAPE_FLAT).map(|i| b.param(i)).collect();
        let place = [
            b.param(SHAPE_FLAT),
            b.param(SHAPE_FLAT + 1),
            b.param(SHAPE_FLAT + 2),
        ];
        let (hi, lo) = self.run_space(m, &mut b);
        let args = Self::alloc(&mut b, at.size, 8);
        b.emit(Inst::Zero {
            dst: l(args),
            len: i32c(at.size as i32),
        });
        b.store(MemTy::I64, l(args), at.space, l(hi));
        b.store(MemTy::I64, l(args), at.space + 8, l(lo));
        self.store_shape(&mut b, &at, args, &shape);
        // The pose: the place, unturned.
        for (k, v) in place.iter().enumerate() {
            b.store(MemTy::F64, l(args), at.pose + 8 * k as u32, l(*v));
        }
        let one = b.un(UnOp::F64ToF32Bits, ValTy::F64, Operand::F64(1f64.to_bits()));
        b.store(MemTy::I32, l(args), at.pose + 24 + 12, l(one));
        let classes = match call {
            PhysicsCall::Overlap => at.bodies,
            PhysicsCall::Sweep => at.bodies | at.terrain,
        };
        b.store(MemTy::U8, l(args), at.filter, i32c(classes as i32));
        match call {
            PhysicsCall::Overlap => {
                // At least one body, at most what one overlap answers.
                let max = b.set(ValTy::I64, Expr::Op(l(b.param(SHAPE_FLAT + 3))));
                let low = b.bin64(BinOp::LtS, l(max), i64c(1));
                b.if_(l(low), |b| b.assign(max, Expr::Op(i64c(1))));
                let high = b.bin64(BinOp::GtS, l(max), i64c(MOST_FOUND));
                b.if_(l(high), |b| b.assign(max, Expr::Op(i64c(MOST_FOUND))));
                let max = b.un(UnOp::Wrap, ValTy::I64, l(max));
                b.store(MemTy::I32, l(args), at.last, l(max));
            }
            PhysicsCall::Sweep => {
                // From `from` toward `to`, as far as `to` is.
                let to = [
                    b.param(SHAPE_FLAT + 3),
                    b.param(SHAPE_FLAT + 4),
                    b.param(SHAPE_FLAT + 5),
                ];
                let d: Vec<Local> = (0..3)
                    .map(|k| {
                        b.set(
                            ValTy::F64,
                            Expr::Bin(BinOp::Sub, ValTy::F64, l(to[k]), l(place[k])),
                        )
                    })
                    .collect();
                let sum = b.set(ValTy::F64, Expr::Op(Operand::F64(0)));
                for &v in &d {
                    let sq = b.set(ValTy::F64, Expr::Bin(BinOp::Mul, ValTy::F64, l(v), l(v)));
                    b.assign(sum, Expr::Bin(BinOp::Add, ValTy::F64, l(sum), l(sq)));
                }
                let len = b.un(UnOp::FSqrt, ValTy::F64, l(sum));
                // A sweep of no length meets nothing.
                let still = b.set(
                    ValTy::I32,
                    Expr::Bin(BinOp::LeS, ValTy::F64, l(len), Operand::F64(0)),
                );
                let mut nothing = vec![i32c(0)];
                nothing.extend(none_after_has());
                b.if_(l(still), |b| b.ret(nothing.clone()));
                for (k, &v) in d.iter().enumerate() {
                    let unit = b.set(ValTy::F64, Expr::Bin(BinOp::DivS, ValTy::F64, l(v), l(len)));
                    let bits = b.un(UnOp::F64ToF32Bits, ValTy::F64, l(unit));
                    b.store(MemTy::I32, l(args), at.dir + 4 * k as u32, l(bits));
                }
                let bits = b.un(UnOp::F64ToF32Bits, ValTy::F64, l(len));
                b.store(MemTy::I32, l(args), at.max, l(bits));
            }
        }
        let rp = Self::alloc(&mut b, self.types.size(&ret).max(16), 8);
        b.emit(Inst::Call {
            callee,
            args: vec![l(args), l(rp)],
            results: vec![],
        });
        match call {
            PhysicsCall::Overlap => {
                self.refuse_read(&mut b, m, &ret, rp, "the overlap was not read")?;
                self.overlap_rows(&mut b, &ret, rp)?;
            }
            PhysicsCall::Sweep => {
                self.refuse_read(&mut b, m, &ret, rp, "the sweep was not read")?;
                self.sweep_hit(&mut b, &ret, rp)?;
            }
        }
        Ok(b.finish())
    }

    /// The query's `shape` from a `QueryShape`'s values: `box` a cuboid of its half
    /// extents, `sphere` a sphere, `capsule` a capsule along +Y; each length an `f32`.
    fn store_shape(&self, b: &mut FnBuilder, at: &QueryAt, args: Local, shape: &[Local]) {
        let f32_at = |b: &mut FnBuilder, off: u32, v: Local| {
            let bits = b.un(UnOp::F64ToF32Bits, ValTy::F64, l(v));
            b.store(MemTy::I32, l(args), off, l(bits));
        };
        let case = shape[0];
        let table = [
            (
                0,
                at.cuboid,
                vec![(0, shape[1]), (4, shape[2]), (8, shape[3])],
            ),
            (1, at.sphere, vec![(0, shape[4])]),
            (2, at.capsule, vec![(0, shape[5]), (4, shape[6])]),
        ];
        for (ours, theirs, values) in table {
            let is = b.bin32(BinOp::Eq, l(case), i32c(ours));
            b.if_(l(is), |b| {
                b.store(MemTy::U8, l(args), at.shape, i32c(theirs as i32));
                for (off, v) in &values {
                    f32_at(b, at.shape_payload + off, *v);
                }
            });
        }
    }

    /// An overlap's answer as a list of entities, each its handle and lasting id.
    fn overlap_rows(
        &self,
        b: &mut FnBuilder,
        ret: &wit_parser::Type,
        rp: Local,
    ) -> Result<(), String> {
        let (po, ok, _) = self.types.result_payload(ret)?;
        let entry = self
            .types
            .list_element(&ok.ok_or("physics.overlap gives nothing")?)?;
        let (entity_at, _) = self.types.field(&entry, "entity")?;
        let (id_at, _) = self.types.field(&entry, "id")?;
        let entry_size = self.types.size(&entry) as i32;
        let row = patina_ir::lower::list_stride(self.entity) as i32;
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
            let handle = b.load(MemTy::I64, l(e), entity_at);
            let id = b.load(MemTy::I64, l(e), id_at);
            b.store(MemTy::I64, l(r), 0, l(handle));
            b.store(MemTy::I64, l(r), 8, l(id));
            b.assign(i, Expr::Bin(BinOp::Add, ValTy::I32, l(i), i32c(1)));
            b.emit(Inst::Br(0));
        });
        b.ret(vec![l(out), l(n)]);
        Ok(())
    }

    /// A sweep's answer as a `Hit?`: where it met, how far along, the body's entity
    /// (an assembly's, for one of its cells), the face's normal and the terrain's or
    /// the assembly's cell; never a region.
    fn sweep_hit(
        &self,
        b: &mut FnBuilder,
        ret: &wit_parser::Type,
        rp: Local,
    ) -> Result<(), String> {
        let (po, ok, _) = self.types.result_payload(ret)?;
        let (hit_po, hit) = self
            .types
            .option_payload(&ok.ok_or("physics.shape-cast gives nothing")?)?;
        let h = po + hit_po;
        let (target_at, target) = self.types.field(&hit, "target")?;
        let (toi_at, _) = self.types.field(&hit, "toi")?;
        let (point_at, _) = self.types.field(&hit, "point")?;
        let (normal_at, _) = self.types.field(&hit, "normal")?;
        let body = self.types.case(&target, "body")?;
        let cell = self.types.case(&target, "assembly-cell")?;
        let terrain = self.types.case(&target, "terrain")?;
        let tp = h + target_at + self.types.variant_payload(&target)?;
        // An assembly's cell: its entity reference, then the cell (after the
        // reference, at the tuple's second field).
        let cell_at = 16;
        let some = b.load(MemTy::U8, l(rp), po);
        let missed = b.un(UnOp::Eqz, ValTy::I32, l(some));
        let mut nothing = vec![i32c(0)];
        nothing.extend(none_after_has());
        b.if_(l(missed), |b| b.ret(nothing.clone()));
        let case = b.load(MemTy::U8, l(rp), h + target_at);
        let point: Vec<Local> = (0..3)
            .map(|k| b.load(MemTy::F64, l(rp), h + point_at + 8 * k))
            .collect();
        let toi = b.load(MemTy::I32, l(rp), h + toi_at);
        let toi = b.un(UnOp::F32BitsToF64, ValTy::I32, l(toi));
        let normal: Vec<Local> = (0..3)
            .map(|k| {
                let bits = b.load(MemTy::I32, l(rp), h + normal_at + 4 * k);
                b.un(UnOp::F32BitsToF64, ValTy::I32, l(bits))
            })
            .collect();
        let (has_entity, handle, id) = (
            b.set(ValTy::I32, Expr::Op(i32c(0))),
            b.set(ValTy::I64, Expr::Op(i64c(0))),
            b.set(ValTy::I64, Expr::Op(i64c(0))),
        );
        let has_block = b.set(ValTy::I32, Expr::Op(i32c(0)));
        let block: Vec<Local> = (0..3)
            .map(|_| b.set(ValTy::I64, Expr::Op(i64c(0))))
            .collect();
        let read_block = |b: &mut FnBuilder, at: u32| {
            b.assign(has_block, Expr::Op(i32c(1)));
            for (k, v) in block.iter().enumerate() {
                let c = b.load(MemTy::I32, l(rp), at + 4 * k as u32);
                b.assign(*v, Expr::Un(UnOp::ExtendS, ValTy::I32, l(c)));
            }
        };
        let read_entity = |b: &mut FnBuilder| {
            b.assign(has_entity, Expr::Op(i32c(1)));
            let x = b.load(MemTy::I64, l(rp), tp);
            let y = b.load(MemTy::I64, l(rp), tp + 8);
            b.assign(handle, Expr::Op(l(x)));
            b.assign(id, Expr::Op(l(y)));
        };
        let is_body = b.bin32(BinOp::Eq, l(case), i32c(body as i32));
        b.if_(l(is_body), read_entity);
        let is_cell = b.bin32(BinOp::Eq, l(case), i32c(cell as i32));
        b.if_(l(is_cell), |b| {
            read_entity(b);
            read_block(b, tp + cell_at);
        });
        let is_terrain = b.bin32(BinOp::Eq, l(case), i32c(terrain as i32));
        b.if_(l(is_terrain), |b| read_block(b, tp));
        let mut out = vec![i32c(1)];
        out.extend(point.iter().map(|v| l(*v)));
        out.push(l(toi));
        out.extend([l(has_entity), l(handle), l(id)]);
        out.extend(normal.iter().map(|v| l(*v)));
        out.push(l(has_block));
        out.extend(block.iter().map(|v| l(*v)));
        // No region: a sweep meets bodies, not a rig's hit regions.
        out.extend([i32c(0), i32c(0), i32c(0)]);
        b.ret(out);
        Ok(())
    }
}

/// A `Hit?`'s values after its tag, all zero: what a miss returns.
fn none_after_has() -> Vec<Operand> {
    crate::predicted::trace_results()
        .into_iter()
        .skip(1)
        .map(|t| match t {
            ValTy::I32 => i32c(0),
            ValTy::I64 => i64c(0),
            ValTy::F64 => Operand::F64(0),
            _ => i32c(0),
        })
        .collect()
}

/// Where an overlap's or a shape cast's arguments go, in the memory they are passed
/// in, and the numbers of the cases and flags this module writes.
struct QueryAt {
    size: u32,
    space: u32,
    /// The shape: its case, then its payload; and the engine's number of each case.
    shape: u32,
    shape_payload: u32,
    cuboid: u32,
    sphere: u32,
    capsule: u32,
    /// The pose: the place, then the rotation (x, y, z, w).
    pose: u32,
    /// A shape cast's direction and length.
    dir: u32,
    max: u32,
    /// The filter's classes (its first field), and the bits of the bodies a query
    /// sees and of terrain.
    filter: u32,
    bodies: u32,
    terrain: u32,
    /// An overlap's most results.
    last: u32,
}

impl QueryAt {
    fn of(g: &Glue<'_>, iface: &str, func: &str) -> Result<Self, String> {
        let t = &g.types;
        let names: &[&str] = match func {
            "overlap" => &["space", "shape", "at", "filter", "max-results"],
            _ => &["space", "shape", "start", "dir", "max", "filter"],
        };
        let tys = names
            .iter()
            .map(|n| t.param_of(iface, func, n))
            .collect::<Result<Vec<_>, _>>()?;
        let offs = t.layouts.offsets(tys.iter());
        let last = tys.len() - 1;
        let size = (offs[last] + t.size(&tys[last])).next_multiple_of(8);
        let shape = &tys[1];
        let filter_i = names.iter().position(|n| *n == "filter").expect("a filter");
        let (classes_at, classes) = t.field(&tys[filter_i], "classes")?;
        let bit = |name: &str| flag_bit(t, &classes, name);
        let bodies = bit("dynamic")? | bit("kinematic")? | bit("fixed")? | bit("props")?;
        Ok(Self {
            size,
            space: offs[0],
            shape: offs[1],
            shape_payload: offs[1] + t.variant_payload(shape)?,
            cuboid: t.case(shape, "cuboid")?,
            sphere: t.case(shape, "sphere")?,
            capsule: t.case(shape, "capsule-y")?,
            pose: offs[2],
            dir: if func == "overlap" { 0 } else { offs[3] },
            max: if func == "overlap" { 0 } else { offs[4] },
            filter: offs[filter_i] + classes_at,
            bodies,
            terrain: bit("terrain")?,
            last: if func == "overlap" { offs[4] } else { 0 },
        })
    }
}

/// The bit of flag `name` in a `flags` type of at most eight flags.
fn flag_bit(
    t: &patina_wasm::abi::Types<'_>,
    ty: &wit_parser::Type,
    name: &str,
) -> Result<u32, String> {
    let mut ty = *ty;
    loop {
        let wit_parser::Type::Id(id) = ty else {
            return Err(format!("{ty:?} is not flags"));
        };
        match &t.resolve.types[id].kind {
            wit_parser::TypeDefKind::Type(inner) => ty = *inner,
            wit_parser::TypeDefKind::Flags(f) if f.flags.len() <= 8 => {
                return f
                    .flags
                    .iter()
                    .position(|x| x.name == name)
                    .map(|i| 1 << i)
                    .ok_or_else(|| format!("the flags have no {name}"));
            }
            _ => return Err(format!("{ty:?} is not flags of a byte")),
        }
    }
}
