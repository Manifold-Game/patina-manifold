# The Patina reference for Manifold

The language itself (its values and types, units, structs, enums, traits, generics,
failures, lists and maps, events, waits and tasks, unique values and modules) is
described for any host in the core's
[language reference](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/README.md),
with its [error codes](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/errors/README.md).
These pages are Manifold's: the words its host adds (components, blocks, items, brushes,
`sync`, prediction, client code, screens, data files, mods) and how the language's
constructs behave in the engine. The design record, with the reasons and the options
turned down, is the language's [decisions.md](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/decisions.md) and Manifold's
[decisions.md](../decisions.md); the syntax alone is
[grammar.md](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/grammar.md); what a script meets at the compiler's and the engine's limits
is [limits.md](../limits.md).

| Page | Covers |
|---|---|
| [Lexical structure](lexical.md) | where scripts live, Manifold's words, ticks, the time of day, assets |
| [Types](types.md) | Manifold's types, the three clocks, the text catalogue, lists and maps of entities and stacks, things, entities, players and teams, places, assets |
| [Items](items.md) | components and blocks and their members, functions over components, traits, amounts, data kinds, aliases |
| [Statements](statements.md) | `if let … with`, `if mod`, `match` on entities, loops over entities, `fail` and `defer` in the world, `server` |
| [Expressions](expressions.md) | the host's names, comparison of entities, blocks and areas, `.Component?`, calls, randomness |
| [Waits and tasks](waits-and-tasks.md) | play time, waiting for the engine's events, `start` and `Task` with players, paused calls through saves and edits, `on load` |
| [Events and handlers](events.md) | `event`, `emit`, `on`, the engine's events, timers, requests, input, predicted and client code |
| [Components and data](components-and-data.md) | components and scopes, settings, sync, traits, blocks, unique values, data files, screens, saved state, creatures |
| [Editor code](editor.md) | brushes, strokes, cell brushes, gizmos |
| [Mods and dependencies](mods.md) | the namespace, dependencies, what crosses between mods, permissions, versions |
| [Error codes](errors/README.md) | Manifold's diagnostics and the core's it raises in its own situations, each with an example and the fix; the index links the rest to the core's catalogue |
| [Changes to the language](change.md) | what a newer compiler may change, and what it keeps (a draft) |

## How to read it

- **Examples compile.** Every ```` ```patina ```` block on these pages is a whole script,
  built through every stage of the compiler, against Manifold's host, by
  `crates/db-tests/tests/reference.rs`: a change to the compiler that breaks one fails the
  suite. A block marked `fails=P0712` is a mistake that gives that error; the pages of the
  error catalogue are made of such pairs. A script names assets from the example catalog
  (`examples/assets.txt`) and is mod `game` unless its fence says otherwise.
- **Not built yet** marks what is decided and not in this compiler, so nothing in a page
  is a promise the compiler doesn't keep.
- **The host.** Everything a script asks of Manifold (its types, functions and events,
  with their documentation) is in the host's prelude,
  [`crates/patina-manifold/prelude/manifold.pta`](../../crates/patina-manifold/prelude/manifold.pta).
  These pages use the host's names in examples without describing each one.

## Status

The reference describes patina-lang batch T (2026-11-22), against Manifold's host as the
engine's slice gives it (bulk-19, `7dd998da91`). Batch T adds data files' text keyed for
translation (the compiler's half, behind the engine's features) to batch S, which added
item behaviour (`item Name { }`, a stack's vars, item runs, tasks and predicted handlers,
traits on items, `me.Wand` in client code) and an upgrade across parts and for enums to
batch R, which added the ladder on base (its examples' stand-ins replaced by the base
library's code) to batch Q2, which added a kept kind's trait values decoded once a
revision, tags read like a list (`entity.tags.contains`, `add`, `remove`) and a client
`Cue` to stop, and `internal fn` refused by the engine too, to batch P. Batch P added the
formatter's R1 and R2, versioning-1's renames that keep saved state (`was` on a struct and
a quest task, an enum case renamed), base-lib-4's compiler halves (a setting typed by a
dependency's component, `on realm.<event>` from a dependency, a dependency's `extend`
functions, predictable marks, a dependency's data kinds, `world.create_team`, what a body
crafted, placed and broke) and `internal fn`'s compiler half, to batch O's measured
compiler stack on batch N. Batch N ran crossmod-1's engine-backed halves (`if mod`,
contract mods, `entity.Trait?`, a trait's event across mods) on batch M, which added
screens-text-1's block screens and text for each reader, and criterion 4's cost items, to
batch L, which merged criterion 7's language notes (late wakes, a failed resume, a
divergence's effect order), crossmod-1's mods working together (contract and glue mods, `if
mod`, `deprecated`, failing and waiting calls between mods, lists and maps across a call),
blocks-e6's per-state looks, light and loot, and client-team's input reads, client code's
presses, HUD values and team changes. Every example on these pages builds as its fence
says.

Error codes here with no example (a mistake no single build can show): P0490 and P0905;
each entry says why. The core's codes are explained in its own catalogue, each with an
example on its toy host or a reason it has none.

To check the reference after a change:

```text
cargo test -p patina-manifold-db-tests --test reference
PATINA_REFERENCE=errors/p03.md cargo test -p patina-manifold-db-tests --test reference   # one page
PATINA_REGEN_REFERENCE=1 cargo test -p patina-manifold-db-tests --test reference         # rewrite the error index
```
