//! New York's street life: manholes steam, barrels burn and traffic lights change, wherever a map has them (the level
//! itself: levels.rs; its map: tools/newyork.py).

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Player, focus};
use crate::car_lights::LightsOn;
use crate::editor::MapRes;
use crate::schedule::Stage;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

pub struct NewYorkPlugin;

impl Plugin for NewYorkPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Signals>().add_systems(OnEnter(AppState::Play), (make_street_life, find_signals)).add_systems(Update, (steam, fires, signals).in_set(Stage::Effects));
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
    /// Traffic lights: index into `Map::objects`, and where.
    signals: Vec<(usize, Vec3)>,
    /// A lit lamp, and its materials: red, yellow, green.
    lamp: Handle<Mesh>,
    lit: [Handle<StandardMaterial>; 3],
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
        signals: at("traffic_light"),
        lamp: meshes.add(Cuboid::new(0.075, 0.035, 0.03)),
        lit: LAMPS.map(|c| materials.add(StandardMaterial { base_color: c, unlit: true, ..default() })),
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

/// One of the two lamps of the traffic light at this index of `Map::objects`.
#[derive(Component)]
struct Signal {
    light: usize,
    /// It is for the traffic going north and south.
    north_south: bool,
    junction: IVec3,
}

const LAMPS: [Color; 3] = [Color::srgb(1.0, 0.1, 0.06), Color::srgb(1.0, 0.72, 0.1), Color::srgb(0.1, 1.0, 0.4)];
/// Seconds of green, of yellow, and of red both ways after it.
const GREEN: f32 = 8.0;
const YELLOW: f32 = 2.0;
const CLEAR: f32 = 1.0;
/// How bright, by day and by night (lumens).
const SIGNAL_LUMENS: [f32; 2] = [60000.0, 16000.0];

/// The junctions with traffic lights, by road cell, and where in the round each starts (seconds).
/// The lamps here and the drivers (traffic.rs) go by it.
#[derive(Resource, Default)]
pub struct Signals(HashMap<IVec3, f32>);

impl Signals {
    #[cfg(test)]
    pub fn at(cell: IVec3, offset: f32) -> Signals {
        Signals([(cell, offset)].into_iter().collect())
    }

    /// The lamp for traffic going north and south (or east and west) at junction `cell`, `now`
    /// seconds into the game; `None`: no lights there.
    pub fn lamp(&self, cell: IVec3, north_south: bool, now: f32) -> Option<Lamp> {
        self.0.get(&cell).map(|offset| lamp_at(now + offset, north_south))
    }
}

/// The road cell a traffic light at `p` (on the corner of a junction) belongs to.
fn junction(p: Vec3) -> IVec3 {
    p.floor().as_ivec3() - IVec3::Y
}

fn find_signals(map: Res<MapRes>, mut signals: ResMut<Signals>) {
    // neighbours don't change all at once
    let lights = map.map.objects.iter().filter(|o| o.sprite == "traffic_light").map(|o| junction(Vec3::from(o.pos)));
    signals.0 = lights.map(|c| (c, (c.x * 5 + c.z * 3).rem_euclid(22) as f32)).collect();
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lamp {
    Red,
    Yellow,
    Green,
}

/// Which lamp is lit, `t` seconds into the rounds.
fn lamp_at(t: f32, north_south: bool) -> Lamp {
    let half = GREEN + YELLOW + CLEAR;
    match (t + if north_south { 0.0 } else { half }).rem_euclid(2.0 * half) {
        t if t < GREEN => Lamp::Green,
        t if t < GREEN + YELLOW => Lamp::Yellow,
        _ => Lamp::Red,
    }
}

/// The traffic lights near the player: each shines on the street its arm hangs over, and on the
/// one behind its post, so two on opposite corners light all four sides of a junction.
#[allow(clippy::too_many_arguments)]
fn signals(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    player: Single<&Player>,
    driving: Res<Driving>,
    cars: Query<&Car>,
    life: Res<StreetLife>,
    all: Res<Signals>,
    night: Option<Res<LightsOn>>,
    mut lamps: Query<(Entity, &Signal, &mut SpotLight, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let at = focus(&player, &driving, &cars);
    let near = |p: Vec3| p.distance(at) < NEAR;
    let lumens = SIGNAL_LUMENS[night.is_some_and(|l| l.0) as usize];
    let mut there = Vec::new();
    for (e, s, mut light, mut look) in &mut lamps {
        if !life.signals.iter().any(|l| l.0 == s.light && near(l.1)) {
            commands.entity(e).despawn();
            continue;
        }
        there.push(s.light);
        let Some(lamp) = all.lamp(s.junction, s.north_south, time.elapsed_secs()).map(|l| l as usize) else { continue };
        if look.0 != life.lit[lamp] {
            look.0 = life.lit[lamp].clone();
            light.color = LAMPS[lamp];
        }
        if light.intensity != lumens {
            light.intensity = lumens;
        }
    }
    for &(i, p) in life.signals.iter().filter(|l| near(l.1) && !there.contains(&l.0)) {
        let Some(o) = map.map.objects.get(i) else { continue };
        let turn = crate::sprite::transform(p, o.angle, 0.0).rotation;
        // the arm's way; left of it the street it is over
        let (arm, left) = (turn * Vec3::NEG_Z, turn * Vec3::NEG_X);
        let px = o.size[0] / 128.0;
        // the box: tools/textures/newyork.py, its heights in shapes.rs
        let centre = p + arm * 46.0 * px + Vec3::Y * 0.6;
        let junction = junction(p);
        for (face, edge, target) in [(left, 24.0, left * 0.6 + arm * 0.32), (-arm, 18.0, arm * -0.7 - left * 0.43)] {
            let north_south = face.z.abs() > face.x.abs();
            let Some(lamp) = all.lamp(junction, north_south, time.elapsed_secs()).map(|l| l as usize) else { continue };
            let from = centre + face * (edge * px + 0.012);
            let light = SpotLight { color: LAMPS[lamp], intensity: lumens, range: 2.2, inner_angle: 0.1, outer_angle: 0.55, ..default() };
            commands.spawn((
                InPlay,
                Signal { light: i, north_south, junction },
                light,
                Transform::from_translation(from).looking_at(centre + target - Vec3::Y * 0.6, Vec3::Y),
                Mesh3d(life.lamp.clone()),
                MeshMaterial3d(life.lit[lamp].clone()),
                NotShadowCaster,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traffic_lights_take_turns() {
        let round: Vec<[Lamp; 2]> = (0..44).map(|i| i as f32 / 2.0).map(|t| [lamp_at(t, true), lamp_at(t, false)]).collect();
        assert!(round.iter().all(|l| l.contains(&Lamp::Red)), "one way is always red: {round:?}");
        for way in [0, 1] {
            let secs = |lamp| round.iter().filter(|l| l[way] == lamp).count() as f32 / 2.0;
            assert_eq!([secs(Lamp::Green), secs(Lamp::Yellow), secs(Lamp::Red)], [GREEN, YELLOW, GREEN + YELLOW + 2.0 * CLEAR]);
        }
    }
}
