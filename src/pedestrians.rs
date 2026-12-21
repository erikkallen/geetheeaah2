//! Pedestrians: people wandering the sidewalks, parks and crossings; run over or blown up, they
//! die and lie still on their `<look>_dead.png`.

use crate::AppState;
use crate::common::{
    Car, Dead, Driving, Health, InPlay, PERSON_HEIGHT, PERSON_RADIUS, PERSON_STEP, Pedestrian, Rng, Sinking, WALK_SPEED,
    Walk, blocking_cars, forward, person_outline, settle, walk_frames, walker_floor,
};
use crate::editor::{Editor, MapRes};
use crate::events::{Crime, CrimeKind, Damage, Died};
use crate::map::{FULL, Surface};
use crate::schedule::Stage;
use crate::sprite::{self, PX};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

pub struct PedestriansPlugin;

impl Plugin for PedestriansPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn_pedestrians)
            .add_systems(Update, wander.in_set(Stage::Movement))
            .add_systems(Update, run_over.in_set(Stage::Combat))
            .add_systems(Update, die.in_set(Stage::Deaths));
    }
}

const PEDESTRIANS: usize = 40;
/// One hit of anything kills (a car, a blast, later a bullet).
const PEDESTRIAN_HEALTH: f32 = 1.0;
/// A car going faster than this kills whoever it hits.
const RUN_OVER_SPEED: f32 = 1.0;
const PEDESTRIAN_SPEED: f32 = WALK_SPEED * 0.45;
const PEDESTRIAN_SPRITES: [&str; 5] = ["person_1", "person_2", "person_3", "person_4", "person_5"];

/// Put people on the open ground of the start level (sidewalks, parks), not on roofs.
fn spawn_pedestrians(
    mut commands: Commands,
    assets: Res<AssetServer>,
    map: Res<MapRes>,
    ed: Res<Editor>,
    mut rng: ResMut<Rng>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let map = &map.map;
    let open: Vec<[i32; 3]> = map
        .blocks
        .iter()
        .filter(|&(&[x, y, z], b)| {
            y == ed.level
                && b.surface == Surface::Ground
                && b.corners == [FULL; 4]
                && (y + 1..y + 16).all(|l| !map.blocks.contains_key(&[x, l, z]))
        })
        .map(|(k, _)| *k)
        .collect();
    if open.is_empty() {
        return;
    }
    let frames = walk_frames(&mut meshes);
    let looks: Vec<_> = PEDESTRIAN_SPRITES
        .iter()
        .map(|n| materials.add(sprite::material(assets.load(format!("textures/{n}_walk.png")))))
        .collect();
    for _ in 0..PEDESTRIANS {
        let [x, y, z] = open[rng.pick(open.len())];
        let pos = Vec3::new(x as f32 + rng.range(0.2, 0.8), y as f32 + 1.0, z as f32 + rng.range(0.2, 0.8));
        if map.ground_at(pos.x, pos.y, pos.z, PERSON_HEIGHT, PERSON_STEP).is_none() {
            continue; // a tree trunk
        }
        let heading = rng.range(0.0, TAU);
        let look = rng.pick(looks.len());
        commands.spawn((
            InPlay,
            Mesh3d(frames[0].clone()),
            MeshMaterial3d(looks[look].clone()),
            sprite::transform(pos, heading, 0.03),
            Pedestrian { pos, heading, turn_in: rng.range(1.0, 4.0), look },
            Walk { frames: frames.clone(), walked: 0.0, moving: false },
            Health::new(PEDESTRIAN_HEALTH),
        ));
    }
}

fn wander(
    time: Res<Time>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    cars: Query<&Car>,
    mut pedestrians: Query<(&mut Pedestrian, &mut Walk, &mut Transform), Without<Dead>>,
) {
    let dt = time.delta_secs();
    let outline = person_outline();
    let all_cars: Vec<&Car> = cars.iter().collect();
    for (mut p, mut w, mut t) in &mut pedestrians {
        let cars = blocking_cars(&map.map, &all_cars, p.pos, &outline);
        p.turn_in -= dt;
        if p.turn_in <= 0.0 {
            p.heading += rng.range(-0.8, 0.8);
            p.turn_in = rng.range(1.0, 4.0);
        }
        let fwd = forward(p.heading);
        let next = p.pos + Vec3::new(fwd.x, 0.0, fwd.y) * PEDESTRIAN_SPEED * dt;
        let look = next + Vec3::new(fwd.x, 0.0, fwd.y) * 0.2;
        let floor = walker_floor(&map.map, cars, next, &outline);
        // only ground or a crossing ahead: no roads, no water, no walls, no cars
        let surface = map.map.surface_at(look.x, look.y, look.z, PERSON_HEIGHT, PERSON_STEP);
        match floor {
            Some(floor) if surface.is_some_and(Surface::for_pedestrians) => {
                p.pos = next.with_y(settle(next.y, floor, dt));
                w.walked += PEDESTRIAN_SPEED * dt;
                w.moving = true;
            }
            _ => {
                // turn away, left or right, a bit more than a quarter turn
                let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
                p.heading += side * (FRAC_PI_2 + rng.range(0.0, 0.6));
                w.moving = false;
            }
        }
        *t = sprite::transform(p.pos, p.heading, 0.03);
    }
}

/// A car going faster than walking pace that hits a pedestrian kills them; when the player
/// drives it, that's a crime.
fn run_over(
    driving: Res<Driving>,
    player: Single<Entity, With<crate::common::Player>>,
    cars: Query<(Entity, &Car), Without<Sinking>>,
    pedestrians: Query<(Entity, &Pedestrian), Without<Dead>>,
    mut damage: MessageWriter<Damage>,
    mut crimes: MessageWriter<Crime>,
) {
    for (e, p) in &pedestrians {
        let hit = cars.iter().find(|(_, c)| c.speed().abs() > RUN_OVER_SPEED && c.covers(p.pos.xz(), PERSON_RADIUS));
        if let Some((car, _)) = hit {
            damage.write(Damage { target: e, amount: PEDESTRIAN_HEALTH, source: Some(car) });
            if driving.0 == Some(car) {
                crimes.write(Crime { by: *player, kind: CrimeKind::RunOver, at: p.pos });
            }
        }
    }
}

/// Health at 0 (run over, blown up, later shot): dead.
fn die(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut died: MessageWriter<Died>,
    pedestrians: Query<(Entity, &Pedestrian, &Health), Without<Dead>>,
) {
    for (e, p, h) in &pedestrians {
        if h.hp <= 0.0 {
            kill(&mut commands, &assets, &mut meshes, &mut materials, e, p);
            died.write(Died { entity: e, source: None });
        }
    }
}

/// Lies still where it was, on `<look>_dead.png` (48x48, with blood).
fn kill(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    e: Entity,
    p: &Pedestrian,
) {
    let name = PEDESTRIAN_SPRITES[p.look];
    let mut body = commands.entity(e);
    body.insert(Dead).remove::<Walk>();
    if std::path::Path::new(&format!("assets/textures/{name}_dead.png")).exists() {
        body.insert((
            Mesh3d(meshes.add(sprite::quad(48.0 * PX, 48.0 * PX, 0.0, 1.0))),
            MeshMaterial3d(materials.add(sprite::material(assets.load(format!("textures/{name}_dead.png"))))),
        ));
    } else {
        // ponytail: placeholder for a look without a dead sprite
        let tinted = StandardMaterial { base_color: Color::srgb(0.6, 0.1, 0.1), ..sprite::material(assets.load(format!("textures/{name}_walk.png"))) };
        body.insert(MeshMaterial3d(materials.add(tinted)));
    }
}
