# {{name}}

A Patina mod for Manifold, made by `patina new`. It is the click counter of
[Make your first Patina mod](https://docs.manifold.quest/next/scripting/getting-started.html):
a post that counts every time a player uses it. The count shows on your HUD, and every
tenth use says so in chat.

## The files

| File | What it is |
|---|---|
| `mod.toml` | The manifest: the mod's id (`{{id}}`, the namespace of its keys), its name, version and the SDK it is built for |
| `scripts/counter.pta` | The `Counter` component, the mod's code: it counts each use, and every tenth one says so |
| `data/archetypes/post.ron` | The post: an entity type (archetype) that carries `Counter` and can be used |
| `data/declarations/actions.ron` | The action that uses the post, on <kbd>E</kbd> |
| `data/declarations/hud_layers.ron` | The HUD layer that shows the count |
| `assets/ui/hud/counter.ui.ron` | What the HUD layer draws: each counter you can see, with its clicks |
| `.gitignore` | The files `patina build` writes, kept out of git |

## Build it

From the folder that holds this mod:

```sh
patina build {{dir}}
```

Inside the mod's folder, `patina build` with no folder named builds it too. A build checks
the scripts and writes the compiled component (`{{wasm}}`), its `contract.toml` and
`locales/en/patina-text.ftl`, the text the scripts show players. `patina check` checks
without writing anything, and `patina watch` builds again each time you save a file.

## Try it in game

From an engine checkout, start a world with this folder loaded as a dev mod:

```sh
python scripts/dev-session.py singleplayer --test --dev-mod <path to>/{{dir}}
```

When the output says `MANIFOLD_STARTUP=ready`, open the console with the backquote key
(`` ` ``) and spawn a post where you stand:

```text
/entity spawn {{id}}:post
```

Close the console and press <kbd>E</kbd>. The top left of the screen reads "Clicks 1", and
the number goes up with each press; the tenth press also says "Ten more!" in chat. The
post has no model, so nothing is drawn where it stands: press <kbd>E</kbd> within 3 metres
of the spot where you spawned it.

With `patina watch {{dir}}` running in a second terminal, change `clicks % 10` to
`clicks % 5` in the script and save: the game takes the new code before its next tick, and
the count carries on.

## Where to go next

- [Make your first Patina mod](https://docs.manifold.quest/next/scripting/getting-started.html):
  this mod, file by file, and what to do when something fails.
- [Make a locked door](https://docs.manifold.quest/next/scripting/make-a-locked-door.html):
  an item, a model and a door that opens only for the player carrying its key.
- [Show your mod's state on a screen](https://docs.manifold.quest/next/scripting/show-state-on-a-screen.html):
  a screen a player opens, whose buttons call back into your script.
- [Where to go next](https://docs.manifold.quest/next/scripting/next-steps.html): the
  reference, the base library and the other guides.
