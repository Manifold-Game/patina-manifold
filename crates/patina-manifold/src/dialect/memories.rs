//! A creature's memories in code [H6]: `brain.recall(@k)`, `brain.remember(@k,
//! value: v, for: t)` and `brain.forget(@k)`, each typed by the kind the data
//! declares ([`crate::brains::MemoryKindDef`]). The kind is written out at the call
//! (P0489), the creature's brain lists it (P0487), and its value is of a type code
//! reads and writes (P0488).

use patina_sema::Diagnostic;
use patina_sema::TypeRole;
use patina_sema::dialect::BodyApi;
use patina_sema::prelude::HostMember;
use patina_sema::ty::Ty;
use patina_syntax::SyntaxKind;
use patina_syntax::ast::{self, ExprKind as AK};

use crate::brains::{BrainAssets, BrainUnit, MemoryType, memories_of};

/// The members of the host's `Brain` a memory's kind types.
const MEMORY_MEMBERS: [&str; 3] = ["recall", "remember", "forget"];

/// `member` with its value's type the memory kind's, when it is one of `Brain`'s
/// memory members ([`MEMORY_MEMBERS`]); any other member as it is. `None`, reported,
/// when the kind is not written out, is one the creature's brain doesn't list, or is
/// of a type this compiler doesn't read.
pub fn call_member(
    cx: &mut BodyApi<'_>,
    member: Box<HostMember>,
    args: &[ast::Arg<'_>],
) -> Option<Box<HostMember>> {
    if cx.prelude().host_ty("Brain") != Some(member.receiver)
        || !MEMORY_MEMBERS.contains(&member.name.as_str())
    {
        return Some(member);
    }
    let first = args.first().and_then(|a| a.value())?;
    let AK::Literal(t) = first.kind() else {
        cx.report(Diagnostic::error(
            "P0489",
            first.range(),
            "a memory's kind is written out here, so its type is known: `@game:friend`",
        ));
        return None;
    };
    if t.kind != SyntaxKind::Asset {
        // Not a kind at all: the argument's own check says so.
        return Some(member);
    }
    let key = t.text.trim_start_matches('@').to_string();
    let Some(value) = cx.assets().memory_kind(&key).map(|k| k.value.clone()) else {
        // No such kind: the argument's own check says so.
        return Some(member);
    };
    // The creature's brains: those that name one of the unit's members
    // [open question 9]. With none, any kind the mod declares.
    let unlisted = {
        let (assets, unit) = (cx.assets(), cx.unit());
        let brains: Vec<_> = assets
            .brains()
            .filter(|b| unit.brains().contains(&b.key))
            .collect();
        brains
            .first()
            .filter(|_| {
                !brains
                    .iter()
                    .any(|b| memories_of(assets, &b.key).contains(&key))
            })
            .map(|b| (b.key.clone(), b.file_name().to_string()))
    };
    if let Some((brain, file)) = unlisted {
        let creature = brain.rsplit(':').next().unwrap_or(&brain).replace('_', " ");
        cx.report(Diagnostic::error(
            "P0487",
            t.range,
            format!(
                "the {creature}'s brain ({file}) doesn't remember `{key}`: add it to its `memories`"
            ),
        ));
        return None;
    }
    let Some(ty) = value_ty(cx, &value) else {
        let what = match &value {
            MemoryType::Unknown(n) => format!("`{n}`"),
            _ => String::new(),
        };
        cx.report(
            Diagnostic::error(
                "P0488",
                t.range,
                format!("`{key}` remembers {what}, which this compiler can't read or write yet"),
            )
            .help("a memory of an entity, a list of entities, a place, a flag, an int, a number, a tick or a tag works"),
        );
        return None;
    };
    let mut member = member;
    match member.name.as_str() {
        "recall" => member.result = Ty::opt(ty),
        "remember" => {
            if let Some(p) = member.params.get_mut(1) {
                p.ty = ty;
            }
        }
        _ => {}
    }
    Some(member)
}

/// The type code reads and writes a memory of `value` as: a tick is how long ago it
/// was, on the play clock; a list of entities a list [H6; creatures-1]; a tag its
/// key, whose id the engine keeps [engine E2; creatures-1b]. `None` for a type this
/// compiler doesn't know.
fn value_ty(cx: &BodyApi<'_>, value: &MemoryType) -> Option<Ty> {
    let prelude = cx.prelude();
    match value {
        MemoryType::Entity => Some(prelude.carrier()),
        MemoryType::Position => prelude.role_ty(TypeRole::Place),
        MemoryType::Flag => Some(Ty::Bool),
        MemoryType::Int => Some(Ty::Int),
        MemoryType::Number => Some(Ty::Float),
        MemoryType::Tick => Some(Ty::Time),
        MemoryType::EntityList(_) => Some(Ty::list(prelude.carrier())),
        MemoryType::Tag => prelude.host_ty("Tag"),
        MemoryType::Unknown(_) => None,
    }
}
