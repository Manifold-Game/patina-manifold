//! lang-core-1, item 3: ranges (T4), run by the interpreter against an oracle in
//! `i128`, both ends of the ints included: `for` over `until`, `down_to`, `step`
//! and a range a local holds; `in`; `random(in:)` over every form.

mod support;

fn said(src: &str) -> String {
    patina_interp::front::render(src, &crate::support::diagnostics(src))
}

// ---- closures anywhere a function value fits (lang-core-1) -------------------------

#[test]
fn what_a_kept_closure_refuses() {
    let src = "component Bad {
    var n = 0
    fn two(a: int, b: int) -> bool => a < b
    fn f() {
        let xs = world.all(Bad)
        var c = x => x
        let d = x => x.Bad.n > n
        let e = d
        n = xs.count(two)
        let w = x => wait_a_bit()
        n = xs.count(w)
        n = xs.count(w)
    }
    fn wait_a_bit() -> bool {
        wait 1s
        return true
    }
}
";
    let got = said(src);
    for w in [
        "6:13 P0914 a closure is kept in a `let`, with no type written",
        "8:17 P0914 `d` is a closure: it is given where a list function takes one",
        "9:22 P0916 `count` gives each item alone, and `two` takes 2 values",
    ] {
        assert!(got.contains(w), "{w}\n--\n{got}");
    }
    // The wait inside `w` is said once, at its first use.
    assert_eq!(got.matches("can't `wait`").count(), 1, "{got}");
}
