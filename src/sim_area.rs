//! The simulation area: only cars and pedestrians within a few map chunks (`map::CHUNK`) of
//! the player (or the player's car) run AI and physics, so the cost stays flat however big the
//! map gets. The rest get `Frozen` and stand where they are until the player comes near again;
//! nothing is despawned or respawned, so the traffic and crowd near the player are the map's
//! own, as before. Always simulated: the player's car, police while you're wanted (chasing or
//! searching), officers on foot, the mission's car and the
//! rivals in a race.
//!
//! Nothing comes in from the frozen outside, so traffic and pedestrians near the edge turn
//! back rather than leave (traffic.rs `choose`, pedestrians.rs `wander`): otherwise the area
//! would empty out while the player stands still.
//! How far: assets/defs/sim_area.json.

use crate::common::{Car, Driving, Pedestrian, Player, Wanted};
use crate::map::chunk_of;
use crate::missions::Missions;
use crate::police::{Officer, Police};
use crate::schedule::Stage;
use bevy::prelude::*;
use serde::Deserialize;

pub struct SimAreaPlugin;

impl Plugin for SimAreaPlugin {
    fn build(&self, app: &mut App) {
        let defs = SimDefs::load(crate::defs::DEFS_DIR).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(SimArea { centre: IVec2::ZERO, chunks: defs.chunks, active: (0, 0) })
            .add_systems(Update, freeze.in_set(Stage::Input));
    }
}

/// The "sim_area" section of assets/defs/sim_area.json (its own section: defs.rs skips it).
#[derive(Deserialize)]
struct SimDefs {
    /// Simulated: the player's chunk and this many chunks around it each way.
    chunks: i32,
}

impl SimDefs {
    fn load(dir: &str) -> Result<SimDefs, String> {
        let file = format!("{dir}/sim_area.json");
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_value(doc["sim_area"].clone()).map_err(|e| format!("{file}: sim_area: {e}"))
    }
}

/// Too far from the player: no AI, no physics. Added and removed by `freeze`.
#[derive(Component)]
pub struct Frozen;

#[derive(Resource, Clone, Copy, Debug)]
pub struct SimArea {
    /// The chunk the player (or the player's car) is in.
    pub centre: IVec2,
    /// Simulated: this many chunks around it each way.
    pub chunks: i32,
    /// Cars and pedestrians simulated this frame, for the perf scenarios.
    pub active: (usize, usize),
}

impl SimArea {
    /// Whether cell column (x, z) is in the area.
    pub fn contains_cell(&self, x: i32, z: i32) -> bool {
        let (cx, cz) = chunk_of(x, z);
        (cx - self.centre.x).abs().max((cz - self.centre.y).abs()) <= self.chunks
    }

    pub fn contains(&self, p: Vec2) -> bool {
        self.contains_cell(p.x.floor() as i32, p.y.floor() as i32)
    }
}

/// Freezes what is out of the area and unfreezes what is in it (or always simulated).
// ponytail: checks every car and pedestrian each frame, a distance test each; only when the
// chunk changes, plus cars that change chunk, if that ever shows up in a profile
#[allow(clippy::too_many_arguments)]
fn freeze(
    mut commands: Commands,
    mut area: ResMut<SimArea>,
    player: Single<&Player>,
    driving: Res<Driving>,
    wanted: Res<Wanted>,
    missions: Option<Res<Missions>>,
    cars: Query<(Entity, &Car, Has<Police>, Has<crate::races::Rival>, Has<Frozen>)>,
    people: Query<(Entity, &Pedestrian, Has<Officer>, Has<Frozen>)>,
) {
    let at = driving.0.and_then(|e| cars.get(e).ok()).map_or(player.pos, |c| c.1.pos);
    let (cx, cz) = chunk_of(at.x.floor() as i32, at.z.floor() as i32);
    area.centre = IVec2::new(cx, cz);
    let a = *area;
    let mission_car = missions.and_then(|m| Some(m.run.as_ref()?.car?.0));
    let mut set = |e: Entity, pos: Vec3, always: bool, frozen: bool| {
        let freeze = !always && !a.contains(pos.xz());
        if freeze && !frozen {
            commands.entity(e).try_insert(Frozen);
        } else if !freeze && frozen {
            commands.entity(e).try_remove::<Frozen>();
        }
        !freeze as usize
    };
    let chasing = wanted.level > 0;
    let active_cars = cars.iter().map(|(e, c, police, rival, f)| set(e, c.pos, rival || driving.0 == Some(e) || mission_car == Some(e) || (police && chasing), f)).sum();
    let active_people = people.iter().map(|(e, p, officer, f)| set(e, p.pos, officer, f)).sum();
    area.active = (active_cars, active_people);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::car_at;
    use crate::common::{Rng, Walk};
    use crate::editor::MapRes;
    use crate::map::{Block, FULL, Map, Surface, Tile};
    use crate::traffic::CarAi;
    use crate::common::forward;
    use crate::pedestrians::Panic;
    use std::f32::consts::{FRAC_PI_2, PI};

    fn area(x: i32, z: i32) -> SimArea {
        SimArea { centre: IVec2::new(x, z), chunks: 1, active: (0, 0) }
    }

    #[test]
    fn near_is_the_chunks_around_the_players() {
        let a = area(2, 3);
        // chunk (2, 3) is cells 32..48 x 48..64; one chunk round it: 16..64 x 32..80
        assert!(a.contains(Vec2::new(40.0, 50.0)));
        assert!(a.contains(Vec2::new(16.0, 32.0)) && a.contains(Vec2::new(63.9, 79.9)));
        assert!(!a.contains(Vec2::new(15.9, 50.0)) && !a.contains(Vec2::new(64.0, 50.0)));
        assert!(!a.contains(Vec2::new(40.0, 31.9)) && !a.contains(Vec2::new(40.0, 80.0)));
        // diagonal neighbours count, two away don't; below zero too
        assert!(a.contains(Vec2::new(17.0, 79.0)));
        let b = area(0, 0);
        assert!(b.contains(Vec2::new(-16.0, -0.5)) && !b.contains(Vec2::new(-16.1, 0.0)));
        assert!(SimDefs::load(crate::defs::DEFS_DIR).unwrap().chunks >= 1);
    }

    fn block(surface: Surface) -> Block {
        Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface, flow: 0 }
    }

    /// `size` cells square: roads every 8 cells (x or z = 4 mod 8), sidewalk in between.
    fn grid_map(size: i32) -> Map {
        let mut map = Map::default();
        for x in 0..size {
            for z in 0..size {
                let road = x % 8 == 4 || z % 8 == 4;
                map.blocks.insert([x, 0, z], block(if road { Surface::Road } else { Surface::Ground }));
            }
        }
        map
    }

    const FPS: f32 = 60.0;

    fn headless(map: Map) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, SimAreaPlugin, crate::traffic::TrafficPlugin, crate::vehicles::VehiclesPlugin))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / FPS)))
            .configure_sets(Update, (Stage::Input, Stage::Ai, Stage::Movement).chain())
            .add_systems(Update, crate::pedestrians::wander.in_set(Stage::Movement))
            .init_resource::<crate::levels::Level>()
            .insert_resource(MapRes { map, generation: 0 })
            .insert_resource(crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap())
            .insert_resource(Rng(7))
            .init_resource::<Driving>()
            .init_resource::<Wanted>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<crate::events::Knocked>().add_message::<crate::events::Crime>();
        app
    }

    fn player(app: &mut App, x: f32, z: f32) -> Entity {
        app.world_mut().spawn(Player { pos: Vec3::new(x, 1.0, z), heading: 0.0, vy: 0.0 }).id()
    }

    fn person(app: &mut App, x: f32, z: f32) -> Entity {
        let pos = Vec3::new(x, 1.0, z);
        let walk = Walk { frames: Default::default(), walked: 0.0, moving: false };
        app.world_mut().spawn((Pedestrian { pos, heading: 0.0, turn_in: 2.0, look: 0 }, walk, Transform::default())).id()
    }

    fn frozen(app: &App, e: Entity) -> bool {
        app.world().get::<Frozen>(e).is_some()
    }

    #[test]
    fn far_things_freeze_unless_always_simulated() {
        let mut app = headless(grid_map(8));
        let me = player(&mut app, 8.0, 8.0);
        let car = |app: &mut App, x: f32| app.world_mut().spawn(car_at(x, 4.5, 0.0)).id();
        let (near, far) = (car(&mut app, 20.0), car(&mut app, 100.0));
        let (police, mission, mine) = (car(&mut app, 110.0), car(&mut app, 120.0), car(&mut app, 300.0));
        app.world_mut().entity_mut(police).insert(Police::default());
        let (walker, far_walker, officer) = (person(&mut app, 10.0, 10.0), person(&mut app, 90.0, 10.0), person(&mut app, 95.0, 10.0));
        app.world_mut().entity_mut(officer).insert(crate::police::test_officer(police));
        let mut missions = Missions::default();
        missions.run = Some(crate::missions::Run { car: Some((mission, 0)), ..default() });
        app.insert_resource(missions);
        app.update();
        let state = |app: &App| [near, far, police, mission, mine, walker, far_walker, officer].map(|e| frozen(app, e));
        // not wanted: the police car is just traffic
        assert_eq!(state(&app), [false, true, true, false, true, false, true, false]);
        assert_eq!(app.world().resource::<SimArea>().active, (2, 2));
        app.world_mut().resource_mut::<Wanted>().level = 2;
        app.update();
        assert_eq!(state(&app), [false, true, false, false, true, false, true, false], "wanted: police chase from anywhere");
        // the player walks over to the far car: what was near freezes, what is near now wakes
        app.world_mut().get_mut::<Player>(me).unwrap().pos = Vec3::new(100.0, 1.0, 8.0);
        app.update();
        assert_eq!(state(&app), [true, false, false, false, true, true, false, false]);
        // driving: the car is where the area is, wherever the player was standing
        app.world_mut().resource_mut::<Driving>().0 = Some(mine);
        app.update();
        assert_eq!(state(&app), [true, true, false, false, false, true, true, false]);
    }

    /// A car on every other road segment each way and a person on every sidewalk block of
    /// `grid_map(size)`.
    fn populate(app: &mut App, size: i32) -> (Vec<Entity>, Vec<Entity>) {
        let mut cars = Vec::new();
        let proto = car_at(0.0, 0.0, 0.0); // car_at reads the defs; once is enough
        let car_at = |x: f32, z: f32, heading: f32| Car { pos: Vec3::new(x, 1.0, z), heading, input: Default::default(), handling: proto.handling.clone(), ..proto };
        for a in (4..size).step_by(8) {
            for b in (8..size).step_by(16) {
                // northbound on x = a, eastbound on z = a, in the right-hand lane
                let (x, z) = (a as f32 + 0.5 + 0.19, b as f32 + 0.5);
                cars.push(app.world_mut().spawn((CarAi::new(Vec3::ZERO, 0.0), car_at(x, z, 0.0), Transform::default())).id());
                let (x, z) = (b as f32 + 0.5, a as f32 + 0.5 + 0.19);
                cars.push(app.world_mut().spawn((CarAi::new(Vec3::ZERO, FRAC_PI_2), car_at(x, z, FRAC_PI_2), Transform::default())).id());
            }
        }
        let mut people = Vec::new();
        for x in (0..size).step_by(8) {
            for z in (0..size).step_by(8) {
                people.push(person(app, x as f32 + 1.5, z as f32 + 1.5));
            }
        }
        (cars, people)
    }

    /// What `cross` saw.
    #[derive(Debug)]
    struct Crossing {
        /// The most simulated in one frame.
        most_cars: usize,
        most_people: usize,
        /// The furthest any car moved that was never near the player.
        far_moved: f32,
        /// Cars near the player at the end, and how many of them moved since the player got there.
        near: usize,
        moving: usize,
    }

    /// The player crosses `grid_map(size)`, full of cars and people, corner to corner, a chunk
    /// each way at a time with a few frames in each (a very fast car), then stands for 1 s.
    fn cross(size: i32) -> Crossing {
        let mut app = headless(grid_map(size));
        let me = player(&mut app, 8.0, 8.0);
        let (cars, _) = populate(&mut app, size);
        let pos = |app: &App, e: Entity| app.world().get::<Car>(e).unwrap().pos;
        let start: Vec<Vec3> = cars.iter().map(|&e| pos(&app, e)).collect();
        let mut ever_near = vec![false; cars.len()];
        let (mut most_cars, mut most_people) = (0, 0);
        let mut run = |app: &mut App, frames: usize| {
            for _ in 0..frames {
                app.update();
                let (c, p) = app.world().resource::<SimArea>().active;
                (most_cars, most_people) = (most_cars.max(c), most_people.max(p));
                for (i, &e) in cars.iter().enumerate() {
                    ever_near[i] |= !frozen(app, e);
                }
            }
        };
        let mut at = 8.0;
        while at < size as f32 - 8.0 {
            app.world_mut().get_mut::<Player>(me).unwrap().pos = Vec3::new(at, 1.0, at);
            run(&mut app, 2);
            at += 16.0;
        }
        let at_stop: Vec<Vec3> = cars.iter().map(|&e| pos(&app, e)).collect();
        run(&mut app, FPS as usize);
        let end = Vec2::splat(at - 16.0);
        let far_moved = (0..cars.len()).filter(|&i| !ever_near[i]).map(|i| pos(&app, cars[i]).distance(start[i])).fold(0.0, f32::max);
        let near: Vec<usize> = (0..cars.len()).filter(|&i| pos(&app, cars[i]).xz().distance(end) < 16.0).collect();
        let moving = near.iter().filter(|&&i| pos(&app, cars[i]).distance(at_stop[i]) > 0.5).count();
        Crossing { most_cars, most_people, far_moved, near: near.len(), moving }
    }

    #[test]
    fn crossing_a_big_map_simulates_only_whats_near() {
        // 3 x 3 chunks: everything is near
        let mut app = headless(grid_map(48));
        player(&mut app, 24.0, 24.0);
        let (cars, people) = populate(&mut app, 48);
        app.update();
        assert_eq!(app.world().resource::<SimArea>().active, (cars.len(), people.len()));
        // 5 x 5 chunks
        let big = cross(80);
        println!("3 x 3 chunks: {} cars, {} people; 80x80: {big:?}", cars.len(), people.len());
        // about 3 x 3 chunks' worth (4 x 4 in the frame the player crosses a corner, and a few
        // cars drive in and out at the edge)
        assert!(big.most_cars <= cars.len() * 2, "{} cars simulated, 3 x 3 chunks have {}", big.most_cars, cars.len());
        assert!(big.most_people <= people.len() * 2, "{} people simulated, 3 x 3 chunks have {}", big.most_people, people.len());
        assert!(big.far_moved < 0.01, "a car never near the player moved {}", big.far_moved);
        assert!(big.moving * 2 > big.near, "only {} of {} cars near the player still move", big.moving, big.near);
    }

    #[test]
    fn traffic_and_people_near_the_edge_stay_in_the_area() {
        // the player in the middle of 5 x 5 chunks: the area is cells 16..64 each way. Cars just
        // short of the last junction inside, heading out; people a step from the edge walking
        // out, and some running out in a panic. Nothing comes in from outside, so whatever left
        // would be gone; without the fence all of them are out within 3 s.
        let mut app = headless(grid_map(80));
        player(&mut app, 40.0, 40.0);
        let lane = 0.5 + 0.19;
        let mut cars = Vec::new();
        for a in [28, 44] {
            let a = a as f32;
            // north, south, east, west; the right-hand lane
            for (x, z, h) in [(a + lane, 22.5, 0.0), (a + 1.0 - lane, 57.5, PI), (57.5, a + lane, FRAC_PI_2), (22.5, a + 1.0 - lane, -FRAC_PI_2)] {
                cars.push(app.world_mut().spawn((CarAi::new(Vec3::ZERO, h), car_at(x, z, h), Transform::default())).id());
            }
        }
        let mut people = Vec::new();
        for (i, b) in [26.5, 34.5, 42.5, 50.5].into_iter().enumerate() {
            for (x, z, h) in [(b, 16.5, 0.0), (b, 63.5, PI), (63.5, b, FRAC_PI_2), (16.5, b, -FRAC_PI_2)] {
                let e = person(&mut app, x, z);
                app.world_mut().get_mut::<Pedestrian>(e).unwrap().heading = h;
                if i % 2 == 1 {
                    // running from a danger just inside, straight out
                    let from = Vec2::new(x, z) - forward(h) * 2.0;
                    app.world_mut().entity_mut(e).insert(Panic { from, left: 10.0 });
                }
                people.push(e);
            }
        }
        let car_pos = |app: &App, e: Entity| app.world().get::<Car>(e).unwrap().pos.xz();
        let person_pos = |app: &App, e: Entity| app.world().get::<Pedestrian>(e).unwrap().pos.xz();
        let start: Vec<Vec2> = people.iter().map(|&e| person_pos(&app, e)).collect();
        let car_start: Vec<Vec2> = cars.iter().map(|&e| car_pos(&app, e)).collect();
        for _ in 0..(3.0 * FPS) as usize {
            app.update();
        }
        let a = *app.world().resource::<SimArea>();
        for (i, &e) in cars.iter().enumerate() {
            let p = car_pos(&app, e);
            assert!(a.contains(p) && !frozen(&app, e), "a car drove out to {p}");
            assert!(p.distance(car_start[i]) > 1.0, "a car at the edge stopped at {p}");
        }
        for (i, &e) in people.iter().enumerate() {
            let p = person_pos(&app, e);
            assert!(a.contains(p), "a pedestrian walked out to {p}");
            if app.world().get::<Panic>(e).is_some() {
                assert!(p.distance(start[i]) > 1.0, "a runner at the edge stopped at {p}");
            }
        }
    }
}
