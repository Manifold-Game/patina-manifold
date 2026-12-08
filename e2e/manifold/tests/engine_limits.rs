//! The engine's limits the compiler checks at build time, copied into the compiler
//! (which links no engine crate): each copy is the engine's own.

/// A motion's values at their largest (P0851): the limit Manifold's profile states
/// (`surface.json`'s `types.traits.Motion.bytes`).
#[test]
fn the_motion_limit_is_the_engines() {
    let bytes = patina_manifold::bindings::surface().types.traits["Motion"]
        .bytes
        .expect("the profile states a motion's limit");
    assert_eq!(bytes as usize, manifold_player::motion::MAX_MOTION_PARAMS);
}

/// The property names a block definition can't take (P0477).
#[test]
fn the_reserved_property_names_are_the_engines() {
    assert_eq!(
        patina_manifold::block_rules::RESERVED_NAMES,
        manifold_world::block_model::props::RESERVED_NAMES
    );
}
