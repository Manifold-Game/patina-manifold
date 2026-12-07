# Lexical structure

The language itself (files, comments, names, numbers, quantities, text, lines and
nesting) is in the core reference's [Lexical
structure](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/lexical.md)
page. This page covers what Manifold adds: where scripts live, the words its profile
adds, ticks, the time of day and assets.

## Files

A script is a UTF-8 text file ending in `.pta`, under a mod's `scripts/` folder. A
byte-order mark at the start of a file is ignored. All of a mod's scripts make one
namespace: a name declared in one file is used bare in every other
([Mods and dependencies](mods.md)).

## Names

A name is a letter or `_`, then letters, digits and `_`, in ASCII. Case is part of the
rule, and the compiler enforces it:

| Capitalized (`KingOfTheHill`) | lowercase (`time_left`) |
|---|---|
| types, structs, enums, traits, amounts, components, blocks, items, brushes, data kinds | settings, vars, locals, parameters, functions, fields, enum cases, `needs` names, events |

A name that code reads bare (a local, a setting, a var, a function, a `needs` name, an
event, a type) can't be one of the language's words below. A parameter, a field and an
enum case may be any word, because they are written as a label (`for: 2s`) or after a
`.` (`.in`). A parameter whose label is a word of the language gives its body a second
name to read ([Items](items.md#functions)).

### Words of the language

These words are never a name:

```text
break  component  continue  defer  else  emit  event  fail  fn  for  if  in  let
match  needs  on  pub  return  sync  try  var  wait  while
```

These are words only where the grammar expects them, and names elsewhere: `acts`,
`amount`, `block`, `brush`, `client`, `data`, `div`, `down_to`, `enum`, `extend`,
`fails`, `first`, `gizmo`, `predicted`, `server`, `start`, `step`, `struct`, `trait`,
`until`, `upgrade`, `was`, `where`, `with`, and an event's name after `on`.

The built-in types (`int`, `float`, `bool`, `string`, `text`, `time`, `angle`,
`distance`, `speed`, `rate`, `Moment`, `TimeOfDay`, `Entity`, `Player`, `Task`) can't be
taken as a type's name. `true`, `false` and `none` are values; `self`, `entity`,
`block`, `holder`, `world`, `data`, `me` and the editor's `edit`, `draw` and `handle`
are names the language and the host give ([Expressions](expressions.md#names)).

## Literals

### Quantities

A number glued to a unit is a **quantity**: its type is the unit's kind, and it is kept in
the kind's base unit.

| Kind | Units | Kept in |
|---|---|---|
| `time` | `ms`, `s`, `min`, `h`, `d`, `t` (ticks) | seconds |
| `angle` | `deg`, `rad`, `turn` | radians |
| `distance` | `m`, `cm` | metres |
| `speed` | a distance unit over a time unit: `18m/s`, `5m/min` | metres a second |
| `acceleration` | a speed over a time unit: `9.8m/s/s`, `60m/s/min` | metres a second, a second |
| `spin` | an angle unit over a time unit: `180deg/s`, `0.5turn/s` | radians a second |
| `rate` | a bare number over a time unit: `2/s`, `30/min`, `1/d` | times a second |

The unit is glued: `8min`, never `8 min`. `2 / s` divides by something named `s`, and
`2/min(a, b)` divides by a call. Ticks count only a block timer's interval
(`on every 20t`); a rate over ticks (`2/t`) and a tick anywhere else are refused (P0902). A bare `0` is a
quantity of any kind, so `time_left > 0` reads as you'd expect. There is no percent unit:
a fraction is a decimal (`0.05`), and `%` is the remainder.

```patina
component Turret {
    let reach = 20m
    let swing = 90deg
    let reload = 1.5s
    let fire_rate = 30/min
    let bolt_speed = 18m/s
    var heat = 0s

    on every 1 / fire_rate {
        heat += reload
        if heat > 0 {
            heat -= 1s
        }
    }
}
```

### Time of day

Two digits, `:`, two digits is a point on the clock face of the world's day, of type
`TimeOfDay`: `20:00`, `06:30` ([Types](types.md#time)).

### Assets

`@namespace:path` names an asset: a sound, an item kind, a block, an input action, a
screen, a prefab. The namespace is a mod's id (`base`, `game`); the path is names joined
by `/` or `.`. The compiler checks that the asset exists and is of the kind the place
wants ([Types](types.md#assets)).

```patina
component Bell {
    let chime = @base:door_creak

    on use(by: Player) {
        play_sound(chime)
    }
}
```
