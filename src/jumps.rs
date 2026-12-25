//! Stunt jumps: ramps (assets/defs/jumps.json) that throw the player's car into the air when it
//! goes over the edge. Landing far enough pays, the first time off each ramp the most.
//!
//! The ramps themselves are blocks of the map, put there by tools/mapkit.py `stunt_ramps` from the
//! same file: run both map scripts after changing it. In the air (`Airborne`) a car is moved here,
//! not by vehicles.rs. The ramps jumped are in `Missions::unlocked` ("jump:<level>:<place in the
//! list>"): add new ones at the end.

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Money, Sinking, forward, right};
use crate::hud::money_text;
use crate::levels::Level;
use crate::map::Map;
use crate::missions::Missions;
use crate::schedule::Stage;
use crate::toast::{self, Toast};
use crate::{editor::MapRes, shapes::CAR_LIFT, sprite};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::BTreeMap;

/// A ramp is this long and this high (cells), on the ground.
pub const LONG: f32 = 2.0;
const HIGH: f32 = 1.0;
const SLOPE: f32 = HIGH / LONG;
/// Of a cell, in metres, going by the speedometer (a cell a second is 30 km/h).
const METRES: f32 = 30.0 / 3.6;
/// Hitting something in the air bounces this share of the speed back, as on the ground.
const BOUNCE: f32 = -0.3;

pub struct JumpsPlugin;

impl Plugin for JumpsPlugin {
    fn build(&self, app: &mut App) {
        toast::add(app);
        let defs: JumpDefs = crate::defs::settings(crate::defs::DEFS_DIR, "jumps.json", "jumps").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .add_systems(OnEnter(AppState::Play), spawn)
            .add_systems(Update, (fly, take_off).chain().after(crate::vehicles::drive).in_set(Stage::Movement));
    }
}

/// The cell of its low end (x, z), and the way up: "n", "e", "s" or "w".
#[derive(Deserialize, Clone, Debug)]
pub struct Ramp(i32, i32, char);

impl Ramp {
    #[cfg(test)]
    pub fn new(x: i32, z: i32, way: char) -> Ramp {
        Ramp(x, z, way)
    }

    pub fn way(&self) -> Vec2 {
        match self.2 {
            'n' => Vec2::NEG_Y,
            'e' => Vec2::X,
            's' => Vec2::Y,
            _ => Vec2::NEG_X,
        }
    }

    /// The middle of its low edge.
    pub fn foot(&self) -> Vec2 {
        Vec2::new(self.0 as f32 + 0.5, self.1 as f32 + 0.5) - self.way() * 0.5
    }

    /// How far up from its foot `at` is, `None` beside it.
    fn along(&self, at: Vec2) -> Option<f32> {
        let d = at - self.foot();
        (d.dot(self.way().perp()).abs() <= 0.5).then(|| d.dot(self.way()))
    }
}

#[derive(Resource, Deserialize, Clone, Debug)]
pub struct JumpDefs {
    /// What a car in the air falls with (cells/s²): much less than a person, for the show.
    pub gravity: f32,
    /// Nothing goes over the edge slower than this.
    min_speed: f32,
    /// How far it must land from the edge to pay.
    pub min_cells: f32,
    first: u32,
    again: u32,
    /// By level.
    pub ramps: BTreeMap<String, Vec<Ramp>>,
}

impl JumpDefs {
    pub fn of(&self, level: &str) -> &[Ramp] {
        self.ramps.get(level).map_or(&[], |r| r)
    }

    pub fn done(&self, level: &str, missions: &Missions) -> usize {
        (0..self.of(level).len()).filter(|&n| missions.unlocked.contains(&key(level, n))).count()
    }
}

fn key(level: &str, n: usize) -> String {
    format!("jump:{level}:{n}")
}

/// A car in the air, off the level's nth ramp.
#[derive(Component, Clone, Copy, Debug)]
pub struct Airborne {
    pub vy: f32,
    pub from: Vec2,
    pub ramp: usize,
}

#[derive(PartialEq, Debug)]
pub enum Flight {
    Flying,
    Landed,
    Hit,
}

impl Airborne {
    pub fn new(ramp: &Ramp, n: usize, speed: f32) -> Airborne {
        Airborne { vy: speed * SLOPE, from: ramp.foot() + ramp.way() * LONG, ramp: n }
    }

    /// Moves `c` on through the air.
    pub fn step(&mut self, map: &Map, c: &mut Car, gravity: f32, dt: f32) -> Flight {
        self.vy -= gravity * dt;
        let next = c.pos + Vec3::new(c.vel.x, self.vy, c.vel.y) * dt;
        let (f, s) = (forward(c.heading) * c.half.x, right(c.heading) * c.half.y);
        let h = &c.handling;
        let clear = [f + s, f - s, -f + s, -f - s].iter().all(|o| map.ground_at(next.x + o.x, next.y, next.z + o.y, h.height, h.step).is_some());
        match map.ground_at(next.x, next.y, next.z, h.height, h.step).filter(|_| clear) {
            None => Flight::Hit,
            Some(floor) if next.y <= floor => {
                c.pos = next.with_y(floor);
                Flight::Landed
            }
            Some(_) => {
                c.pos = next;
                Flight::Flying
            }
        }
    }
}

/// The stripes on the ramps.
fn spawn(
    mut commands: Commands,
    (defs, level, assets): (Res<JumpDefs>, Res<Level>, Res<AssetServer>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(sprite::quad(1.0, LONG.hypot(HIGH), 0.0, 1.0));
    let material = materials.add(sprite::material(assets.load("textures/stunt_ramp.png")));
    for r in defs.of(&level.name) {
        let mid = r.foot() + r.way() * LONG / 2.0;
        let mut at = sprite::transform(Vec3::new(mid.x, 1.0 + HIGH / 2.0, mid.y), r.way().x.atan2(-r.way().y), 0.012);
        at.rotate_local_x(SLOPE.atan());
        commands.spawn((InPlay, Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), at));
    }
}

/// The player's car: nose up on a ramp, and into the air over its edge.
fn take_off(
    mut commands: Commands,
    (defs, level, driving): (Res<JumpDefs>, Res<Level>, Res<Driving>),
    mut cars: Query<(&mut Car, &mut Transform), (Without<Airborne>, Without<Sinking>)>,
    // the ramp it was on
    mut on: Local<Option<(Entity, usize)>>,
) {
    let was = on.take();
    let Some(e) = driving.0 else { return };
    let Ok((mut c, mut t)) = cars.get_mut(e) else { return };
    for (n, r) in defs.of(&level.name).iter().enumerate() {
        let Some(up) = r.along(c.pos.xz()) else { continue };
        if (0.0..LONG).contains(&up) && c.pos.y > 1.0 {
            *on = Some((e, n));
            t.rotate_local_x(SLOPE.atan() * forward(c.heading).dot(r.way()));
        } else if up >= LONG && was == Some((e, n)) {
            // never so slow that it comes down with its tail in the ramp, and stays stuck there
            let along = c.vel.dot(r.way());
            let speed = along.max(defs.min_speed);
            c.vel += r.way() * (speed - along);
            c.pos.y = 1.0 + HIGH;
            commands.entity(e).insert(Airborne::new(r, n, speed));
        }
    }
}

fn fly(
    mut commands: Commands,
    time: Res<Time>,
    (defs, level, driving, map): (Res<JumpDefs>, Res<Level>, Res<Driving>, Res<MapRes>),
    (mut money, mut missions): (ResMut<Money>, ResMut<Missions>),
    mut cars: Query<(Entity, &mut Car, &mut Transform, &mut Airborne)>,
    mut text: Single<(&mut Text, &mut Toast)>,
) {
    for (e, mut c, mut t, mut air) in &mut cars {
        let flight = air.step(&map.map, &mut c, defs.gravity, time.delta_secs());
        *t = sprite::transform(c.pos, c.heading, CAR_LIFT);
        t.rotate_local_x((air.vy / c.vel.length().max(0.1)).atan().clamp(-SLOPE.atan(), SLOPE.atan()));
        if flight == Flight::Flying {
            continue;
        }
        commands.entity(e).remove::<Airborne>();
        if flight == Flight::Hit {
            c.impact = c.impact.max(c.vel.length());
            c.vel *= BOUNCE;
            continue;
        }
        let h = c.handling;
        let far = c.pos.xz().distance(air.from);
        if driving.0 != Some(e) || far < defs.min_cells || map.map.water_at(c.pos.x, c.pos.y, c.pos.z, h.height, h.step) {
            continue;
        }
        let pay = if missions.unlocked.insert(key(&level.name, air.ramp)) { defs.first } else { defs.again };
        money.0 = money.0.saturating_add(pay);
        let (text, toast) = &mut *text;
        toast.show(text, format!("Stunt jump: {:.0} m, {}", far * METRES, money_text(pay).replace(' ', "")));
    }
}
