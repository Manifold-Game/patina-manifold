//! `entity.set_usable`'s op, decoded by the engine's own decoder
//! (`manifold_ai::api::entity::decode_ops`, what a server's `submit` runs).
//!
//! - `the_doors_op_decodes_as_the_engines_set_usable`: the record
//!   `crates/db-tests/tests/reach_values.rs` proves the compiler writes for a door
//!   made usable from computed values (an interpolated prompt, a size an `if`
//!   chose, a reach and a hold from vars), byte for byte, is the engine's
//!   `SetUsable` with those values, and passes its check.
//! - `a_prompt_written_as_a_message_is_malformed`: the same op with its prompt
//!   written as a `text` message (a key and an int argument, zigzagged), as the
//!   compiler wrote it before, is refused as malformed: the bytes are no UTF-8.

use manifold_ai::api::entity::{EntityOp, EntityReject, decode_ops};

/// `reach_values.rs`'s `USABLE_WIRE`: the door's `SetUsable` record.
const USABLE_WIRE: &str = "0e0004010767616d653a676f01333333bf000000000000c0bf3333333f000040400000c03f280000204012486f6c6420746f206f70656e3a202431353001";

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// `record`, framed as a `submit` buffer of one op.
fn framed(record: &[u8]) -> Vec<u8> {
    let mut out = (record.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(record);
    out
}

#[test]
fn the_doors_op_decodes_as_the_engines_set_usable() {
    let ops = decode_ops(&framed(&unhex(USABLE_WIRE))).expect("one framed op");
    assert_eq!(ops.len(), 1);
    let op = ops.into_iter().next().unwrap();
    let op = op.unwrap_or_else(|e| panic!("refused: {e:?}"));
    if let Err(e) = op.validate() {
        panic!("the check refuses it ({e:?}): {op:?}");
    }
    let set = match op {
        EntityOp::SetUsable(set) => set,
        other => panic!("a SetUsable wanted: {other:?}"),
    };
    assert_eq!(format!("{:?}", set.target), "Entity(4)");
    let (action, volumes) = set.usable.expect("usable");
    assert_eq!(action, "game:go");
    assert_eq!(volumes.len(), 1);
    let v = &volumes[0];
    assert_eq!([v.min.x, v.min.y, v.min.z], [-0.7, 0.0, -1.5]);
    assert_eq!([v.max.x, v.max.y, v.max.z], [0.7, 3.0, 1.5]);
    assert_eq!(v.hold_ticks, 40);
    assert_eq!(v.reach, 2.5);
    assert_eq!(v.prompt, "Hold to open: $150");
    assert!(v.from_inside);
}

#[test]
fn a_prompt_written_as_a_message_is_malformed() {
    let record = unhex(USABLE_WIRE);
    // Everything up to the prompt, then a message: its key, one argument named
    // `price` of an int's kind, 150 zigzagged (0xac 0x02); then `from_inside`.
    let prompt_at = record.len() - 1 - 1 - "Hold to open: $150".len();
    let mut message = Vec::new();
    let key = b"game.text.t0123abcd";
    message.push(key.len() as u8);
    message.extend_from_slice(key);
    message.extend_from_slice(&[1, 5]);
    message.extend_from_slice(b"price");
    message.extend_from_slice(&[2, 0xac, 0x02]);
    let mut bad = record[..prompt_at].to_vec();
    bad.push(message.len() as u8);
    bad.extend_from_slice(&message);
    bad.push(1);
    let ops = decode_ops(&framed(&bad)).expect("one framed op");
    assert_eq!(ops.len(), 1);
    assert!(
        matches!(ops[0], Err(EntityReject::Malformed)),
        "a message's bytes are no prompt: {:?}",
        ops[0]
    );
}
