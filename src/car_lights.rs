//! Car lights at a vehicle's lights (`parts` in its def), children of the car, hidden until lit:
//! the lamp itself lit up on the body, a soft glow over it, and the light it throws on the road
//! (`light`; the body hides what falls under it). Per car: one entity for both headlights, one
//! for their beams, one for the tail lights, one for the brake lights (at the tail lights, far brighter), one per side for the indicators and one per roof light (police, ambulances); meshes and materials are
//! shared per vehicle kind, so they batch into few draw calls.
//!
//! What lights them: braking (`Lamps::brake`, set by vehicles.rs), the indicators
//! (`Lamps::indicate`), a car alarm (alarms.rs `Alarm`: indicators and headlights blink orange),
//! police chasing and ambulances on a job (roof lights flash), and `LightsOn` (headlights and
//! tail lights of every manned car, for day and night). A wreck's are all out.

use crate::alarms::Alarm;
use crate::common::{Driver, Driving, Wanted};
use crate::defs::{Parts, VehicleDef};
use crate::schedule::Stage;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::collections::HashMap;

/// Seconds per blink of indicators and the alarm, on and off.
pub const BLINK: f32 = 0.25;
/// Seconds per roof light flash.
const FLASH: f32 = 0.15;
/// A soft glow from the middle out: part of the radius and how strong (fades to nothing).
const FADE: [(f32, f32); 5] = [(0.0, 1.0), (0.25, 0.72), (0.5, 0.36), (0.75, 0.11), (1.0, 0.0)];
/// Seconds the brake lights stay on after braking: AI drivers mostly dab the brake for a few
/// frames, too short to see.
const BRAKE_HOLD: f32 = 0.25;
/// Corners of a glow's round shape.
const SIDES: u32 = 16;
/// Lit lamps lie this far above the body, their glow a bit higher; light on the road this far
/// above it (over painted lines and scorch marks). Cells.
const LIFT: f32 = 0.004;
const ROAD: f32 = 0.012 - crate::shapes::CAR_LIFT;

pub struct CarLightsPlugin;

impl Plugin for CarLightsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LightsOn>().init_resource::<LampAssets>().add_systems(Update, light_up.in_set(Stage::Presentation));
    }
}

/// Headlights and tail lights on for every car with someone at the wheel (night). For
/// `feat/day-night`; off by default.
#[derive(Resource, Default)]
pub struct LightsOn(pub bool);

/// What a car's lights are asked to do.
#[derive(Component, Default)]
pub struct Lamps {
    /// Braking (foot brake or handbrake), or an AI driver waiting: the brake lights glow.
    pub brake: bool,
    pub indicate: Indicate,
    /// Seconds the brake lights stay on (`BRAKE_HOLD`).
    hold: f32,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Indicate {
    #[default]
    Off,
    Left,
    Right,
    /// Hazard lights.
    Both,
}

/// One of a car's light entities.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lamp {
    Head,
    /// What the headlights throw on the road: at night, not when an alarm blinks them.
    Beam,
    Tail,
    Brake,
    /// The indicators on the left (true) or right side.
    Indicator(bool),
    /// A roof light, by its number: even ones red, odd ones blue.
    Roof(usize),
}

/// Shared meshes (per vehicle kind and lamp) and materials.
#[derive(Resource, Default)]
struct LampAssets {
    meshes: HashMap<(String, Lamp), Handle<Mesh>>,
    materials: HashMap<&'static str, Handle<StandardMaterial>>,
}

/// The colours (unlit; how see-through is in the meshes). Headlights brighten what they shine on.
const COLOURS: [(&str, [f32; 3]); 7] = [
    ("head", [1.0, 0.95, 0.7]),
    ("tail", [0.45, 0.02, 0.02]),
    ("brake", [1.0, 1.0, 1.0]), // the mesh has the colours
    ("indicator", [1.0, 0.55, 0.0]),
    ("alarm", [1.0, 0.55, 0.0]),
    ("red", [1.0, 0.1, 0.1]),
    ("blue", [0.15, 0.35, 1.0]),
];

/// Gives car `car` (of kind `def`) its light entities, all off. vehicles.rs `spawn_car` calls it.
pub fn fit(world: &mut World, car: Entity, def: &VehicleDef) {
    if !world.contains_resource::<LampAssets>() {
        return;
    }
    let p = &def.parts;
    let mut lamps: Vec<(Lamp, Vec<[f32; 2]>)> = vec![(Lamp::Head, p.headlights.clone()), (Lamp::Beam, p.headlights.clone()), (Lamp::Tail, p.tail_lights.clone()), (Lamp::Brake, p.tail_lights.clone())];
    for left in [true, false] {
        let side = p.indicators.iter().filter(|i| (i[0] < def.size[0] * 64.0) == left).copied().collect();
        lamps.push((Lamp::Indicator(left), side));
    }
    for (i, r) in p.roof_lights.iter().enumerate() {
        lamps.push((Lamp::Roof(i), vec![*r]));
    }
    world.resource_scope(|world, mut assets: Mut<LampAssets>| {
        if assets.materials.is_empty() {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            for (name, [r, g, b]) in COLOURS {
                let m = StandardMaterial { base_color: Color::srgba(r, g, b, 1.0), unlit: true, alpha_mode: if name == "head" { AlphaMode::Add } else { AlphaMode::Blend }, cull_mode: None, ..default() };
                assets.materials.insert(name, materials.add(m));
            }
        }
        for (lamp, points) in lamps {
            if points.is_empty() {
                continue;
            }
            let key = (def.sprites[0].clone(), lamp);
            let mesh = match assets.meshes.get(&key) {
                Some(m) => m.clone(),
                None => {
                    let heights = def.shape.lamp_heights(def.size, &points);
                    let m = world.resource_mut::<Assets<Mesh>>().add(light(lamp, &points, &heights, def.size));
                    assets.meshes.insert(key, m.clone());
                    m
                }
            };
            let material = assets.materials[material(lamp, false)].clone();
            world.spawn((lamp, Mesh3d(mesh), MeshMaterial3d(material), Transform::default(), Visibility::Hidden, NotShadowCaster, ChildOf(car)));
        }
    });
    world.entity_mut(car).insert(Lamps::default());
}

/// The material a lamp shows; `alt`: the alarm (headlights).
fn material(lamp: Lamp, alt: bool) -> &'static str {
    match lamp {
        Lamp::Head if alt => "alarm",
        Lamp::Head | Lamp::Beam => "head",
        Lamp::Tail => "tail",
        Lamp::Brake => "brake",
        Lamp::Indicator(_) => "indicator",
        Lamp::Roof(i) if i % 2 == 0 => "red",
        Lamp::Roof(_) => "blue",
    }
}

/// What a lamp lights up, in the car's space (front is -z): the vertex colours are white (red
/// for brake lights, with a pale lamp), as strong as the light; the material has the lamp's colour.
/// `points` in sprite px of a car of `size` cells, each lamp at its height.
fn light(lamp: Lamp, points: &[[f32; 2]], heights: &[f32], size: [f32; 2]) -> Mesh {
    let brake = lamp == Lamp::Brake;
    let mut m = Lit::default();
    let v = Vec2::new;
    for (&p, &h) in points.iter().zip(heights) {
        m.tint = if brake { [1.0, 0.01, 0.005] } else { [1.0; 3] };
        let o = Parts::offset(p, size);
        let at = v(o.x, -o.y);
        // away from the car's middle line, for the indicators
        let out = at.x.signum();
        let px = 1.0 / 128.0;
        // the lamp as drawn (px); its glow's radius and strength; on the road: where from the
        // lamp, radius, strength
        let (lens, glow, strength, road) = match lamp {
            Lamp::Beam => {
                m.beam(at - v(0.0, 3.0 * px), out);
                continue;
            }
            Lamp::Head => (v(5.0, 3.5), v(7.0, 7.0), 0.45, None),
            Lamp::Tail => (v(5.0, 3.0), v(6.0, 6.0), 0.35, Some((v(0.0, 7.0), v(14.0, 13.0), 0.45))),
            Lamp::Brake => (v(6.0, 4.0), v(9.0, 8.0), 0.8, Some((v(0.0, 9.0), v(18.0, 21.0), 0.55))),
            Lamp::Indicator(_) => (v(3.5, 3.5), v(7.0, 7.0), 0.6, Some((v(5.0 * out, 0.0), v(15.0, 13.0), 0.6))),
            Lamp::Roof(_) => (v(7.0, 4.0), v(13.0, 11.0), 0.65, Some((v(12.0 * out, 0.0), v(44.0, 44.0), 0.5))),
        };
        if let Some((from, r, strength)) = road {
            m.glow((at + from * px).extend(ROAD), r * px, strength);
        }
        m.glow(at.extend(h + 2.0 * LIFT), glow * px, strength);
        if brake {
            m.tint = [1.0, 0.3, 0.18];
        }
        // brake lamps over the tail lamps in the same place
        m.lens(at.extend(h + if brake { 3.0 } else { 1.0 } * LIFT), lens * px);
    }
    m.mesh()
}

/// Lit surfaces, all level; points are (x, z, height) in cells.
#[derive(Default)]
struct Lit {
    /// Colour of what is added next, linear.
    tint: [f32; 3],
    pos: Vec<[f32; 3]>,
    colour: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Lit {
    fn point(&mut self, x: f32, z: f32, y: f32, strength: f32) -> u32 {
        self.pos.push([x, y, z]);
        let [r, g, b] = self.tint;
        self.colour.push([r, g, b, strength]);
        self.pos.len() as u32 - 1
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.idx.extend([a, b, c, a, c, d]);
    }

    /// The lamp itself, `size` big.
    fn lens(&mut self, at: Vec3, size: Vec2) {
        let r = size / 2.0;
        let [a, b, c, d] = [(-r.x, -r.y), (r.x, -r.y), (r.x, r.y), (-r.x, r.y)].map(|(x, z)| self.point(at.x + x, at.y + z, at.z, 1.0));
        self.quad(a, b, c, d);
    }

    /// A round glow of radii `r`, softly out to nothing.
    fn glow(&mut self, at: Vec3, r: Vec2, strength: f32) {
        let from = self.pos.len() as u32;
        for (part, s) in FADE {
            for k in 0..SIDES {
                let (sin, cos) = (k as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
                self.point(at.x + part * r.x * cos, at.y + part * r.y * sin, at.z, s * strength);
            }
        }
        for ring in 0..FADE.len() as u32 - 1 {
            for k in 0..SIDES {
                let (a, n) = (from + ring * SIDES, (k + 1) % SIDES);
                self.quad(a + k, a + SIDES + k, a + SIDES + n, a + n);
            }
        }
    }

    /// A headlight's beam on the road, from the lamp at `at` ahead (-z) and a little to its
    /// own side (`out`), widening and fading.
    fn beam(&mut self, at: Vec2, out: f32) {
        const LONG: f32 = 0.95;
        const WIDE: [f32; 2] = [0.03, 0.2];
        const ROWS: u32 = 8;
        const COLS: u32 = 6;
        let from = self.pos.len() as u32;
        for row in 0..=ROWS {
            let t = row as f32 / ROWS as f32;
            for col in 0..=COLS {
                let across = col as f32 / COLS as f32 * 2.0 - 1.0;
                let x = at.x + out * 0.05 * t + across * (WIDE[0] + (WIDE[1] - WIDE[0]) * t);
                self.point(x, at.y - LONG * t, ROAD, 0.3 * (1.0 - t).powf(1.3) * (1.0 - across * across).powi(2));
            }
        }
        for row in 0..ROWS {
            for col in 0..COLS {
                let a = from + row * (COLS + 1) + col;
                self.quad(a, a + COLS + 1, a + COLS + 2, a + 1);
            }
        }
    }

    fn mesh(self) -> Mesh {
        let n = self.pos.len();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colour)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// Which lamps of a car are lit and how, at `t` seconds.
pub struct State {
    pub night: bool,
    pub brake: bool,
    pub indicate: Indicate,
    /// Seconds of alarm left.
    pub alarm: Option<f32>,
    pub flashing: bool,
}

impl State {
    /// Whether `lamp` is lit, and with its other material (`material`'s `alt`).
    pub fn lit(&self, lamp: Lamp, t: f32) -> (bool, bool) {
        let blink = (t / BLINK) as u32 % 2 == 0;
        let alarm = self.alarm.map(|a| (a / BLINK) as u32 % 2 == 0);
        match lamp {
            Lamp::Head => (alarm.unwrap_or(self.night), alarm.is_some()),
            Lamp::Beam => (self.night && alarm.is_none(), false),
            Lamp::Tail => (self.night, false),
            Lamp::Brake => (self.brake, false),
            Lamp::Indicator(left) => {
                let on = match self.indicate {
                    Indicate::Off => false,
                    Indicate::Both => true,
                    Indicate::Left => left,
                    Indicate::Right => !left,
                };
                (alarm.unwrap_or(on && blink), false)
            }
            Lamp::Roof(i) => (self.flashing && (t / FLASH) as usize % 2 == i % 2, false),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn light_up(
    time: Res<Time>,
    on: Res<LightsOn>,
    assets: Res<LampAssets>,
    driving: Res<Driving>,
    wanted: Res<Wanted>,
    missions: Option<Res<crate::missions::Missions>>,
    mut cars: Query<
        (Entity, &mut Lamps, &Children, Option<&Alarm>, Option<&crate::police::Police>, Option<&crate::ambulance::Ambulance>, Has<crate::traffic::CarAi>, Has<Driver>, Has<crate::damage::Wreck>),
        Without<crate::sim_area::Frozen>,
    >,
    mut lamps: Query<(&Lamp, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let t = time.elapsed_secs();
    let ambulance_shift = missions.is_some_and(|m| m.side_job() == Some("ambulance"));
    for (e, mut l, children, alarm, police, ambulance, ai, driver, wreck) in &mut cars {
        l.hold = if l.brake { BRAKE_HOLD } else { (l.hold - time.delta_secs()).max(0.0) };
        let player = driving.0 == Some(e);
        let flashing = match (police, ambulance) {
            (Some(p), _) => !player && !ai && (wanted.level > 0 || p.investigating()),
            (_, Some(a)) => if player { ambulance_shift } else { a.job != crate::ambulance::Job::Idle },
            _ => false,
        };
        // an ambulance stopped to load: hazard lights
        let indicate = if ambulance.is_some_and(|a| matches!(a.job, crate::ambulance::Job::Load(_))) { Indicate::Both } else { l.indicate };
        let state = State { night: on.0 && (driver || player), brake: l.hold > 0.0, indicate, alarm: alarm.map(|a| a.0), flashing };
        for &child in children {
            let Ok((lamp, mut vis, mut mat)) = lamps.get_mut(child) else { continue };
            let (lit, alt) = if wreck { (false, false) } else { state.lit(*lamp, t) };
            vis.set_if_neq(if lit { Visibility::Inherited } else { Visibility::Hidden });
            let want = &assets.materials[material(*lamp, alt)];
            if mat.0 != *want {
                mat.0 = want.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{DEFS_DIR, Defs};

    /// Every vehicle def's parts are on its sprites, where the texture generator drew them:
    /// headlights on the pale yellow lamps, tail lights on the red ones, roof lights on the red
    /// and blue bar, indicators on the body; axles front to back within the sprite. Also the
    /// turning and the lights' logic, folded in.
    #[test]
    fn parts_sit_where_the_sprites_draw_them() {
        use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
        let defs = Defs::load(DEFS_DIR).unwrap();
        for (name, def) in &defs.vehicles {
            let p = &def.parts;
            let (w, h) = (def.size[0] * 128.0, def.size[1] * 128.0);
            assert!(0.0 < p.axles[0] && p.axles[0] < p.axles[1] && p.axles[1] < h, "{name}: axles {:?}", p.axles);
            assert!(p.track >= 0.0 && p.track < w, "{name}: track {}", p.track);
            assert!(!p.headlights.is_empty() && !p.tail_lights.is_empty() && p.indicators.len() >= 2, "{name}: lights missing");
            for sprite in &def.sprites {
                let bytes = std::fs::read(format!("assets/textures/{sprite}.png")).unwrap();
                let img = Image::from_buffer(&bytes, ImageType::Extension("png"), CompressedImageFormats::NONE, true, ImageSampler::Default, RenderAssetUsages::default()).unwrap();
                assert_eq!((img.width() as f32, img.height() as f32), (w, h), "{sprite}: the def's size");
                let px = |q: [f32; 2]| {
                    let i = (q[1] as usize * img.width() as usize + q[0] as usize) * 4;
                    let d = img.data.as_ref().unwrap();
                    [d[i], d[i + 1], d[i + 2], d[i + 3]]
                };
                let check = |what: &str, pts: &[[f32; 2]], ok: &dyn Fn([u8; 4]) -> bool| {
                    for &q in pts {
                        assert!(q[0] >= 0.0 && q[0] < w && q[1] >= 0.0 && q[1] < h, "{sprite}: {what} {q:?} off the sprite");
                        assert!(ok(px(q)), "{sprite}: {what} {q:?} is on {:?}", px(q));
                    }
                };
                check("headlight", &p.headlights, &|c| c[0] > 240 && c[1] > 235 && (175..215).contains(&c[2]) && c[3] > 200);
                // the old cars are drawn without tail lights: theirs glow on the body
                let tail = |c: [u8; 4]| sprite.starts_with("car_old") || (c[0] > 180 && c[1] < 50 && c[2] < 50);
                check("tail light", &p.tail_lights, &|c| tail(c) && c[3] > 200);
                check("indicator", &p.indicators, &|c| c[3] > 200);
                for (i, &r) in p.roof_lights.iter().enumerate() {
                    let red = i % 2 == 0;
                    check("roof light", &[r], &|c| if red { c[0] > 200 && c[2] < 60 } else { c[2] > 200 && c[0] < 60 });
                }
            }
        }
        turning_pivots_on_the_rear_axle(&defs);
        what_lights_up();
    }

    /// Turning: the rear axle comes from the sprite (`parts.axles`) and stays put while the car
    /// turns; the turning circle at full lock is what it was with the old hand-set wheelbases, or
    /// up to 15% tighter (fix/car-feel: spicier steering).
    fn turning_pivots_on_the_rear_axle(defs: &Defs) {
        // wheelbase and max_steer before the axles came from the sprites
        let old = |name: &str| match name {
            "truck" => (0.55, 0.5),
            "motorbike" => (0.22, 0.7),
            "ambulance" => (0.4, 0.55),
            _ => (0.34, 0.6f32),
        };
        // New York's never had others
        for (name, d) in defs.vehicles.iter().filter(|(n, _)| !n.starts_with("ny_")) {
            let h = d.handling;
            let sprite_axle = crate::defs::Parts::offset([0.0, d.parts.axles[1]], d.size).y;
            assert!((h.rear_axle + sprite_axle).abs() < 1e-5 && h.rear_axle > 0.0, "{name}: rear axle {}", h.rear_axle);
            let (pos, heading, turned) = (Vec2::new(3.0, 4.0), 0.3, 0.8);
            let next = crate::vehicles::pivot(pos, heading, turned, h.rear_axle);
            let axle = |p: Vec2, a: f32| p - crate::common::forward(a) * h.rear_axle;
            assert!(axle(pos, heading).distance(axle(next, turned)) < 1e-5, "{name}: the rear axle moved");
            assert!(next.distance(pos) > 0.01, "{name}: the middle didn't swing round");
            let (wb, steer) = old(name);
            let (was, is) = (wb / steer.tan(), h.wheelbase / h.max_steer.tan());
            assert!((0.85..1.03).contains(&(is / was)), "{name}: turning circle {is} (was {was})");
        }
    }


    /// What lights up when (one test with the parts': each test costs its start-up).
    fn what_lights_up() {
        let s = |brake, alarm, flashing| State { night: false, brake, indicate: Indicate::Off, alarm, flashing };
        let idle = s(false, None, false);
        for lamp in [Lamp::Head, Lamp::Tail, Lamp::Brake, Lamp::Indicator(true), Lamp::Roof(0)] {
            assert!(!idle.lit(lamp, 0.1).0, "{lamp:?} on by default");
        }
        assert_eq!(s(true, None, false).lit(Lamp::Brake, 0.1), (true, false), "brake lights");
        let alarm = s(false, Some(1.1), false);
        assert_eq!(alarm.lit(Lamp::Head, 0.0), (true, true), "the alarm: headlights orange");
        assert!(alarm.lit(Lamp::Indicator(false), 0.0).0 && !s(false, Some(1.3), false).lit(Lamp::Indicator(false), 0.0).0, "...blinking");
        let left = State { indicate: Indicate::Left, ..s(false, None, false) };
        assert!(left.lit(Lamp::Indicator(true), 0.1).0 && !left.lit(Lamp::Indicator(true), 0.3).0 && !left.lit(Lamp::Indicator(false), 0.1).0);
        let roof = s(false, None, true);
        assert!(roof.lit(Lamp::Roof(0), 0.1).0 != roof.lit(Lamp::Roof(1), 0.1).0, "red and blue in turn");
        let night = State { night: true, ..idle };
        assert_eq!((night.lit(Lamp::Head, 0.0), night.lit(Lamp::Tail, 0.0)), ((true, false), (true, false)));
    }
}
