//! A block's timers: how its `on every` runs, worked out from what it is written
//! with, and the chances drawn in one [B4, blocks-1b].

use patina_syntax::ast::{self, ExprKind};
use patina_syntax::{SyntaxKind, TextRange};

use patina_host::surface::TriggerOptionClass;
use patina_sema::diag::{Diagnostic, Edit};
use patina_sema::items::UnitSig;
use patina_sema::surface::Words;

use super::*;

/// How a block's `on every` runs, worked out from the numbers and settings it is
/// written with [B4]: the engine is told it when the mod loads. An interval in
/// ticks (`20t`) is the engine's count of ticks, and one that is a setting times
/// or over a number (`grow_time / 2`, `stages * 20t`) follows the setting when it
/// changes [blocks-1b]. `None` when this compiler can't work it out.
pub fn timer_form(h: ast::Handler<'_>, words: Words<'_>, sig: &UnitSig) -> Option<BlockTimer> {
    let written = h.interval()?;
    if let ExprKind::Binary {
        lhs: Some(a),
        op,
        rhs: Some(b),
    } = written.kind()
        && op.text == ".."
        && h.every_random().is_none()
        && words.chance(h).is_none()
    {
        let (lo, hi) = (interval(a, sig)?, interval(b, sig)?);
        // Both the same count, or the engine's seconds and ticks apart: only a
        // range of one count can be checked to run from low to high.
        if lo.1 == hi.1 && lo.0 > hi.0 {
            return None;
        }
        return Some(BlockTimer::Range(lo.2, hi.2));
    }
    let every = interval(written, sig)?.2;
    if h.every_random().is_some() {
        return Some(BlockTimer::Memoryless(every));
    }
    if let Some(c) = words.chance(h) {
        let chance = number(c, sig)?;
        return (0.0..=1.0).contains(&chance).then_some(BlockTimer::Chance {
            step: every,
            chance: chance.to_bits(),
        });
    }
    Some(BlockTimer::Exact(every))
}

/// What an interval's part is counted in.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Count {
    Secs,
    Ticks,
    /// So many a second (`2/s`).
    Rate,
    /// A number with no unit: a factor.
    Plain,
}

/// An interval's part worked out: `scale` times the setting (by index), or
/// `scale` alone, counted in `count`; `now` its value with the setting's value
/// now; `fixed` when it uses a setting in a way the engine can't follow (`1 /
/// rate`, `grow_time + 5s`), so it is worked out when the mod loads.
#[derive(Clone, Copy, Debug)]
struct Part {
    scale: f64,
    setting: Option<usize>,
    count: Count,
    now: f64,
    fixed: bool,
}

impl Part {
    fn number(x: f64, count: Count) -> Part {
        Part {
            scale: x,
            setting: None,
            count,
            now: x,
            fixed: false,
        }
    }
}

/// An interval of a block's timer: its value now, what it is counted in, and the
/// engine's form of it [blocks-1b]. `None` when it isn't a time above zero worked
/// out from numbers and the block's settings, or a whole count of ticks.
pub fn interval(
    e: ast::Expr<'_>,
    sig: &UnitSig,
) -> Option<(f64, bool, crate::block_rules::Interval)> {
    let p = part(e, sig)?;
    let ticks = p.count == Count::Ticks;
    if !(p.now.is_finite() && p.now > 0.0) || (ticks && p.now < 1.0) {
        return None;
    }
    let form = match p.setting {
        Some(i) if !p.fixed && p.scale.is_finite() && p.scale > 0.0 => Interval::Setting {
            setting: u16::try_from(i).ok()?,
            scale: p.scale.to_bits(),
            ticks,
            now: p.now.to_bits(),
        },
        _ if ticks => {
            if p.now.fract() != 0.0 || p.now > f64::from(u32::MAX) {
                return None;
            }
            Interval::Ticks(p.now as u32)
        }
        _ => Interval::Secs(p.now.to_bits()),
    };
    Some((p.now, ticks, form))
}

/// Whether an interval of a block's timer uses a setting in a way the engine can't
/// follow, so a change of it is felt only after a restart: the setting's name.
pub fn fixed_setting(e: ast::Expr<'_>, sig: &UnitSig) -> Option<String> {
    let p = part(e, sig)?;
    if !p.fixed {
        return None;
    }
    e.0.descendant_tokens()
        .iter()
        .find(|t| t.kind == SyntaxKind::Ident && sig.setting(&t.text).is_some())
        .map(|t| t.text.clone())
}

/// [`interval`]'s working out of a part.
fn part(e: ast::Expr<'_>, sig: &UnitSig) -> Option<Part> {
    use patina_sema::ty::Ty;
    match e.kind() {
        ExprKind::Literal(t) => match t.kind {
            SyntaxKind::Quantity => {
                let digits = t.text.strip_suffix('t');
                if let Some(n) = digits.filter(|d| {
                    !d.is_empty()
                        && d.chars()
                            .all(|c| c.is_ascii_digit() || c == '_' || c == '.')
                }) {
                    return Some(Part::number(n.replace('_', "").parse().ok()?, Count::Ticks));
                }
                match patina_sema::items::quantity(&t.text)? {
                    (x, Ty::Time) => Some(Part::number(x, Count::Secs)),
                    (x, Ty::Rate) => Some(Part::number(x, Count::Rate)),
                    _ => None,
                }
            }
            SyntaxKind::Int | SyntaxKind::Float => Some(Part::number(
                t.text.replace('_', "").parse().ok()?,
                Count::Plain,
            )),
            _ => None,
        },
        ExprKind::Name(t) => {
            let (i, s) = sig.setting(&t.text)?;
            let count = match s.ty {
                Ty::Time => Count::Secs,
                Ty::Rate => Count::Rate,
                Ty::Int | Ty::Float => Count::Plain,
                _ => return None,
            };
            Some(Part {
                scale: 1.0,
                setting: Some(i),
                count,
                now: setting_value(sig, &t.text)?,
                fixed: false,
            })
        }
        ExprKind::Paren(Some(x)) => part(x, sig),
        ExprKind::Binary {
            lhs: Some(a),
            op,
            rhs: Some(b),
        } => {
            let (x, y) = (part(a, sig)?, part(b, sig)?);
            let count = |x: Count, y: Count| match (x, y) {
                (Count::Plain, c) | (c, Count::Plain) => Some(c),
                (Count::Rate, Count::Secs) | (Count::Secs, Count::Rate) => Some(Count::Plain),
                _ => None,
            };
            // What a part that can't follow its setting becomes: its value now.
            let fixed = |now: f64, count: Count, setting: Option<usize>| Part {
                scale: now,
                setting,
                count,
                now,
                fixed: setting.is_some(),
            };
            let either = x.setting.or(y.setting);
            match op.text.as_str() {
                "*" => {
                    let c = count(x.count, y.count)?;
                    let now = x.now * y.now;
                    match (x.setting, y.setting) {
                        (Some(_), Some(_)) => Some(fixed(now, c, either)),
                        (Some(i), None) if !x.fixed => Some(Part {
                            scale: x.scale * y.now,
                            setting: Some(i),
                            count: c,
                            now,
                            fixed: false,
                        }),
                        (None, Some(i)) if !y.fixed => Some(Part {
                            scale: y.scale * x.now,
                            setting: Some(i),
                            count: c,
                            now,
                            fixed: false,
                        }),
                        _ => Some(fixed(now, c, either)),
                    }
                }
                "/" if y.now != 0.0 => {
                    // A count over a plain number keeps its count; a count over
                    // its own count is a plain number; a number over a time is
                    // no time.
                    let c = match (x.count, y.count) {
                        (c, Count::Plain) => c,
                        (a, b) if a == b => Count::Plain,
                        (Count::Plain, Count::Rate) => Count::Secs,
                        (Count::Plain, Count::Secs) => Count::Rate,
                        _ => return None,
                    };
                    let now = x.now / y.now;
                    match (x.setting, y.setting) {
                        (Some(i), None) if !x.fixed && y.count == Count::Plain => Some(Part {
                            scale: x.scale / y.now,
                            setting: Some(i),
                            count: c,
                            now,
                            fixed: false,
                        }),
                        _ => Some(fixed(now, c, either)),
                    }
                }
                "+" | "-" => {
                    if x.count != y.count {
                        return None;
                    }
                    let now = if op.text == "+" {
                        x.now + y.now
                    } else {
                        x.now - y.now
                    };
                    Some(fixed(now, x.count, either))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Why [`timer_form`] could not work out a block's timer, said where the item is read
/// [B4], each at its part: a name that is no setting of the block (P0471), an interval
/// that isn't worked out from numbers and settings (P0475, at `at`), a chance that is
/// no number from 0 to 1 (P0470). Else P0475.
pub fn timer_refused(
    h: ast::Handler<'_>,
    words: Words<'_>,
    sig: &UnitSig,
    at: TextRange,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if let Some(x) = h.interval() {
        let ranged = match x.kind() {
            ExprKind::Binary {
                lhs: Some(a),
                op,
                rhs: Some(b),
            } if op.text == ".." && h.every_random().is_none() && words.chance(h).is_none() => {
                interval(a, sig).is_some() && interval(b, sig).is_some()
            }
            _ => interval(x, sig).is_some(),
        };
        if let Some(d) = not_setting(x, sig, "how often it runs") {
            out.push(d);
        } else if !ranged {
            out.push(how_often_unknown(at));
        }
    }
    if let Some(c) = words.chance(h) {
        if let Some(d) = not_setting(c, sig, "its chance") {
            out.push(d);
        } else if number(c, sig).is_none_or(|x| !(0.0..=1.0).contains(&x)) {
            out.push(Diagnostic::error(
                "P0470",
                c.range(),
                "a chance is a number from 0 to 1: `chance: 0.05` is one roll in twenty",
            ));
        }
    }
    if out.is_empty() {
        out.push(how_often_unknown(at));
    }
    out
}

/// P0471: the first name in `x` that is no setting of the block.
fn not_setting(x: ast::Expr<'_>, sig: &UnitSig, what: &str) -> Option<Diagnostic> {
    let bad =
        x.0.descendant_tokens()
            .iter()
            .find(|t| t.kind == SyntaxKind::Ident && sig.setting(&t.text).is_none())
            .map(|t| t.range)?;
    Some(Diagnostic::error(
        "P0471",
        bad,
        format!(
            "a block's timer is set when the mod loads: {what} may use only the block's settings and numbers"
        ),
    ))
}

fn how_often_unknown(at: TextRange) -> Diagnostic {
    Diagnostic::error(
        "P0475",
        at,
        "this compiler could not work out how often this block's timer runs: write a time above zero in seconds or minutes, or a whole count of ticks (`20t`), with numbers and the block's settings",
    )
}

/// P0446 (a warning): each interval of a block's timer that uses a setting in a way
/// the engine can't follow (`1 / fire_rate`, `grow_time + 5s`): it is worked out
/// when the mod loads, so a change of the setting is felt after a restart
/// [blocks-1b].
pub fn timer_fixed(h: ast::Handler<'_>, words: Words<'_>, sig: &UnitSig) -> Vec<Diagnostic> {
    let Some(written) = h.interval() else {
        return Vec::new();
    };
    let parts = match written.kind() {
        ExprKind::Binary {
            lhs: Some(a),
            op,
            rhs: Some(b),
        } if op.text == ".." && h.every_random().is_none() && words.chance(h).is_none() => {
            vec![a, b]
        }
        _ => vec![written],
    };
    parts
        .into_iter()
        .filter_map(|x| {
            let name = fixed_setting(x, sig)?;
            Some(
                Diagnostic::warning(
                    "P0446",
                    x.range(),
                    format!(
                        "this interval is worked out when the mod loads: a change of `{name}` is felt after a restart"
                    ),
                )
                .help("the engine follows a setting in a block's timer as the setting times or over a number: `grow_time / 2`, `stages * 20t`"),
            )
        })
        .collect()
}

/// A number, a quantity in seconds, a setting's value (its definition's, else its
/// default) or arithmetic of them.
pub fn number(e: ast::Expr<'_>, sig: &UnitSig) -> Option<f64> {
    match e.kind() {
        ExprKind::Literal(t) => match t.kind {
            // A count of ticks: how long one is is the world's to say.
            SyntaxKind::Quantity if t.text.ends_with('t') => None,
            SyntaxKind::Quantity => patina_sema::items::quantity(&t.text).map(|(v, _)| v),
            SyntaxKind::Int | SyntaxKind::Float => t.text.replace('_', "").parse().ok(),
            _ => None,
        },
        ExprKind::Name(t) => setting_value(sig, &t.text),
        ExprKind::Paren(Some(x)) => number(x, sig),
        ExprKind::Binary {
            lhs: Some(a),
            op,
            rhs: Some(b),
        } => {
            let (x, y) = (number(a, sig)?, number(b, sig)?);
            match op.text.as_str() {
                "+" => Some(x + y),
                "-" => Some(x - y),
                "*" => Some(x * y),
                "/" if y != 0.0 => Some(x / y),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A setting's value: what the block's definition gives it, else its default.
fn setting_value(sig: &UnitSig, name: &str) -> Option<f64> {
    let (_, s) = sig.setting(name)?;
    let given = sig
        .block()
        .and_then(|b| b.def.as_ref())
        .and_then(|d| d.settings.iter().find(|v| v.name == name));
    if let Some(v) = given {
        return v.value.trim().replace('_', "").parse().ok();
    }
    match s.init {
        patina_sema::items::Const::Float(bits) => Some(f64::from_bits(bits)),
        patina_sema::items::Const::Int(n) => Some(n as f64),
        _ => None,
    }
}

/// P0518 (a warning): a chance written as an `if` in a block's timer [B4]. It is
/// rolled in the handler each time the timer runs, where a chance in the header is
/// drawn for the block's type at once, with nothing run between. Said when the
/// handler is the `if` alone (`if random(in: 0..99) < 5 { … }`), or opens with one
/// that leaves it (`if random(in: 0.0..1.0) >= 0.25 { return }`), the draw a number
/// from a range written in numbers, and what it is compared with a number (or a
/// setting, under a draw from 0 to 1). The fix moves it into the header: `chance:`
/// on an exact timer, times the chance a timer has, or a `~` timer's average over
/// it. A range timer has nowhere to take it, so nothing is said there.
pub fn chance_in_if(
    h: ast::Handler<'_>,
    words: Words<'_>,
    sig: &UnitSig,
    form: &BlockTimer,
) -> Option<Diagnostic> {
    // A block's own function named `random` is an ordinary call.
    if matches!(form, BlockTimer::Range(..)) || sig.fns.iter().any(|f| f.name == "random") {
        return None;
    }
    let stmts: Vec<ast::Stmt<'_>> = h.body()?.stmts().collect();
    let ast::Stmt::If(first) = *stmts.first()? else {
        return None;
    };
    if first.else_branch().is_some() || first.let_binding().is_some() || first.if_mod().is_some() {
        return None;
    }
    let cond = first.cond()?;
    let then = first.then_block()?;
    let start = first.0.token_text("if")?.range.start;
    // The chance the rest runs with, and the body without the `if`.
    let (chance, body) = if stmts.len() == 1 {
        let inner = unwrapped(then.0)?;
        let at = TextRange::new(start, written(then.0)?.end);
        (drawn_chance(cond, sig)?, edit(at, inner))
    } else if let [ast::Stmt::Return(r)] = then.stmts().collect::<Vec<_>>().as_slice()
        && r.value().is_none()
    {
        let next = written(stmts[1].syntax())?.start;
        (
            drawn_chance(cond, sig)?.not(),
            edit(TextRange::new(start, next), ""),
        )
    } else {
        return None;
    };
    if !(chance.now() > 0.0 && chance.now() < 1.0) {
        return None;
    }
    let interval = h.interval()?;
    let every = written(interval.0)?;
    let every_text = interval.0.text().trim().to_string();
    // The host's word for a timer's chance (`chance`).
    let word = words
        .0
        .trigger_options
        .iter()
        .find(|(_, d)| d.class == TriggerOptionClass::Chance)
        .map(|(w, _)| w.as_str())?;
    let (header, head) = match form {
        BlockTimer::Exact(_) => {
            let c = chance.text(false);
            (
                format!("{every_text}, {word}: {c}"),
                edit(
                    TextRange::new(every.end, every.end),
                    format!(", {word}: {c}"),
                ),
            )
        }
        BlockTimer::Chance { .. } => {
            let had = words.chance(h)?;
            let product = match (literal(had), &chance) {
                (Some(a), Chance::Number(c)) => short(a * c),
                _ => format!("{} * {}", operand(had), chance.text(true)),
            };
            (
                format!("{every_text}, {word}: {product}"),
                edit(written(had.0)?, product),
            )
        }
        BlockTimer::Memoryless(_) => {
            let longer = format!("{} / {}", operand(interval), chance.text(true));
            (format!("~{longer}"), edit(every, longer))
        }
        BlockTimer::Range(..) => return None,
    };
    Some(
        Diagnostic::warning(
            "P0518",
            written(cond.0)?,
            "this chance is rolled in the handler, every time the timer runs: in the timer's header, it is drawn for the block's type at once and nothing runs between",
        )
        .help(format!("move it into the header: `on every {header}`"))
        .fix_edits("Move the chance into the timer's header", vec![head, body]),
    )
}

/// A chance [`chance_in_if`] moves: a number, or a setting (`not`: one minus it).
enum Chance {
    Number(f64),
    Setting { name: String, now: f64, not: bool },
}

impl Chance {
    fn now(&self) -> f64 {
        match self {
            Chance::Number(x) => *x,
            Chance::Setting { now, not: true, .. } => 1.0 - now,
            Chance::Setting { now, .. } => *now,
        }
    }

    /// The chance of the other rolls.
    fn not(self) -> Chance {
        match self {
            Chance::Number(x) => Chance::Number(1.0 - x),
            Chance::Setting { name, now, not } => Chance::Setting {
                name,
                now,
                not: !not,
            },
        }
    }

    /// As the header writes it; `beside` when it stands next to `*` or `/`.
    fn text(&self, beside: bool) -> String {
        match self {
            Chance::Number(x) => short(*x),
            Chance::Setting {
                name, not: false, ..
            } => name.clone(),
            Chance::Setting { name, .. } if beside => format!("(1 - {name})"),
            Chance::Setting { name, .. } => format!("1 - {name}"),
        }
    }
}

/// The chance that `cond`, a draw compared with a bound (`random(in: 0..99) < 5`,
/// `0.1 > random(in: 0.0..1.0)`), holds.
fn drawn_chance(cond: ast::Expr<'_>, sig: &UnitSig) -> Option<Chance> {
    let ExprKind::Binary {
        lhs: Some(a),
        op,
        rhs: Some(b),
    } = cond.kind()
    else {
        return None;
    };
    // The draw on the left.
    let (range, bound, op) = match (draw(a), draw(b)) {
        (Some(r), None) => (r, b, op.text.as_str()),
        (None, Some(r)) => (
            r,
            a,
            match op.text.as_str() {
                "<" => ">",
                "<=" => ">=",
                ">" => "<",
                ">=" => "<=",
                _ => return None,
            },
        ),
        _ => return None,
    };
    if !matches!(op, "<" | "<=" | ">" | ">=") {
        return None;
    }
    let (lo, hi, whole) = range;
    let under = matches!(op, "<" | "<=");
    // A setting, under a draw from 0 to 1: the setting is the chance.
    if let ExprKind::Name(t) = bound.kind() {
        let (_, s) = sig.setting(&t.text)?;
        if whole || lo != 0.0 || hi != 1.0 || s.ty != patina_sema::ty::Ty::Float {
            return None;
        }
        return Some(Chance::Setting {
            name: t.text.clone(),
            now: setting_value(sig, &t.text)?,
            not: !under,
        });
    }
    let t = literal(bound)?;
    let p = if whole {
        let n = hi - lo + 1.0;
        let less = (t.ceil() - lo).clamp(0.0, n);
        let at_most = (t.floor() - lo + 1.0).clamp(0.0, n);
        match op {
            "<" => less / n,
            "<=" => at_most / n,
            ">" => (n - at_most) / n,
            _ => (n - less) / n,
        }
    } else {
        let f = ((t - lo) / (hi - lo)).clamp(0.0, 1.0);
        if under { f } else { 1.0 - f }
    };
    Some(Chance::Number(p))
}

/// `random(in: a..b)` (or `a until b`) of numbers written out: its least and
/// greatest values, and whether it draws whole numbers.
fn draw(e: ast::Expr<'_>) -> Option<(f64, f64, bool)> {
    let ExprKind::Call {
        callee: Some(callee),
        args,
    } = e.kind()
    else {
        return None;
    };
    if !matches!(callee.kind(), ExprKind::Name(t) if t.text == "random") {
        return None;
    }
    let [arg] = args.as_slice() else {
        return None;
    };
    if arg.label().is_none_or(|l| l.text != "in") {
        return None;
    }
    let ExprKind::Binary {
        lhs: Some(a),
        op,
        rhs: Some(b),
    } = arg.value()?.kind()
    else {
        return None;
    };
    let whole = is_int(a) && is_int(b);
    let (lo, mut hi) = (literal(a)?, literal(b)?);
    match op.text.as_str() {
        "until" if whole => hi -= 1.0,
        "until" | ".." => {}
        _ => return None,
    }
    (hi > lo).then_some((lo, hi, whole))
}

/// A number written out, with a sign or not.
fn literal(e: ast::Expr<'_>) -> Option<f64> {
    match e.kind() {
        ExprKind::Literal(t) if matches!(t.kind, SyntaxKind::Int | SyntaxKind::Float) => {
            t.text.replace('_', "").parse().ok()
        }
        ExprKind::Prefix {
            op,
            operand: Some(x),
        } if op.text == "-" => literal(x).map(|v| -v),
        ExprKind::Paren(Some(x)) => literal(x),
        _ => None,
    }
}

fn is_int(e: ast::Expr<'_>) -> bool {
    match e.kind() {
        ExprKind::Literal(t) => t.kind == SyntaxKind::Int,
        ExprKind::Prefix {
            operand: Some(x), ..
        }
        | ExprKind::Paren(Some(x)) => is_int(x),
        _ => false,
    }
}

/// A chance as the header writes it: at most six places, trailing zeros dropped.
fn short(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "0" {
        format!("{x}")
    } else {
        s.to_string()
    }
}

/// `e` as it is written, in brackets when it is a sum or a difference, to stand
/// beside `*` or `/`.
fn operand(e: ast::Expr<'_>) -> String {
    let text = e.0.text().trim().to_string();
    match e.kind() {
        ExprKind::Binary { op, .. } if !matches!(op.text.as_str(), "*" | "/") => {
            format!("({text})")
        }
        _ => text,
    }
}

/// From a node's first token to its last, its trivia left out.
fn written(n: &patina_syntax::SyntaxNode) -> Option<TextRange> {
    let tokens = n.descendant_tokens();
    let mut code = tokens.iter().filter(|t| !t.kind.is_trivia());
    let first = code.next()?;
    let last = code.next_back().unwrap_or(first);
    Some(TextRange::new(first.range.start, last.range.end))
}

/// What a block (`{ … }`) holds, as the code it stands in writes it: one level
/// less deep, from where the `if` stood. `None` for a block not laid out as the
/// formatter lays one out.
fn unwrapped(block: &patina_syntax::SyntaxNode) -> Option<String> {
    let text = block.text();
    let inner = &text[text.find('{')? + 1..text.rfind('}')?];
    if !inner.contains('\n') {
        return Some(inner.trim().to_string());
    }
    let lines: Vec<&str> = inner.split('\n').collect();
    let (first, rest) = lines.split_first()?;
    let (closing, lines) = rest.split_last()?;
    if !first.trim().is_empty() || !closing.trim().is_empty() || lines.is_empty() {
        return None;
    }
    // The `}` stands where the `if` did.
    let outer = closing.len();
    let depth = |l: &&str| l.len() - l.trim_start().len();
    let deepest = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(depth)
        .min()?;
    let cut = deepest.saturating_sub(outer);
    let out: Vec<&str> = lines
        .iter()
        .map(|l| if l.trim().is_empty() { "" } else { &l[cut..] })
        .collect();
    Some(out.join("\n").trim_start().to_string())
}

fn edit(range: TextRange, insert: impl Into<String>) -> Edit {
    Edit {
        range,
        insert: insert.into(),
        file: None,
    }
}

/// How a block's timer runs, as the engine is told it [B4]: its intervals, and a
/// chance (a float's bits, so a signature stays comparable) worked out from the
/// numbers and settings it is written with, each setting's value its definition's,
/// else its default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockTimer {
    /// `on every 2s`: every block, each at its own place in the interval.
    Exact(Interval),
    /// `on every ~8min`: the same small chance every tick, averaging this.
    Memoryless(Interval),
    /// `on every 20t, chance: 0.05`: a roll each step.
    Chance { step: Interval, chance: u64 },
    /// `on every 6min..10min`: a wait drawn between the two.
    Range(Interval, Interval),
}

/// One interval of a block's timer [B4; blocks-1b]: a time, a count of ticks, or one
/// of the block's settings times a number, which the engine follows when the
/// setting changes (a data patch, a live edit of the definition).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Interval {
    /// Seconds (a float's bits).
    Secs(u64),
    /// Ticks (`20t`), at least one.
    Ticks(u32),
    /// `grow_time / 2`: the block's setting (its index among the block's settings)
    /// times `scale` (a float's bits), in seconds, or in ticks for a number times a
    /// count of ticks (`stages * 20t`). `now` is its value with the setting's
    /// value now (a float's bits): what an engine that can't follow a setting is
    /// told.
    Setting {
        setting: u16,
        scale: u64,
        ticks: bool,
        now: u64,
    },
}

impl Interval {
    /// The interval as the engine is told it when it can't follow a setting.
    pub fn fixed(self) -> Interval {
        match self {
            Interval::Setting {
                ticks: false, now, ..
            } => Interval::Secs(now),
            Interval::Setting {
                ticks: true, now, ..
            } => Interval::Ticks(f64::from_bits(now).round().max(1.0) as u32),
            x => x,
        }
    }

    /// Whether it is counted in ticks.
    pub fn in_ticks(self) -> bool {
        matches!(
            self,
            Interval::Ticks(_) | Interval::Setting { ticks: true, .. }
        )
    }

    /// Whether it follows a setting.
    pub fn follows_a_setting(self) -> bool {
        matches!(self, Interval::Setting { .. })
    }
}

impl BlockTimer {
    /// Its intervals.
    pub fn intervals(self) -> Vec<Interval> {
        match self {
            BlockTimer::Exact(x) | BlockTimer::Memoryless(x) => vec![x],
            BlockTimer::Chance { step, .. } => vec![step],
            BlockTimer::Range(lo, hi) => vec![lo, hi],
        }
    }

    /// The timer with each interval [`Interval::fixed`].
    pub fn fixed(self) -> BlockTimer {
        match self {
            BlockTimer::Exact(x) => BlockTimer::Exact(x.fixed()),
            BlockTimer::Memoryless(x) => BlockTimer::Memoryless(x.fixed()),
            BlockTimer::Chance { step, chance } => BlockTimer::Chance {
                step: step.fixed(),
                chance,
            },
            BlockTimer::Range(lo, hi) => BlockTimer::Range(lo.fixed(), hi.fixed()),
        }
    }
}

impl patina_sema::kinds::KindData for BlockTimer {
    fn shape(&self, what: &mut dyn std::hash::Hasher, _places: &mut dyn std::hash::Hasher) {
        use std::hash::Hash;
        let mut what = what;
        self.hash(&mut what);
    }

    /// How the timer runs, as a word with no spaces: `memoryless:480`, in ticks
    /// `exact:20t`, following a setting `exact:grow_time*0.5@480`: the setting, the
    /// number and the script's default. The definition's value is not in it: the
    /// engine follows a data patch or a live edit of the definition, so that is no
    /// change of the timer; a new default in the script is said to need a restart, as
    /// before [blocks-1b].
    fn load_form(&self, settings: &[patina_sema::items::SettingSig]) -> Option<String> {
        use patina_sema::items::Const;
        let s = |bits: u64| f64::from_bits(bits);
        let i = |x: Interval| match x {
            Interval::Secs(b) => format!("{}", s(b)),
            Interval::Ticks(n) => format!("{n}t"),
            Interval::Setting {
                setting,
                scale,
                ticks,
                ..
            } => {
                let named = settings.get(usize::from(setting));
                let default = match named.map(|x| &x.init) {
                    Some(Const::Float(b)) => f64::from_bits(*b),
                    Some(Const::Int(n)) => *n as f64,
                    _ => 0.0,
                };
                format!(
                    "{}*{}{}@{default}",
                    named.map_or("?", |x| x.name.as_str()),
                    s(scale),
                    if ticks { "t" } else { "" }
                )
            }
        };
        Some(match *self {
            BlockTimer::Exact(x) => format!("exact:{}", i(x)),
            BlockTimer::Memoryless(x) => format!("memoryless:{}", i(x)),
            BlockTimer::Chance { step, chance } => format!("chance:{}:{}", i(step), s(chance)),
            BlockTimer::Range(lo, hi) => format!("range:{}:{}", i(lo), i(hi)),
        })
    }
}
