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

Comparison is the core's ([Comparison and logic](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/expressions.md#comparison-and-logic)).
Manifold's values compare too: entities by lasting id, assets by key, block places axis
by axis, and areas by the cells they hold (a box written either corner first is the same
box). `<` and the rest order moments and times of day as well.

## Optionals

`??` and `?.` are the core's ([Optionals](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/expressions.md#optionals)).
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

Calls are the core's ([Calls](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/expressions.md#calls)): the first argument bare, the
rest labelled. A host function's parameter may have a default too
(`edit.place(tree, at: spot)`).

A function of the component is called bare (`flip()`); a `needs` name's, through it
(`hinge.toggle()`); another entity's component's, through the entity
(`by.Purse.add(1)`); a host type's, on the value (`entity.despawn()`).

## Members and indexing

`v.Component` is a component on an entity that says it carries one; `v.Component?` is
one it may not carry.

## Randomness

`random` is the core's ([Randomness](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/expressions.md#randomness)). In Manifold a draw
is seeded by the world, the run and the call's place, so replays match. In predicted code
(a `predicted` handler and the functions it calls) a draw is the press's instead: seeded
from the world's prediction salt, the player, the press's input tick and the handler, so
the player's machine and the server draw the same and the prediction stands. A draw
inside its `server { }` is the world's, as in server code.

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
