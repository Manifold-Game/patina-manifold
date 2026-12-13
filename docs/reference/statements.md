# Statements

The language's statements (locals, assignment, `if`, `match`, loops, `return`, `fail`,
`emit` and `defer`) are in the core reference's
[Statements](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/statements.md)
page. This page covers what Manifold adds: `if let … with`, `if mod`, matching and
looping over entities, `server`, and failures and `defer` in the engine's world.

## `if`

`if let name: Type with C = value` runs its block when the value carries the components
named: `if let p: Player with Purse = who` with `who` a `Player`, or `if let e: Entity
with Purse = it` with `it` an `Entity`. The type written is the value's own: `if let`
narrows by `with`, never from one type to another, so `if let p: Player with Purse = it`
with `it: Entity` is P0331 (tell a player's body from another entity with `match`,
below). A trait alone binds the thing on the entity that offers it: `if let f: Freezable
= who` runs when `who` offers `Freezable`, with `f` the thing. The rest of `if` and `if
let` is the core's ([`if`](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/statements.md#if)).

```patina
component Purse {
    var balance = 0

    pub fn add(n: int) {
        balance += n
    }
}

component Fountain {
    var wishes = 0

    on use(by: Player) {
        if let p: Player with Purse = by {
            p.Purse.add(1)
        } else if wishes > 10 {
            by.tell("The fountain is tired.")
        } else {
            wishes += 1
        }
    }
}
```

`if mod pumps { … } else { … }` runs its block when the optional dependency `pumps` is
loaded, and its `else` when it isn't; the dependency's names exist only in the first
block. Whether it loaded is the engine's answer for the load
([Mods and dependencies](mods.md#dependencies)), which only the server is given: in a
`predicted` handler an `if mod` goes in `server { }` (P0835).

## `match`

Besides the core's patterns
([`match`](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/statements.md#match)),
an arm may match an entity by what it is: `Player =>`, `who: Player =>`, or
`Entity with C` for an entity that carries the components named. A match on an entity
needs `else`, and `Entity` or `e: Entity` (with no `with` or `where`) takes the rest, as
`else` does.

```patina
component Greeter {
    on use(by: Entity) {
        match by {
            p: Player => p.tell("Welcome.")
            else => {}
        }
    }
}
```

## Loops

A type after a loop's name skips the items that don't match it
([Loops](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/statements.md#loops)).
Over entities it names components: `for foe: Entity with Health in found` runs only for
the entities that carry `Health`, and the filter names the type of the list's items, or
`Entity` with components when they are entities (P0906). A trait works where a component
does: `for f: Freezable in found` runs for those that offer it, `f` the thing on each
that does, and `for e: Entity with Freezable in found` the same with `e.Freezable` the
thing. Despawning what a loop goes over is safe, as the loop goes over the list as it was
when it began.

A `while` none of whose turns waits runs all its turns in one tick (P0890 says so), and
fuel metering stops any loop that runs too long while the rest of the world keeps
running. A `for` over a list of entities or things may not `wait` inside it, since one
gone while it waits would move the items after it
([Waits and tasks](waits-and-tasks.md)).

## `fail`

Failure is the core's
([Failure](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/failure.md)).
In Manifold a run that fails without a handler (a value that had to be there and wasn't,
an `int` that overflowed, an engine refusal) is undone whole and reported with its line
in `/scripts problems`.

## `defer`

`defer` is the core's
([`defer`](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/statements.md#defer)).
A resume that failed stops a paused call too, so its defers run. An entity that unloads
stops nothing: its paused calls go on when it's back
([Waits and tasks](waits-and-tasks.md#away-then-back)), and no `defer` runs.

## `server`

`server { … }` in predicted code runs only on the server ([Events](events.md#predicted-handlers)).
