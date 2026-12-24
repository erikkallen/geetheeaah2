//! Weather: dry, rain and snow, changing gradually every few minutes of play. Only where the
//! level says so (`levels::Level::weather`: the first city stays sunny); the numbers are in
//! `assets/defs/weather.json`. `WEATHER=rain`, `WEATHER=snow` or
//! `WEATHER=dry` in the environment keeps it so in any level, from the start.
//!
//! - `Weather` is what falls and what lies on the ground: roads get wet and dry up, snow builds
//!   up and melts, on roads the traffic wears it off. Pure numbers, moved on by `Weather::step`.
//! - `Effects` is what the rest of the game reads: grip (vehicles.rs), hurry (pedestrians.rs),
//!   grey and lightning (daynight.rs), thunder (audio.rs).
//! - Drawn: drops and flakes as one mesh around the camera, made each frame; a sheet of snow per
//!   map chunk near the player on whatever lies open to the sky; and the map's own material darker
//!   and shinier when wet, with a sheet of light on the ground in front of neon and lit windows at
//!   night. Nothing falls over the building (or bridge) you're in or under.

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Player, Rng, focus};
use crate::daynight::{TimeOfDay, light_at};
use crate::editor::{MapMaterial, MapRes, MeshView};
use crate::graphics::Graphics;
use crate::levels::Level;
use crate::map::{Block, CORNER_POS, Dir, FULL, Map, NE, NW, SE, SW, Surface, TOP, chunk_cells, chunk_of, chunks_touched};
use crate::schedule::Stage;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use serde::Deserialize;

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        let defs: WeatherDefs = crate::defs::settings(crate::defs::DEFS_DIR, "weather.json", "weather").unwrap_or_else(|e| panic!("{e}"));
        let forced = std::env::var("WEATHER").ok().map(|v| Kind::named(&v).unwrap_or_else(|| panic!("WEATHER={v}: pick dry, rain or snow")));
        app.insert_resource(defs)
            .insert_resource(Forced(forced.filter(|_| !cfg!(test))))
            .init_resource::<Weather>()
            .init_resource::<Effects>()
            .init_resource::<Drawn>()
            .add_systems(OnExit(AppState::Play), leave)
            .add_systems(Update, tick.in_set(Stage::Effects))
            // after the camera and `world::roofs`
            .add_systems(Update, (fall, sheets, wet).in_set(Stage::Presentation).after(crate::camera::follow_camera));
    }
}

/// `WEATHER` in the environment (or a scenario): always this, in any level.
#[derive(Resource, Default, Clone, PartialEq)]
pub struct Forced(pub Option<Kind>);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Kind {
    #[default]
    Dry,
    Rain,
    Snow,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Dry, Kind::Rain, Kind::Snow];

    fn named(name: &str) -> Option<Kind> {
        ["dry", "rain", "snow"].iter().position(|n| *n == name).map(|i| Kind::ALL[i])
    }
}

/// The "weather" section of assets/defs/weather.json. Times in seconds.
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct WeatherDefs {
    pub changes: ChangeDefs,
    pub rain: KindDefs,
    pub snow: KindDefs,
    ground: GroundDefs,
    /// Drops or flakes in the box around the camera (`BOX`) at full strength.
    drops: usize,
    /// Splashes per second in view at full strength.
    splashes: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ChangeDefs {
    /// How often each comes, against each other (of what the level has, and dry).
    dry: f32,
    rain: f32,
    snow: f32,
    /// How long one lasts (random in between), and how long it takes to come up or pass.
    lasts: [f32; 2],
    change: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct KindDefs {
    /// Grip, times this, on a soaked or snowy road (brakes: times its root).
    pub grip: f32,
    /// People walk this many times as fast.
    pub hurry: f32,
    /// How grey and dark the light gets, 0..1.
    grey: f32,
    /// Cells per second.
    falls: f32,
    /// Thunder when it comes down harder than this (0..1), so often.
    thunder_from: f32,
    thunder_every: [f32; 2],
}

#[derive(Deserialize, Clone, Debug)]
struct GroundDefs {
    /// Rain soaks the road in this long; it dries again in `dries`.
    wets: f32,
    dries: f32,
    /// Snow covers the ground in this long, melts in `melts`, or in `washes` when it rains.
    covers: f32,
    melts: f32,
    washes: f32,
    /// Traffic never leaves more than this on the road (0..1), and keeps up this fast.
    road_most: f32,
    road_changes: f32,
}

#[derive(Resource, Default, Clone, PartialEq, Debug)]
pub struct Weather {
    /// What it is turning into, how hard (0..1), and for how much longer.
    pub kind: Kind,
    strength: f32,
    left: f32,
    /// What falls now, 0..1.
    pub rain: f32,
    pub snow: f32,
    /// What lies on the ground: water, snow, and what is left of that on the roads. 0..1.
    pub wet: f32,
    pub white: f32,
    pub slush: f32,
    /// Seconds until the next lightning, and from a flash until its thunder.
    lightning: f32,
    thunder: Option<f32>,
}

/// What the weather does to the rest of the game, new each frame.
#[derive(Resource, Clone, PartialEq, Debug)]
pub struct Effects {
    /// Cars: grip times this, brakes times its root.
    pub grip: f32,
    /// Walkers: speed times this.
    pub hurry: f32,
    /// The light: 0 as ever, 1 as dark and grey as clouds make it; and lightning, 0..1.
    pub grey: f32,
    pub flash: f32,
    /// How wet the map is drawn, 0..1 (`darkened`).
    pub wet: f32,
    /// Thunder, this frame.
    pub thunder: bool,
}

impl Default for Effects {
    fn default() -> Self {
        Effects { grip: 1.0, hurry: 1.0, grey: 0.0, flash: 0.0, wet: 0.0, thunder: false }
    }
}

/// `x` towards `to`, by `by` at most.
fn toward(x: f32, to: f32, by: f32) -> f32 {
    x + (to - x).clamp(-by, by)
}

impl Weather {
    /// The next kind out of `sky` (the level's), not `last` again, and how hard and how long.
    fn turn(&mut self, last: Option<Kind>, sky: &[Kind], c: &ChangeDefs, rng: &mut Rng) {
        let odds = Kind::ALL.map(|k| if Some(k) == last || (k != Kind::Dry && !sky.contains(&k)) { 0.0 } else { [c.dry, c.rain, c.snow][k as usize] });
        let mut at = rng.next() * odds.iter().sum::<f32>();
        self.kind = Kind::ALL.into_iter().zip(odds).find(|(_, o)| { at -= o; at < 0.0 && *o > 0.0 }).map_or(self.kind, |f| f.0);
        self.strength = rng.range(0.5, 1.0);
        self.left = rng.range(c.lasts[0], c.lasts[1]);
    }

    /// `dt` seconds on: what falls comes up or passes in `change` seconds, the ground follows.
    fn step(&mut self, dt: f32, change: f32, d: &WeatherDefs) {
        let g = &d.ground;
        let of = |k| if self.kind == k { self.strength } else { 0.0 };
        (self.rain, self.snow) = (toward(self.rain, of(Kind::Rain), dt / change), toward(self.snow, of(Kind::Snow), dt / change));
        // snow leaves the road damp
        let soaked = self.rain.sqrt().max(self.slush * 0.4);
        self.wet = toward(self.wet, soaked, dt / if soaked > self.wet { g.wets } else { g.dries });
        let gone = if self.rain > 0.0 { self.rain / g.washes } else if self.snow > 0.0 { 0.0 } else { 1.0 / g.melts };
        self.white = (self.white + dt * (self.snow / g.covers - gone)).clamp(0.0, 1.0);
        self.slush = toward(self.slush, self.snow.sqrt() * g.road_most, dt / g.road_changes);
    }

    /// As if it had been like this for a while.
    fn settle(&mut self, d: &WeatherDefs) {
        for _ in 0..400 {
            self.step(1.0, 1.0, d);
        }
    }

    pub fn grip(&self, d: &WeatherDefs) -> f32 {
        let snowy = (self.slush / d.ground.road_most).min(1.0);
        1.0f32.lerp(d.rain.grip, self.wet).min(1.0f32.lerp(d.snow.grip, snowy))
    }

    fn effects(&self, d: &WeatherDefs) -> Effects {
        let most = |rain: f32, snow: f32| (rain * self.rain).max(snow * self.snow);
        Effects { grip: self.grip(d), hurry: 1.0 + most(d.rain.hurry - 1.0, d.snow.hurry - 1.0), grey: most(d.rain.grey, d.snow.grey), wet: step16(self.wet), ..default() }
    }

    /// Lightning now and then while it pours, its thunder a moment later: (a flash starts, thunder).
    fn storm(&mut self, dt: f32, d: &KindDefs, rng: &mut Rng) -> (bool, bool) {
        let thunder = self.thunder.is_some_and(|t| t <= dt);
        self.thunder = self.thunder.filter(|_| !thunder).map(|t| t - dt);
        if self.rain <= d.thunder_from {
            return (false, thunder);
        }
        self.lightning -= dt;
        let flash = self.lightning <= 0.0;
        if flash {
            self.lightning = rng.range(d.thunder_every[0], d.thunder_every[1]);
            self.thunder = Some(rng.range(0.4, 1.8));
        }
        (flash, thunder)
    }
}

/// Its own random numbers (seeded from the game's on arriving in a level), and where that was.
type Sky = (Rng, Option<(String, Forced)>);

#[allow(clippy::too_many_arguments)]
fn tick(time: Res<Time>, defs: Res<WeatherDefs>, level: Res<Level>, forced: Res<Forced>, mut game_rng: ResMut<Rng>, mut w: ResMut<Weather>, mut effects: ResMut<Effects>, mut sky: Local<Sky>) {
    let dt = time.delta_secs();
    let here: Vec<Kind> = level.weather.iter().map(|name| Kind::named(name).unwrap_or_else(|| panic!("levels.json: no weather {name}"))).collect();
    if here.is_empty() && forced.0.is_none() {
        if sky.1.take().is_some() {
            (*w, *effects) = default();
        }
        return;
    }
    let (rng, started) = &mut *sky;
    let start = Some((level.name.clone(), forced.clone()));
    if *started != start {
        *started = start;
        rng.0 = game_rng.0 ^ 0x5EED_0F5C_1E50_0001 | 1;
        game_rng.next();
        *w = Weather { lightning: defs.rain.thunder_every[0] / 2.0, ..default() };
        match forced.0 {
            Some(kind) => (w.kind, w.strength) = (kind, 1.0),
            None => w.turn(None, &here, &defs.changes, rng),
        }
        w.settle(&defs);
    }
    if forced.0.is_none() {
        w.left -= dt;
        if w.left <= 0.0 {
            let last = w.kind;
            w.turn(Some(last), &here, &defs.changes, rng);
        }
    }
    w.step(dt, defs.changes.change, &defs);
    let (flash, thunder) = w.storm(dt, &defs.rain, rng);
    let fading = (effects.flash - dt / 0.35).max(0.0);
    *effects = Effects { flash: if flash { 1.0 } else { fading }, thunder, ..w.effects(&defs) };
}

/// Out of play: the light and the map's material as they were (the sheets are `InPlay`).
fn leave(mut effects: ResMut<Effects>, mut drawn: ResMut<Drawn>, map: Option<Res<MapMaterial>>, materials: Option<ResMut<Assets<StandardMaterial>>>) {
    *effects = default();
    if drawn.wet.0 != 0.0
        && let (Some(map), Some(mut materials)) = (map, materials)
        && let Some(mut m) = materials.get_mut(&map.0)
    {
        soak(&mut m, 0.0, 0.0);
    }
    *drawn = default();
}

/// What is on the screen of it, in this play.
#[derive(Resource, Default)]
struct Drawn {
    /// The drops' mesh, and the materials of the three `SHEETS`.
    drops: Option<Handle<Mesh>>,
    looks: Option<[Handle<StandardMaterial>; 3]>,
    /// Each chunk's sheets.
    chunks: HashMap<(i32, i32), [Option<Entity>; 3]>,
    /// The map and the see-through building they were made for.
    generation: u64,
    view: MeshView,
    /// Wet and night as set on the map's material, in steps.
    wet: (f32, f32),
    /// Light from walls on wet ground, by atlas tile.
    glows: HashMap<u16, Option<[f32; 3]>>,
}

/// The box around the player in which it falls (cells; it repeats, so it is everywhere), and how
/// far under the player's feet it starts.
const BOX: Vec3 = Vec3::new(26.0, 6.5, 16.0);
const UNDER: f32 = 0.5;
/// One pixel of the 8-bit look (cells).
const PIXEL: f32 = 1.0 / 32.0;
/// A streak: how long it shows (seconds of falling), its width as if down on the ground.
const STREAK: f32 = 0.035;
const STREAK_WIDTH: f32 = 0.014;
/// Nothing is drawn this close under the camera (cells).
const CLOSEST: f32 = 2.0;
/// Splashes: how long they last, how wide they get.
const SPLASH_TIME: f32 = 0.3;
const SPLASH_SIZE: f32 = 0.075;

/// Coloured quads without a texture.
#[derive(Default)]
struct Quads {
    pos: Vec<[f32; 3]>,
    colour: Vec<[f32; 4]>,
}

impl Quads {
    fn add(&mut self, corners: [Vec3; 4], colour: [f32; 4]) {
        self.pos.extend(corners.map(|c| c.to_array()));
        self.colour.extend([colour; 4]);
    }

    /// A square or, `round`, a hexagon lying flat.
    fn dot(&mut self, at: Vec3, r: f32, round: bool, colour: [f32; 4]) {
        let p = |x: f32, z: f32| at + Vec3::new(x * r, 0.0, z * r);
        if round {
            self.add([p(-1.0, 0.0), p(1.0, 0.0), p(0.5, -0.87), p(-0.5, -0.87)], colour);
            self.add([p(-0.5, 0.87), p(0.5, 0.87), p(1.0, 0.0), p(-1.0, 0.0)], colour);
        } else {
            self.add([p(-1.0, 1.0), p(1.0, 1.0), p(1.0, -1.0), p(-1.0, -1.0)], colour);
        }
    }

    fn mesh(self) -> Mesh {
        let n = self.pos.len() as u32 / 4;
        let idx = (0..n).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|k| i * 4 + k)).collect();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; self.pos.len()])
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colour)
            .with_inserted_indices(Indices::U32(idx))
    }
}

/// The top block of column (x, z), and its level.
fn top(map: &Map, x: i32, z: i32) -> Option<(i32, &Block)> {
    let (lo, hi) = map.block_bounds()?;
    (lo.y..=hi.y).rev().find_map(|y| Some((y, map.blocks.get(&[x, y, z])?)))
}

/// Drops and flakes in the air, kept between frames.
#[derive(Default)]
struct Air {
    /// Places in the box, 0..1, and each one's own phase.
    seeds: Vec<[f32; 4]>,
    /// How far the wind has blown and how far the drops have fallen.
    blown: Vec3,
    /// Where splashes are, and how old.
    splashes: Vec<(Vec3, f32)>,
    due: f32,
    rng: Rng,
    /// Columns of the building (or bridge) over the player.
    under: HashSet<(i32, i32)>,
    showing: bool,
}

/// Rain and snow in the air, and splashes: one mesh, made anew each frame, only what the camera sees.
#[allow(clippy::too_many_arguments)]
fn fall(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<WeatherDefs>,
    w: Res<Weather>,
    effects: Res<Effects>,
    map: Res<MapRes>,
    view: Res<MeshView>,
    tod: Option<Res<TimeOfDay>>,
    graphics: Option<Res<Graphics>>,
    cam: Option<Single<(&Transform, &Projection), With<Camera3d>>>,
    who: (Single<&Player>, Res<Driving>, Query<&Car>),
    mut drawn: ResMut<Drawn>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut air: Local<Air>,
) {
    let air = &mut *air;
    let amount = w.rain.max(w.snow);
    let Some(cam) = cam else { return };
    if amount == 0.0 && !air.showing {
        return;
    }
    air.showing = amount > 0.0;
    let mesh = drawn.drops.get_or_insert_with(|| {
        let mesh = meshes.add(Quads::default().mesh());
        // over everything else you can see through
        let look = StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, cull_mode: None, depth_bias: 50.0, ..default() };
        commands.spawn((InPlay, Mesh3d(mesh.clone()), MeshMaterial3d(materials.add(look)), Transform::default(), NoFrustumCulling, NotShadowCaster, NotShadowReceiver));
        mesh
    });
    if air.seeds.is_empty() {
        let rng = &mut air.rng;
        rng.0 = 0x5EED;
        air.seeds = (0..defs.drops).map(|_| [rng.next(), rng.next(), rng.next(), rng.next()]).collect();
    }
    if view.is_changed() || air.under.is_empty() != view.see_through.is_empty() {
        air.under = view.see_through.iter().map(|k| (k[0], k[2])).collect();
    }
    let under = |p: Vec3| !air.under.is_empty() && air.under.contains(&(p.x.floor() as i32, p.z.floor() as i32));
    let (dt, now) = (time.delta_secs(), time.elapsed_secs());
    let rainy = w.rain >= w.snow;
    let falls = if rainy { defs.rain.falls } else { defs.snow.falls };
    // the wind turns slowly; rain is too quick to be blown far
    let turn = now * 0.05;
    let wind = Vec3::new(turn.cos() * 0.5 + 0.5, 0.0, turn.sin() * 0.4) * if rainy { 1.0 } else { 0.5 };
    let speed = wind - Vec3::Y * falls;
    air.blown = (air.blown + speed * dt).rem_euclid(BOX);

    let (eye, projection) = *cam;
    let eye = eye.translation;
    let (high, aspect) = match projection {
        Projection::Perspective(p) => ((p.fov / 2.0).tan(), p.aspect_ratio),
        _ => (0.42, 16.0 / 9.0),
    };
    let sees = |p: Vec3| {
        let far = (eye.y - p.y) * high + 0.1;
        // (right in front of the camera they'd be huge)
        eye.y - p.y > CLOSEST && (p.z - eye.z).abs() < far && (p.x - eye.x).abs() < far * aspect
    };
    let feet = focus(&who.0, &who.1, &who.2).y - UNDER;
    let corner = Vec3::new(eye.x, feet + BOX.y / 2.0, eye.z) - BOX / 2.0;
    let night = tod.map_or(0.0, |t| light_at(t.hours).night);
    let light = (1.0 - 0.6 * night + effects.flash).min(1.2);
    let square = graphics.is_some_and(|g| g.eight_bit);
    let lit = |c: [f32; 3], a: f32| [c[0] * light, c[1] * light, c[2] * light, a];

    let mut q = Quads::default();
    let n = (air.seeds.len() as f32 * amount) as usize;
    let view_far = (eye.y - feet) * high + 0.1;
    let shift = (air.blown - corner).rem_euclid(BOX) / BOX;
    for &[x, y, z, own] in &air.seeds[..n] {
        // where it is in the box, the box's edges coming round; most are out of view: out early
        let round = |v: f32| if v >= 1.0 { v - 1.0 } else { v };
        let north = corner.z + round(z + shift.z) * BOX.z;
        if (north - eye.z).abs() > view_far {
            continue;
        }
        let mut p = Vec3::new(corner.x + round(x + shift.x) * BOX.x, corner.y + round(y + shift.y) * BOX.y, north);
        if !sees(p) {
            continue;
        }
        if rainy {
            if under(p) {
                continue;
            }
            let tail = p - speed * STREAK * (0.7 + 0.6 * own);
            // across the way it falls on the screen, as thin near the camera as down there
            let seen = |p: Vec3| (p - eye).xz() / (eye.y - p.y).max(0.1);
            let along = (seen(p) - seen(tail)).normalize_or(Vec2::X);
            let across = Vec3::new(-along.y, 0.0, along.x) * if square { PIXEL * 0.75 } else { STREAK_WIDTH } / 2.0 * (eye.y - p.y) / (eye.y - feet);
            q.add([p - across, p + across, tail + across, tail - across], lit([0.62, 0.72, 0.82], 0.38));
        } else {
            let sway = now * (0.8 + own) + own * 40.0;
            p += Vec3::new(sway.sin(), 0.0, (sway * 0.8).cos()) * 0.08;
            if under(p) {
                continue;
            }
            let r = if square { PIXEL / 2.0 * if own > 0.7 { 2.0 } else { 1.0 } } else { 0.011 + 0.014 * own };
            q.dot(p, r, !square, lit([0.95, 0.96, 1.0], 0.9));
        }
    }

    // splashes on whatever is open to the sky
    air.splashes.iter_mut().for_each(|s| s.1 += dt);
    air.splashes.retain(|s| s.1 < SPLASH_TIME);
    air.due = (air.due + w.rain * defs.splashes * dt).min(20.0);
    while air.due >= 1.0 {
        air.due -= 1.0;
        let far = (eye.y - feet) * high;
        let (x, z) = (eye.x + air.rng.range(-far, far) * aspect, eye.z + air.rng.range(-far, far));
        let (cx, cz) = (x.floor() as i32, z.floor() as i32);
        if air.under.contains(&(cx, cz)) {
            continue;
        }
        if let Some((y, b)) = top(&map.map, cx, cz) {
            air.splashes.push((Vec3::new(x, y as f32 + b.top_height(x - cx as f32, z - cz as f32) + 0.012, z), 0.0));
        }
    }
    for &(at, age) in &air.splashes {
        let k = age / SPLASH_TIME;
        let (r, colour) = (SPLASH_SIZE * (0.25 + 0.75 * k), lit([0.75, 0.84, 0.92], 0.6 * (1.0 - k)));
        if square {
            for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                q.dot(at + Vec3::new(x, 0.0, z) * r, PIXEL / 2.0, false, colour);
            }
        } else {
            let rim = |i: usize, r: f32| {
                let (s, c) = (i as f32 / 8.0 * std::f32::consts::TAU).sin_cos();
                at + Vec3::new(c, 0.0, s) * r
            };
            for i in 0..8 {
                q.add([rim(i, r), rim(i + 1, r), rim(i + 1, r - 0.012), rim(i, r - 0.012)], colour);
            }
        }
    }
    let _ = meshes.insert(&*mesh, q.mesh());
}

/// Snow on the ground, what the traffic leaves of it on the roads, and light on wet ground.
const SHEETS: usize = 3;
/// This many chunks around the player have sheets.
const REACH: i32 = 1;
/// Snow textures repeat after this many cells (tools/textures/weather.py).
const REPEAT: i32 = 4;
/// Heights over the ground: under tyre marks (0.01) and everything that stands there.
const SNOW_Y: f32 = 0.005;
/// How much a full cover hides of what is under it.
const SNOW_ALPHA: f32 = 0.88;
/// Across a road, from one side to the other: how much snow the wheels leave (two lanes,
/// `traffic::LANE` from the middle).
const WORN: [(f32, f32); 9] = [(0.0, 1.0), (0.13, 0.9), (0.22, 0.1), (0.4, 0.1), (0.5, 0.75), (0.6, 0.1), (0.78, 0.1), (0.87, 0.9), (1.0, 1.0)];
/// Light from a wall reaches this far over wet ground (cells).
const GLOW: f32 = 0.95;
/// How bright it is there: (part of the way, of the light).
const POOL: [(f32, f32); 4] = [(0.0, 1.0), (0.35, 0.5), (0.7, 0.13), (1.0, 0.0)];

/// A sheet over the ground: textured, with colour and alpha per corner.
#[derive(Default)]
struct Sheet {
    pos: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colour: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Sheet {
    /// Part of the top of `b` at `k`: corners NW, NE, SE, SW (within the cell), each with its colour.
    fn quad(&mut self, k: [i32; 3], b: &Block, corners: [(f32, f32); 4], colours: [[f32; 4]; 4], lift: f32) {
        let base = self.pos.len() as u32;
        let p = corners.map(|(x, z)| Vec3::new(k[0] as f32 + x, k[1] as f32 + b.top_height(x, z) + lift, k[2] as f32 + z));
        let n = (p[3] - p[0]).cross(p[1] - p[0]).normalize_or(Vec3::Y);
        for i in 0..4 {
            self.pos.push(p[i].into());
            self.normal.push(n.into());
            let uv = |cell: i32, at: f32| (cell.rem_euclid(REPEAT) as f32 + at) / REPEAT as f32;
            self.uv.push([uv(k[0], corners[i].0), uv(k[2], corners[i].1)]);
            self.colour.push(colours[i]);
        }
        // folded like the block's own top (map.rs `add_block`)
        let fold = if b.corners[NW].abs_diff(b.corners[SE]) <= b.corners[NE].abs_diff(b.corners[SW]) { [3, 2, 0, 2, 1, 0] } else { [3, 2, 1, 3, 1, 0] };
        self.idx.extend(fold.map(|i| base + i));
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colour)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// The three sheets of one chunk: over the top of every column but the see-through building's.
/// `glow`: the light a wall with this atlas tile gives.
fn chunk_sheets(map: &Map, chunk: (i32, i32), view: &MeshView, mut glow: impl FnMut(u16) -> Option<[f32; 3]>) -> [Sheet; SHEETS] {
    let mut tops: HashMap<(i32, i32), i32> = default();
    for &[x, y, z] in chunk_cells(map, chunk) {
        let t = tops.entry((x, z)).or_insert(y);
        *t = y.max(*t);
    }
    let under: HashSet<(i32, i32)> = view.see_through.iter().map(|k| (k[0], k[2])).collect();
    let [mut snow, mut slush, mut light] = [(); SHEETS].map(|_| Sheet::default());
    let whole = CORNER_POS.map(|(x, z)| (x as f32, z as f32));
    let white = |a: f32| [1.0, 1.0, 1.0, a];
    let mut tops: Vec<_> = tops.into_iter().filter(|(c, _)| !under.contains(c)).collect();
    tops.sort_unstable();
    for ((x, z), y) in tops {
        let k = [x, y, z];
        let b = &map.blocks[&k];
        if b.surface == Surface::Water || b.faces[TOP].is_none() {
            continue;
        }
        if b.surface.drivable() {
            let road = |d: Dir| (-1..=1).any(|up| map.is_road(IVec3::from(k) + d.step() + IVec3::Y * up));
            let [n, e, s, w] = Dir::ALL.map(road);
            if (n || s) == (e || w) {
                slush.quad(k, b, whole, [white(0.25); 4], SNOW_Y); // a junction: worn all over
            } else {
                for pair in WORN.windows(2) {
                    let ((u0, a0), (u1, a1)) = (pair[0], pair[1]);
                    if n || s {
                        slush.quad(k, b, [(u0, 0.0), (u1, 0.0), (u1, 1.0), (u0, 1.0)], [a0, a1, a1, a0].map(white), SNOW_Y);
                    } else {
                        slush.quad(k, b, [(0.0, u0), (1.0, u0), (1.0, u1), (0.0, u1)], [a0, a0, a1, a1].map(white), SNOW_Y);
                    }
                }
            }
        } else {
            snow.quad(k, b, whole, [white(1.0); 4], SNOW_Y);
        }
        // the wall next to it, a level up, shines on it
        for d in Dir::ALL {
            let s = d.step();
            let wall = map.blocks.get(&[x + s.x, y + 1, z + s.z]);
            let Some([r, g, bl]) = wall.and_then(|w| w.faces[d.rotated(2).face()]).and_then(|t| glow(t.index)) else { continue };
            if b.corners != [FULL; 4] {
                continue;
            }
            // a pool of light: half a disc round the middle of the wall's foot
            let (out, side) = (Vec2::new(-s.x as f32, -s.z as f32) * GLOW, Vec2::new(s.z as f32, -s.x as f32) / 2.0);
            let foot = Vec2::splat(0.5) - out / GLOW / 2.0;
            for i in 0..POOL.len() - 1 {
                for part in 0..6 {
                    let at = |ring: usize, part: i32| {
                        let (s, c) = (part as f32 / 6.0 * std::f32::consts::PI).sin_cos();
                        (foot + (side * c + out * s) * POOL[ring].0).clamp(Vec2::ZERO, Vec2::ONE)
                    };
                    let mut corners = [(i, part), (i + 1, part), (i + 1, part + 1), (i, part + 1)];
                    // clockwise from above, like NW, NE, SE, SW
                    if side.perp_dot(out) < 0.0 {
                        corners.reverse();
                    }
                    let shade = |ring: usize| [r, g, bl].map(|c| c * POOL[ring].1);
                    light.quad(k, b, corners.map(|(ring, part)| at(ring, part).into()), corners.map(|(ring, _)| { let [r, g, b] = shade(ring); [r, g, b, 1.0] }), SNOW_Y + 0.002);
                }
            }
        }
    }
    [snow, slush, light]
}

/// The light a wall tile gives: its neon in its own colour, or its lit windows, as far as it has them.
fn tile_glow(atlas: &Image, tile: u16) -> Option<[f32; 3]> {
    let data = atlas.data.as_ref()?;
    let width = atlas.width() as usize;
    let slot = (crate::map::ATLAS_TILE_PX + 2 * crate::map::ATLAS_GUTTER) as usize;
    let (col, row) = (tile as usize % crate::map::ATLAS_TILES as usize, tile as usize / crate::map::ATLAS_TILES as usize);
    let (mut sum, mut neon, mut glass) = ([0.0f32; 3], 0.0f32, 0.0f32);
    for y in row * slot..(row + 1) * slot {
        for p in data.get((y * width + col * slot) * 4..(y * width + (col + 1) * slot) * 4)?.chunks(4) {
            if crate::daynight::is_one_of(p, &crate::daynight::NEON) {
                (0..3).for_each(|i| sum[i] += p[i] as f32 / 255.0);
                neon += 1.0;
            } else if crate::daynight::is_one_of(p, &crate::daynight::GLASS) {
                glass += 1.0;
            }
        }
    }
    let part = |n: f32, full: f32| (n / (slot * slot) as f32 / full).min(1.0);
    if neon > 0.0 {
        Some(sum.map(|c| (c / neon).powi(2) * 0.25 * part(neon, 0.04)))
    } else if glass > 0.0 {
        Some([1.0, 0.72, 0.35].map(|c| c * 0.15 * part(glass, 0.15)))
    } else {
        None
    }
}

/// The sheets around the player: made one chunk a frame while there is anything on the ground
/// (at once where the map or the see-through building changed), and as thick as it is now.
#[allow(clippy::too_many_arguments)]
fn sheets(
    mut commands: Commands,
    w: Res<Weather>,
    map: Res<MapRes>,
    view: Res<MeshView>,
    tod: Option<Res<TimeOfDay>>,
    assets: Res<AssetServer>,
    atlas: Option<Res<MapMaterial>>,
    images: Option<Res<Assets<Image>>>,
    player: Single<&Player>,
    (driving, cars, mut shown): (Res<Driving>, Query<&Car>, Query<&mut Visibility>),
    mut drawn: ResMut<Drawn>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let night = tod.map_or(0.0, |t| light_at(t.hours).night);
    let amounts = [w.white * SNOW_ALPHA, w.slush * SNOW_ALPHA, w.wet * night];
    if amounts == [0.0; SHEETS] && drawn.chunks.is_empty() {
        return;
    }
    let d = &mut *drawn;
    let looks = d.looks.get_or_insert_with(|| {
        // under tyre marks and the like
        let snow = StandardMaterial { base_color_texture: Some(assets.load("textures/snow.png")), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, reflectance: 0.1, depth_bias: -20.0, base_color: Color::NONE, ..default() };
        let light = StandardMaterial { unlit: true, alpha_mode: AlphaMode::Add, depth_bias: -15.0, base_color: Color::BLACK, ..default() };
        [materials.add(snow.clone()), materials.add(snow), materials.add(light)]
    });
    for (i, a) in amounts.into_iter().enumerate() {
        let a = (a * 64.0).round() / 64.0;
        let colour = if i == 2 { Color::linear_rgb(a, a, a) } else { Color::srgba(1.0, 1.0, 1.0, a) };
        if materials.get(&looks[i]).is_some_and(|m| m.base_color != colour)
            && let Some(mut m) = materials.get_mut(&looks[i])
        {
            m.base_color = colour;
        }
    }
    // an empty sheet costs as much to draw as a thick one
    let vis = amounts.map(|a| if a > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
    for sheets in d.chunks.values() {
        for (e, v) in sheets.iter().zip(vis) {
            if let Some(mut shown) = e.and_then(|e| shown.get_mut(e).ok()) {
                shown.set_if_neq(v);
            }
        }
    }
    let at = focus(&player, &driving, &cars);
    let (cx, cz) = chunk_of(at.x.floor() as i32, at.z.floor() as i32);
    let near = |c: &(i32, i32), by: i32| (c.0 - cx).abs() <= by && (c.1 - cz).abs() <= by;
    let mut old: Vec<(i32, i32)> = Vec::new();
    if d.generation != map.generation {
        old = d.chunks.keys().copied().collect();
        d.generation = map.generation;
    } else if d.view != *view {
        old = chunks_touched(d.view.see_through.symmetric_difference(&view.see_through).copied()).into_iter().filter(|c| d.chunks.contains_key(c)).collect();
    }
    if d.view != *view {
        d.view = view.clone();
    }
    let far: Vec<_> = d.chunks.keys().copied().filter(|c| !near(c, REACH + 1)).collect();
    let none = amounts == [0.0; SHEETS];
    for c in if none { d.chunks.keys().copied().collect() } else { [far, old.clone()].concat() } {
        for e in d.chunks.remove(&c).into_iter().flatten().flatten() {
            commands.entity(e).despawn();
        }
    }
    if none {
        return;
    }
    let mut make: Vec<_> = old.into_iter().filter(|c| near(c, REACH + 1)).collect();
    // the nearest missing one
    let ring = (-REACH..=REACH).flat_map(|x| (-REACH..=REACH).map(move |z| (cx + x, cz + z)));
    make.extend(ring.filter(|c| !d.chunks.contains_key(c)).min_by_key(|c| (c.0 - cx).abs() + (c.1 - cz).abs()));
    let atlas = atlas.and_then(|a| materials.get(&a.0)?.base_color_texture.clone());
    let atlas = atlas.zip(images).and_then(|(a, i)| i.into_inner().get(&a));
    for c in make {
        if d.chunks.contains_key(&c) {
            continue;
        }
        let glow = |tile: u16| match atlas {
            Some(image) => *d.glows.entry(tile).or_insert_with(|| tile_glow(image, tile)),
            None => None,
        };
        let made = chunk_sheets(&map.map, c, &view, glow);
        let mut i = 0;
        let entities = made.map(|s| {
            i += 1;
            (!s.idx.is_empty()).then(|| commands.spawn((InPlay, Mesh3d(meshes.add(s.mesh())), MeshMaterial3d(looks[i - 1].clone()), Transform::default(), vis[i - 1], NotShadowCaster)).id())
        });
        d.chunks.insert(c, entities);
    }
}

/// In 16 steps, so the map's material changes only now and then.
fn step16(x: f32) -> f32 {
    (x * 16.0).round() / 16.0
}

/// The colours of everything `wet`, times this.
pub fn darkened(wet: f32) -> f32 {
    1.0 - 0.3 * wet
}

/// The map's material, `wet` (0..1): darker, and at `night` shiny enough that lamps show in it
/// (by day the sun would wash out the walls).
fn soak(m: &mut StandardMaterial, wet: f32, night: f32) {
    let c = darkened(wet);
    m.base_color = Color::srgb(c, c, c);
    m.perceptual_roughness = 1.0 - 0.62 * wet * (0.2 + 0.8 * night);
}

/// Wet streets.
fn wet(w: Res<Weather>, tod: Option<Res<TimeOfDay>>, mut drawn: ResMut<Drawn>, map: Option<Res<MapMaterial>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let now = if w.wet > 0.0 { (step16(w.wet), tod.map_or(0.0, |t| step16(light_at(t.hours).night))) } else { (0.0, 0.0) };
    if now != drawn.wet
        && let Some(map) = map
        && let Some(mut m) = materials.get_mut(&map.0)
    {
        soak(&mut m, now.0, now.1);
        drawn.wet = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Tile;

    fn defs() -> WeatherDefs {
        crate::defs::settings(crate::defs::DEFS_DIR, "weather.json", "weather").unwrap()
    }

    /// (one test, not five: each costs ~50 M instructions to start; AGENTS.md budget)
    #[test]
    fn weather_changes_bit_by_bit_and_the_ground_follows() {
        let d = defs();
        let c = &d.changes;
        let sky = [Kind::Rain, Kind::Snow];
        // an hour of it, a second at a time
        let run = |seed: u64| {
            let (mut w, mut rng) = (Weather::default(), Rng(seed));
            let mut kinds = Vec::new();
            w.turn(None, &sky, c, &mut rng);
            for _ in 0..3600 {
                let before = w.clone();
                w.left -= 1.0;
                if w.left <= 0.0 {
                    w.turn(Some(before.kind), &sky, c, &mut rng);
                    assert!(w.kind != before.kind && w.left >= c.lasts[0] && w.left <= c.lasts[1]);
                    kinds.push(w.kind);
                }
                w.step(1.0, c.change, &d);
                for (a, b) in [(before.rain, w.rain), (before.snow, w.snow), (before.wet, w.wet), (before.white, w.white), (before.slush, w.slush)] {
                    assert!((a - b).abs() < 0.06 && (0.0..=1.0).contains(&b), "bit by bit: {a} to {b}");
                }
                let g = w.grip(&d);
                assert!(g <= 1.0 && g >= d.snow.grip - 1e-6, "{g}");
            }
            kinds
        };
        let kinds = run(1);
        assert!(Kind::ALL.iter().all(|k| kinds.contains(k)), "{kinds:?}");
        assert!(run(1) == kinds && run(2) != kinds, "seeded");
        let mut w = Weather::default();
        (0..20).for_each(|_| { w.turn(None, &[Kind::Rain], c, &mut Rng(7)); assert!(w.kind != Kind::Snow, "only what the level has") });

        // rain: wet, slippery, dries up
        let mut w = Weather { kind: Kind::Rain, strength: 1.0, ..default() };
        w.settle(&d);
        assert_eq!((w.rain, w.wet, w.white, w.grip(&d)), (1.0, 1.0, 0.0, d.rain.grip));
        let e = w.effects(&d);
        assert_eq!((e.hurry, e.grey), (d.rain.hurry, d.rain.grey));
        // snow after it: builds up on the ground, less on the road, more slippery than rain
        w.kind = Kind::Snow;
        (0..45).for_each(|_| w.step(1.0, 1.0, &d));
        assert!(w.white > 0.3 && w.white < 0.7, "half covered: {}", w.white);
        w.settle(&d);
        assert!(w.white == 1.0 && w.slush == d.ground.road_most && w.wet < 1.0, "{w:?}");
        assert!(w.grip(&d) == d.snow.grip && d.snow.grip < d.rain.grip);
        // dry: the roads are clear long before the ground
        w.kind = Kind::Dry;
        (0..60).for_each(|_| w.step(1.0, 1.0, &d));
        assert!(w.slush == 0.0 && w.white > 0.3, "{w:?}");
        w.settle(&d);
        assert_eq!((w.white, w.wet, w.effects(&d)), (0.0, 0.0, Effects::default()));

        thunder_follows_lightning(&d);
        ais_can_still_stop(&d);
        snow_lies_under_the_open_sky();
    }

    fn thunder_follows_lightning(d: &WeatherDefs) {
        let mut rng = Rng(3);
        let mut storm = |rain: f32| {
            let mut w = Weather { rain, ..default() };
            let seen: Vec<_> = (0..1200).map(|_| w.storm(0.1, &d.rain, &mut rng)).collect();
            (seen.iter().filter(|s| s.0).count(), seen.iter().filter(|s| s.1).count())
        };
        let (flashes, thunders) = storm(1.0);
        assert!((3..=9).contains(&flashes) && thunders + 1 >= flashes && thunders <= flashes, "{flashes} {thunders}");
        assert_eq!(storm(0.5), (0, 0), "only when it pours");
    }

    /// AI drivers plan on `traffic::DECEL`; brakes lose the root of the grip (vehicles.rs).
    fn ais_can_still_stop(d: &WeatherDefs) {
        let defs = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap();
        for (name, v) in &defs.vehicles {
            assert!(v.handling.brake * d.snow.grip.sqrt() > crate::traffic::DECEL, "{name}");
        }
    }

    fn snow_lies_under_the_open_sky() {
        use crate::checks::maps;
        let mut map = maps::ground(8, 5);
        maps::paint(&mut map, 0..8, 2..3, Surface::Road);
        maps::paint(&mut map, 0..8, 4..5, Surface::Water);
        maps::wall(&mut map, 2..4, 0..2);
        map.blocks.get_mut(&[2, 1, 1]).unwrap().faces[Dir::South.face()] = Some(Tile { index: 7, ..default() });
        let glow = |t: u16| (t == 7).then_some([1.0, 0.0, 0.0]);
        let sheets = |view: &MeshView| chunk_sheets(&map, (0, 0), view, glow);
        let [snow, slush, light] = sheets(&MeshView::default());
        assert_eq!(snow.pos.len(), 24 * 4, "ground and roofs, once each; no water");
        let roof = |s: &Sheet| s.pos.iter().filter(|p| p[1] > 2.9).count();
        assert_eq!(roof(&snow), 4 * 4);
        assert_eq!(slush.pos.len(), 8 * 4 * (WORN.len() - 1));
        assert!(slush.normal.iter().chain(&snow.normal).all(|n| n[1] > 0.99));
        // the sign shines on the road in front of it, brightest at the wall
        assert_eq!(light.pos.len(), (POOL.len() - 1) * 6 * 4);
        assert!(light.pos.iter().zip(&light.colour).all(|(p, c)| p[1] < 1.1 && p[2] >= 2.0 && p[2] <= 3.0 && (c[0] == 1.0) == (p[0] == 2.5 && p[2] == 2.0)), "{:?}", light.pos);
        assert!(light.normal.iter().all(|n| n[1] > 0.99));
        // inside: the building over you is see-through, and has no snow
        let see_through = map.building_above(2.5, 1.0, 1.5);
        assert!(see_through.is_empty() || roof(&sheets(&MeshView { hide_above: None, see_through })[0]) == 0);
        let over = map.blocks.keys().filter(|k| k[1] > 0).copied().collect();
        assert_eq!(roof(&sheets(&MeshView { hide_above: None, see_through: over })[0]), 0);
    }
}
