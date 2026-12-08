# Lexical structure

The language itself (files, comments, names, numbers, quantities, text, lines and
nesting) is in the core reference's [Lexical
structure](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/lexical.md)
page. This page covers what Manifold adds: where scripts live, the words its profile
adds, ticks, the time of day and assets.

## Files

A mod's scripts are `.pta` files under its `scripts/` folder, and all of them make one
namespace ([Mods and dependencies](mods.md)).

## Names

Names follow the core's rules ([Names](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/lexical.md#names)). Manifold's kinds are
Capitalized with the types:

| Capitalized (`KingOfTheHill`) | lowercase (`time_left`) |
|---|---|
| types, structs, enums, traits, amounts, components, blocks, items, brushes, data kinds | settings, vars, locals, parameters, functions, fields, enum cases, `needs` names, events |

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

Quantities are the core's ([Quantities](https://github.com/Manifold-Game/patina-lang/blob/HEAD/docs/reference/lexical.md#quantities)). Manifold adds the
tick, `t`, a `time`.

Ticks count only a block timer's interval (`on every 20t`); a rate over ticks (`2/t`)
and a tick anywhere else are refused (P0902), since how long a tick lasts is the
world's.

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
