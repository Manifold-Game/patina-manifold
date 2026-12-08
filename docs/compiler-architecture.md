# The Manifold backend's architecture

How Patina compiles onto Manifold: the crates of this repository, Manifold's bindings and
the backend that turns a mod into what the engine loads. The compiler itself, its stages,
the database, PIR, code generation and the host bundle, is the core's
[compiler architecture](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/compiler-architecture.md), in the patina-lang repository; this page is the half of
it about Manifold, which moved here at the cut (2026-12-06).

The language itself is in [the core's decisions](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/decisions.md), Manifold's part in
[decisions](decisions.md); the host surface is in
[the host API page](host-api.md); the speed and iteration targets are in
[performance goals](performance-goals.md).

## Crate layout

The core's crates (`patina-syntax` to `patina-cli`) come from patina-lang by git, at the
commit `Cargo.toml` pins (`tools/link-core.sh` builds against a local checkout instead).
This repository adds:

| Crate | Role | Depends on |
|---|---|---|
| `patina-manifold` | The Manifold host backend: event and handler wiring, component parts, declarations, the package (component, `contract.toml`, persist rows), screen-binding checks, the prelude and the dialect | host, sema, ir, wasm, backend, link |
| `patina` (CLI) | `patina build`, `check`, `watch`, `publish`, `install`, `fmt`, `lsp`: `patina_cli::main_with` over Manifold's host, its sessions on disk and the `.mod` packer | cli, db, lsp, manifold |
| `patina-corpus` | The conformance ladder over `examples/` and `conformance/`, and the decisions' proofs | syntax, db, manifold |
| `patina-web` | The compiler as a wasm module, for the browser studio | db, manifold |
| `patina-manifold-interp` | Manifold's engine stubbed for the PIR interpreter: a scripted host and a creature, for tests | interp |
| `db-tests`, `ir-tests`, `syntax-tests`, `fuzz` | The core's tests that read Manifold's front end, corpus or backend (tests only) | the core crate each tests |

## Bindings

The core's page says what a binding is: a Patina signature in a host prelude, joined to a
host function by the host description's own names.

**As built (second slice).** The surface is Patina source now: the host prelude
(`patina-manifold/prelude/manifold.pta`) declares the host's types, enums, events and
functions as `host` items, each naming its target by the host description's own names:

```text
host type Item: asset(item)
enum Axis { yaw, pitch, roll }
host event use(user: Entity) = "Entity.interacted"
host let Player.inventory: Inventory = "guest:inventory"
host fn Inventory.has(item: Item) -> bool = "Inventory.count"
host fn Entity.has_tag(tag: Tag) -> bool
```

The checker reads only the prelude (`patina_sema::prelude`): a `host type` says how its
values are carried (an asset key, an entity, an entity and a name), and a signature's id
is its place in the prelude. The backend resolves every target against the bundle when
it starts (a target the bundle lacks is a backend error naming it) and keeps, per target,
the argument mapping in Rust (`bindings::Lowering`), because the foreign-function form
still needs records, variants and lists. A target written `guest:…` is made in the guest
(a model's part is the entity and a name); a signature with no target checks, warns at
the call, and fails the run that reaches it, so a prelude can describe what a host will
have before it has it. The prelude ships with the backend for now; when the engine ships
it in the host bundle, it moves there unchanged.

### The Manifold backend

`patina-manifold` decides how Patina's constructs become a Manifold mod, as agreed in
the engine specs (host-api, "Compiling onto the host"):

- **Components become parts.** `<mod>:<component>` holds the server-only vars and always
  exists; each synced audience in use is a part `<mod>:<component>--<audience>`; the
  settings (`let`) are a settings-only part `<mod>:<component>--settings`, with each
  setting's metadata (its tooltip, the control its type picks, its unit), which the
  inspector and `/entity set` edit and code only reads. Every part is a
  `ComponentDeclWire` with its field schema, replication, default, and persist row;
  `ScriptDecls.parts` names the logical component and its members, so screens and
  diagnostics never see a part key.
- **A run reaches its entity's components through a frame table.** A component's code
  takes a pointer to one `i32` per component of the mod: the address of that
  component's state frame on the run's entity. The dispatch fills it for the component
  and everything it `needs`, so `hinge.toggle()` is a direct call with the same table
  and entity, and every frame it changed is written back when the run ends.
- **Handlers become systems.** Each component's handlers for one channel are one server
  system, in the declarations, with the component access and domains the handlers need.
  The system takes its events, opens a nested run per event (`journal.begin`), loads the
  target's state, calls the handler, writes the state back, and commits. A failed event
  undoes only its own run.
- **Events come from the host's channels, to declared handlers.** The handler system is
  declared in `ScriptDecls.handlers` with the kinds it handles: host events (block,
  world, request) by the mask's low half, entity events (`use`, `touch`, `died`) by its
  high half (script-host-access §1.1, as built). The engine fills the system's inbox, and
  an entity event arrives as a `HostEvent::Entity` record holding the postcard
  `EntityEvent`. Each record runs in its own nested run and is marked handled there: a
  record whose run fails is dropped with a strike, and the records the failed call took
  after it are delivered again. Nothing is subscribed at run time, so nothing has to be
  remembered across a reload or a restart. (The first slice subscribed through a
  runtime resource, which lost the events a failed call had taken; it is gone.)
- **The most specific handler runs.** A component may handle `use` once for players
  (`on use(player: Player)`) and once for anything (`on use(other)`); its dispatch gives
  a player's use to the first and anything else's to the second [D21].
- **Declarations are compiled, not computed at run time.** The backend builds the
  `ModDeclarations` value and encodes it with the schema-driven encoder at its envelope
  version; the `declarations` export returns the constant bytes. From declarations v16
  (the engine's D07) they claim the payload shapes the mod was built against: each
  `track` payload whose bytes cross a function the module imports (the contract's
  `sites`) or a resource one of its systems reads, with its shape's hash in this
  contract (`decls::payload_claims`). An engine whose shape of one differs refuses the
  mod at load, naming the payload, instead of misreading its bytes; a payload the mod
  never touches is not claimed. Against an engine before v16 the field is left out.
- **The package** is the mod folder the engine loads with `--dev-mod`: the component,
  `contract.toml` (written from the component's imports and the signature list), and the
  creator's own `mod.toml`, `data/` and `assets/`. Writes are atomic (a temporary file
  renamed into place, the summary before the component), so the engine's code watch never
  reads half a build.
