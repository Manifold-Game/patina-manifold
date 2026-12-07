//! The design corpus's gizmo formats as it is written (rung 18, [E5]): its
//! `handle.arc` call stays on one line (R1, the owner's decision of 2026-11-21). The
//! formatter's own rule is tested in the core (`format_rules.rs`); this is the
//! example's file.

use patina_syntax::format::format;

#[test]
fn the_examples_gizmo_formats_as_written() {
    let example = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/scripts/10-scatter-brush/hinge_gizmo.pta"),
    )
    .unwrap();
    assert_eq!(format(&example).unwrap(), example);
    assert!(example.contains(
        "        handle.arc(around: at, axis: .up, from: 0deg, to: open_angle, radius: 1m)\n"
    ));
}
