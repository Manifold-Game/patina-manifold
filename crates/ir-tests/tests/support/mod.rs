//! The front end these tests check scripts with (`patina_interp::front::Front`), over
//! Manifold's prelude with `Fail`'s one case `other`: no host's fail codes.
//!
//! These tests write Manifold's words (`component`, `entity`, its members): they test
//! lowering what Manifold's profile and dialect make. The core lowers the rest on the
//! toy host (`patina-ir`'s own tests).

#![allow(dead_code)]

use patina_interp::Val;
use patina_interp::front::{Checked, Compiled, Front, Typed};
use patina_interp::world::Cell;
use patina_ir::{HostOp, ValTy};
use patina_sema::{Assets, Diagnostic};

/// The assets a test's script may name: one `kind key` a line, in Manifold's kinds.
pub const ASSETS: &str = "action test:act\nitem test:key\nsound test:thud\ntag test:tag/marked\n";

/// The front end over Manifold's prelude, its scripts naming [`ASSETS`].
pub fn front() -> Front {
    Front::new(
        patina_manifold::bindings::prelude_text(&["other".into()]),
        patina_manifold::bindings::surface(),
        std::sync::Arc::new(patina_manifold::dialect::ManifoldDialect),
    )
    .with_assets(ASSETS)
}

/// A block's properties, as Manifold's ops read and write them (`prop.get`,
/// `prop.of`, `prop.set`), on the test's cell's values [B2]: a world's
/// `Stub::ops`.
pub fn block_props(
    op: &HostOp,
    args: &[Val],
    results: &[ValTy],
    cell: &mut Cell,
) -> Option<Vec<Val>> {
    let prop = |i: usize| op.text(i).unwrap_or_default().to_string();
    Some(match op.name.as_str() {
        "prop.get" | "prop.of" => {
            let name = prop(usize::from(op.name == "prop.of"));
            let v = cell.props.get(&name).copied().unwrap_or(0);
            match results.first() {
                Some(ValTy::I32) => vec![Val::I32(v as i32)],
                _ => vec![Val::I64(v)],
            }
        }
        "prop.set" => {
            let v = match args.first() {
                Some(Val::I32(b)) => i64::from(*b),
                Some(v) => v.i64(),
                None => 0,
            };
            cell.props.insert(prop(0), v);
            vec![]
        }
        _ => return None,
    })
}

/// [`Front::compile`] on [`front`].
pub fn compile(src: &str) -> Compiled {
    front().compile(src)
}

/// [`Front::check`] on [`front`].
pub fn check(src: &str) -> Checked {
    front().check(src)
}

/// [`Front::check_with`] on [`front`].
pub fn check_with(src: &str, assets: &Assets) -> Checked {
    front().check_with(src, assets)
}

/// [`Front::diagnostics`] on [`front`].
pub fn diagnostics(src: &str) -> Vec<Diagnostic> {
    front().diagnostics(src)
}

/// [`Front::typed`] on [`front`].
pub fn typed(src: &str, assets: &Assets) -> Typed {
    front().typed(src, assets)
}
