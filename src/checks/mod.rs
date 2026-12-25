//! Headless checks of features working together, in `cargo test`: a Bevy `App` with
//! `MinimalPlugins` and the gameplay plugins, a tiny map built in code, nothing random spawned
//! and a fixed 1/60 s step. No window, GPU or textures (textures are asked for but never load).
//!
//!     let mut game = Game::new(maps::plain());
//!     let car = game.car("car_red", Vec3::new(4.5, 1.0, 16.5), 0.0, true);
//!     game.seconds(1.0);
//!
//! Start each test from the state you want to check (set `Wanted`, `Health`, positions) instead
//! of waiting for it to build up. One file per area.

mod alarms;
mod bumps;
mod ambulance;
mod ambulance_job;
mod character;
mod crowds;
mod daynight;
mod ferry;
mod explosives;
mod garage;
mod hints;
mod hits;
mod hud;
mod jumps;
mod lola;
mod map_data;
mod map_screen;
mod menu;
mod newyork_map;
mod newyork_missions;
mod on_foot;
mod pickups;
mod sound;
mod street_jobs;
mod taxis;
mod tracks;
mod traffic;
mod police;
mod roadblocks;
mod save;
mod vehicles;
mod vince;
mod violence;
mod water;
mod weather;

use crate::AppState;
use crate::common::{Player, SpawnSettings};
use crate::map::{Block, CarSpawn, FULL, Map, Surface, Tile};
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

pub const DT: f32 = 1.0 / 60.0;

/// The game in play mode on a map.
pub struct Game {
    pub app: App,
    pub player: Entity,
}

impl Game {
    /// Play mode on `map` with every gameplay plugin, nothing random spawned. The player starts
    /// in the middle of the map (move them with `place`).
    pub fn new(map: Map) -> Game {
        Game::with(map, SpawnSettings::none())
    }

    pub fn with(map: Map, spawn: SpawnSettings) -> Game {
        Game::build(map, spawn, |_| {})
    }

    /// Like `with`, and `setup` adds more (plugins, resources) before play starts.
    pub fn build(map: Map, spawn: SpawnSettings, setup: impl FnOnce(&mut App)) -> Game {
        let n = map.blocks.len().max(1) as f32;
        let focus = map.blocks.keys().fold(Vec3::ZERO, |s, &[x, _, z]| s + Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5)) / n;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Mesh>()
            .init_asset::<crate::flames::FlameMaterial>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(DT)))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<bevy::input::mouse::AccumulatedMouseScroll>()
            // the render plugins make every mesh visible; without them nothing has a Visibility
            .register_required_components::<Mesh3d, Visibility>()
            .init_state::<AppState>()
            .insert_resource(spawn)
            .insert_resource(map_data::DEFS.clone())
            .insert_resource(crate::editor::MapRes { map, generation: 1 })
            .insert_resource(crate::editor::test_editor(focus))
            .init_resource::<crate::editor::MeshView>()
            .add_plugins(crate::schedule::CorePlugin)
            .add_plugins((
                crate::player::PlayerPlugin,
                crate::vehicles::VehiclesPlugin,
                crate::traffic::TrafficPlugin,
                crate::pedestrians::PedestriansPlugin,
                crate::damage::DamagePlugin,
                crate::world::WorldPlugin,
                crate::police::PolicePlugin,
                crate::weapons::WeaponsPlugin,
                crate::melee::MeleePlugin,
                crate::parking::ParkingPlugin,
                crate::pickups::PickupsPlugin,
                crate::garage::GaragePlugin,
            ))
            .add_plugins((crate::bumps::BumpsPlugin, crate::explosives::ExplosivesPlugin, crate::alarms::AlarmsPlugin, crate::car_lights::CarLightsPlugin, crate::tracks::TracksPlugin, crate::water::WaterPlugin, crate::cleanup::CleanupPlugin))
            // off unless a test inserts `HintSettings` (checks/hints.rs)
            .add_plugins(crate::hints::HintsPlugin)
            // the same random numbers every run (the game seeds them from the clock): a test
            // that passes passes every time
            .insert_resource(crate::common::Rng(0x9E37_79B9_7F4A_7C15));
        setup(&mut app);
        // one thread: the tests run side by side already, and handing tiny systems to threads costs
        // more than running them
        for (_, schedule) in app.world_mut().resource_mut::<Schedules>().iter_mut() {
            schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        }
        app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Play);
        app.update();
        app.update();
        let player = app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).expect("a player");
        Game { app, player }
    }

    pub fn world(&mut self) -> &mut World {
        self.app.world_mut()
    }

    pub fn res<R: Resource>(&self) -> &R {
        self.app.world().resource::<R>()
    }

    pub fn res_mut<R: Resource<Mutability = bevy::ecs::component::Mutable>>(&mut self) -> Mut<'_, R> {
        self.app.world_mut().resource_mut::<R>()
    }

    pub fn get<C: Component>(&self, e: Entity) -> &C {
        self.app.world().get::<C>(e).unwrap_or_else(|| panic!("{e} has no {}", std::any::type_name::<C>()))
    }

    pub fn get_mut<C: Component<Mutability = bevy::ecs::component::Mutable>>(&mut self, e: Entity) -> Mut<'_, C> {
        self.app.world_mut().get_mut::<C>(e).unwrap_or_else(|| panic!("{e} has no {}", std::any::type_name::<C>()))
    }

    pub fn has<C: Component>(&self, e: Entity) -> bool {
        self.app.world().get::<C>(e).is_some()
    }

    /// Every entity with `C`.
    pub fn all<C: Component>(&mut self) -> Vec<Entity> {
        self.world().query_filtered::<Entity, With<C>>().iter(self.app.world()).collect()
    }

    /// One frame; keys pressed before it are "just pressed" in it, then only held.
    pub fn frame(&mut self) {
        self.app.update();
        self.res_mut::<ButtonInput<KeyCode>>().clear();
    }

    pub fn frames(&mut self, n: u32) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// Game seconds, frame by frame.
    pub fn seconds(&mut self, s: f32) {
        self.frames((s / DT).round() as u32);
    }

    /// Frames until `done` holds, at most `s` game seconds; whether it did.
    pub fn until(&mut self, s: f32, mut done: impl FnMut(&mut Game) -> bool) -> bool {
        for _ in 0..(s / DT).round() as u32 {
            self.frame();
            if done(self) {
                return true;
            }
        }
        false
    }

    pub fn press(&mut self, key: KeyCode) {
        self.res_mut::<ButtonInput<KeyCode>>().press(key);
    }

    pub fn release(&mut self, key: KeyCode) {
        self.res_mut::<ButtonInput<KeyCode>>().release(key);
    }

    /// Press `key` for one frame.
    pub fn tap(&mut self, key: KeyCode) {
        self.press(key);
        self.frame();
        self.release(key);
        self.frame();
    }

    pub fn place(&mut self, pos: Vec3) {
        let player = self.player;
        self.get_mut::<Player>(player).pos = pos;
    }

    pub fn player_pos(&self) -> Vec3 {
        self.get::<Player>(self.player).pos
    }

    /// A car of `sprite`'s kind heading `angle` (0 = north, pi/2 = east); `parked`: no AI driver.
    pub fn car(&mut self, sprite: &str, pos: Vec3, angle: f32, parked: bool) -> Entity {
        let spawn = CarSpawn { pos: pos.into(), angle, sprite: sprite.into(), parked, driver: false };
        let e = crate::vehicles::spawn_car(&mut self.world().commands(), spawn);
        self.world().flush();
        e
    }

    pub fn pedestrian(&mut self, pos: Vec3) -> Entity {
        let e = crate::pedestrians::spawn_pedestrian(&mut self.world().commands(), pos, 0.0);
        self.world().flush();
        e
    }

    /// Put the player at the wheel of `car` (or on foot with `None`).
    pub fn drive(&mut self, car: Option<Entity>) {
        self.res_mut::<crate::common::Driving>().0 = car;
    }

    pub fn wanted(&self) -> u32 {
        self.res::<crate::common::Wanted>().level
    }

    /// From now on, keep every message `M` sent, for `seen`.
    pub fn record<M: Message + Clone>(&mut self) {
        self.app.insert_resource(Seen::<M>(Vec::new())).add_systems(Last, record::<M>);
    }

    /// The messages `M` sent since `record`.
    pub fn seen<M: Message + Clone>(&self) -> &[M] {
        &self.res::<Seen<M>>().0
    }

    /// A map object (a pickup, a decoration) at `pos`, sized like its preset; its index.
    pub fn object(&mut self, preset: &str, pos: Vec3) -> usize {
        let d = self.res::<crate::defs::Defs>().object(preset).unwrap_or_else(|| panic!("no {preset} preset")).clone();
        let mut map = self.res_mut::<crate::editor::MapRes>();
        map.map.objects.push(crate::map::Object { pos: pos.into(), angle: 0.0, sprite: d.sprite.clone(), size: [d.size, d.size], lift: d.lift, radius: d.radius, trunk: d.trunk });
        map.map.objects_changed();
        map.generation += 1;
        map.map.objects.len() - 1
    }
}

#[derive(Resource)]
pub struct Seen<M: Message>(pub Vec<M>);

fn record<M: Message + Clone>(mut messages: MessageReader<M>, mut seen: ResMut<Seen<M>>) {
    seen.0.extend(messages.read().cloned());
}

/// Maps built in code.
pub mod maps {
    use super::*;

    pub fn block(surface: Surface) -> Block {
        Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface, flow: 0 }
    }

    /// `w` x `d` cells of sidewalk on level 0, from (0, 0).
    pub fn ground(w: i32, d: i32) -> Map {
        let mut map = Map::default();
        for x in 0..w {
            for z in 0..d {
                map.blocks.insert([x, 0, z], block(Surface::Ground));
            }
        }
        map
    }

    /// Cells (x0..x1, z0..z1) of level 0 become `surface`.
    pub fn paint(map: &mut Map, x: std::ops::Range<i32>, z: std::ops::Range<i32>, surface: Surface) {
        for x in x {
            for z in z.clone() {
                map.blocks.insert([x, 0, z], block(surface));
            }
        }
    }

    /// Walls on levels 1 and 2 over cells (x0..x1, z0..z1).
    pub fn wall(map: &mut Map, x: std::ops::Range<i32>, z: std::ops::Range<i32>) {
        for x in x {
            for z in z.clone() {
                for level in [1, 2] {
                    map.blocks.insert([x, level, z], block(Surface::Ground));
                }
            }
        }
    }

    /// Like the old "plain" test map: 33x33 sidewalk, an east-west road at z = 16, a two-storey
    /// building at x 24..27, z 13..16.
    pub fn plain() -> Map {
        let mut map = ground(33, 33);
        paint(&mut map, 0..33, 16..17, Surface::Road);
        wall(&mut map, 24..27, 13..16);
        map
    }

    /// A long straight east-west road at z = 2 with sidewalk either side (x 0..len, z 0..5).
    pub fn strip(len: i32) -> Map {
        let mut map = ground(len, 5);
        paint(&mut map, 0..len, 2..3, Surface::Road);
        map
    }
}
