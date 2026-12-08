use super::*;

#[test]
fn kinds_are_spelled_from_the_declared_value() {
    let case = |name: &str, fields: Vec<Value>| {
        Value::record([("name", Value::str(name)), ("fields", Value::List(fields))])
    };
    let field =
        |name: &str, kind: Value| Value::record([("name", Value::str(name)), ("kind", kind)]);
    let plain = Value::variant(
        "Enum",
        Value::List(vec![case("a", vec![]), case("b", vec![])]),
    );
    assert_eq!(kind_text(&plain), "Enum(a|b)");
    let record = Value::variant(
        "Record",
        Value::List(vec![
            field("x", Value::unit("I64")),
            field("y", Value::unit("F64")),
        ]),
    );
    assert_eq!(
        kind_text(&Value::variant("Option", record.clone())),
        "Option(Record(x:I64|y:F64))"
    );
    let with_values = Value::variant(
        "Enum",
        Value::List(vec![
            case("never", vec![]),
            case("after", vec![field("t", Value::unit("F64"))]),
        ]),
    );
    assert_eq!(kind_text(&with_values), "Enum(never|after(t:F64))");
    assert_eq!(
        kind_text(&Value::variant("AssetRef", Value::str("manifold:item"))),
        "AssetRef(manifold:item)"
    );
    let schema = vec![
        ("n".to_string(), Value::unit("I64")),
        ("p".to_string(), record),
    ];
    assert_eq!(kinds_text(&schema), "I64;Record(x:I64|y:F64)");
    assert_eq!(kinds_text(&[]), "-");
}
