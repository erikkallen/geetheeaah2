//! New York: downtown in the 80s, across the sea to the north-east (tools/newyork.py). It has a map
//! file of its own that joins the city's when the game starts, and is written apart again when the
//! editor saves. The ferry goes there (ferry.rs). The closer you get, the greyer the sky; manholes
//! steam and barrels burn.

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Player, focus};
use crate::car_lights::LightsOn;
use crate::editor::MapRes;
use crate::map::Map;
use crate::schedule::Stage;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

pub const FILE: &str = "assets/newyork.ron";
/// Everything east and north of this (x, z) belongs to New York's file.
const CORNER: Vec2 = Vec2::new(76.0, -24.0);
/// The land, west and south edge; and how far from it the sky starts to turn grey (cells).
const LAND: Vec2 = Vec2::new(91.0, -31.0);
const FADE: f32 = 28.0;

/// Whether (x, z) is in New York (or in the water round it).
pub fn there(x: f32, z: f32) -> bool {
    x >= CORNER.x && z < CORNER.y
}

/// Adds New York to the city's map.
pub fn join(city: &mut Map) {
    match Map::load(FILE) {
        Ok(ny) => {
            city.blocks.extend(ny.blocks);
            city.cars.extend(ny.cars);
            city.objects.extend(ny.objects);
            city.parking.extend(ny.parking);
        }
        Err(e) => error!("{FILE}: {e}"),
    }
}

/// The city without New York, and New York.
fn split(map: &Map) -> (Map, Map) {
    let (mut city, mut ny) = (map.clone(), map.clone());
    for (m, side) in [(&mut city, false), (&mut ny, true)] {
        m.blocks.retain(|k, _| there(k[0] as f32, k[2] as f32) == side);
        m.cars.retain(|c| there(c.pos[0], c.pos[2]) == side);
        m.objects.retain(|o| there(o.pos[0], o.pos[2]) == side);
        m.parking.retain(|b| there(b.pos[0], b.pos[2]) == side);
    }
    (city, ny)
}

/// Saves the joined map: the city to `file`, New York to its own.
pub fn save(map: &Map, file: &str) -> Result<(), String> {
    let (city, ny) = split(map);
    if !ny.blocks.is_empty() {
        ny.save(FILE)?;
    }
    city.save(file)
}

/// How grey it is where the player is: 0 in the sun, 1 in New York (daynight.rs).
#[derive(Resource, Default)]
pub struct Gloom(pub f32);

fn gloom_at(p: Vec2) -> f32 {
    let off = Vec2::new((LAND.x - p.x).max(0.0), (p.y - LAND.y).max(0.0)).length();
    1.0 - (off / FADE).min(1.0)
}

pub struct NewYorkPlugin;

impl Plugin for NewYorkPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Gloom>()
            .add_systems(OnEnter(AppState::Play), make_street_life)
            .add_systems(OnExit(AppState::Play), |mut g: ResMut<Gloom>| g.0 = 0.0)
            .add_systems(Update, (gloom, steam, fires).in_set(Stage::Effects));
    }
}

fn gloom(player: Single<&Player>, driving: Res<Driving>, cars: Query<&Car>, mut gloom: ResMut<Gloom>) {
    let now = gloom_at(focus(&player, &driving, &cars).xz());
    if gloom.0 != now {
        gloom.0 = now;
    }
}

/// A puff of steam: seconds since it left the manhole, and its drift.
#[derive(Component)]
struct Puff(f32, Vec2);

/// The fire in a barrel (index into `Map::objects`).
#[derive(Component)]
struct Fire(usize);

/// The puffs' mesh and materials (thick to thin), where the manholes and barrels are.
#[derive(Resource)]
struct StreetLife {
    puff: Handle<Mesh>,
    fade: Vec<Handle<StandardMaterial>>,
    manholes: Vec<Vec3>,
    barrels: Vec<(usize, Vec3)>,
    next: f32,
}

/// How near the player they steam and burn, how long a puff lives (seconds), and between puffs.
const NEAR: f32 = 11.0;
const PUFF_TIME: f32 = 2.6;
const PUFF_EVERY: f32 = 0.28;

fn make_street_life(mut commands: Commands, map: Res<MapRes>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let at = |s: &str| map.map.objects.iter().enumerate().filter(|(_, o)| o.sprite == s).map(|(i, o)| (i, Vec3::from(o.pos))).collect::<Vec<_>>();
    let fade = [0.34, 0.28, 0.21, 0.14, 0.07].map(|a| {
        materials.add(StandardMaterial { base_color: Color::srgba(0.82, 0.84, 0.88, a), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, reflectance: 0.0, cull_mode: None, ..default() })
    });
    commands.insert_resource(StreetLife {
        puff: meshes.add(soft_disc(14)),
        fade: fade.into(),
        manholes: at("manhole").into_iter().map(|m| m.1).collect(),
        barrels: at("burn_barrel"),
        next: 0.0,
    });
}

/// A flat disc of radius 1 that thins out towards its edge.
fn soft_disc(sides: u32) -> Mesh {
    let mut pos = vec![[0.0, 0.0, 0.0]];
    let mut colour = vec![[1.0, 1.0, 1.0, 1.0]];
    let mut idx = Vec::new();
    for (r, a) in [(0.5, 0.75), (1.0, 0.0)] {
        for k in 0..sides {
            let (s, c) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            pos.push([r * c, 0.0, r * s]);
            colour.push([1.0, 1.0, 1.0, a]);
        }
    }
    for k in 0..sides {
        let n = (k + 1) % sides;
        let (a, b, c, d) = (1 + k, 1 + n, 1 + sides + k, 1 + sides + n);
        idx.extend([0, b, a, a, b, d, a, d, c]);
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colour)
        .with_inserted_indices(Indices::U32(idx))
}

/// Steam from the manholes near the player: puffs rise, grow and thin out.
fn steam(
    mut commands: Commands,
    time: Res<Time>,
    player: Single<&Player>,
    driving: Res<Driving>,
    cars: Query<&Car>,
    mut life: ResMut<StreetLife>,
    mut puffs: Query<(Entity, &mut Puff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let dt = time.delta_secs();
    for (e, mut p, mut t, mut look) in &mut puffs {
        p.0 += dt;
        let age = p.0 / PUFF_TIME;
        if age >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        t.translation += Vec3::new(p.1.x, 0.35, p.1.y) * dt;
        t.scale = Vec3::splat(0.08 + 0.34 * age);
        let shade = &life.fade[(age * life.fade.len() as f32) as usize];
        if look.0 != *shade {
            look.0 = shade.clone();
        }
    }
    life.next -= dt;
    if life.next > 0.0 {
        return;
    }
    life.next = PUFF_EVERY;
    let at = focus(&player, &driving, &cars);
    let now = time.elapsed_secs();
    for m in life.manholes.iter().filter(|m| m.distance(at) < NEAR) {
        // each its own wander, from where it is and the time
        let turn = m.x * 7.3 + m.z * 3.1 + now * 2.4;
        let from = *m + Vec3::new(turn.cos() * 0.05, 0.03, turn.sin() * 0.05);
        let drift = Vec2::new(0.07 + 0.05 * turn.sin(), -0.05 + 0.04 * (turn * 1.7).cos());
        commands.spawn((InPlay, Puff(0.0, drift), Mesh3d(life.puff.clone()), MeshMaterial3d(life.fade[0].clone()), NotShadowCaster, Transform::from_translation(from).with_scale(Vec3::splat(0.08))));
    }
}

/// The barrels near the player give a flickering light, brighter to the eye at night.
fn fires(
    mut commands: Commands,
    time: Res<Time>,
    player: Single<&Player>,
    driving: Res<Driving>,
    cars: Query<&Car>,
    life: Res<StreetLife>,
    lit: Option<Res<LightsOn>>,
    mut fires: Query<(Entity, &Fire, &mut PointLight)>,
) {
    let at = focus(&player, &driving, &cars);
    let night = lit.is_some_and(|l| l.0);
    let near = |p: Vec3| p.distance(at) < NEAR;
    let mut burning = Vec::new();
    for (e, f, mut light) in &mut fires {
        if life.barrels.iter().any(|b| b.0 == f.0 && near(b.1)) {
            burning.push(f.0);
            let t = time.elapsed_secs() * 9.0 + f.0 as f32;
            let flicker = 0.8 + 0.12 * t.sin() + 0.08 * (t * 2.7).sin();
            light.intensity = if night { 9000.0 } else { 3500.0 } * flicker;
        } else {
            commands.entity(e).despawn();
        }
    }
    for &(i, p) in life.barrels.iter().filter(|b| near(b.1) && !burning.contains(&b.0)) {
        let light = PointLight { color: Color::srgb(1.0, 0.55, 0.2), range: 2.2, intensity: 0.0, ..default() };
        commands.spawn((InPlay, Fire(i), light, Transform::from_translation(p + Vec3::Y * 0.4)));
    }
}
