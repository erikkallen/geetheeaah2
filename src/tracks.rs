//! Tyre marks: a wheel sliding sideways (a handbrake skid, a sharp corner) leaves a dark mark
//! under the rear wheels, hard braking short straight ones under all four. Only on hard ground
//! (road, crossing, garage, sidewalk; not grass, sand or water). Each mark is a short quad that
//! fades out; there are at most `max` (the oldest go first). All marks are one mesh with one
//! material, rebuilt each frame: one draw call. Numbers: assets/defs/tracks.json.
//!
//! vehicles.rs fills in `Tyres` for every car (AI traffic too); `marking` says which wheels
//! leave marks, and so when the tyres screech.
//!
//! Footprints are marks too (`tread`): whoever walks through a `Puddle` (blood by a body, oil by a
//! burnt-out car), over a garage's oily floor or through mud leaves a few, fainter every step.

use crate::AppState;
use crate::common::{Car, Dead, InPlay, Walk, forward, right};
use crate::editor::MapRes;
use crate::map::{Map, Surface, TOP};
use crate::schedule::Stage;
use crate::shapes::PERSON_LIFT;
use crate::vehicles::Tyres;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::VecDeque;

/// Over the road, under the cars (their sprites are 0.04 up).
const LIFT: f32 = 0.01;

pub struct TracksPlugin;

impl Plugin for TracksPlugin {
    fn build(&self, app: &mut App) {
        let defs: TrackDefs = crate::defs::settings(crate::defs::DEFS_DIR, "tracks.json", "tracks").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .init_resource::<Marks>()
            .add_systems(OnEnter(AppState::Play), setup)
            .add_systems(Update, (lay, tread, draw).chain().in_set(Stage::Effects));
    }
}

/// The "tracks" section of assets/defs/tracks.json.
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct TrackDefs {
    /// Sideways sliding faster than this (cells/s) marks the rear wheels.
    pub slide: f32,
    /// So does a turn pulling harder than this (speed x turn rate, cells/s²).
    pub corner: f32,
    /// Braking faster than this (cells/s) marks all four wheels.
    pub brake_speed: f32,
    /// Seconds a mark takes to fade away.
    pub fade: f32,
    /// Most marks at once.
    pub max: usize,
    /// Mark width and the length of one piece (cells).
    pub width: f32,
    pub piece: f32,
    /// Darkest colour (rgba, fresh).
    pub colour: [f32; 4],
    pub prints: PrintDefs,
    /// Atlas tiles on plain ground that are soft (grass, sand, dirt, fields): no marks.
    pub soft_tiles: Vec<u16>,
}

/// Footprints.
#[derive(Deserialize, Clone, Debug)]
pub struct PrintDefs {
    /// How many someone leaves after stepping in something.
    pub steps: u32,
    /// Their size, and how far left and right of the middle the feet come down (cells).
    pub length: f32,
    pub width: f32,
    pub apart: f32,
    /// Colours (rgba, the first print).
    pub blood: [f32; 4],
    pub oil: [f32; 4],
    pub mud: [f32; 4],
    /// Atlas tiles that are mud.
    pub mud_tiles: Vec<u16>,
}

/// What sticks to people's soles.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dirt {
    Blood,
    Oil,
    Mud,
}

/// Something wet on the ground around the entity's `Transform`, this far (cells).
#[derive(Component, Clone, Copy, Debug)]
pub struct Puddle {
    pub of: Dirt,
    pub radius: f32,
}

/// How far from the middle of a garage's floor its oil stains reach (cells).
const GARAGE_OIL: f32 = 0.2;

/// Which wheels leave marks (rear, front): the rear ones when sliding or cornering hard, all
/// of them when braking hard. A screech plays while either is on.
pub fn marking(t: &Tyres, speed: f32, d: &TrackDefs) -> (bool, bool) {
    let brake = t.braking && speed > d.brake_speed;
    (brake || t.slide > d.slide || t.corner > d.corner, brake)
}

/// One piece of a mark, from `a` to `b` on the ground, laid at game time `born`.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub a: Vec3,
    pub b: Vec3,
    pub born: f32,
    /// Rgba, fresh.
    pub colour: [f32; 4],
    pub width: f32,
}

/// Every mark, oldest first, and where each car's wheels last laid one.
#[derive(Resource, Default)]
pub struct Marks {
    pub marks: VecDeque<Mark>,
    last: HashMap<Entity, [Option<Vec3>; 4]>,
}

impl Marks {
    /// Whether `car`'s wheels are laying marks right now (`marking`, on hard ground): it screeches.
    pub fn laying(&self, car: Entity) -> bool {
        self.last.contains_key(&car)
    }

    /// Adds a mark, dropping the oldest beyond `max`.
    pub fn push(&mut self, m: Mark, max: usize) {
        self.marks.push_back(m);
        while self.marks.len() > max {
            self.marks.pop_front();
        }
    }

    /// Drops the marks `fade` seconds old or older at time `now`.
    pub fn fade(&mut self, now: f32, fade: f32) {
        while self.marks.front().is_some_and(|m| now - m.born >= fade) {
            self.marks.pop_front();
        }
    }
}

/// How dark a mark of `age` seconds is (1 fresh .. 0 gone): full for the first half, then fading.
fn strength(age: f32, fade: f32) -> f32 {
    ((fade - age) / (fade * 0.5)).clamp(0.0, 1.0)
}

/// Whether the ground under (x, z), with the floor at `y`, takes marks.
pub(crate) fn hard(map: &Map, x: f32, y: f32, z: f32, soft: &[u16]) -> bool {
    let Some(b) = map.blocks.get(&[x.floor() as i32, (y - 0.01).floor() as i32, z.floor() as i32]) else { return false };
    match b.surface {
        Surface::Road | Surface::Crossing | Surface::Garage => true,
        Surface::Water => false,
        Surface::Ground => b.faces[TOP].is_some_and(|t| !soft.contains(&t.index)),
    }
}

#[derive(Component)]
struct TrackMesh;

fn setup(mut commands: Commands, mut marks: ResMut<Marks>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    *marks = Marks::default();
    let material = StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Blend, cull_mode: None, ..default() };
    commands.spawn((
        TrackMesh,
        InPlay,
        Mesh3d(meshes.add(build(&marks, 0.0, 1.0))),
        MeshMaterial3d(materials.add(material)),
        Transform::default(),
        Visibility::Hidden,
    ));
}

/// Lays marks under the wheels that slide, and forgets faded ones.
fn lay(
    time: Res<Time>,
    defs: Res<TrackDefs>,
    map: Res<MapRes>,
    mut marks: ResMut<Marks>,
    cars: Query<(Entity, &Car, &Tyres), Without<crate::sim_area::Frozen>>,
) {
    let now = time.elapsed_secs();
    let d = &*defs;
    let mut last = std::mem::take(&mut marks.last);
    let mut seen = HashMap::new();
    for (e, c, t) in &cars {
        let (rear, front) = marking(t, c.speed(), d);
        let mut ends = last.remove(&e).unwrap_or_default();
        let (f, r) = (forward(c.heading), right(c.heading));
        // a motorbike has one wheel per axle: the left one
        let wheels = if t.wheels[0] == t.wheels[1] { [0, 2].as_slice() } else { [0, 1, 2, 3].as_slice() };
        for &i in wheels {
            let w = t.wheels[i];
            let p = (c.pos.xz() + r * w.x + f * w.y).extend(c.pos.y + LIFT).xzy();
            let on = if i < 2 { rear } else { front } && hard(&map.map, p.x, c.pos.y, p.z, &d.soft_tiles);
            ends[i] = match ends[i] {
                Some(a) if on && a.distance(p) >= d.piece => {
                    marks.push(Mark { a, b: p, born: now, colour: d.colour, width: d.width }, d.max);
                    Some(p)
                }
                Some(a) if on => Some(a),
                _ if on => Some(p),
                _ => None,
            };
        }
        if ends.iter().any(Option::is_some) {
            seen.insert(e, ends);
        }
    }
    marks.last = seen;
    marks.fade(now, d.fade);
}

/// Footprints, one each time a foot comes down (every other frame of the walk cycle), of
/// whoever stepped in something a moment ago.
fn tread(
    time: Res<Time>,
    defs: Res<TrackDefs>,
    map: Res<MapRes>,
    mut marks: ResMut<Marks>,
    walkers: Query<(Entity, &Walk, &Transform), (Without<Dead>, Without<crate::sim_area::Frozen>)>,
    puddles: Query<(&Puddle, &Transform)>,
    // per walker: the steps they've taken, and what's on their soles for how many more
    mut soles: Local<HashMap<Entity, (u32, Option<(Dirt, u32)>)>>,
) {
    let (d, map) = (&defs.prints, &map.map);
    let mut last = std::mem::take(&mut *soles);
    for (e, w, t) in &walkers {
        let step = (w.walked / (2.0 * crate::player::STRIDE)) as u32;
        let (was, mut on) = last.remove(&e).unwrap_or((step, None));
        if step != was {
            let p = t.translation - Vec3::Y * PERSON_LIFT;
            if let Some(dirt) = stepped_in(map, puddles.iter(), p, &d.mud_tiles) {
                on = Some((dirt, d.steps));
            } else if let Some((dirt, left)) = on {
                let ahead = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();
                let side = Vec3::new(-ahead.z, 0.0, ahead.x) * if step % 2 == 0 { d.apart } else { -d.apart };
                if hard(map, p.x, p.y, p.z, &defs.soft_tiles) {
                    let mut colour = match dirt {
                        Dirt::Blood => d.blood,
                        Dirt::Oil => d.oil,
                        Dirt::Mud => d.mud,
                    };
                    colour[3] *= left as f32 / d.steps as f32;
                    let at = |k: f32| p + side + Vec3::Y * LIFT + ahead * d.length * k;
                    // the heel and the sole
                    for (a, b, width) in [(-0.5, -0.22, d.width * 0.8), (-0.08, 0.5, d.width)] {
                        marks.push(Mark { a: at(a), b: at(b), born: time.elapsed_secs(), colour, width }, defs.max);
                    }
                }
                on = (left > 1).then_some((dirt, left - 1));
            }
        }
        soles.insert(e, (step, on));
    }
}

/// What someone at `p` (their feet) stands in.
fn stepped_in<'a>(map: &Map, puddles: impl Iterator<Item = (&'a Puddle, &'a Transform)>, p: Vec3, mud: &[u16]) -> Option<Dirt> {
    let mut near = puddles.filter(|(q, t)| (t.translation.y - p.y).abs() < 0.3 && t.translation.xz().distance(p.xz()) < q.radius);
    if let Some((q, _)) = near.next() {
        return Some(q.of);
    }
    let b = map.blocks.get(&[p.x.floor() as i32, (p.y - 0.01).floor() as i32, p.z.floor() as i32])?;
    if b.surface == Surface::Garage {
        return ((p.xz() - p.xz().floor()).distance(Vec2::splat(0.5)) < GARAGE_OIL).then_some(Dirt::Oil);
    }
    b.faces[TOP].is_some_and(|t| mud.contains(&t.index)).then_some(Dirt::Mud)
}

/// The marks as one mesh: a quad per piece, its alpha fading with age.
fn build(marks: &Marks, now: f32, fade: f32) -> Mesh {
    let n = marks.marks.len();
    let (mut pos, mut col, mut idx) = (Vec::with_capacity(n * 4), Vec::with_capacity(n * 4), Vec::with_capacity(n * 6));
    for m in &marks.marks {
        let along = (m.b - m.a).xz().normalize_or_zero();
        let across = Vec3::new(-along.y, 0.0, along.x) * m.width / 2.0;
        let colour = m.colour;
        let c = [colour[0], colour[1], colour[2], colour[3] * strength(now - m.born, fade)];
        let b = pos.len() as u32;
        pos.extend([m.a - across, m.a + across, m.b + across, m.b - across].map(|p| p.to_array()));
        col.extend([c; 4]);
        idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    let v = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; v])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

fn draw(
    time: Res<Time>,
    defs: Res<TrackDefs>,
    marks: Res<Marks>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut track: Query<(&Mesh3d, &mut Visibility), With<TrackMesh>>,
) {
    let Ok((mesh, mut vis)) = track.single_mut() else { return };
    let shown = !marks.marks.is_empty();
    vis.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    // ponytail: rebuilt every frame while there are marks (at most `max` quads: cheap)
    if shown {
        let _ = meshes.insert(&mesh.0, build(&marks, time.elapsed_secs(), defs.fade));
    }
}
