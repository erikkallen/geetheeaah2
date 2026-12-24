//! Day and night: a game-time clock (`TimeOfDay`, a day lasts `day_minutes` real minutes, in
//! `assets/defs/daynight.json`) drives the sun, the ambient light and the sea (`ClearColor`)
//! through dawn, day, dusk and night (`light_at`). At night car lights come on (`LightsOn`),
//! street lights glow and building windows light up.
//!
//! - Windows: an emissive mask over the tile atlas, made from the level's atlas when it loads (the
//!   pixels in the window-glass and neon colours), so the map's material and the see-through
//!   building's light them without a second set of tiles. The 8-bit look keeps the same window places, so the mask fits it too.
//! - Street lights: a real light under each lamp head, shining down on the road and whatever
//!   passes under it (no shadows, short range: cheap), and a soft glow on the head itself.
//!
//! `TIME_KEY` jumps an hour ahead, with Shift an hour back; the editor panel sets the time and runs or stops the clock
//! there (`EditorClock`); one `TimeOfDay` for both, so the time carries over with F5. `TIME_OF_DAY=22` (hours) starts at another time, e.g. for
//! screenshots. Without it the day starts late in the morning, which looks as the game did
//! before day and night.

use crate::car_lights::LightsOn;
use crate::editor::{MapGlass, MapMaterial, MapRes, ObjectSprite, slot_used};
use crate::levels::Level;
use crate::map::{ATLAS_TILE_PX, ATLAS_TILES};
use crate::AppState;
use crate::schedule::Stage;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

/// Jumps the clock `step` hours ahead, with Shift back (in play and in the editor).
pub const TIME_KEY: KeyCode = KeyCode::KeyN;
/// The sun's place at late morning (and its shadows): what the map's object lifts are tuned to.
const SUN: Vec3 = Vec3::new(6.0, 6.0, 3.0);
/// Window glow at full night (linear colour, not scaled by exposure).
const WINDOW_GLOW: [f32; 3] = [1.0, 0.78, 0.4];

pub struct DayNightPlugin;

impl Plugin for DayNightPlugin {
    fn build(&self, app: &mut App) {
        let defs: DayNightDefs = crate::defs::settings(crate::defs::DEFS_DIR, "daynight.json", "daynight").unwrap_or_else(|e| panic!("{e}"));
        let start = std::env::var("TIME_OF_DAY").ok().and_then(|v| v.parse().ok()).unwrap_or(defs.start);
        app.insert_resource(TimeOfDay { hours: start.rem_euclid(24.0), day_minutes: defs.day_minutes, step: defs.step })
            .init_resource::<LightsOn>()
            .init_resource::<Windows>()
            .init_resource::<EditorClock>()
            .add_systems(Update, (keys, tick).chain().in_set(Stage::Effects))
            .add_systems(Update, (editor_tick.run_if(in_state(AppState::Editor)), lights).chain().after(Stage::Effects).before(Stage::Presentation))
            .add_systems(Update, (apply, window_mask, window_glow, street_lights).chain());
    }
}

#[derive(Deserialize)]
struct DayNightDefs {
    /// Real minutes per game day.
    day_minutes: f32,
    /// The hour play starts at.
    start: f32,
    /// Hours `TIME_KEY` jumps.
    step: f32,
}

/// The game's time of day.
#[derive(Resource, Clone, Debug)]
pub struct TimeOfDay {
    /// 0..24.
    pub hours: f32,
    pub day_minutes: f32,
    pub step: f32,
}

impl TimeOfDay {
    /// `secs` real seconds on.
    pub fn advance(&mut self, secs: f32) {
        self.hours = (self.hours + secs * 24.0 / (self.day_minutes * 60.0)).rem_euclid(24.0);
    }

    /// `TIME_KEY`: `step` hours ahead, with Shift back.
    pub fn jump(&mut self, keys: &ButtonInput<KeyCode>) {
        if keys.just_pressed(TIME_KEY) {
            let back = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
            self.hours = (self.hours + if back { -self.step } else { self.step }).rem_euclid(24.0);
        }
    }
}

/// Whether the clock runs in the editor (the editor panel's play/pause); in play it always runs.
#[derive(Resource, Default)]
pub struct EditorClock {
    pub running: bool,
}

/// "21:30".
pub fn clock_text(hours: f32) -> String {
    let m = (hours * 60.0) as u32 % (24 * 60);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The light at one time of day. Colours are sRGB 0..1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light {
    /// The sun's illuminance (lux) and colour.
    pub sun: f32,
    pub sun_colour: [f32; 3],
    pub ambient: f32,
    pub ambient_colour: [f32; 3],
    /// The clear colour: the open sea. As the water tile looks in this light (picked from a screenshot).
    pub sea: [f32; 3],
    /// The same off New York, whose harbour's tiles are another colour.
    harbour: [f32; 3],
    /// 0 by day, 1 at night: lamps and windows.
    pub night: f32,
}

const DAY: Light = Light {
    sun: 6000.0,
    sun_colour: [1.0; 3],
    ambient: 300.0,
    ambient_colour: [1.0; 3],
    sea: [78.0 / 255.0, 170.0 / 255.0, 183.0 / 255.0],
    harbour: [0.243, 0.247, 0.341],
    night: 0.0,
};
/// Moonlight: dark blue, still enough to play by.
const NIGHT: Light = Light {
    sun: 700.0,
    sun_colour: [0.55, 0.65, 1.0],
    ambient: 230.0,
    ambient_colour: [0.45, 0.55, 1.0],
    sea: [0.033, 0.215, 0.395],
    harbour: [0.047, 0.055, 0.114],
    night: 1.0,
};
const DAWN: Light = Light {
    sun: 2500.0,
    sun_colour: [1.0, 0.75, 0.55],
    ambient: 240.0,
    ambient_colour: [0.85, 0.75, 0.9],
    sea: [0.141, 0.404, 0.369],
    harbour: [0.161, 0.153, 0.208],
    night: 0.3,
};
const DUSK: Light = Light {
    sun: 2200.0,
    sun_colour: [1.0, 0.6, 0.4],
    ambient: 240.0,
    ambient_colour: [0.9, 0.65, 0.75],
    sea: [0.129, 0.318, 0.278],
    harbour: [0.110, 0.094, 0.137],
    night: 0.3,
};

/// Hour and light, in order; between two the light blends, and after the last comes the first.
const KEYS: [(f32, Light); 7] = [(0.0, NIGHT), (5.0, NIGHT), (6.5, DAWN), (8.0, DAY), (18.0, DAY), (19.5, DUSK), (21.0, NIGHT)];

pub fn light_at(hours: f32) -> Light {
    let h = hours.rem_euclid(24.0);
    let i = KEYS.iter().rposition(|(k, _)| *k <= h).unwrap_or(0);
    let ((h0, a), (h1, b)) = (KEYS[i], KEYS.get(i + 1).copied().unwrap_or((24.0, KEYS[0].1)));
    let t = (h - h0) / (h1 - h0);
    if t == 0.0 {
        return a; // exactly a key (the day plateau): no blending error
    }
    let mix = |x: f32, y: f32| x + (y - x) * t;
    let mix3 = |x: [f32; 3], y: [f32; 3]| [mix(x[0], y[0]), mix(x[1], y[1]), mix(x[2], y[2])];
    Light {
        sun: mix(a.sun, b.sun),
        sun_colour: mix3(a.sun_colour, b.sun_colour),
        ambient: mix(a.ambient, b.ambient),
        ambient_colour: mix3(a.ambient_colour, b.ambient_colour),
        sea: mix3(a.sea, b.sea),
        harbour: mix3(a.harbour, b.harbour),
        night: mix(a.night, b.night),
    }
}

/// The sun's turn around the vertical (radians): 0 at 11:00, east to west over the day
/// (6:00-20:00), then slowly back through the night, when its light is faint, so shadows
/// never jump.
pub fn sun_turn(hours: f32) -> f32 {
    let h = if hours < 6.0 { hours + 24.0 } else { hours };
    let deg = if h <= 20.0 { (h - 11.0) * 7.0 } else { 63.0 - (h - 20.0) * 9.8 };
    deg.to_radians()
}

fn keys(keys: Res<ButtonInput<KeyCode>>, mut time: ResMut<TimeOfDay>) {
    time.jump(&keys);
}

fn tick(time: Res<Time>, mut tod: ResMut<TimeOfDay>, hint_settings: Option<Res<crate::hints::HintSettings>>, hints: Option<ResMut<crate::hints::Hints>>) {
    tod.advance(time.delta_secs());
    if light_at(tod.hours).night > 0.5 && hint_settings.is_some_and(|s| s.enabled) {
        if let Some(mut h) = hints {
            h.first("night");
        }
    }
}

fn editor_tick(time: Res<Time>, clock: Res<EditorClock>, mut tod: ResMut<TimeOfDay>) {
    if clock.running {
        tod.advance(time.delta_secs());
    }
}

/// Car and street lights on at night (in play and in the editor).
fn lights(tod: Res<TimeOfDay>, mut lights: ResMut<LightsOn>) {
    let on = light_at(tod.hours).night > 0.5;
    if lights.0 != on {
        lights.0 = on;
    }
}

impl Light {
    /// Under New York's grey sky, `g` (0..1) of it: a weaker, colder sun, and a dirty sea.
    fn gloomy(self, g: f32) -> Light {
        let mix = |a: f32, b: f32| a + (b - a) * g;
        let grey = |c: [f32; 3], tint: [f32; 3]| {
            let y = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            [0, 1, 2].map(|i| mix(c[i], (0.35 * c[i] + 0.65 * y) * tint[i]))
        };
        Light {
            sun: self.sun * mix(1.0, 0.5),
            sun_colour: grey(self.sun_colour, [0.92, 0.97, 1.05]),
            ambient: self.ambient * mix(1.0, 0.85),
            ambient_colour: grey(self.ambient_colour, [0.92, 0.97, 1.06]),
            sea: [0, 1, 2].map(|i| mix(self.sea[i], self.harbour[i])),
            ..self
        }
    }
}

impl Light {
    /// Under clouds and lightning (`weather::Effects`): the sun weaker and greyer, part of its light
    /// from all sides instead.
    fn overcast(self, w: &crate::weather::Effects) -> Light {
        let dull = |c: [f32; 3]| {
            let y = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            c.map(|v| v + (y - v) * 0.6 * w.grey)
        };
        let l = Light {
            sun: self.sun * (1.0 - w.grey),
            sun_colour: dull(self.sun_colour),
            ambient: self.ambient + 0.08 * w.grey * self.sun + 500.0 * w.flash,
            ambient_colour: dull(self.ambient_colour),
            ..self
        };
        // the open sea has no light on it: darker as much as the water tiles, which do (and are
        // wet like the rest of the map)
        let linear = |c: [f32; 3]| LinearRgba::from(Srgba::rgb(c[0], c[1], c[2])).to_f32_array();
        let on_tiles = |l: &Light| {
            let (sun, all) = (linear(l.sun_colour), linear(l.ambient_colour));
            [0, 1, 2].map(|i| 0.21 * l.sun * sun[i] + l.ambient * all[i])
        };
        let (before, now, wet, sea) = (on_tiles(&self), on_tiles(&l), linear([crate::weather::darkened(w.wet); 3])[0], linear(self.sea));
        // (picked from screenshots, as the seas are)
        let sheen = w.wet * (0.0048 - 0.0031 * l.night);
        let [r, g, b] = [0, 1, 2].map(|i| sea[i] * wet * now[i] / before[i] + sheen);
        let sea = Srgba::from(LinearRgba::rgb(r, g, b));
        Light { sea: [sea.red, sea.green, sea.blue], ..l }
    }
}

/// Sun, ambient light and sea for the time of day (also in the editor).
fn apply(
    tod: Res<TimeOfDay>,
    level: Res<Level>,
    weather: Option<Res<crate::weather::Effects>>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform)>,
    ambient: Option<ResMut<GlobalAmbientLight>>,
    clear: Option<ResMut<ClearColor>>,
) {
    let l = light_at(tod.hours).gloomy(level.grey);
    let l = weather.filter(|w| **w != default()).map_or(l, |w| l.overcast(&w));
    let srgb = |[r, g, b]: [f32; 3]| Color::srgb(r, g, b);
    for (mut light, mut t) in &mut sun {
        light.illuminance = l.sun;
        light.color = srgb(l.sun_colour);
        let at = Transform::from_translation(Quat::from_rotation_y(sun_turn(tod.hours)) * SUN).looking_at(Vec3::ZERO, Vec3::Y);
        t.set_if_neq(at);
    }
    if let Some(mut a) = ambient {
        a.brightness = l.ambient;
        a.color = srgb(l.ambient_colour);
    }
    if let Some(mut c) = clear {
        let sea = srgb(l.sea);
        if c.0 != sea {
            c.0 = sea;
        }
    }
}

/// The emissive window mask and the atlas it is made from.
#[derive(Resource, Default)]
struct Windows {
    atlas: Option<Handle<Image>>,
    mask: Option<Handle<Image>>,
    /// The glow set on the map material (0..1, in steps).
    glow: Option<f32>,
}

/// The colours of window glass, which nothing else has: PANE and PANE_LOW in tools/textures/_palette.py.
pub(crate) const GLASS: [[u8; 3]; 2] = [[44, 156, 210], [24, 92, 164]];
/// The neon tubes (TUBE_* there; the yellow one last): these glow in their own colour.
pub(crate) const NEON: [[u8; 3]; 3] = [[255, 56, 188], [88, 244, 255], [255, 232, 84]];

/// Whether an atlas pixel has one of these colours (each channel within 8).
pub(crate) fn is_one_of(p: &[u8], colours: &[[u8; 3]]) -> bool {
    colours.iter().any(|g| (0..3).all(|i| p[i].abs_diff(g[i]) <= 8))
}

/// Lamplight where the atlas's walls have glass, the tube's colour where they have neon, black elsewhere. `rgba`: the atlas pixels.
fn mask_pixels(rgba: &[u8], width: usize) -> Vec<u8> {
    let [r, g, b] = WINDOW_GLOW;
    let lamplight = Srgba::from(LinearRgba::rgb(r, g, b)).to_u8_array_no_alpha();
    let mut out = vec![0u8; rgba.len()];
    for i in out.chunks_mut(4) {
        i[3] = 255;
    }
    let slot = (ATLAS_TILE_PX + 2 * crate::map::ATLAS_GUTTER) as usize;
    for tile in (0..ATLAS_TILES * ATLAS_TILES).filter(|&i| slot_used(rgba, i)) {
        let (x0, y0) = ((tile % ATLAS_TILES) as usize * slot, (tile / ATLAS_TILES) as usize * slot);
        // ripe wheat is as yellow as the yellow tube: that colour alone doesn't make a tile glow
        let mut sure = false;
        for y in y0..(y0 + slot).min(rgba.len() / 4 / width) {
            for x in x0..x0 + slot {
                let k = (y * width + x) * 4;
                let p = &rgba[k..k + 3];
                if is_one_of(p, &GLASS) {
                    out[k..k + 3].copy_from_slice(&lamplight);
                    sure = true;
                } else if is_one_of(p, &NEON) {
                    out[k..k + 3].copy_from_slice(p);
                    sure |= !is_one_of(p, &NEON[2..]);
                }
            }
        }
        if !sure {
            for y in y0..(y0 + slot).min(rgba.len() / 4 / width) {
                out[(y * width + x0) * 4..][..slot * 4].chunks_mut(4).for_each(|p| p[..3].fill(0));
            }
        }
    }
    out
}

/// Makes the mask once the level's atlas has loaded (its original pixels: the 8-bit swap comes later).
fn window_mask(
    assets: Res<AssetServer>,
    level: Res<Level>,
    mut windows: ResMut<Windows>,
    mut images: ResMut<Assets<Image>>,
) {
    if level.is_changed() || windows.atlas.is_none() {
        let atlas = Some(assets.load(&level.atlas));
        if windows.atlas != atlas {
            *windows = Windows { atlas, mask: None, glow: None };
        }
    }
    let Some(atlas) = windows.atlas.as_ref().filter(|_| windows.mask.is_none()) else { return };
    let Some(image) = images.get(atlas) else { return };
    let Some(data) = &image.data else { return };
    let size = image.texture_descriptor.size;
    let mask = Image::new(size, bevy::render::render_resource::TextureDimension::D2, mask_pixels(data, size.width as usize), image.texture_descriptor.format, RenderAssetUsages::RENDER_WORLD);
    let mask = images.add(mask);
    windows.mask = Some(mask);
    windows.glow = None;
}

/// Windows glow with the night, in 16 steps so the materials change only now and then: the
/// map's, and the building's you see through.
fn window_glow(
    tod: Res<TimeOfDay>,
    mut windows: ResMut<Windows>,
    map_material: Option<Res<MapMaterial>>,
    glass: Query<&MeshMaterial3d<StandardMaterial>, With<MapGlass>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let glow = (light_at(tod.hours).night * 16.0).round() / 16.0;
    if windows.mask.is_none() || windows.glow == Some(glow) {
        return;
    }
    let Some(map_material) = map_material else { return };
    for handle in glass.iter().map(|m| &m.0).chain([&map_material.0]) {
        if let Some(mut m) = materials.get_mut(handle) {
            m.emissive_texture.clone_from(&windows.mask);
            m.emissive = LinearRgba::rgb(glow, glow, glow);
        }
    }
    windows.glow = Some(glow);
}

/// A lamp's glow, at a street light (a map object).
#[derive(Component)]
pub struct StreetGlow;

/// Lamp heads in sprite pixels (128 = the sprite's width) per street light sprite, from
/// tools/textures/props.py.
// ponytail: a table here; lamp places in objects.json once more objects light up
const LAMPS: [(&str, &[[f32; 2]]); 2] = [("street_light", &[[64.0, 28.0]]), ("street_light_double", &[[24.0, 64.0], [104.0, 64.0]])];
/// Radius of the glow at the head, in cells.
const HEAD: f32 = 0.11;
const SIDES: u32 = 16;
/// The light: lumens, how far it reaches (cells), and its cone's half angles: full and nothing.
const LUMENS: f32 = 26000.0;
const REACH: f32 = 2.6;
const CONE: [f32; 2] = [0.35, 1.25];

/// Glows at every street light, respawned with the map's objects; shown at night.
#[allow(clippy::too_many_arguments)]
fn street_lights(
    mut commands: Commands,
    map: Res<MapRes>,
    lit: Res<LightsOn>,
    added: Query<(), Added<ObjectSprite>>,
    mut glows: Query<(Entity, &mut Visibility), With<StreetGlow>>,
    mut shared: Local<(Option<Handle<StandardMaterial>>, HashMap<(String, [u32; 3]), Handle<Mesh>>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let vis = if lit.0 { Visibility::Inherited } else { Visibility::Hidden };
    if added.is_empty() {
        if lit.is_changed() {
            for (_, mut v) in &mut glows {
                v.set_if_neq(vis);
            }
        }
        return;
    }
    for (e, _) in &glows {
        commands.entity(e).despawn();
    }
    let (material, shapes) = &mut *shared;
    let material = material
        .get_or_insert_with(|| materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, ..default() }))
        .clone();
    for o in &map.map.objects {
        let Some((_, heads)) = LAMPS.iter().find(|(s, _)| *s == o.sprite) else { continue };
        let key = (o.sprite.clone(), [o.size[0].to_bits(), o.size[1].to_bits(), o.lift.to_bits()]);
        let mesh = shapes.entry(key).or_insert_with(|| meshes.add(lamp_mesh(heads, o.size, o.lift))).clone();
        let lights = heads.iter().map(|&[px, py]| {
            let at = Vec3::new((px / 128.0 - 0.5) * o.size[0], o.lift - 0.03, (py / 128.0 - 0.5) * o.size[1]);
            let light = SpotLight { color: Color::srgb(1.0, 0.8, 0.5), intensity: LUMENS, range: REACH, inner_angle: CONE[0], outer_angle: CONE[1], ..default() };
            (light, Transform::from_translation(at).looking_to(Vec3::NEG_Y, Vec3::NEG_Z))
        });
        let lights: Vec<_> = lights.collect();
        commands
            .spawn((StreetGlow, Mesh3d(mesh), MeshMaterial3d(material.clone()), NotShadowCaster, crate::sprite::transform(Vec3::from(o.pos), o.angle, 0.0), vis))
            .with_children(|glow| lights.into_iter().for_each(|l| { glow.spawn(l); }));
    }
}

/// Soft glows at the heads (`heads` in sprite pixels of a sprite `size` cells big, drawn
/// `lift` up), in the object's space; vertex colours fade to black at the rim.
fn lamp_mesh(heads: &[[f32; 2]], size: [f32; 2], lift: f32) -> Mesh {
    const RINGS: [(f32, f32); 4] = [(0.0, 1.0), (0.35, 0.55), (0.65, 0.16), (1.0, 0.0)];
    let (mut pos, mut colour, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for &[px, py] in heads {
        let (x, z) = ((px / 128.0 - 0.5) * size[0], (py / 128.0 - 0.5) * size[1]);
        for (ring, (part, s)) in RINGS.into_iter().enumerate() {
            let b = pos.len() as u32;
            for k in 0..SIDES {
                let (sin, cos) = (k as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
                pos.push([x + part * HEAD * cos, lift + 0.03, z + part * HEAD * sin]);
                colour.push([s, 0.9 * s, 0.65 * s, 1.0]);
                if ring > 0 {
                    let n = (k + 1) % SIDES;
                    idx.extend([b - SIDES + k, b + k, b + n, b - SIDES + k, b + n, b - SIDES + n]);
                }
            }
        }
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colour)
        .with_inserted_indices(Indices::U32(idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_light_and_windows() {
        let mut t = TimeOfDay { hours: 23.0, day_minutes: 12.0, step: 1.0 };
        t.advance(60.0); // a real minute = 2 game hours
        assert!((t.hours - 1.0).abs() < 1e-4, "{}", t.hours);
        assert_eq!(clock_text(21.5), "21:30");
        assert_eq!(clock_text(0.0), "00:00");
        assert_eq!(clock_text(23.999), "23:59");
        // (one test, not three: each test costs ~50 M instructions to start; AGENTS.md budget)
        noon_looks_as_before_and_midnight_is_dark_blue();
        only_window_glass_glows();
    }

    fn noon_looks_as_before_and_midnight_is_dark_blue() {
        let start: DayNightDefs = crate::defs::settings(crate::defs::DEFS_DIR, "daynight.json", "daynight").unwrap();
        assert_eq!(light_at(start.start), DAY, "the default start looks like the game before day and night");
        assert_eq!(light_at(12.0), DAY);
        assert_eq!(sun_turn(11.0), 0.0, "late morning: the sun where the object lifts are tuned");
        let night = light_at(0.0);
        assert!(night.sun < DAY.sun / 4.0 && night.night == 1.0);
        let [r, g, b] = night.sea;
        assert!(b > r && b > g && b > 0.15, "dark blue, not black: {:?}", night.sea);
        // no jumps through the day: neighbouring minutes stay close
        for m in 0..24 * 60 {
            let (a, b) = (light_at(m as f32 / 60.0), light_at((m + 1) as f32 / 60.0));
            assert!((a.sun - b.sun).abs() < 60.0 && (a.night - b.night).abs() < 0.02, "at {m} min");
            assert!((sun_turn(m as f32 / 60.0) - sun_turn((m + 1) as f32 / 60.0)).abs() < 0.01, "sun jumps at {m} min");
        }
    }

    fn only_window_glass_glows() {
        // the atlas's first row is enough: a wall in slot 11, wheat in slot 3
        let slot = (ATLAS_TILE_PX + 2 * crate::map::ATLAS_GUTTER) as usize;
        let width = slot * ATLAS_TILES as usize;
        let mut rgba = vec![0u8; width * slot * 4];
        let mut put = |x: usize, c: [u8; 3]| rgba[x * 4..x * 4 + 3].copy_from_slice(&c);
        put(11 * slot + 5, [46, 154, 211]); // glass in a wall
        put(11 * slot + 6, [20, 170, 184]); // a turquoise wall
        put(3 * slot + 5, [255, 231, 81]); // as yellow as a tube, but no wall
        put(11 * slot + 8, [255, 232, 84]); // a yellow tube
        put(11 * slot + 7, [88, 244, 255]); // a neon tube
        let m = mask_pixels(&rgba, width);
        let lit = |x: usize| m[x * 4] > 0;
        assert!(lit(11 * slot + 5) && !lit(11 * slot + 6) && !lit(3 * slot + 5));
        assert_eq!(m[(11 * slot + 7) * 4..][..3], [88, 244, 255], "neon glows in its own colour");
        assert!(lit(11 * slot + 8));
        // the lamps shine where their sprites have them: lamp glass is light (props.py)
        for (sprite, heads) in LAMPS {
            let png = std::fs::read(format!("assets/textures/{sprite}.png")).unwrap();
            let img = Image::from_buffer(&png, bevy::image::ImageType::Extension("png"), default(), true, default(), RenderAssetUsages::default()).unwrap();
            assert_eq!(img.width(), 128, "{sprite}: LAMPS are in its pixels");
            for &[x, y] in heads {
                let c = img.get_color_at(x as u32, y as u32).unwrap().to_srgba();
                assert!(c.red > 0.9 && c.green > 0.85 && c.alpha == 1.0, "{sprite}: no lamp at {x}, {y}: {c:?}");
            }
        }
    }
}
