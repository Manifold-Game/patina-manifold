# Patina for Manifold

The Manifold host for Patina: the backend that compiles Patina mods onto
[Manifold](https://github.com/Manifold-Game/manifold)'s engine, Manifold's host program
`patina-manifold` (which the `patina` command creators type runs for a mod), and the corpus, conformance ladder and end-to-end tests that hold it to the
design. The language itself, its compiler and the toy host are the core,
[patina-lang](https://github.com/Manifold-Game/patina-lang), which this repository depends
on by git (the commit `Cargo.toml` pins).

> **Status: on the way to 1.0.** Every script of the design's twelve example games
> (a door, a coin purse, a round-based minigame, a tower defense, an auction house,
> crops, a creature's hooks, a grapple, a freeze spell across mods, editor brushes and
> gizmos, a questbook and a predicted frost staff) compiles to a component Manifold
> loads, and each deliberate mistake gives its designed first error
> ([conformance ladder](docs/ladder.md): 27 of 27 scripts, 36 of 36 mistakes). Code
> reloads live on save with its state kept; paused calls (`wait`, `wait first`, tasks)
> survive reloads, saves and releases; predicted code runs on the player's machine and the
> server from one source, natively and in the browser; blocks, creatures' brain hooks,
> traits across mods, lists, maps, conserved amounts and items, data files and screens
> are checked against the scripts. The tools are `patina new`, `build`, `check`, `watch`,
> `publish`, `fmt` and `lsp` (a language server), installable as one archive with its SDK
> ([install](docs/install.md)). What is left before 1.0 is the
> [1.0 checklist](docs/patina-1.0.md).
>
> **The language as Manifold's creators write it** is described in the
> [reference](docs/reference/README.md), whose every example is compiled by the test
> suite, with every error code explained in its
> [catalogue](docs/reference/errors/README.md); what a script meets at the compiler's and
> the engine's limits is [limits](docs/limits.md). The design record, with the reasons, is
> the language's [decisions](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/decisions.md) and Manifold's [decisions](docs/decisions.md); the [example corpus](examples/README.md) holds every
> script and expected error from the design, generated from the sketchbook
> (`design/sketchbook.html`). [The host API page](docs/host-api.md) says how Patina
> compiles onto Manifold's host, and this repository's half of the compiler's
> architecture is [the Manifold backend](docs/compiler-architecture.md);
> [performance](docs/performance.md) measures it against its
> [goals](docs/performance-goals.md) (`bench/`).
>
> Packages and crates are named `patina-lang`.

## A taste

```rust
// A door that opens for players carrying the right key.
component LockedDoor {
    needs hinge: Hinge
    let key = @base:brass_key        // a setting: pick a different item in the inspector

    on use(player: Player) {
        if player.inventory.has(key) { hinge.toggle() } else { player.tell("It's locked.") }
    }
}
```

## Start a mod

With Patina [installed](docs/install.md):

```sh
patina new my-mod      # a mod that builds at once: a post whose uses count up on the HUD
patina build my-mod
```

`patina new` makes the click counter of
[Make your first Patina mod](https://docs.manifold.quest/next/scripting/getting-started.html),
for the SDK the install carries (or the engine checkout's, from source). The mod's
`README.md` says what each file is and how to try it in game.

## What lives here

| Piece | Purpose |
|---|---|
| `crates/patina-manifold` | Manifold's backend: the prelude and dialect, bindings, parts, declarations, glue, the package |
| `crates/patina` | Two programs: `patina-manifold`, Manifold's host (`new`, `build`, `check`, `watch`, `publish`, `install`, `fmt`, `lsp`), and `patina`, the core's front-end, built at the same core commit, which runs `patina-manifold` for a mod |
| `crates/patina-corpus` | The conformance ladder, and the decisions' proofs |
| `crates/patina-web` | The compiler as a wasm module, for the browser studio |
| `crates/patina-manifold-interp` | Manifold's engine stubbed for the PIR interpreter, for tests |
| `crates/db-tests`, `ir-tests`, `syntax-tests`, `fuzz` | The core's stages tested in Manifold's words and against its backend |
| `docs/` | The reference, the decisions and their proofs, the host API, the ladder, limits, performance, install and the 1.0 checklist |
| `conformance/` | The decided sketches written out whole, each with its expected output or first error |
| `tests/mods/` | Mods the tests build |
| `e2e/` | End-to-end tests against the engine, in their own workspace |
| `examples/` | The design corpus: example scripts, deliberate mistakes with their expected errors, and decision fragments |
| `bench/` | Patina and a Rust guest in the engine, against the core's neutral rows |
| `design/`, `tools/` | The design sketchbook and its exporter, the compatibility oracle, the release scripts and the links to the core and the engine |

The runtime stays with the engine: it loads Patina's WebAssembly, carries components and
events across the sandbox, saves paused code with the world, and swaps code into a
running game.

## Building against the core

`Cargo.toml` pins the core by git. To work on both at once, link a local checkout:

```sh
tools/link-core.sh ../patina-lang    # writes .cargo/config.toml (a [patch]) and links core/
tools/link-core.sh --off             # back to the pinned commit
```

`.cargo/config.toml.example` is the patch it writes. The engine's host bundle comes from
a Manifold checkout (`PATINA_MANIFOLD_ENGINE`, or `tools/link-engine.ps1`).

## Licence

Not chosen yet.

## Unit tests live under `tests/src`

A Rust file under `src/` holds product code only. The unit tests of `src/<path>/<file>.rs`
are in `tests/src/<path>/<file>_test.rs` of the same crate, and the source file ends with a
pointer to them:

```rust
#[cfg(test)]
#[path = "../tests/src/<path>/<file>_test.rs"]
mod tests;
```

The path climbs one `../` per folder between the source file and the crate. The tests stay a
child module of the source file, so `use super::*;` and private items work as in an in-file
module. A test module inside an inline module (`mod store { .. }`) points the same way, and
the inline module carries `#[path = "."]`.

`python3 tools/split_tests.py <paths>` moves a file's test modules there, and corrects the pointer and
the test file's place after a source file moves. Run `cargo fmt` afterwards. `python3 tools/split_tests.py --check .`
only reports and exits 1 when something would move; CI runs it. The script is a copy of the
engine's `tools/dev/split_tests.py` (Manifold-Game/manifold); change it there.
