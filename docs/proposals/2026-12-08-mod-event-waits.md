# Waiting for another mod's event on Manifold (stage 36)

**Status: built (2026-12-08), on `exp/agnostic-reach`.** The owner asked on 2026-12-08
for every language loose end and host gap to be closed before playtesting. One was a
wait for another mod's event: `wait hinge.opened` of a need from a dependency, or
`wait d.Hinge.opened` of that mod's component on an entity value. The core built it on
its generic path in its stage 35. Manifold refused it as not built (P0820), by the
owner's decision of 2026-12-04, which closed O4 for 1.0 with that refusal. This stage
builds it on Manifold and moves the pins to the core that carries it.

## The design, end to end

The engine already carries a dependency's event to a dependent's paused call. Nothing
on the engine changes; the compiler names the wait the way the engine wakes it.

1. **The checker.** A backend now says how it builds a wait for another mod's event
   (`patina_sema::limits::ModEventWaits`, a core change of this stage):
   - `NotBuilt`, the default: P0820.
   - `Sent`: the generic backend carries the event itself and names the wait by the
     event's name across mods (`belts::Belt.carried`).
   - `Raised`: the host wakes a dependent's paused call on the raise itself, so the wait
     names the raise as the raising mod keys it (`patina_sema::raise_name_in`:
     `<namespace>:<unit in snake case>.<event>`).

   Manifold's backend says `Raised` (`Backend::new`). A wait on a dependency's
   `Hinge.opened`, keyed in namespace `base`, is the event `base:hinge.opened`: the key
   the dependency's `emit` raises it under, and the key a dependent's handler
   `on hinge.opened` hears [K2b].
2. **The pause.** The core lowers the wait as it lowers a wait for the mod's own event:
   `patina.task.on_event(entity, FNV-1a 64 of the name)`, with `gone_on(entity)` for an
   entity value. The glue's event runtime (`event_waits.rs`) is unchanged. It writes
   the pairs into `tasks.pause-on`, and the engine keeps them in the task's record
   (`TaskRecord.events`).
3. **The wake.** The dependency's `emit` of a `pub event` is a `messages.raise` with
   `public: true`. When its run commits, the engine's `wake_tasks`
   (`manifold-server-state/src/script_host/mod.rs`) hands the raise to the tasks
   waiting on that `(entity, key)`. Its hearers follow the handlers' rule: the raising
   mod, and for a `pub` event each mod that lists the raiser as a dependency. The task
   is due at the next tick's recheck point, woken `Event { key, payload }`, the payload
   the `HostEventRecord` a handler gets.
4. **The value.** The resume reads the record (`read_woke_events`) and keeps the
   raise's lasting id and its `args`. `take_event(key, id)` hands them to the site,
   where an entity value's wait also checks the id. The site's decoder
   (`patina.event.take.base:hinge.opened`) reads the values as the dependency's
   handlers do. `Glue::event_decoders` finds the event in the dependency's interface:
   the unit whose namespace and snake-case name match the key.

**Deterministic in the authoritative tick.** The wake is the engine's own task system:
it runs in the tick, in the order raises commit. Its hearers are an ordered set and it
reads no clock. The waiting call is a task like any other: its frames, its site and its
wake are what a wait for the mod's own event writes.

**Journaled and rebuilt on restore.** `pause-on` is journaled with the run that makes it.
The waited pairs live in the task's record, saved with the entity that owns it, and the
engine's index of waited pairs (`event_waits`) is rebuilt from the loaded records on
demand. A wait for a dependency's event is saved, restored and reloaded exactly as a wait
for the mod's own is.

**What is heard.** As for the mod's own events, by `pause-on`'s contract: the call wakes
at the next tick's recheck point after the raise, and an event delivered before its pause
is not seen. Only a `pub` event of a mod this mod lists as a dependency is waited for. A
private event isn't on the dependency's interface, so it can't be named.

## Calls made

1. **No engine change.** The engine's `pause-on` wakes a dependent's task on a public
   raise (crossmod-1 E1, `another_mods_event_wakes_a_task_only_when_public_and_depended_on`).
   Its WIT already says so. A contract addition, a SURFACE row and a protocol bump would
   add nothing. The waking is the host's, so the wait names the host's key, not the
   generic backend's cross-mod name (which would need a second send on every raise).
2. **The naming is the core's, chosen by the backend's limits.** It is not a Manifold
   rewrite of the core's typed bodies. The core's flag (`mod_event_waits: bool`) became
   `ModEventWaits`. The same fact, "who carries the event", then settles both whether
   the wait is built and the name it listens for. The generic backend says `Sent`, so
   its names and bytes don't move.
3. **The decoder finds the event in the dependency's interface by its key.** The key
   names the namespace, not the mod, so a dependency keyed in `base` is found through
   the prelude's namespaces (`HostPrelude::key_ns`).
4. **The conformance mistake moves.** `conformance/T6/mistakes/t6.pta` waited for base's
   `Hinge.opened` and expected P0820. That wait is now `conformance/T6/dependency_waits.pta`,
   checked and compiled. The mistake is now a placed thing's event, which stays P0820.
5. **P0820 keeps its other cases**: a placed thing's event, a host event other than
   `PathFollower.arrived`, and a block's code. The owner's O4 decision of 2026-12-04
   stands for those.

## Tests

- `crates/db-tests/tests/mod_event_waits.rs`:
  - The need, the race, `at_most:` and the entity value each pause on the raise's key in
    the dependency's namespace, with its decoder (`doors` and `base`).
  - A private event isn't named.
  - The run, on the scripted host as the engine's task system drives it:
    - a use starts the call;
    - its first resume pauses on `(its entity, base:hinge.opened)`;
    - a resume of another event pauses again;
    - the raise hands the value, and the call ends.
- `e2e/manifold/tests/mod_event_waits.rs`: two mods in a headless server. A
  dependency's hinge swings every second. The dependent waits for it as a need, in a
  race, and on a player's body as an entity value. Each task pauses on one event and is
  not checked every tick. Each ends with the swing that opened it, and no problem is
  said.
- `conformance/T6/dependency_waits.pta`, and the moved mistake.
- The core's `a_wait_for_another_mods_event_is_named_by_what_carries_it` (toy): `Sent`
  names `belts::Belt.carried`, and `Raised` names `belts:belt.carried`.

## Pins

- Core `b7f5e294` (`exp/agnostic-core`: stage 35's merge `2e2848c6` and this stage's
  `ModEventWaits`), in the workspace, `e2e/manifold` and `bench/rust-guest`. The pin's
  breaks: `waits::mark_waits` (was `items::mark_waits`, now given the checked calls) in
  `sema_review_items.rs`, and two doc links.
- The engine (`exp/agnostic-interop`) pins this core and this repository's commit
  together, so a build has one copy of each core crate.

## Verification

- `cargo test --locked -p patina-manifold -p patina-manifold-db-tests` once: 1803
  passed, 0 failed. `patina-corpus`'s tests (the ladder holds, the decisions' proofs):
  all pass. The ladder (`docs/ladder.md`) gains `conformance/T6/dependency_waits.pta`
  on rungs 1, 2 and 4 (181, 180, 180), mistakes 64 of 64. The proofs: 547 entries, 501
  proved, 39 not built, 7 no code, 0 untested.
- clippy `-D warnings` (`--all-targets`) on patina-manifold and the db-tests;
  `cargo fmt --all`; `git diff --check`.
- **The oracle** (`target/oracle/s36.json`, this stage's compiler on engine `615ddea48a`,
  against stage 32's `s32.json`): 2 of 262 cases differ, both inputs this stage changed.
  `conformance/T6` builds one more script (`dependency_waits.pta`, its component one
  more in the module: 40061 to 43218 bytes; its diagnostics unchanged).
  `conformance/T6/mistakes/t6.pta` is the new mistake, with its P0820. Every other case
  is identical, so the core's stages 32 to 36 move no Manifold program's output.
  (`dependency_waits.pta` first declared a `Runner`, as `waits.pta` does; the folder
  built as one mod said P0404, so it is `HingeWatcher`.)
- **e2e** (`e2e/manifold`, engine `exp/agnostic-interop` at this stage's pins, a fresh
  `MANIFOLD_HOME`, muted): `horde_port` 10 of 10; `mod_event_waits` (the new test: a
  dependency's `opened` heard by `listen`, by `race`, and by a task started on use) 1 of
  1; `needs_across_mods` and `lang_core_3_events` 1 of 1 each. Its lock moves the core to
  `b7f5e294` and takes the engine's git copy of this repository at `773dc69`.
