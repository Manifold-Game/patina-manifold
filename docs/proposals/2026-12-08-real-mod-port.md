# A real mod ported to Patina: the horde spawner

Item 5 of the verification plan, its headless half: take one mod Manifold already
runs, write it again in Patina as a modder would, and show the two behave alike
without opening a game window. Done 2026-12-08 on `exp/agnostic-port` (core pinned at
`0c0a8663`, engine `exp/agnostic-interop`, base `base-combined-r2`).

## The mod chosen

**`test-horde-spawner`** (`engine/tools/test-mods/horde-spawner`): natural spawning of
test-horde-stress's walkers around every player. It is a data pack the engine's load
rehearsal really plays (`tools/dev-playtest/accept_server_load.py`, its `natural`
round): one `PlayerAnchored` spawner (`max_alive` 30 per player, an evaluation every
second, 8 attempts and at most 8 started an evaluation, a leash of 48), its spawn
category (30 per player, 60 per region), its rule (the walker, 10 to 28 blocks from the
player, 30 per region) and a patch that gives canary-station's crew a 110-degree view
cone, since natural spawning places only where no player looks.

Why this one. The survey found no other real gameplay that exists as code outside
Patina:

- every base pack with logic (`base-vitals`, `base-logic`, `base-items`, `base-quests`,
  `base-teams`, `base-player`) is already Patina; the rest are tuning data for engine
  mechanisms (damage types, hazards, impact rules);
- the engine's Rust test mods are probes of one engine seam each (`call-provider`,
  `task-probe`, `predicted-probe`, `gameplay-probe`, `mana-litmus`, `regen-demo`…),
  fixtures by their own description;
- canary-station, the engine's own game, registers blocks and an action in Rust; its
  puzzle is unwired archetypes over the engine's IO components.

The horde spawner is the brief's "spawner-style pack": several things working together
(a timer, per-player state, deaths, players joining and leaving), state kept with the
player, content of two other mods (it spawns test-horde-stress's walker and patches
canary-station's crew), and a unique value (each walker belongs to exactly one
player's ring). It is also an honest test of the question a modder asks: can I write
this myself instead of waiting for the engine's data to cover it?

**Runner-up: `call-provider`'s purse** (`engine/tools/test-mods/call-provider`): a
base-pack-style component with conserved coins, failing calls, an event, a waiting call
and a trait offered to other mods, driven by a Rust caller that would have driven the
port unchanged. It lost because it is a fixture (half its functions trap, burn fuel or
re-enter on purpose), and the design corpus already has a coin purse.

## The port

`tests/mods/patina-horde`:

- `scripts/horde_ring.pta`: `HordeRing`, on each player's body. Once a second it
  spawns up to 8 walkers, never past 30 alive, each on standing ground at a random
  place 10 to 28 blocks out and at least 10 from every player, and keeps them in a list.
- `scripts/horde_walker.pta`: `HordeWalker`, given to each walker at its spawn
  (`with: HordeWalker(ring: entity)`), naming its ring; its death (`on vitals.died`)
  frees its place (`ring?.HordeRing?.lose(entity)`), and once a second a walker with
  no player within 96 blocks despawns (the engine's ambient despawn of what nobody
  watches; see F9).
- `data/archetypes/crew.update.ron`: the original's patch, adding the ring's parts.

### Line count

| | Original | Port |
|---|---|---|
| `mod.toml` | 26 (13 not comments) | 36 (16) |
| data | 35 in 4 files (26) | 15 in 1 file (10) |
| scripts | none | 122 in 2 files (78) |
| total | 61 (39) | 173 (104) |

The original is data for 4,000 lines of engine spawner (`manifold-server-state`'s
`coord/spawner`, `manifold-ai`'s `coord/spawn`); the port is the whole behaviour a game
needs from it, in 78 lines of code.

## What read well

- **A per-player component is the right shape.** The engine's spawner works out "a ring
  around every player" as a special case of a spawner entity (§11.4.1, per-anchor
  rooms); the port is one component on each body, so "a farm near A never blocks B" is
  just how it is built, and the ring's state goes with the player.
- **Kept lists of entities.** `var walkers: [Entity]` with `walkers.count` as "alive",
  and gone walkers dropping out of the list on their own, is the census the engine keeps
  in a relation index. After a restart the list's walkers are gone and the ring refills
  with no cleanup code.
- **Spawning with a component.** `world.spawn(walker, at:, with: HordeWalker(ring:
  entity))` puts the attribution on another mod's prefab from its first tick: the
  engine's `SpawnOrigin.attributed`, in one line.
- **Engine events and calls across entities.** `on vitals.died` and
  `ring?.HordeRing?.lose(entity)` read as what they do.
- **Quantities.** `random(in: inner..outer)` gives a distance and `random(in:
  0deg..360deg)` an angle; `cos(turn) * far` is a distance, and `x * .east` a place.
  No unit bug was possible.
- **Settings for the data's numbers.** `max_alive`, `per_evaluation`, `inner` and
  `outer` are `let`s, so a game tunes them per archetype as it tuned the data.

## Friction

Each item: the line of the original it concerns, what blocked the port, and the error
a modder meets.

| | Original | What blocked it | Error |
|---|---|---|---|
| F1 | `crew.update.ron`: `"manifold-ai:view-cone": (degrees: 110.0)`, and the engine placing only cells hidden from every viewer | Server code can't read where a player looks: no yaw, pitch, forward or view cone on a `Player` (`entity.aim` is only a predicted handler's, for its own presser). The port spawns in plain view | `P0205` a Player has no field `yaw` / `look` / `forward`; `P0842` for `p.aim` |
| F2 | (the ring's place: `feet + far × (cos, 0, sin)`) | A `Vec3` can't be built in code: `Vec3(x:, y:, z:)` is only a setting's literal. Worked round with `feet + (cos(turn) * far) * .east + (sin(turn) * far) * .north`, and a flat distance as `(d - d.y * .up).length` | `P0208` there is no function `Vec3` |
| F3 | the engine's `doNaturalSpawning` game rule, which stops every player ring | No game rule can be read from a script | `P0206` a World has no function `rule` |
| F4 | `SpawnRule(… density: (per_region: 30, category_per_region: 60))`, `SpawnCategory(per_region: 60)` | Region caps need the engine's interest regions and its census across spawners and mods; a script can count its own walkers near a place (`world.all(HordeWalker, within:, of:)`) but not the region's creatures of a category | none (not attempted) |
| F5 | the spawn query's standable cells for the walker's locomotion profile (`find_spawn_cells`, `profile_of`) | No "can this creature stand here" question: the port looks for two empty cells over a solid one, blind to the walker's body size, hazards and nav class | `P0206` a World has no function `standable` |
| F6 | `Spawner(… leash: Some(48))`: the engine gives each spawned creature a `Home` 48 blocks wide that its brain's `Wander(around: Home)` keeps to | No way to give a creature its home or leash from a script | `P0310` only a local or a member can be assigned to (`entity.Brain.home = …`) |
| F7 | the spawn's random yaw (`YAW_SITE`) | `world.spawn` takes no facing | none |
| F8 | `attempts_per_eval: 8`: a bounded retry loop | `while started < room && tries < 8` warns that the loop never waits; rewritten as `for _ in 1..8 { if started == room { break } … }` | `P0890` (warning) |
| F9 | the spawn category's despawn bands (`manifold-ai` `coord/spawn/despawn.rs`): an ambient creature no client subscribes to is despawned at once | A script can't ask whether any client draws a place. The port's walker despawns when no player is within 96 blocks, a stand-in for the engine's interest regions | none |

Mod reach (stage 26, `2026-12-08-mod-reach.md`) closed F1 and F7: the ring now skips a
place any player's look takes in (`p.look`, the crew's 110 degrees from an eye 1.6 m up)
and spawns each walker facing its player (`world.spawn(…, facing:)`). F3 is the first of
that stage's planned bindings; F5, F6 and F9 are class A, new engine reach.

Mod reach batch 1 (stage 27) closed F3, F5, F6 and F9 and most of F4: the ring finds
standing room with `world.nearest_standable(drawn, for: walker)`, asks the engine who sees
a place (`world.seen_by`, the crew's view cone and a voxel ray) in place of its own cone
test, spawns into its spawn category (`category: @patina-horde:horde`) and homes each
walker where it appeared with the original's 48-block leash (`set_home`); the walker goes
once `world.watchers` says no client draws it. A script reads game rules
(`world.rule_on`, …) too. What is left of F4: a spawn past a category's cap fails the run,
and a script can't ask a category's room first, so the port's category sets caps over its
own `max_alive`.

F9 was found by the tests, not by reading: the first run of the leave scenario had the
original's walkers gone and the port's still standing. The port then learned the rule.

F1, F3, F5, F6 and F9 are engine reach (the prelude binds no such read); F2 is a language
gap the reference half-documents (a place is a setting's literal); F4 and F7 are what a
spawner mechanism is for. Every error above is the compiler correctly refusing a name
the prelude doesn't bind, and the one warning (F8) is the decided rule for loops that
never wait. None needs a compiler feature to make this port fit, and none was added.

### A language bug the port exposed

Adding the port to `tests/mods` gives the fuzz crate new seeds, and with them
`the_formatter_never_crashes` (`cargo test -p patina-manifold-fuzz --test never_crash`)
fails at core 0c0a8663. Without the port it passes, at the same seed. The bug is in
the formatter, not the port: an asset literal followed by a field across a space is
written back without the space, which reads as one longer literal. The formatter's
own meaning check catches it and refuses, so no file is changed, but valid code can't
be formatted. The smallest form:

```
component A {
    fn y() -> Asset {
        return @test:horde_walker .name
    }
}
```

`patina fmt` reports `3:16: not formatted: the formatter would have changed what the
code means (... Enter(FieldExpr) became Enter(Literal))` and exits 2. The fuzzer's
minimised case is `t a{fn y()->d{e{@e:b .t}}on r{}}`. The fix belongs in core (keep
the space, or parenthesise, after an asset literal when a `.field` follows).

## The scenarios proven

`e2e/manifold/tests/horde_port.rs` runs each scenario twice, **driving the original
and the port in the same harness**: the engine's mod test server (headless,
`manifold-mod-test`), canary-station's crew on its own floor with test-horde-stress's
walkers, and either the original pack or the port. It reads only what both show the
world: each walker, where it stood the tick it appeared, whose ring it is in (the
original's `SpawnOrigin.attributed`, the port's `HordeWalker.ring`) and whether it is a
corpse.

| Scenario | Original | Port |
|---|---|---|
| Nothing spawns before a player; one player's ring grows by at most 8 an evaluation to exactly 30 and stays; every walker appeared 10 to 28 blocks out and is that player's | passes: 8, 16, 24, 30, 30… | passes: 8, 16, 24, 30, 30… |
| No walker appears in the player's view | passes: 0 of 30 in view | passes since mod reach (`p.look`, stage 26); before, ignored (finding F1), failing with 7 to 12 of 30 in view |
| A walker the player kills frees its place, filled at the next evaluations (31 spawned, 30 alive); once the player leaves, nothing more spawns and the walkers, unwatched, go | passes | passes (after F9) |
| Two players 160 blocks apart get 30 each, and every walker is exactly one ring's, the one it appeared beside | passes | passes |
| After a save and a restart the walkers (a session's) are gone and the returning player's ring fills to 30 again, not more; the port's ring kept its count of spawns with the player | passes | passes |

Run: `cargo test --profile test-fast --test horde_port` in `e2e/manifold` (README):
9 passed, 1 ignored, in about 10 s of tests once built; since mod reach (stage 26) the
port's view scenario runs too. No game window opens.

## Calls made overnight

- **The mod.** The horde spawner over the purse (above). The brief asked for code that
  exists as Rust or data and is not a fixture; this is the only such gameplay left
  outside Patina.
- **Driving the original, not only the spec.** Both run in the e2e harness on the same
  session, because the engine runs the original as data. The e2e workspace needed the
  engine and Enki links (`engine/` to `engine-interop`, `enki/` to the local Enki
  checkout) and a lock refreshed against them; the refreshed `e2e/manifold/Cargo.lock`
  is not committed (it follows whichever engine is linked).
- **Observables, not internals.** The tests compare what a player could see of the
  world (counts, places, attribution, corpses), never the engine's spawner state or the
  port's vars, except the port's own spawn count across a restart, which has no
  original.
- **The view cone stays on the crew in the port.** The port can't use it (F1), but
  keeping the original's patch whole means the two sessions differ only in who spawns.
- **The port learned the unwatched despawn (F9)** rather than the test excusing it: a
  horde that outlives its player is a behaviour a game would notice. 96 blocks stands
  in for "a client draws its region", and is a setting a game can change.
- **The fuzz failure stays failing.** Core is pinned and out of this lane, and the
  port's text is valid, so neither changing the port to dodge the seed nor marking the
  test ignored is right: the branch carries the failing fuzz test and the reproducer
  above for core to fix.
- **Region caps left out** (F4): with the two players 160 blocks apart neither the
  original's region caps nor their absence in the port show, so the scenario tests the
  per-player rule both have.
