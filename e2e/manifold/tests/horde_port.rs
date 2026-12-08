//! The real-mod port (`docs/proposals/2026-12-08-real-mod-port.md`): the engine's
//! `test-horde-spawner` (`engine/tools/test-mods/horde-spawner`, a data pack: one
//! `PlayerAnchored` spawner keeping up to 30 of test-horde-stress's walkers in a 10-28
//! block ring around every player) against its Patina port, `tests/mods/patina-horde`.
//!
//! Every scenario runs twice on the same session, the engine's test game as the load
//! rehearsal plays it: canary-station's crew on its own floor, with test-horde-stress's
//! walkers. One run loads the original pack and the engine's spawner places the
//! walkers; the other loads the port and its script does. Each checks the same things
//! it can see from outside, read off the server's world: which walkers exist, where each
//! stood the tick it appeared, which player's ring it belongs to (the original's
//! `SpawnOrigin.attributed`, the port's `HordeWalker.ring`), and whether it is a corpse.
//!
//! - `*_fills_its_ring`: one player. The ring grows by at most 8 an evaluation to 30
//!   and stays there; every walker appeared between 10 and 28 blocks from the player
//!   and is the player's.
//! - `*_hides_every_spawn`: no walker appears inside the player's 110-degree view.
//!   The port holds it since mod reach (stage 26) gave a script `entity.look` (finding
//!   F1, closed); since batch 1 (stage 27) its ring asks the engine `world.seen_by`,
//!   the same view cone and line of sight the original's spawner reads.
//! - `*_refills_a_death_and_stops_when_its_player_leaves`: a walker killed by the
//!   player frees its place, which the next evaluations fill (31 spawned, 30 alive);
//!   once the player leaves, nothing more spawns and the walkers, watched by nobody,
//!   go. The first run found this: the original's walkers went and the port's stayed,
//!   until the port's walker learned to go (its friction F9); since mod reach batch 1
//!   it goes as the original's do, once `world.watchers` says no client draws it.
//! - `*_keeps_a_ring_per_player`: two players far apart each get 30 of their own, and
//!   every walker belongs to exactly one of them, the one it appeared beside.
//! - `*_refills_after_a_restart`: the world saved and started again: the walkers (a
//!   session's) are gone, and the returning player's ring fills to 30 again, not to
//!   more and not to none. The port's ring kept its count of spawns with the player.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use glam::Vec3;
use manifold_mod_test::{Client, ModTest, ServeOptions, Server};

/// Who places the walkers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Horde {
    /// The engine's spawner, from the original data pack.
    Original,
    /// The Patina port's `HordeRing`.
    Port,
}

/// The walker both place: test-horde-stress's archetype.
const WALKER: &str = "test:horde_walker";
/// The spawner's `max_alive`, per player.
const MAX_ALIVE: usize = 30;
/// Its `catch_up_max` (and `attempts_per_eval`): most started by one evaluation.
const PER_EVALUATION: usize = 8;
/// The rule's distance, in blocks, with the engine's own test's slack for where in a
/// cell a walker stands (`a_player_anchored_spawner_rings_each_player…`).
const INNER: f32 = 10.0 - 1.0;
const OUTER: f32 = 28.0 + 1.5;
/// The crew's view cone (`crew.update.ron`), and its eye over its feet.
const CONE_DEGREES: f32 = 110.0;
const EYE: f32 = 1.6;
/// The port's parts.
const RING_PUBLIC: &str = "patina-horde:horde_ring--public";
const WALKER_PUBLIC: &str = "patina-horde:horde_walker--public";

fn test_mod(name: &str) -> PathBuf {
    support::repo().join("engine/tools/test-mods").join(name)
}

/// The mod under test and the mods it is played with, the port built under `tmp`.
fn mods(horde: Horde, tmp: &Path) -> (PathBuf, Vec<PathBuf>) {
    let stress = test_mod("horde-stress");
    let canary = test_mod("canary-station");
    match horde {
        Horde::Original => (test_mod("horde-spawner"), vec![canary, stress]),
        Horde::Port => {
            let dir = tmp.join("patina-horde");
            if !dir.join("contract.toml").exists() {
                support::copy_sources("patina-horde", &dir);
                let mut session = support::Session::open(&dir, std::slice::from_ref(&stress));
                if let Err(errors) = session.build() {
                    panic!("the port builds: {errors:#?}");
                }
            }
            (dir, vec![canary, stress])
        }
    }
}

/// A session of `horde` on the canary's floor, saved under `tmp`.
fn serve(horde: Horde, tmp: &Path) -> Server {
    support::home();
    let (under_test, with) = mods(horde, tmp);
    let mut test = ModTest::at(under_test);
    for dir in with {
        test = test.with_dev_mod(dir);
    }
    test.boot()
        .expect("the canary, the horde and its spawner boot")
        .serve_with(
            ServeOptions::default()
                .development()
                .saves_in(tmp.join("saves"))
                .fill_block("canary-station:floor"),
        )
        .expect("a development session")
}

/// Join `name` and step until the server gives them a body: the client and the body.
fn join(server: &mut Server, name: &str) -> (Client, u64) {
    let mut client = server.join(name).expect("the player joins");
    for _ in 0..400 {
        if let Some(body) = client.player_id().and_then(|p| support::body_of(server, p)) {
            return (client, body);
        }
        server.step_with(&mut [&mut client], 1).unwrap();
    }
    panic!("{name} has no body");
}

/// A player's body as the spawner sees it.
#[derive(Clone, Copy, Debug)]
struct Body {
    /// Its durable id: what a walker's ring names.
    id: u64,
    feet: Vec3,
    yaw: f32,
    pitch: f32,
}

impl Body {
    /// Whether `point` is inside its view cone (the engine's `Viewer::in_cone`), with a
    /// degree's slack for where in its cell a walker stands.
    fn sees(&self, point: Vec3) -> bool {
        let forward = Vec3::new(
            self.pitch.cos() * (-self.yaw).sin(),
            self.pitch.sin(),
            -(self.pitch.cos() * (-self.yaw).cos()),
        );
        let d = point - (self.feet + Vec3::Y * EYE);
        let half = (CONE_DEGREES / 2.0 - 1.0).to_radians();
        d.length() > 1e-3 && forward.dot(d) / d.length() >= half.cos()
    }
}

/// One walker, read off the server's world.
#[derive(Clone, Copy, Debug)]
struct Row {
    id: u64,
    at: Vec3,
    dead: bool,
    /// The durable id of the body whose ring it belongs to, if it names one.
    ring: Option<u64>,
}

/// Every player's body.
fn bodies(server: &mut Server) -> Vec<Body> {
    server
        .with_world(|world| {
            let hecs = world.hecs_ref();
            let mut query = hecs.query::<(
                &manifold_server_state::ControlledBy,
                &manifold_ecs::Tracked<manifold_player::components::Position>,
                Option<&manifold_ecs::Tracked<manifold_player::components::Yaw>>,
                Option<&manifold_ecs::Tracked<manifold_player::components::Pitch>>,
            )>();
            let found: Vec<_> = query
                .iter()
                .map(|(e, (_, p, yaw, pitch))| {
                    (
                        manifold_ecs::Entity(e),
                        p.get().0,
                        yaw.map_or(0.0, |y| y.get().0),
                        pitch.map_or(0.0, |p| p.get().0),
                    )
                })
                .collect();
            drop(query);
            found
                .into_iter()
                .map(|(e, feet, yaw, pitch)| Body {
                    id: manifold_engine::entity_identity::durable_id(world, e),
                    feet,
                    yaw,
                    pitch,
                })
                .collect()
        })
        .unwrap()
}

/// Whether a walker's `HordeWalker--public` bytes name body `id`: its `ring`, an
/// `Entity?` kept by the entity's lasting id, as a varint after its tag.
fn names(bytes: &[u8], id: u64) -> bool {
    let mut varint = Vec::new();
    let mut v = id;
    loop {
        let low = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            varint.push(low);
            break;
        }
        varint.push(low | 0x80);
    }
    let le = id.to_le_bytes();
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    has(&varint) || has(&le)
}

/// Every walker in the world. `bodies` are the durable ids a port's walker may name.
fn walkers(server: &mut Server, horde: Horde, bodies: Vec<u64>) -> Vec<Row> {
    let type_id = patina_manifold::decls::type_id(WALKER_PUBLIC);
    server
        .with_world(move |world| {
            let all: Vec<manifold_ecs::Entity> = world
                .hecs_ref()
                .iter()
                .map(|e| manifold_ecs::Entity(e.entity()))
                .collect();
            all.into_iter()
                .filter(|e| {
                    manifold_server_state::entity_lookup::archetype_name(world, *e).as_deref()
                        == Some(WALKER)
                })
                .map(|e| {
                    let hecs = world.hecs_ref();
                    let at = hecs
                        .get::<&manifold_ecs::Tracked<manifold_player::components::Position>>(e.0)
                        .map_or(Vec3::NAN, |p| p.get().0);
                    let dead = hecs
                        .get::<&manifold_ecs::Tracked<manifold_gameplay::death::Corpse>>(e.0)
                        .is_ok();
                    let ring = match horde {
                        Horde::Original => hecs
                            .get::<&manifold_ai::coord::spawn::SpawnOrigin>(e.0)
                            .ok()
                            .map(|o| o.attributed)
                            .filter(|id| *id != 0),
                        Horde::Port => hecs
                            .get::<&manifold_engine::DynComponents>(e.0)
                            .ok()
                            .and_then(|c| c.get_bytes(type_id).map(<[u8]>::to_vec))
                            .and_then(|b| bodies.iter().copied().find(|id| names(&b, *id))),
                    };
                    Row {
                        id: manifold_engine::entity_identity::durable_id(world, e),
                        at,
                        dead,
                        ring,
                    }
                })
                .collect()
        })
        .unwrap()
}

/// What a session's walkers did, as watched tick by tick.
#[derive(Default)]
struct Watch {
    /// Every walker seen, by durable id: where it stood and whose ring it was in the
    /// tick it was first seen, and whether a player saw it there.
    first: BTreeMap<u64, (Vec3, Option<u64>, bool)>,
    /// How many were alive at the end of each evaluation (each second).
    alive_by_second: Vec<usize>,
    /// The bodies as of the last look.
    bodies: Vec<Body>,
    /// The walkers as of the last look.
    now: Vec<Row>,
}

impl Watch {
    fn alive(&self) -> usize {
        self.now.iter().filter(|r| !r.dead).count()
    }

    fn alive_for(&self, body: u64) -> usize {
        self.now
            .iter()
            .filter(|r| !r.dead && r.ring == Some(body))
            .count()
    }

    /// Look once: note every walker not seen before.
    fn look(&mut self, server: &mut Server, horde: Horde) {
        self.bodies = bodies(server);
        let ids = self.bodies.iter().map(|b| b.id).collect();
        self.now = walkers(server, horde, ids);
        for row in &self.now {
            let seen = self.bodies.iter().any(|b| b.sees(row.at));
            self.first.entry(row.id).or_insert((row.at, row.ring, seen));
        }
    }

    /// Step `seconds`, one tick at a time with `clients`, looking every tick.
    fn run(
        &mut self,
        server: &mut Server,
        clients: &mut [&mut Client],
        horde: Horde,
        seconds: u32,
    ) {
        let rate = support::tick_rate(server);
        for _ in 0..seconds {
            for _ in 0..rate {
                server.step_with(clients, 1).unwrap();
                self.look(server, horde);
            }
            self.alive_by_second.push(self.alive());
        }
    }

    /// Step until `done` holds, at most `seconds`.
    fn until(
        &mut self,
        server: &mut Server,
        clients: &mut [&mut Client],
        horde: Horde,
        seconds: u32,
        done: impl Fn(&Watch) -> bool,
    ) -> bool {
        for _ in 0..seconds {
            if done(self) {
                return true;
            }
            self.run(server, clients, horde, 1);
        }
        done(self)
    }
}

/// How far apart two places are across the ground.
fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// No script problems on the server.
fn quiet(server: &mut Server) {
    let notices = support::notices(server);
    assert!(notices.is_empty(), "{notices:#?}");
}

/// The ring of `body` filled: what a fill must show, the same for both.
fn check_fill(horde: Horde, watch: &Watch, body: Body) {
    let mine: Vec<_> = watch
        .first
        .values()
        .filter(|(_, ring, _)| *ring == Some(body.id))
        .collect();
    assert_eq!(
        mine.len(),
        MAX_ALIVE,
        "{horde:?}: the ring spawned exactly max_alive ({:?} by second)",
        watch.alive_by_second
    );
    for (at, _, _) in &mine {
        let d = flat(*at, body.feet);
        assert!(
            (INNER..=OUTER).contains(&d),
            "{horde:?}: a walker appeared {d} blocks from its player, outside 10-28"
        );
    }
}

/// Fill one player's ring and check the fill, the same for both: the watch and the
/// body.
fn fill(horde: Horde, server: &mut Server, ada: &mut Client) -> (Watch, Body) {
    let mut watch = Watch::default();
    watch.look(server, horde);
    let full = watch.until(server, &mut [&mut *ada], horde, 30, |w| {
        w.alive() >= MAX_ALIVE
    });
    assert!(
        full,
        "{horde:?}: the ring fills within 30 s ({:?} by second)",
        watch.alive_by_second
    );
    // Three more evaluations: full stays full.
    watch.run(server, &mut [&mut *ada], horde, 3);
    let body = watch.bodies[0];
    let mut before = 0;
    for &n in &watch.alive_by_second {
        assert!(n <= MAX_ALIVE, "{horde:?}: never more than max_alive: {n}");
        assert!(
            n <= before + PER_EVALUATION,
            "{horde:?}: at most 8 an evaluation: {:?}",
            watch.alive_by_second
        );
        before = n;
    }
    assert_eq!(watch.alive(), MAX_ALIVE, "{horde:?}");
    check_fill(horde, &watch, body);
    quiet(server);
    (watch, body)
}

fn fills_its_ring(horde: Horde) {
    let tmp = tempfile::tempdir().unwrap();
    let mut server = serve(horde, tmp.path());
    // No player, no ring: two seconds of an empty world spawn nothing.
    let mut empty = Watch::default();
    empty.run(&mut server, &mut [], horde, 2);
    assert_eq!(
        empty.first.len(),
        0,
        "{horde:?}: nothing spawns before a player"
    );
    let (mut ada, _) = join(&mut server, "ada");
    let (watch, _) = fill(horde, &mut server, &mut ada);
    let in_view = watch.first.values().filter(|(_, _, seen)| *seen).count();
    eprintln!(
        "horde_port {horde:?}: alive by second {:?}; {in_view} of {} appeared in view",
        watch.alive_by_second,
        watch.first.len()
    );
    drop(ada);
    server.shutdown().unwrap();
}

fn hides_every_spawn(horde: Horde) {
    let tmp = tempfile::tempdir().unwrap();
    let mut server = serve(horde, tmp.path());
    let (mut ada, _) = join(&mut server, "ada");
    let (watch, _) = fill(horde, &mut server, &mut ada);
    let in_view: Vec<_> = watch.first.values().filter(|(_, _, seen)| *seen).collect();
    assert!(
        in_view.is_empty(),
        "{horde:?}: {} of {} walkers appeared in the player's view: {in_view:?}",
        in_view.len(),
        watch.first.len()
    );
    drop(ada);
    server.shutdown().unwrap();
}

fn refills_a_death_and_stops_when_its_player_leaves(horde: Horde) {
    let tmp = tempfile::tempdir().unwrap();
    let mut server = serve(horde, tmp.path());
    let (mut ada, _) = join(&mut server, "ada");
    let (mut watch, body) = fill(horde, &mut server, &mut ada);

    // Ada kills one: it is a corpse, then gone, and its place fills again.
    let victim = watch.now.iter().find(|r| !r.dead).unwrap().id;
    server.kill_as(victim, &ada).unwrap();
    let died = watch.until(&mut server, &mut [&mut ada], horde, 3, |w| {
        w.now.iter().any(|r| r.id == victim && r.dead) || !w.now.iter().any(|r| r.id == victim)
    });
    assert!(died, "{horde:?}: the walker dies");
    let refilled = watch.until(&mut server, &mut [&mut ada], horde, 5, |w| {
        w.alive_for(body.id) == MAX_ALIVE && w.first.len() == MAX_ALIVE + 1
    });
    assert!(
        refilled,
        "{horde:?}: one more spawned and 30 are alive again: {} spawned, {} alive",
        watch.first.len(),
        watch.alive()
    );
    watch.run(&mut server, &mut [&mut ada], horde, 2);
    assert_eq!(
        (watch.first.len(), watch.alive()),
        (MAX_ALIVE + 1, MAX_ALIVE),
        "{horde:?}: no more than the one"
    );

    // Ada leaves: nothing more spawns, and with nobody to see them the walkers go.
    ada.leave();
    watch.run(&mut server, &mut [], horde, 4);
    assert!(watch.bodies.is_empty(), "{horde:?}: ada's body is gone");
    assert_eq!(
        (watch.first.len(), watch.now.len()),
        (MAX_ALIVE + 1, 0),
        "{horde:?}: a ring with no player spawns nothing, and its unwatched walkers go"
    );
    quiet(&mut server);
    server.shutdown().unwrap();
}

fn keeps_a_ring_per_player(horde: Horde) {
    let tmp = tempfile::tempdir().unwrap();
    let mut server = serve(horde, tmp.path());
    let (mut ada, _) = join(&mut server, "ada");
    let (mut bo, bo_body) = join(&mut server, "bo");
    // Bo stands far from ada: their rings and their regions are apart.
    let far = support::position(&mut server, bo_body) + Vec3::new(160.0, 0.0, 0.0);
    support::place(&mut server, bo_body, far);
    bo.send_view_interest(None, 6);
    ada.send_view_interest(None, 6);
    let mut watch = Watch::default();
    let full = watch.until(&mut server, &mut [&mut ada, &mut bo], horde, 40, |w| {
        w.bodies.len() == 2 && w.bodies.iter().all(|b| w.alive_for(b.id) == MAX_ALIVE)
    });
    assert!(
        full,
        "{horde:?}: both rings fill: {:?} alive by ring",
        watch
            .bodies
            .iter()
            .map(|b| watch.alive_for(b.id))
            .collect::<Vec<_>>()
    );
    watch.run(&mut server, &mut [&mut ada, &mut bo], horde, 2);
    assert_eq!(watch.alive(), 2 * MAX_ALIVE, "{horde:?}: 30 each, no more");
    // Every walker is exactly one ring's: the ring of the player it appeared beside.
    for (at, ring, _) in watch.first.values() {
        let ring = ring.unwrap_or_else(|| panic!("{horde:?}: a walker with no ring at {at}"));
        let nearest = watch
            .bodies
            .iter()
            .min_by(|a, b| flat(a.feet, *at).total_cmp(&flat(b.feet, *at)))
            .unwrap();
        assert_eq!(
            ring, nearest.id,
            "{horde:?}: a walker is the ring's of the player it appeared beside"
        );
    }
    for body in watch.bodies.clone() {
        check_fill(horde, &watch, body);
    }
    quiet(&mut server);
    drop((ada, bo));
    server.shutdown().unwrap();
}

/// The port's ring on `body`: its `spawned` and `alive`.
fn ring_counts(server: &mut Server, body: u64) -> Vec<i64> {
    support::ints(&support::part(server, body, RING_PUBLIC))
}

fn refills_after_a_restart(horde: Horde) {
    let tmp = tempfile::tempdir().unwrap();
    let mut server = serve(horde, tmp.path());
    let (mut ada, body) = join(&mut server, "ada");
    fill(horde, &mut server, &mut ada);
    let before = (horde == Horde::Port).then(|| ring_counts(&mut server, body)[0]);
    drop(ada);
    server.shutdown().unwrap();

    let mut server = serve(horde, tmp.path());
    let mut watch = Watch::default();
    watch.look(&mut server, horde);
    assert_eq!(
        watch.alive(),
        0,
        "{horde:?}: the walkers were the session's, not saved"
    );
    let (mut ada, body) = join(&mut server, "ada");
    if let Some(before) = before {
        assert_eq!(
            ring_counts(&mut server, body)[0],
            before,
            "the port's ring kept its count of spawns with the player"
        );
    }
    let full = watch.until(&mut server, &mut [&mut ada], horde, 30, |w| {
        w.alive() >= MAX_ALIVE
    });
    assert!(full, "{horde:?}: the ring fills again after the restart");
    watch.run(&mut server, &mut [&mut ada], horde, 3);
    assert_eq!(
        (watch.first.len(), watch.alive()),
        (MAX_ALIVE, MAX_ALIVE),
        "{horde:?}: to 30 again, not more"
    );
    if let Some(before) = before {
        assert_eq!(
            ring_counts(&mut server, body)[0],
            before + MAX_ALIVE as i64,
            "the port's count went on from where it was"
        );
    }
    quiet(&mut server);
    drop(ada);
    server.shutdown().unwrap();
}

#[test]
fn original_fills_its_ring() {
    fills_its_ring(Horde::Original);
}

#[test]
fn port_fills_its_ring() {
    fills_its_ring(Horde::Port);
}

#[test]
fn original_hides_every_spawn() {
    hides_every_spawn(Horde::Original);
}

#[test]
fn port_hides_every_spawn() {
    hides_every_spawn(Horde::Port);
}

#[test]
fn original_refills_a_death_and_stops_when_its_player_leaves() {
    refills_a_death_and_stops_when_its_player_leaves(Horde::Original);
}

#[test]
fn port_refills_a_death_and_stops_when_its_player_leaves() {
    refills_a_death_and_stops_when_its_player_leaves(Horde::Port);
}

#[test]
fn original_keeps_a_ring_per_player() {
    keeps_a_ring_per_player(Horde::Original);
}

#[test]
fn port_keeps_a_ring_per_player() {
    keeps_a_ring_per_player(Horde::Port);
}

#[test]
fn original_refills_after_a_restart() {
    refills_after_a_restart(Horde::Original);
}

#[test]
fn port_refills_after_a_restart() {
    refills_after_a_restart(Horde::Port);
}
