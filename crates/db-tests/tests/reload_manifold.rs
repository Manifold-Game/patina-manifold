//! The reload check (`patina_db::reload`) on Manifold's parts: a block's timers wait for
//! a restart, and an engine's live flags say what it takes without one. Moved from
//! `patina-db`'s unit tests at the cut: these read Manifold's front end and its parts.

use patina_manifold::block_rules::BlockAssets;
use std::collections::BTreeMap;

use patina_db::reload::{Live, ReloadShape, check};
use patina_sema::UnitSig;

/// Names for a shape with no type of the host's in it.
struct Plain;
impl patina_sema::Names for Plain {
    fn host_type_name(&self, _: u16) -> String {
        "?".into()
    }
    fn enum_name(&self, _: u16) -> String {
        "?".into()
    }
    fn component_name(&self, _: u16) -> String {
        "?".into()
    }
    fn conserved_name(&self, _: u16) -> String {
        "?".into()
    }
}

/// The block `Bloom`'s components, its timers written as `timers`.
fn bloom(timers: &str, grow_time: &str) -> Vec<UnitSig> {
    use patina_manifold::block_rules::{BlockDef, PropDef, PropKind};
    let src = format!(
        "block Bloom {{
    let grow_time = {grow_time}
{timers}}}
"
    );
    let mut assets = patina_sema::Assets::default();
    assets.add_block(BlockDef {
        key: "t:bloom".into(),
        file: "bloom.ron".into(),
        key_range: Default::default(),
        properties: vec![PropDef {
            name: "stage".into(),
            kind: PropKind::Int { min: 0, max: 4 },
            default: "0".into(),
            range: Default::default(),
        }],
        add_at: None,
        has_properties: true,
        needs_comma: false,
        settings: vec![],
        traits: vec![],
        states: vec![],
        parts: vec![],
    });
    let t = manifold_front().typed(&src, &assets);
    let errors: Vec<_> = t.diagnostics.iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    t.components
}

/// Each component's saved parts, as Manifold's backend gives a component's.
fn saved(components: &[UnitSig]) -> Vec<Vec<patina_backend::SavedPart>> {
    components
        .iter()
        .map(|c| {
            patina_manifold::decls::parts(c)
                .into_iter()
                .map(|p| patina_backend::SavedPart {
                    local_id: p.local_id,
                    settings: p.settings,
                    members: p.vars,
                })
                .collect()
        })
        .collect()
}

/// Manifold's prelude: what the reload check names a unit's kind from.
fn prelude() -> patina_sema::HostPrelude {
    patina_manifold::bindings::prelude(&["other".into()], &patina_manifold::bindings::surface())
}

fn shape(components: &[UnitSig]) -> ReloadShape {
    ReloadShape::of(
        components,
        &saved(components),
        &Plain,
        &[],
        &[],
        &BTreeMap::new(),
        &[],
        &[],
        &BTreeMap::new(),
        &[],
    )
}

#[test]
fn a_block_timer_is_kept_until_a_restart() {
    let both = "    on every ~grow_time {
        return
    }
    on every 2s {
        return
    }
";
    let before = shape(&bloom(both, "8min"));
    assert_eq!(
        before
            .load_forms
            .get("Bloom.every ~grow_time")
            .map(String::as_str),
        Some("memoryless:grow_time*1@480")
    );
    // The forms go with the component and read back.
    assert_eq!(
        ReloadShape::from_text(&before.to_text()),
        Some(before.clone())
    );
    // The same code: nothing to say.
    let same = bloom(both, "8min");
    assert!(
        check(
            &before,
            &shape(&same),
            &same,
            &saved(&same),
            &Plain,
            &[],
            &BTreeMap::new(),
            Live::default(),
            &prelude(),
        )
        .diagnostics
        .is_empty()
    );
    // The setting's default changed, and the exact timer went: the engine keeps
    // both as they were until a restart (E10).
    let one = "    on every ~grow_time {
        return
    }
";
    let after = bloom(one, "10min");
    let said = check(
        &before,
        &shape(&after),
        &after,
        &saved(&after),
        &Plain,
        &[],
        &BTreeMap::new(),
        Live::default(),
        &prelude(),
    );
    // The engine takes the code: these wait for a start, and the reload is not
    // refused.
    assert!(!said.refused);
    let messages: Vec<&str> = said
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "this edit needs a restart: `Bloom.every 2s` goes on running: the engine takes a block's timers when the mod loads, and keeps them",
            "this edit needs a restart: `Bloom.every ~grow_time` runs as it did: the engine takes a block's timers when the mod loads",
        ],
        "{said:#?}"
    );
    assert!(
        said.diagnostics
            .iter()
            .all(|d| d.code == "P0970" && d.file == "scripts/t.pta")
    );
}

/// The components of a script that declares them as `src`.
fn typed(src: &str) -> Vec<UnitSig> {
    let t = manifold_front().typed(src, &patina_sema::Assets::default());
    let errors: Vec<_> = t.diagnostics.iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    t.components
}

#[test]
fn an_engine_that_adds_components_is_not_said_to_need_a_restart_for_one() {
    let before = shape(&typed(
        "component Pot {
    var soil = 0
}
",
    ));
    // A first synced var (a new part, `pot--public`) and a new component.
    let after = typed(
        "component Pot {
    var soil = 0
    sync var bloom = 0
}

component Lid {
    var shut = false
}
",
    );
    let older = check(
        &before,
        &shape(&after),
        &after,
        &saved(&after),
        &Plain,
        &[],
        &BTreeMap::new(),
        Live::default(),
        &prelude(),
    );
    assert!(older.refused);
    let messages: Vec<&str> = older
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "this edit needs a restart: `bloom` is `Pot`'s first var for this audience, which adds a part (`pot--public`) to the component",
            "this edit needs a restart: `Lid` is a new component, and the engine adds components only at a start",
        ],
        "{older:#?}"
    );
    let live = Live {
        adds_components: true,
        ..Live::default()
    };
    let said = check(
        &before,
        &shape(&after),
        &after,
        &saved(&after),
        &Plain,
        &[],
        &BTreeMap::new(),
        live,
        &prelude(),
    );
    assert!(!said.refused);
    assert!(said.diagnostics.is_empty(), "{said:#?}");
}

#[test]
fn an_engine_that_reapproves_uses_is_not_said_to_need_a_restart_for_them() {
    let pot = typed(
        "component Pot {
    var soil = 0
}
",
    );
    let mut before = shape(&pot);
    before.uses = Some(vec!["entity.others".into()]);
    let mut after = shape(&pot);
    after.uses = Some(vec![]);
    let older = check(
        &before,
        &after,
        &pot,
        &saved(&pot),
        &Plain,
        &[],
        &BTreeMap::new(),
        Live::default(),
        &prelude(),
    );
    assert!(older.refused);
    assert_eq!(
        older
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        [
            "this edit needs a restart: the mod's permissions (`[permissions] uses` in mod.toml) changed"
        ]
    );
    let live = Live {
        reapproves_uses: true,
        ..Live::default()
    };
    let said = check(
        &before,
        &after,
        &pot,
        &saved(&pot),
        &Plain,
        &[],
        &BTreeMap::new(),
        live,
        &prelude(),
    );
    assert!(!said.refused);
    assert!(said.diagnostics.is_empty(), "{said:#?}");
}

/// The interpreter's front end over Manifold's prelude with no host's fail codes
/// (`Fail`'s one case `other`).
fn manifold_front() -> patina_interp::front::Front {
    patina_interp::front::Front::new(
        patina_manifold::bindings::prelude_text(&["other".into()]),
        patina_manifold::bindings::surface(),
        std::sync::Arc::new(patina_manifold::dialect::ManifoldDialect),
    )
}
