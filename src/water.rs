//! Water: swimming near land, the shark further out, and cars going under. Numbers in
//! assets/defs/water.json.
//!
//! - Shallow is water within `shallow` cells of land; the rest is deep, and so is the open sea
//!   where the map has no tiles any more. `Shore` holds the distance to land, worked out once when
//!   play starts (the map only changes in the editor); deep water is drawn a bit darker.
//! - The player in the water has `Swimming`, and `Sinking` too: that is what keeps weapons,
//!   fists, pickups, car doors and walking off (their queries skip it). You climb out wherever the
//!   ground is a step (`PERSON_STEP`) up at most.
//! - In deep water a shark circles closer and closer; after `shark_after` seconds, or `shark_beyond`
//!   cells from land, it comes for you. Back in shallow water before it bites, it leaves.
//! - A `Sinking` car goes under in `sink` seconds. Whoever drives it can get out until then (E,
//!   player.rs), or drowns with it.

use crate::AppState;
use crate::common::{Car, Driving, Health, InPlay, PERSON_HEIGHT, PERSON_RADIUS, PERSON_STEP, Player, Sinking, blocking_cars, forward, movement, person_outline, right, slide};
use crate::damage::{Anim, VehicleDamage, sheet};
use crate::editor::MapRes;
use crate::hints::{HintSettings, Hints};
use crate::map::{Map, Surface};
use crate::player::{RUN_KEYS, Stamina, StaminaDefs, walk_dir};
use crate::schedule::Stage;
use crate::shapes::{self, CAR_LIFT, PERSON_LIFT};
use crate::sprite;
use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::math::Affine2;
use bevy::prelude::*;
use serde::Deserialize;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        let defs: WaterDefs = crate::defs::settings(crate::defs::DEFS_DIR, "water.json", "water").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .add_systems(OnEnter(AppState::Play), survey)
            .add_systems(Update, swim.in_set(Stage::Input).run_if(resource_exists::<Shore>))
            .add_systems(Update, (sink, shark).chain().in_set(Stage::Damage).run_if(resource_exists::<Shore>))
            .add_systems(Update, waves.in_set(Stage::Presentation).run_if(resource_exists::<Waves>))
            // after player.rs has set the walking pose (Effects)
            .add_systems(Update, swim_pose.in_set(Stage::Presentation));
    }
}

/// The "water" section of assets/defs/water.json. Distances in cells, speeds in cells per second.
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct WaterDefs {
    /// Water this close to land is shallow.
    pub shallow: f32,
    pub swim: f32,
    /// With the run key, on stamina.
    pub swim_fast: f32,
    /// Seconds in deep water until the shark attacks; or at once this far from land.
    pub shark_after: f32,
    pub shark_beyond: f32,
    /// Seconds a car takes to go under.
    pub sink: f32,
}

/// Distances to land are worked out up to here; further is all the same.
const FAR: f32 = 6.0;
/// The darker deep is drawn this many cells past the map's edges.
const MARGIN: i32 = 12;
/// How dark the deep gets, over `DARKENS_OVER` cells around where it starts.
const DEEP_ALPHA: f32 = 0.4;
const DARKENS_OVER: f32 = 1.6;
/// Heights above the water, so nothing drawn on it fights for the same depth.
const WAVES_Y: f32 = 0.0015;
const FOAM_Y: f32 = 0.0028;
const DEEP_Y: f32 = 0.004;
const SHADOW_Y: f32 = 0.007;
const RIPPLE_Y: f32 = 0.010;
const JAWS_Y: f32 = 0.012;
const BLOOD_Y: f32 = 0.014;
const SPLASH_Y: f32 = 0.15;

/// The moving water's frames per second, how many there are (a loop), and in how many columns.
const WAVES_FPS: f32 = 6.0;
const WAVES_FRAMES: usize = 16;
const WAVES_COLUMNS: usize = 4;
/// How far the foam's image reaches from the shore (cells).
const FOAM_WIDE: f32 = 0.25;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Column {
    /// No blocks at all: open sea.
    Empty,
    Land,
    Water,
}

/// How far every grid point is from land.
#[derive(Resource)]
pub struct Shore {
    lo: IVec2,
    /// Cells; there is one more grid point each way.
    size: IVec2,
    columns: Vec<Column>,
    dist: Vec<f32>,
    /// Height of the (lowest) water.
    level: f32,
    /// Position, angle and half size of the hull of every boat.
    boats: Vec<(Vec2, f32, Vec2)>,
}

/// Whether a swimmer at `q` touches this boat.
fn in_boat(&(at, angle, half): &(Vec2, f32, Vec2), q: Vec2) -> bool {
    let d = q - at;
    d.dot(right(angle)).abs() < half.x + PERSON_RADIUS && d.dot(forward(angle)).abs() < half.y + PERSON_RADIUS
}

impl Shore {
    /// `None`: a map without water.
    pub fn new(map: &Map) -> Option<Shore> {
        let water = map.blocks.iter().filter(|(_, b)| b.surface == Surface::Water);
        let level = water.map(|(k, b)| k[1] as f32 + b.max_height()).reduce(f32::min)?;
        let (lo, hi) = map.block_bounds()?;
        let (lo, size) = (lo.xz() - MARGIN, (hi - lo).xz() + 1 + 2 * MARGIN);
        // the hull is a bit narrower than its image (tools/textures/vehicles.py)
        let boats = map.objects.iter().filter(|o| o.sprite.starts_with("boat_"));
        let boats = boats.map(|o| (Vec2::new(o.pos[0], o.pos[2]), o.angle, Vec2::new(o.size[0] * 0.36, o.size[1] * 0.48))).collect();
        let points = ((size.x + 1) * (size.y + 1)) as usize;
        let mut s = Shore { lo, size, columns: vec![Column::Empty; (size.x * size.y) as usize], dist: vec![FAR; points], level, boats };
        for (&[x, _, z], b) in &map.blocks {
            let i = s.cell(IVec2::new(x, z)).unwrap();
            if b.surface == Surface::Water {
                s.columns[i] = Column::Water;
            } else if s.columns[i] == Column::Empty {
                s.columns[i] = Column::Land;
            }
        }
        // from every land cell with water or sea around it, to the grid points around
        let r = FAR as i32;
        for c in (0..size.y).flat_map(|z| (0..size.x).map(move |x| IVec2::new(x, z))) {
            let land = |c: IVec2| s.cell(c + lo).is_some_and(|i| s.columns[i] == Column::Land);
            if !land(c) || (-1..=1).all(|z| (-1..=1).all(|x| land(c + IVec2::new(x, z)))) {
                continue;
            }
            for z in (c.y - r).max(0)..=(c.y + 1 + r).min(size.y) {
                for x in (c.x - r).max(0)..=(c.x + 1 + r).min(size.x) {
                    let p = IVec2::new(x, z);
                    let d = (p - p.clamp(c, c + 1)).as_vec2().length();
                    let at = &mut s.dist[(z * (size.x + 1) + x) as usize];
                    *at = at.min(d);
                }
            }
        }
        Some(s)
    }

    fn cell(&self, c: IVec2) -> Option<usize> {
        let c = c - self.lo;
        (c.cmpge(IVec2::ZERO).all() && c.cmplt(self.size).all()).then(|| (c.y * self.size.x + c.x) as usize)
    }

    /// Cells from (x, z) to the nearest land, for a point on the water; `FAR` at most.
    pub fn off(&self, p: Vec2) -> f32 {
        let c = p.floor().as_ivec2();
        if self.cell(c).is_none() {
            return FAR;
        }
        let (f, c) = (p - p.floor(), c - self.lo);
        let i = (c.y * (self.size.x + 1) + c.x) as usize;
        let row = |i: usize| self.dist[i].lerp(self.dist[i + 1], f.x);
        row(i).lerp(row(i + self.size.x as usize + 1), f.y)
    }

    /// Open sea: no tiles here.
    fn open(&self, p: Vec2) -> bool {
        self.cell(p.floor().as_ivec2()).is_none_or(|i| self.columns[i] == Column::Empty)
    }

    /// The moving water over every water tile of `map` and the open sea around, and the foam where
    /// it meets land. Each cell is a quarter of a frame, the foam's image is a cell long.
    fn waves_meshes(&self, map: &Map) -> [Mesh; 2] {
        let (mut water, mut foam) = (Quads::default(), Quads::default());
        let tiles = map.blocks.iter().filter(|(_, b)| b.surface == Surface::Water).map(|(k, b)| (IVec2::new(k[0], k[2]), k[1] as f32 + b.max_height()));
        let cells = (0..self.size.y).flat_map(|z| (0..self.size.x).map(move |x| IVec2::new(x, z) + self.lo));
        let sea = cells.filter(|&c| self.cell(c).is_some_and(|i| self.columns[i] == Column::Empty)).map(|c| (c, self.level));
        for (c, y) in tiles.chain(sea) {
            let (at, uv) = (c.as_vec2(), c.rem_euclid(IVec2::splat(2)).as_vec2() / 2.0);
            // (a hair inside its quarter: nothing of the next frame shows)
            let near = |v: f32| 0.0002 + v * 0.4996;
            let corner = |dx: f32, dz: f32| ((at + Vec2::new(dx, dz)).extend(y + WAVES_Y).xzy(), uv + Vec2::new(near(dx), near(dz)));
            water.push([corner(0.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0), corner(1.0, 0.0)]);
            for out in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                if self.cell(c + out).is_none_or(|i| self.columns[i] != Column::Land) {
                    continue;
                }
                let (out, middle) = (out.as_vec2(), at + 0.5);
                // from the shore into the water, and along it
                let along = out.perp();
                let corner = |u: f32, v: f32| {
                    let p = middle + out * (0.5 - v * FOAM_WIDE) + along * (u - 0.5);
                    (p.extend(y + FOAM_Y).xzy(), Vec2::new(u, 0.002 + v * 0.996))
                };
                foam.push([corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0), corner(0.0, 0.0)]);
            }
        }
        [water.mesh(), foam.mesh()]
    }

    /// A see-through dark sheet over the deep water; near black under a `grey` sky (`Level::grey`),
    /// where the water is darker than the blue at night.
    fn deep_mesh(&self, shallow: f32, grey: f32) -> Mesh {
        let w = self.size.x + 1;
        let (mut pos, mut colour, mut idx) = (vec![], vec![], vec![]);
        for (i, d) in self.dist.iter().enumerate() {
            let i = i as i32;
            pos.push([(self.lo.x + i % w) as f32, self.level + DEEP_Y, (self.lo.y + i / w) as f32]);
            let k = ((d - shallow) / DARKENS_OVER + 0.5).clamp(0.0, 1.0);
            let blue = 1.0 - 0.9 * grey;
            colour.push([0.0, 0.03 * blue, 0.12 * blue, k * DEEP_ALPHA]);
        }
        for (i, _) in self.columns.iter().enumerate().filter(|(_, c)| **c != Column::Land) {
            let (x, z) = (i as i32 % self.size.x, i as i32 / self.size.x);
            let a = (z * w + x) as u32;
            let (b, c, d) = (a + 1, a + w as u32, a + w as u32 + 1);
            if [a, b, c, d].iter().any(|&v| colour[v as usize][3] > 0.0) {
                idx.extend([a, c, b, b, c, d]);
            }
        }
        let up = vec![[0.0, 1.0, 0.0]; pos.len()];
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, up)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colour)
            .with_inserted_indices(Indices::U32(idx))
    }
}

/// For src/checks: the cells with moving water, and how many of their sides have foam.
#[cfg(test)]
pub fn waves_count(map: &Map) -> (std::collections::HashSet<(i32, i32)>, usize) {
    let [water, foam] = Shore::new(map).unwrap().waves_meshes(map);
    let at = |m: &Mesh| m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().chunks(4).map(|q| (q[0][0].floor() as i32, q[0][2].floor() as i32)).collect::<Vec<_>>();
    (at(&water).into_iter().collect(), at(&foam).len())
}

/// Flat quads facing up, each four corners (anticlockwise from above) with where in the image.
#[derive(Default)]
struct Quads(Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>);

impl Quads {
    fn push(&mut self, corners: [(Vec3, Vec2); 4]) {
        let i = self.0.len() as u32;
        self.0.extend(corners.map(|c| c.0.to_array()));
        self.1.extend(corners.map(|c| c.1.to_array()));
        self.2.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; self.0.len()])
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.0)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.1)
            .with_inserted_indices(Indices::U32(self.2))
    }
}

/// The materials of the moving water and its foam, and the frame they show.
#[derive(Resource)]
struct Waves {
    water: Handle<StandardMaterial>,
    foam: Handle<StandardMaterial>,
    frame: usize,
}

/// The waves roll: the next frame of both images. As dark and shiny as the map in the rain.
fn waves(time: Res<Time>, mut w: ResMut<Waves>, map: Option<Res<crate::editor::MapMaterial>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let frame = (time.elapsed_secs() * WAVES_FPS) as usize % WAVES_FRAMES;
    if frame == w.frame {
        return;
    }
    w.frame = frame;
    let map = map.and_then(|m| materials.get(&m.0)).map(|m| (m.base_color, m.perceptual_roughness));
    let at = Vec2::new((frame % WAVES_COLUMNS) as f32, (frame / WAVES_COLUMNS) as f32) / WAVES_COLUMNS as f32;
    let water = Affine2::from_scale_angle_translation(Vec2::splat(1.0 / WAVES_COLUMNS as f32), 0.0, at);
    let foam = Affine2::from_scale_angle_translation(Vec2::new(1.0, 1.0 / WAVES_FRAMES as f32), 0.0, Vec2::new(0.0, frame as f32 / WAVES_FRAMES as f32));
    for (material, part) in [(&w.water, water), (&w.foam, foam)] {
        let Some(mut m) = materials.get_mut(material) else { continue };
        m.uv_transform = part;
        if let Some((colour, rough)) = map {
            (m.base_color, m.perceptual_roughness) = (colour, rough);
        }
    }
}

/// A sprite sheet ready to draw: its frames and material.
type Look = (Vec<Handle<Mesh>>, Handle<StandardMaterial>);

/// What is drawn on the water.
#[derive(Resource)]
pub struct Art {
    ripple: Look,
    splash: Look,
    bubbles: Look,
    blood: Look,
    jaws: Look,
    fin: Look,
    /// The shark's body under the surface.
    shadow: Look,
}

/// Play starts: how far is land everywhere, and the deep drawn darker.
fn survey(mut commands: Commands, map: Res<MapRes>, level: Res<crate::levels::Level>, defs: Res<WaterDefs>, assets: Res<AssetServer>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let Some(shore) = Shore::new(&map.map) else {
        commands.remove_resource::<Shore>();
        commands.remove_resource::<Waves>();
        return;
    };
    let [water, foam] = ["", "_foam"].map(|part| {
        // (no frame yet: `waves` picks the first)
        materials.add(StandardMaterial { uv_transform: Affine2::from_scale(Vec2::splat(1.0 / WAVES_FRAMES as f32)), ..sprite::material(assets.load(format!("textures/{}{part}.png", level.water))) })
    });
    for (mesh, material) in shore.waves_meshes(&map.map).into_iter().zip([&water, &foam]) {
        commands.spawn((InPlay, Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), Transform::default(), NotShadowCaster));
    }
    commands.insert_resource(Waves { water, foam, frame: usize::MAX });
    let clear = StandardMaterial { alpha_mode: AlphaMode::Blend, unlit: true, ..default() };
    commands.spawn((InPlay, Mesh3d(meshes.add(shore.deep_mesh(defs.shallow, level.grey))), MeshMaterial3d(materials.add(clear.clone())), Transform::default(), NotShadowCaster, NotShadowReceiver));
    let mut look = |name: &str, size: f32, n: usize| (sheet(&mut meshes, size, size, n), materials.add(sprite::material(assets.load(format!("textures/{name}.png")))));
    let (ripple, splash, bubbles) = (look("ripple", 0.6, 4), look("splash", 1.0, 4), look("bubbles", 0.5, 4));
    let (blood, jaws) = (look("blood_1", 1.5, 1), look("shark_jaws", 0.8, 4));
    let shark = assets.load("textures/shark.png");
    let fin = (vec![meshes.add(shapes::fin())], materials.add(sprite::material(shark.clone())));
    let shadow = StandardMaterial { base_color: Color::srgba(0.1, 0.15, 0.3, 0.6), base_color_texture: Some(shark), ..clear };
    let shadow = (vec![meshes.add(sprite::quad(48.0 * sprite::PX, 112.0 * sprite::PX, 0.0, 1.0))], materials.add(shadow));
    commands.insert_resource(Art { ripple, splash, bubbles, blood, jaws, fin, shadow });
    commands.insert_resource(shore);
}

/// `look` played `times` over at `fps` where `at` is, then gone.
fn play(commands: &mut Commands, look: &Look, fps: f32, times: usize, at: Vec3) {
    let frames: Vec<_> = look.0.iter().cycle().take(look.0.len() * times).cloned().collect();
    commands.spawn((InPlay, Mesh3d(frames[0].clone()), MeshMaterial3d(look.1.clone()), Transform::from_translation(at), NotShadowCaster, Anim::new(frames, fps, 0.0, true)));
}

/// The player, in the water.
#[derive(Component, Default)]
pub struct Swimming {
    /// Distance swum: the stroke, and a ripple (and its sound) every so often.
    pub swum: f32,
    /// Seconds in deep water; runs back in shallow water.
    pub deep: f32,
    /// Being eaten: seconds in.
    pub bite: Option<f32>,
}

/// Distance per frame of the stroke, and per ripple left behind.
const STROKE: f32 = 0.1;
pub const RIPPLE_EVERY: f32 = 0.2;

/// The movement keys in the water: slower than on foot, faster with the run key while there is
/// stamina. Out of it as soon as there is ground underfoot.
#[allow(clippy::too_many_arguments)]
fn swim(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    map: Res<MapRes>,
    defs: Res<WaterDefs>,
    stamina_defs: Res<StaminaDefs>,
    shore: Res<Shore>,
    art: Res<Art>,
    cars: Query<&Car, Without<Sinking>>,
    player: Single<(Entity, &mut Player, &mut Transform, &mut Stamina, &mut Swimming)>,
    settings: Res<HintSettings>,
    mut hints: ResMut<Hints>,
) {
    let (e, mut p, mut t, mut stamina, mut s) = player.into_inner();
    if s.bite.is_some() {
        return;
    }
    let map = &map.map;
    if !shore.open(p.pos.xz()) && !map.water_at(p.pos.x, p.pos.y, p.pos.z, PERSON_HEIGHT, PERSON_STEP) {
        commands.entity(e).remove::<(Swimming, Sinking)>();
        return;
    }
    if settings.enabled {
        hints.first("swim");
    }
    let dt = time.delta_secs();
    let dir = walk_dir(movement(&keys));
    let fast = stamina.step(&stamina_defs.player, dir != Vec2::ZERO && keys.any_pressed(RUN_KEYS), dt);
    if dir != Vec2::ZERO {
        p.heading = dir.x.atan2(-dir.y);
        let step = dir * if fast { defs.swim_fast } else { defs.swim } * dt;
        // moored boats don't stop anyone on the map (no radius), but nobody swims through one
        let boat = |q: Vec2| shore.boats.iter().any(|b| in_boat(b, q));
        let here = p.pos.xz();
        let along = [step, Vec2::new(step.x, 0.0), Vec2::new(0.0, step.y)];
        let step = if boat(here) { step } else { along.into_iter().find(|s| !boat(here + *s)).unwrap_or(Vec2::ZERO) };
        let from = p.pos;
        let outline = person_outline();
        let to = p.pos + Vec3::new(step.x, 0.0, step.y);
        // out to sea the map has no floor to swim over (which is a wall for `slide`)
        let mut sea = false;
        let free = outline.iter().all(|o| {
            let open = shore.open(to.xz() + *o);
            sea |= open;
            open || map.ground_at(to.x + o.x, to.y, to.z + o.y, PERSON_HEIGHT, PERSON_STEP).is_some()
        });
        if sea && free {
            p.pos = to;
        } else {
            let cars: Vec<&Car> = cars.iter().collect();
            if let Some((next, floor)) = slide(map, blocking_cars(map, &cars, p.pos, &outline), p.pos, step, &outline) {
                p.pos = next.with_y(floor);
            }
        }
        let before = s.swum;
        s.swum += p.pos.xz().distance(from.xz());
        if (s.swum / RIPPLE_EVERY).floor() != (before / RIPPLE_EVERY).floor() {
            play(&mut commands, &art.ripple, 5.0, 1, from + Vec3::Y * RIPPLE_Y);
        }
    }
    *t = sprite::transform(p.pos, p.heading, PERSON_LIFT);
}

/// The swimming pose instead of the walking one; back on land player.rs sets that again.
fn swim_pose(
    player: Single<(&Swimming, &mut Mesh3d)>,
    look: Option<Res<crate::character::PlayerLook>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pose: Local<Option<(f32, [Handle<Mesh>; 4])>>,
) {
    let (s, mut mesh) = player.into_inner();
    let half = look.map_or(shapes::BODY_HALF, |l| crate::character::BODY_HALVES[l.body]);
    if pose.as_ref().is_none_or(|p| p.0 != half) {
        *pose = Some((half, [0, 1, 2, 3].map(|i| meshes.add(shapes::swimmer(i, half)))));
    }
    mesh.0 = pose.as_ref().unwrap().1[(s.swum / STROKE) as usize % 4].clone();
}

/// How far a car's nose dips on its way down (radians), and how fast it stops gliding.
const NOSE_DOWN: f32 = 0.3;
const WATER_DRAG: f32 = 3.0;

/// Cars going under: they glide on a bit, nose first, and are gone after `WaterDefs::sink`
/// seconds. The driver still in there drowns: health to 0, and player.rs respawns them.
#[allow(clippy::too_many_arguments)]
fn sink(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<WaterDefs>,
    map: Res<MapRes>,
    art: Res<Art>,
    driving: Res<Driving>,
    mut cars: Query<(Entity, &mut Sinking, &mut Car, &mut Transform, Option<&VehicleDamage>)>,
    mut health: Single<&mut Health, With<Player>>,
) {
    let dt = time.delta_secs();
    for (e, mut s, mut c, mut t, looks) in &mut cars {
        if s.0 == 0.0 {
            play(&mut commands, &art.splash, 8.0, 1, c.pos + Vec3::Y * SPLASH_Y);
            // where it glides to, over it once its roof is under
            play(&mut commands, &art.bubbles, 6.0, (defs.sink * 6.0 / 4.0) as usize + 1, c.pos + Vec3::new(c.vel.x, 0.0, c.vel.y) / WATER_DRAG + Vec3::Y * JAWS_Y);
        }
        s.0 += dt;
        let next = c.pos + Vec3::new(c.vel.x, 0.0, c.vel.y) * dt;
        c.vel *= (-WATER_DRAG * dt).exp();
        if map.map.water_at(next.x, next.y, next.z, PERSON_HEIGHT, PERSON_STEP) {
            c.pos = next;
        }
        let height = looks.map_or(0.2, |l| l.roof()) + CAR_LIFT + 0.01;
        c.pos.y -= height * dt / defs.sink;
        let dip = NOSE_DOWN * (s.0 / defs.sink * std::f32::consts::PI).sin().max(0.0);
        *t = sprite::transform(c.pos, c.heading, CAR_LIFT);
        t.rotate_local_x(-dip);
        if s.0 >= defs.sink {
            commands.entity(e).despawn();
            if driving.0 == Some(e) {
                health.hp = 0.0;
            }
        }
    }
}

/// The shark's fin and the dark shape under it.
#[derive(Component)]
pub struct Shark {
    pub at: Vec2,
    /// Round the swimmer, radians.
    angle: f32,
    /// 0 deep down, 1 at the surface.
    up: f32,
}

/// Its mouth, coming up under the swimmer.
#[derive(Component)]
pub struct Jaws;

/// It circles from this far, down to `CLOSE` when it attacks; speeds in cells per second.
const CIRCLE: f32 = 1.4;
const CLOSE: f32 = 0.6;
const SHARK_SPEED: f32 = 1.6;
const LUNGE_SPEED: f32 = 2.2;
/// It bites from this close.
const BITE_RANGE: f32 = 0.12;
/// The bite, in seconds: the mouth is wide open, closes, is shut, goes down; the end.
const WIDE: f32 = 0.25;
const CLOSES: f32 = 0.7;
const SHUT: f32 = 0.85;
const DIVES: f32 = 1.4;
const EATEN: f32 = 2.0;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn shark(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<WaterDefs>,
    shore: Res<Shore>,
    art: Res<Art>,
    player: Single<(&Player, &mut Health, &mut Visibility, Option<&mut Swimming>)>,
    mut sharks: Query<(Entity, &mut Shark, &mut Transform), Without<Jaws>>,
    mut jaws: Query<(Entity, &mut Transform, &mut Mesh3d), With<Jaws>>,
    settings: Res<HintSettings>,
    mut hints: ResMut<Hints>,
) {
    let dt = time.delta_secs();
    let (p, mut health, mut vis, swimming) = player.into_inner();
    let me = p.pos.xz();
    let (mut deep, mut attack, mut near) = (false, false, 0.0);
    if let Some(mut s) = swimming {
        if let Some(t) = &mut s.bite {
            let before = *t;
            *t += dt;
            let t = *t;
            let now = |at: f32| before < at && t >= at;
            if let Ok((_, mut place, mut mesh)) = jaws.single_mut() {
                let frame = [WIDE, CLOSES, SHUT].iter().filter(|&&at| t >= at).count();
                mesh.0 = art.jaws.0[frame].clone();
                // under the swimmer while open, over them once it closes
                place.translation.y = p.pos.y + if t < CLOSES { JAWS_Y } else { SPLASH_Y / 2.0 };
                let down = ((t - DIVES) / (EATEN - DIVES)).max(0.0);
                place.scale = Vec3::splat((0.3 + t / WIDE * 0.7).min(1.0) * (1.0 - down).max(0.01));
            }
            if now(CLOSES) {
                *vis = Visibility::Hidden;
                play(&mut commands, &art.splash, 6.0, 1, p.pos + Vec3::Y * SPLASH_Y);
                play(&mut commands, &art.blood, 0.1, 1, p.pos + Vec3::Y * BLOOD_Y);
            }
            if now(DIVES) {
                play(&mut commands, &art.splash, 8.0, 1, p.pos + Vec3::Y * JAWS_Y);
            }
            if t >= EATEN {
                health.hp = 0.0; // player.rs: WASTED
            }
            return;
        }
        let off = shore.off(me);
        deep = off > defs.shallow;
        s.deep = (s.deep + if deep { dt } else { -dt }).clamp(0.0, defs.shark_after);
        attack = deep && (s.deep >= defs.shark_after || off > defs.shark_beyond);
        near = s.deep / defs.shark_after;
        if deep && settings.enabled {
            hints.now("shark");
        }
        if deep && sharks.is_empty() {
            let shark = Shark { at: me + forward(p.heading) * CIRCLE, angle: p.heading, up: 0.0 };
            commands
                .spawn((InPlay, shark, Mesh3d(art.fin.0[0].clone()), MeshMaterial3d(art.fin.1.clone()), Transform::from_xyz(0.0, -10.0, 0.0)))
                .with_child((Mesh3d(art.shadow.0[0].clone()), MeshMaterial3d(art.shadow.1.clone()), Transform::from_xyz(0.0, SHADOW_Y, 0.0), NotShadowCaster));
        }
        if attack && let Some((e, ..)) = sharks.iter().find(|(_, k, _)| k.at.distance(me) < BITE_RANGE) {
            commands.entity(e).despawn();
            s.bite = Some(0.0);
            play(&mut commands, &art.splash, 8.0, 1, p.pos + Vec3::Y * RIPPLE_Y);
            let place = sprite::transform(p.pos, p.heading, JAWS_Y).with_scale(Vec3::splat(0.3));
            commands.spawn((InPlay, Jaws, Mesh3d(art.jaws.0[0].clone()), MeshMaterial3d(art.jaws.1.clone()), place, NotShadowCaster));
            return;
        }
    } else {
        // eaten, or something else got them first
        for (e, ..) in &jaws {
            commands.entity(e).despawn();
        }
    }
    for (e, mut k, mut t) in &mut sharks {
        k.up = (k.up + if deep { dt } else { -dt } * 2.0).min(1.0);
        if k.up < 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        let radius = CIRCLE.lerp(CLOSE, near);
        k.angle += SHARK_SPEED / radius * dt;
        let (goal, speed) = if attack { (me, LUNGE_SPEED) } else { (me + forward(k.angle) * radius, SHARK_SPEED * 1.2) };
        let to = goal - k.at;
        k.at += to.clamp_length_max(speed * dt);
        // the nose along the circle, or straight at you
        let along = if attack { to } else { forward(k.angle + std::f32::consts::FRAC_PI_2) };
        *t = sprite::transform(Vec3::new(k.at.x, shore.level, k.at.y), along.x.atan2(-along.y), 0.0).with_scale(Vec3::new(1.0, k.up.max(0.01), 1.0));
    }
}
