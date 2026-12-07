//! lang-core-1, item 4: a parameter that takes any number of values (C12), run by
//! the interpreter: given bare, none to many, after other parameters, as a list
//! inside; and `min` and `max` of more than two.

mod support;

fn said(src: &str) -> String {
    patina_interp::front::render(src, &crate::support::diagnostics(src))
}

#[test]
fn what_a_parameter_of_any_number_refuses() {
    let src = "component Bad {
    var n = 0
    fn a(values: ..int, last: int) -> int => last
    fn b(values: ..[int]) -> int => 0
    fn c(values: ..int) -> int => values.count
    on use(by: ..Player) {
        n = c(1, values: 2)
        n = c(1, \"two\")
        n = min(1)
    }
    event happened(times: ..int)
}
trait Counts {
    fn count(values: ..int) -> int
}
";
    let got = said(src);
    for w in [
        "3:18 P0319 only the last parameter takes any number of values",
        "4:18 P0319 a parameter that takes any number of values takes them one by one, and a list isn't one",
        "6:16 P0319 only a function of the mod's components and structs takes any number of values",
        "7:18 P0320 `c` takes any number of `values`, given bare: no label",
        "8:18 P0301",
        "9:13 P0218 `min` takes two or more numbers: `min(a, b)`",
        "11:27 P0319 only a function of the mod's components and structs takes any number of values",
        "14:22 P0319 only a function of the mod's components and structs takes any number of values",
    ] {
        assert!(got.contains(w), "{w}\n--\n{got}");
    }
}
