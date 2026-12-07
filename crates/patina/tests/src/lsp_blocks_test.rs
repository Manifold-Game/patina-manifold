use super::{InBlock, in_block_string};

fn in_block(s: &str) -> Option<InBlock> {
    let at = s.find('|').unwrap();
    in_block_string(&s.replace('|', ""), at)
}

fn at(field: &str, bracket: u8, key: Option<Option<&str>>, from: usize) -> InBlock {
    InBlock {
        field: Some(field.to_string()),
        bracket,
        key: key.map(|k| k.map(str::to_string)),
        from,
    }
}

#[test]
fn where_a_string_in_a_block_definition_stands() {
    // A `when`'s property, then its value.
    let s = "Block(name: \"g:x\", states: [(when: (props: {\"st|";
    assert_eq!(in_block(s), Some(at("props", b'{', None, s.len() - 3)));
    let s = "Block(states: [(when: (props: {\"stage\": \"|";
    assert_eq!(
        in_block(s),
        Some(at("props", b'{', Some(Some("stage")), s.len() - 1))
    );
    // The next key, after a `,`.
    let s = "Block(states: [(when: (props: {\"stage\": \"2\", \"|";
    assert_eq!(in_block(s), Some(at("props", b'{', None, s.len() - 1)));
    // A setting's name, and a state's loot table inside `Some(`.
    let s = "Block(
  settings: { \"gr|";
    assert_eq!(in_block(s), Some(at("settings", b'{', None, s.len() - 3)));
    let s = "Block(states: [(when: (props: {\"stage\": \"2\"}), loot: Some(\"|";
    assert_eq!(in_block(s), Some(at("loot", b'(', None, s.len() - 1)));
    // Not in a string, or in a comment.
    assert_eq!(in_block("Block(name: |"), None);
    assert_eq!(
        in_block(
            "Block(
  // \"st|"
        ),
        None
    );
}
