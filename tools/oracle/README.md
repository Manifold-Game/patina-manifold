# The compatibility oracle

The agnostic-core split ([proposal](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/proposals/2026-12-06-agnostic-core.md))
promises that every Manifold Patina program compiles exactly as before: the same
diagnostics and the same output. This tool checks that promise mechanically. It runs the
`patina` command line, `check` and then `build`, on every compilable source, and records
what it says and writes. A later compiler must reproduce the record exactly.

```sh
export PATINA_MANIFOLD_ENGINE=E:/manifold-worktrees/engine-names
export PATINA_MANIFOLD_BASE=E:/manifold-worktrees/base-combined-r2

# Record what a binary does (about two minutes at 12 jobs).
python tools/oracle/oracle.py capture --patina target/release/patina-manifold.exe --out target/oracle/now.json

# Compare with the baseline: prints the differences by case; exits 1 on any.
python tools/oracle/oracle.py compare tools/oracle/baseline-7f714520.json target/oracle/now.json

# The cases, and what each is built with.
python tools/oracle/oracle.py list
```

`capture` options: `--engine` and `--base` (defaults: the variables above), `--jobs N`
(default 12: cases run as separate processes), `--only <label prefix>` (repeatable),
`--work <folder>` (where the work folder goes; default `target/oracle`) and `--keep` (keep
the work folder to look at).

The baseline, `baseline-7f714520.json`, was captured with this repository's CLI built
on core 7f714520 (the agnostic core's stage 16: the core's own words in what it writes),
against engine `exp/agnostic-names` 9cd936e4c6, whose `host.json` says the core's words
(`types`, `rollback`, `assets_rollback`, `reload_adds_units`; its WIT is the stage 15
baseline engine's, byte for byte), and the base checkout the record's `inputs` names.
Against the stage 15 baseline it differs in 196 of 261 cases, each a
`*.component.wasm` and nothing else (diagnostics, notes and every other file
identical), and in the six test mods whose ledgers gained their kinds column (an input,
not an output). Every differing component was compared with the one the binary before
the stage writes (on the stage 15 engine), printed as text: with the renamed entries
(`patina.task.start`, `patina.query.unit.`) and the reload shape's words
(`patina-reload-shape 3`, `conserved`, `unit`, `load_form`, `authority`) read back as
they were, all 196 are identical, so the code built is the same. The core proposal's
"Stage 16" log has the classification.

The stage 15 baseline, `baseline-ad91db50.json`, was captured with this repository's CLI built
on core ad91db50 (the agnostic core's stage 15, interface format v2), against the
engine and base checkouts the record's `inputs` names. Compare against the same engine
and base: `compare` treats a different engine or base commit as a difference.

The stage 12 baseline, `baseline-4311470b.json`, is kept: stages 12 to 14 and interop A1
compared zero-diff against it. Against the new baseline it differs in 152 cases, each a
`*.component.wasm` of the same size and nothing else: diagnostics, notes and every
other file are identical. In each, the only bytes that differ are the sha256 the
component's source table keeps of a dependency's interface (`deps/<id>.pta`), for the
dependencies whose interface has marks (base-logic, base-player, base-quests,
base-teams, and the test mods beltworks and rails): a compiler now reads it with v2's
`@` marks. With those hashes masked every component is byte-identical, so the code
built is the same. No case's own build writes an interface section. The core
proposal's "Stage 15" log has the classification.

The first baseline, `baseline-207b5c6a.json`, was captured with the pre-split CLI built
at 207b5c6a and is kept. Stages 0 to 11 of the split compared zero-diff against it.
Against the stage 12 baseline it differs in 45 cases, each a `*.component.wasm` two bytes
longer and nothing else. The cause is the runtime entry `patina.task.player_again`,
renamed `patina.task.narrowed_again` in the name section. The core proposal's
"Stage 12" log classifies the re-cut.

## What it compiles

Each case is one mod folder, written into a fresh folder of its own (only files git
tracks, so nothing a build left in a checkout is read) and built `--with` its
dependencies. Dependencies are written once into a shared folder, which no case builds.
The capture fails if a run writes into it.

| Label | What | Built with |
|---|---|---|
| `mods/<name>` | every `tests/mods/*` mod, data packs too | what its `[deps]` require, transitively, found by id among the test mods and base packs |
| `base/<pack>` | each base pack with scripts, from `$PATINA_MANIFOLD_BASE` (copied; base is never written) | its required `[deps]`, transitively |
| `e2e/...` | the mods `e2e/` builds from files: `e2e/browser/overflow/patina-overflow`; the three `kept_unloaded` mods, as `kept_unloaded.rs` writes them; the auction with `auction_load_bench.pta` | as those tests build them |
| `conformance/<ID>…`, `examples/scripts/<NN>…` | each folder written out as the mods the conformance ladder makes of it (`corpus.py`) | every base pack, and the folder's mods it depends on |

A conformance or example folder is not a mod folder, so `corpus.py` writes one: `<folder>`
for a folder of one mod, `<folder>#<mod>` for each mod a sketch `mod.toml` names,
`<folder>#<mod>~<script>` for a script built apart from its alternatives, and
`<folder>/mistakes/<file>` for each mistake, in its mod in place of what it stands for. Its
docstring says how this follows the ladder and where it differs (every folder depends on
every base pack; each mod asks for every permission node, since the ladder reads no
`mod.toml`).

Not covered: `compare/` scripts and the decision fragments (options rejected, or not whole
files); sources `e2e/manifold` assembles in Rust code (inline scripts, and
`tower_load_bench.pta`, which is joined with a script written in the test).

## What it records

One JSON file, keys sorted, indented. Per case: its `kind`, the labels it was built
`with`, a sha256 of its input files (`input`, and each dependency's in `deps_input`), and
for each of `check` and `build`:

- `exit`: the exit code;
- `diagnostics`: each diagnostic as printed, read from the text (the CLI has no
  machine-readable output): `severity`, `code`, `message`, `file`, `line`, `col`, the
  caret's `width`, the `source` line shown, its `notes`, `help` and `fixes`, and in
  `other` any line of it the reader does not know. The CLI prints a range as its start's
  line and column and a caret over the token's width on that line, so that is the range
  recorded;
- `notes`: the driver's own lines (`patina: …`), the summary among them;
- `stdout`: anything else on stdout;
- `writes`: each file the run wrote, changed or removed in its folder, with its sha256
  and size. For `build` these are its outputs: the component, `contract.toml`,
  `locales/en/patina-text.ftl`, and anything else it writes. `check` writes nothing.

## What is normalised, and why

Two captures with the same binary must be identical (stage 0 proved this). Only these
parts of a line change from one capture to another, so only these are replaced:

- **Absolute paths of the run.** The work folder (a fresh temporary folder each capture)
  is replaced with `$WORK`, and the engine checkout with `$ENGINE`, in each spelling
  (`/` or `\`). The summary of a build names the component's path, and a warning can
  name a file's.
- **Wall-clock times.** `read in N ms` on the host bundle's line and `built <id> in N ms`
  in a build's summary become `<ms>`.

Nothing else is touched: component bytes, sizes, counts and messages are compared exactly.
