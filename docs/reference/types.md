# Types

The language itself (numbers, quantities, strings, optionals, lists, maps, ranges,
structs, enums, traits, `Task` and conversions) is in the core reference's
[Types](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/types.md)
page. This page covers what Manifold adds: its types, the clocks, the text catalogue,
lists and maps of entities and stacks, things, entities, players and teams, places,
assets and unique values.

Manifold's types, beside the core's:

| Type | Values | Written |
|---|---|---|
| `Moment` | a point in real-world time | `now()` |
| `TimeOfDay` | a time of the world's day | `20:00` |
| `Entity`, `Player`, `Team` | things in the world, by their lasting id | |
| amounts | conserved amounts a mod declares ([Items](items.md)) | `pub amount Coins` |
| the host's types | `Vec3`, `BlockPos`, `Item`, `Sound`, `Marker`… | |

The host's types, functions and events (everything a script can ask of Manifold) are
listed with their documentation in the host's prelude,
[`crates/patina-manifold/prelude/manifold.pta`](../../crates/patina-manifold/prelude/manifold.pta).

A mod's own type may take the name of one of the host's: in the mod's code the name is
the mod's, so a name the engine gains later never breaks it. `engine.` before the name
reaches the engine's: under the mod's `struct Loot`, `engine.Loot.roll(table)` rolls a
loot table, and `engine.Style.hint` is a case of the engine's `Style`. An enum whose
cases carry values takes a name the same way: under the mod's `enum Step`, a motion's
`step` gives an `engine.Step`. So do a struct and a trait: under the mod's `struct Body`
and `trait Motion`, `engine.Body` and `engine.Motion` name the engine's wherever a type
is written, `engine.Body(…)` builds one, and `struct Fall: engine.Motion` offers the
engine's trait. The engine's struct and the mod's are two types, even with the same
fields. Only the language's own words (`int`, `Entity`, `Player`…) can't be taken
(P0404).

## Quantities

Quantities, their arithmetic and the maths functions are the core's
([Quantities](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/types.md#quantities)). Each maths function is the engine's deterministic
version, the same bits on every machine, so predicted code may use them ([Predicted
handlers](events.md#predicted-handlers)), and text shows a spin once it is a plain
number (`{round(s / 1deg/s)}`).

```patina
component Compass {
    var heading = 0deg
    var reach = 0m

    on use(by: Player) {
        let dx = 3m
        let dz = 4m
        heading = atan2(dz, dx)               // an angle
        reach = sqrt(dx * dx + dz * dz)       // a distance: 5m
    }
}
```

## Time

There are three clocks:

- **real-world time**, `now()`, a `Moment`. It keeps going while the server is off, is
  fixed for a tick and recorded for replays. A `Moment` plus a `time` is a `Moment`, and
  a `Moment` minus a `Moment` is a `time`. Time units stop at `d`: there are no months
  or years.
- **play time**, which `wait` and timers count. It stops while the server is off or the
  game is paused.
- **the time of day**, `world.clock.now`, a `TimeOfDay` (`20:00`), with `on dawn` and
  `on dusk`. A world with no day reads `12:00`.

```patina
component Shop {
    var opened_at: Moment? = none

    on use(by: Player) {
        if world.clock.now > 20:00 {
            by.tell("The shop is closed for the night.")
            return
        }
        opened_at = now()
    }
}
```

## Text and strings

`text` is for players, and each player reads it in their own language. `string` is
internal: keys, ids, names in data. A literal is `text` or `string` by where it goes.

- **A text literal is a message of the mod's catalog.** The build writes the catalog,
  `locales/en/patina-text.ftl`, one message for each text the scripts write, keyed by its
  words: the same words are one message, and words that change are a new one. A
  translation is a file of the same keys in `locales/<language>/`; where it has none, a
  player reads the mod's own words.
- **Words in data are in the catalog too:** the `text` fields of the mod's data files (a
  quest's title), the defaults of its data structs' `text` fields, and the text its
  archetypes give its components' settings and vars. A chapter the mod writes for
  another mod's kind of data is the mod's own, so its words are in the mod's catalog. A
  key starts with the mod's id. Until the engine translates words in data, players read
  a data file's text and a text setting as written.
- **Each `{…}` is put in for each reader**, on their machine:
  - an `int` or a `float`, in the reader's way of writing numbers;
  - a `time`, as a span (`1:30`);
  - a `Moment`, as a date and time in the reader's form;
  - a `string`, as written;
  - `text`, itself translated;
  - an enum case, by its name, which is a message of the catalog too.

  - a distance, a speed, an acceleration or a rate, as its number in the reader's form
    and its unit as the language writes it (`12.5 m`, `4 m/s`, `9.8 m/s²`, `2/s`), never
    converted to the reader's units: to show another unit, divide by it and write its
    words (`"{far / 1cm} cm"`).

  Others are words the same for every reader: an `angle` (whole degrees, `90°`) and a
  `TimeOfDay` (`20:00`, 24-hour). A `bool` is never shown in text (P0328): choose the
  words with it. In the catalog a value is a variable named for what it shows:
  `{petals}` is `$petals`, `{p.name}` is `$p_name`, `{winner}` (a case) is
  `$winner_name`.
- **Text never goes into a `string`** (P0328): a string's words are the same for every
  reader. A `string` in text is shown as written.
- **Words written for the log**, `print("…")`, are a string, and never in the catalog.
  Text printed (`print(title)`) shows in the log as its key and its arguments
  (`game.text.t1a2b3c4d {n: 3}`), the same for every reader.

An enum's `.name` is its case as players read it (`in_out` is "In out"), a message of
the catalog, so it is translated too.

A `string`'s functions are the core's ([Strings and text](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/types.md#strings-and-text)).

## Lists

Lists are the core's ([Lists](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/types.md#lists)). A kept list may hold entities and players:
an entity in a kept list that is gone drops out when a run reads the list, and a
`sync var` list is sent whole when it changes.

A list of item stacks, `[ItemStack]`, is what `Loot.roll(@table)` gives. It is unique as a
whole (see [unique values](#amounts-and-unique-values)): kept in a local, given to a
function that takes it or returned, never copied and never left to vanish, and not held
across a `wait`. `xs[i]`, `first`, `last`, `max_by`, `min_by` and a closure's item give a
look at a stack, to read; `remove(at: i)`, in a `var` list, takes one out to hand on. A
`for` over the list spends it: each turn hands its stack on, and the loop can't `break`,
`return` or `wait` while stacks are still to come (P0726). `filter` and `sort_by` would
copy the stacks (P0906), and `xs[i] = v` would lose the stack there (P0706). It isn't
kept in a component's `var`.

```ron mod=kept-roll file=data/loot_tables/chest_loot.ron
LootTable(
    id: "game:chest_loot",
    pools: [Pool(rolls: Const(2), entries: [Item(item: "base:diamond")])],
)
```

```patina mod=kept-roll uses=item.give
component Chest {
    on use(player: Player) {
        var drops = Loot.roll(@game:chest_loot)
        if let first = drops.remove(at: 0) {
            first.burn("the chest keeps one")
        }
        for stack in drops {
            player.receive(stack)
        }
    }
}
```

```patina
component Queue {
    var waiting: [Player] = []
    var served = 0

    on use(by: Player) {
        if !waiting.contains(by) {
            waiting.add(by)
        }
        let next = waiting.remove(at: 0) ?? return
        next.tell("Your turn.")
        served += 1
    }
}
```

## Maps

Maps are the core's ([Maps](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/types.md#maps)). Manifold's map keys add players, entities and
teams to the core's ints, strings and enum cases: a player key is kept while the player
is offline, and an entity key whose entity is gone drops out when the map is read from
its var. A `sync var` map sends players only the entries that changed.

A run whose maps, lists or text grow past the memory a run may have fails at the line
it was on, and its words say so: in a mod with a map, that its maps hold too much to
read and write in one run.

```patina
component Tally {
    var hits: [Player: int] = [:]

    on use(by: Player) {
        hits[by, or: 0] += 1
        for who, count in hits {
            if count >= 3 {
                who.tell("You have used this {count} times.")
            }
        }
    }
}
```

## Structs, enums and traits

Structs, enums and traits are the core's
([Structs, enums and traits](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/types.md#structs-enums-and-traits)), declared in
[Items](items.md). What Manifold adds:

- A component var may hold an enum whose cases carry values (`sync var phase =
  Phase.idle`): saved and synced as its case and that case's values, which are what a
  saved struct's field may be or a block's place (P0407). It starts at the case written
  out, with its values when it carries some (`var phase: Phase = .running(3)`, each
  value written out and one left out at its default), or at its first case when none is
  written and that case carries nothing (P0434). A screen binds its case's name,
  `….phase.case`, and its values by their names, `….phase.left`.
- A value whose type is a trait is a **thing**: one component of one entity, or one
  block, that offers the trait. Only what the trait promises can be called on it, plus
  `.entity`, `.position` and `.block` (the block it is, or `none`; a block is asked its
  type by name, `thing.block?.Conveyor`, and `.position`). A thing may be a struct's field and a map's value; a struct
  kept in a var holds one as optional (`t: Hot?`), which reads `none` once its entity is
  gone, and a map entry whose thing is gone drops out. A struct's field of a trait that a
  struct offers holds any struct offering it instead (a data record's), and so does a
  field of a `pub` trait that a `pub data` kind's records hold, which a mod that depends
  on this one offers with a struct of its own though no struct of this mod does. Any
  other trait a kind of data holds is P0632: no data file can write a thing.
- A data record's trait value is found once a revision: a kind the mod keeps holds its
  trait values decoded, so a call through one costs neither a name compare nor a
  decode. A trait no struct offers is a thing as a parameter's type. Another mod can't
  call a function that takes a trait value structs offer.
- A trait value that structs offer is its struct's name in a `string` (`"{shape}"` is
  `"Square"`), and `shape.names` is its struct's names, today's first, then the ones it
  had before (a struct's `was`, [Saved state](components-and-data.md#saved-state-across-versions)).

```patina
enum Phase { waiting, playing, done }

struct Score {
    points: int
    best: int = 0
}

component Match {
    sync var phase = Phase.waiting
    var last: Score? = none

    on use(by: Player) {
        if phase == .waiting {
            phase = .playing
        }
        let before = last ?? Score(points: 0)
        let now = Score(points: before.points + 1, best: before.best)
        last = now
        by.tell("Phase {phase}: {now.points} points.")
    }
}
```

## Entities, players and teams

The built-in kinds of thing are `Entity`, `Player` and `Team`. Everything else about a
thing is said by its components: `Entity with Health` is an entity that carries
`Health`. A type alias names a combination (`type Critter = Entity with Health`).
A `pub` trait may stand in a `with` too (`if let e: Entity with Freezable = it`, `on
use(by: Entity with Freezable)`): `e.Freezable` is then the thing on the entity that
offers it, any mod's, found as `e.Freezable?` is, and the code runs only where there
is one (an `if let`'s `else` block runs where there isn't; a handler does nothing). A
function's parameter can't name a trait in its `with` (P0210). The engine's parts of
an entity (`Brain`) stand in a `with` as components do; a build with one waits for the
engine to say whether an entity has it, and says so.

- A `Player` where an `Entity` is wanted is the player's body.
- `thing.Health` is the `Health` component on another entity. The thing's type must say
  it carries one: a handler's parameter filters by it (`on use(by: Player with Health)`
  runs only for players who carry one), and `if let x: Player with Health = thing`
  narrows a `Player` (`if let x: Entity with Health = thing` an `Entity`: the type
  written is the value's own, P0331). Without a `with`, it might be missing:
  `thing.Health?` is the component or `none`, and so are `thing.Health?.heal(1.0)` and
  `if let h = thing.Health { … }`. A call on another entity's component calls its `pub
  fn`s, and its vars and settings are read (`thing.Health.current`).
- A var keeps a component on a thing as `var hill: Zone? = none` (the mod's component or
  a dependency's): it is kept as an `Entity?` is, by the entity's lasting id, and is
  `none` once the entity is gone.
- `player.name` is the name the player shows (over their body, in the player list, in
  chat), a `string?`: their account's unless a mod renamed them, `none` once they have
  left. Server code reads it. `player.rename(to: name)` shows them by another name until
  they leave, and gives back the name as cleaned.
- `player.teleport(to: spot)` moves the player's body so its feet stand at `spot` and
  gives back where they stand (a body that doesn't fit stands nearby); `yaw: 180deg`
  and `pitch: 0deg` turn them (yaw 0deg looks north, positive turns left), and without
  them they keep looking the way they were. It fails with `TeleportError` (`.away`,
  `.no_body`, `.unloaded`, `.no_room`), the mod lists `entity.teleport` in its
  `mod.toml`, and the move is not undone if the run fails after it.
  `player.walk_speed`, `sprint_speed` and `sneak_speed` are the speeds their body moves
  at now, `none` when they have no body.
- A player's body has movement settings, the lever beside motions [P4]:
  `entity.movement.gravity` is the gravity it falls under as a multiple of its world's
  (`1` the world's own, `0` floats), `none` for a body no player controls. Server code
  sets it from 0 to 4 (`entity.movement.gravity = 0.25`; in predicted code, in
  `server { }`): it takes effect when the run succeeds, from the player's next press on
  both machines (the player's machine predicts with it, so nothing jumps), and a motion
  running then steps with it (`input.gravity`). It lasts until set again or the player
  leaves, and isn't saved. A value outside 0 to 4, or a body no player controls, fails
  the run; the mod lists `entity.movement` in its `mod.toml`.
- In client code, `me.would_use` is a `Use?`, the struct `Use { prompt: string, action:
  Action, needs_hold: bool, hold: float? }` of what the crosshair would use now;
  `me.device` is a `Device` (`.keyboard_and_mouse`, `.gamepad`, `.touch`) and
  `me.gamepad` a `Gamepad?` (`.xbox`, `.playstation`, `.switch_pro`, `.joycon_pair`,
  `.joycon`, `.gamecube`, `.steam_controller`, `.steam_deck`, `.other`), none while no
  pad is connected. Server code reads none of them.
- A reference to an entity is its lasting id: a reference kept in a `var` becomes `none`
  when the thing goes, and a player kept in a var or a map is kept by id while offline.
- `==` compares entities by their lasting ids, and assets by their keys.
- A team is a group of players with components of its own; a component named where a
  kind of team is wanted is its key (`Party` is `game:party`, declared in the mod's
  `data/team_kinds/`). `player.team(Party)` is the player's team of that kind, if any,
  and `player.teams(Party)` every team of the kind they are on, in the order they
  joined. Only a team kind's own component changes a team's members (P0871):
  `team.join(player)` fails with `TeamError` (`.gone`, `.already_member`,
  `.one_per_player`, `.too_many_teams`); `team.leave(player)` and `team.disband()` do
  nothing to a team that is gone. Each change is drafted: the run reads it back at once,
  and a failed run undoes it.
- `player.tell(message)`, `team.tell(message)` and `world.tell(message)` show a message
  to the player, to the team's members or to everyone in the world. `as:` is its
  `Style` (`.chat`, the default, `.title`, `.subtitle` or `.hint`) and `for:` how long a
  title, subtitle or hint stays up (`for: 3s`). Messages are sent when the run succeeds;
  a failed run sends none. The base library's `Zone.tell` tells the players in a zone
  the same way, and `Zone.players()` lists them.

```patina
component Counter {
    var count = 0

    pub fn bump() -> int {
        count += 1
        return count
    }
}

component Clicker {
    on use(by: Player) {
        if let c: Player with Counter = by {
            let n = c.Counter.bump()
            by.tell("Count: {n}")
        }
    }
}

component Button {
    on use(by: Player with Counter) {
        by.Counter.bump()
    }
}
```

### Places

`Vec3` is a place or a direction, in metres: `v.x`, `v.y` and `v.z` are distances, and
`v.length` and `v.normal` its length and direction. `v.dot(w)` is a plain number, the sum
of their coordinates' products, and `v.without(along: w)` is `v` less its part along `w` (a
swing round a rope's anchor that doesn't stretch it; all of `v` when `w` is zero). Places
add and take away, and scale by a number or a quantity. `.up`, `.down`, `.north`, `.south`, `.east` and `.west` are
places a metre that way from the origin. Any code makes one from three distances,
`Vec3(x: far * cos(turn), y: 0m, z: far * sin(turn))`, each axis labelled as a struct's
fields are, as a place setting's default is written. `BlockPos` is a block's cell, with `above`,
`below`, `north` and the rest, and `+ offset`; any code makes one from its numbers,
`BlockPos(x: 4, y: 64, z: -2)`, each labelled as a struct's fields are.

`Area` is an area of the world: a shape and its parts. So far it is a box,
`Area.box(a, to: b)` (or `.box(a, to: b)` where an `Area` is wanted), holding the cells
from the smaller to the larger of each coordinate, both ends in, whichever corner comes
first. Other shapes will come as cases of their own, so a `match` over an area has
`else` (P0715). An area is made, handed to functions and matched, and a var keeps one
that may be missing (`var zone: Area? = none`), as it keeps a `BlockPos?`. An event
carries an area or a `BlockPos`, and another mod's function takes and gives them. Two areas
are `==` when they hold the same cells, so a box written either corner first is the
same box; two `BlockPos` are `==` axis by axis. `area.contains(pos)` says whether it
holds a place, `area.cells` lists every cell it holds (from its smaller corner, along
`x`, then `z`, then up `y`; at most 32,768, as a fill takes, or the run fails), and
`area.bounds` is the smallest box that holds it, its smaller corner first.
`wait world.fill(area, with: @kind)` fills one
([Components and data](components-and-data.md)).

## Assets

An asset literal (`@base:door_creak`) is typed by the kind the place wants: a `Sound`,
an `Item`, an `Action`, a `Block`, a `Prefab`, a `Tag`, an `Effect`, a `Screen`. The
compiler checks that an asset of that kind with that key exists, in the mod's data or a
dependency's.

## Amounts and unique values

Some values can't be copied: an `ItemStack`, a conserved amount (`pub amount Coins`),
a struct marked `unique` or holding one, and a list of stacks. A unique value is handed over (stored,
given, mailed, destroyed) exactly once, and code that would copy it, drop it or use it
after handing it over is an error. See [Components and data](components-and-data.md#things-that-cant-be-copied).

## Conversions

The core's conversions hold ([Conversions](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/types.md#conversions)), and a `Player` is an
`Entity` wherever an entity is wanted: the body.
