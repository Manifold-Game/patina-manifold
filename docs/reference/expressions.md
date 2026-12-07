# Expressions

The language itself (precedence, arithmetic, building values, `if` and `match` as values
and closures) is in the core reference's
[Expressions](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/expressions.md)
page. This page covers what Manifold adds: the names its host gives, comparing entities,
blocks and areas, `.Component?`, calls and randomness.

## Names

A bare name is, in this order: a local or parameter, a member of the component (a
setting, a var, a function, a `needs` name, an event), a type, or one of the host's
globals. The language gives these values:

| Name | Is |
|---|---|
| `entity` | the entity the component is on |
| `block` | in a `block`'s code, the block the run is about |
| `self` | in a struct's or an extension's function, the whole value; in a component, the component, to pass on: kept as `entity.Door` is, or handed where a trait it offers is wanted, as the thing of it |
| `holder` | whoever carries the component: the body it is on |
| `world` | the world the code's entity or block is in (`world.players`, `world.clock`) |
| `data` | the mod's data files (`data.all(Chapter)`) |
| `me` | in client code, the player at this machine |
| `edit`, `draw`, `handle` | in editor and client code ([Editor code](editor.md)) |
| `none`, `true`, `false` | |

## Comparison and logic

`==` and `!=` compare values of one type: numbers and quantities by value, text by its
characters, structs field by field, lists item by item (as many items, each the same at
its place), enum cases (without values), entities by lasting id,
assets by key, block places axis by axis, and areas by the cells they hold (a box
written either corner first is the same box). `<`, `<=`, `>`, `>=` order numbers, quantities, moments and times of
day. `x in range` asks whether a range holds `x`. `!`, `&&` and `||` take `bool`s, and
`&&` and `||` stop as soon as the answer is known.

## Optionals

`a ?? b` is `a` when it is there, else `b`; `b` may be `return`, `continue`, `break` or
`fail …`. `a?.name` reads through an optional, giving `none` when it is missing: an
optional chain gives an optional (`party?.players` is a `[Player]?`), not wrapped again
when the member is optional itself. The members and calls after a `?.` go on in the
chain, so `foes.first?.Health.current` reads `.current` only when there is a first foe;
a chain in parentheses ends there. `x?.f()` of a function that gives nothing does
nothing when `x` is missing.

`x.Name?` asks entity `x` for its component `Name` (the mod's or a dependency's), or for
the thing on it that offers a `pub` trait `Name`, giving `none` when it has none; so do
`x.Name?.f()` and `if let c = x.Name { … }`.

```patina
component Purse {
    var coins = 0

    pub fn add(n: int) {
        coins += n
    }
}

component Fountain {
    var tossed = 0

    on use(by: Player) {
        by.Purse?.add(1)
        if let purse = by.Purse {
            tossed += 1
        }
    }
}
```

## Calls

A call's first argument is bare and the rest are labelled with their parameters' names:
`hinge.turn(axis, to: 90deg, over: 0.4s)`. Any word can be a label (`for: 5s`). The first
argument may say its parameter's name when that reads better
(`aim.trace(within: 20m, hits: .blocks)`); any other label on it is an error. Labelled
arguments are given in order. A parameter with a default may be left out, a host
function's (`edit.place(tree, at: spot)`) or a mod's (`fn ready_for(user: Entity,
in_group: string = "")`, called `recharge.ready_for(caster)`); a default is a value written
out. A function that takes `..T` takes its arguments bare: `min(3, 8, 1)`.

A function of the component is called bare (`flip()`); a `needs` name's, through it
(`hinge.toggle()`); another entity's component's, through the entity
(`by.Purse.add(1)`); a host type's, on the value (`entity.despawn()`).

## Members and indexing

`v.name` reads a field, a property or a host member. `v.Component` is a component on an
entity that says it carries one; `v.Component?` is one it may not carry. `xs[i]` and `m[k]` give an item or `none`; `m[k, or: d]` gives `d` for a missing
key.

## Randomness

`random(in: a..b)` gives a whole number (both ends in) or a quantity in a range, and
`random(from: list)` an item. Draws are seeded by the world, the run and the call's place,
so replays match. In predicted code (a `predicted` handler and the functions it calls) a
draw is the press's instead: seeded from the world's prediction salt, the player, the
press's input tick and the handler, so the player's machine and the server draw the same
and the prediction stands. A draw inside its `server { }` is the world's, as in server
code. Code that computes only (a score, a closure, a struct's function) can't draw.

```patina
component Staff {
    sync var power = 1.0
    sync var crit = false

    predicted on press(@game:cast) {
        power = random(in: 0.9..1.1)     // the same on both machines
        crit = random(in: 1..20) == 20
    }
}
```
