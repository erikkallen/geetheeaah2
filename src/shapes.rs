//! 3D shapes for vehicles and people: a low-poly body with its own sprite laid over it from
//! above, so every colour, wreck and the 8-bit look fit without textures of their own. A
//! vehicle def names its shape (`"shape": "saloon"`); without one it is a flat sprite. The
//! numbers follow where tools/textures/*.py draws the parts.
//!
//! Points are in sprite pixels (128 = a cell): x to the right, y back towards the tail, as
//! `defs::Parts`, plus the height above the road.

use crate::sprite::{self, PX};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use serde::Deserialize;

/// How far above the road a car's origin is (its `sprite::transform` lift).
pub const CAR_LIFT: f32 = 0.04;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Flat,
    /// The boxy car of tools/textures/cars.py (32x64 px).
    Saloon,
    /// The police car of police.py: a saloon with rounder ends and a light bar (32x64).
    Police,
    /// The low wedge with a spoiler of vehicles.py (32x64).
    Sports,
    /// The round old car of vehicles.py: fenders and bumpers (32x64).
    Old,
    /// The truck of vehicles.py: a cab and a cargo box (40x96).
    Truck,
    /// The van of ambulance.py (36x72).
    Van,
    /// The motorbike of vehicles.py (16x40).
    Motorbike,
}

impl Shape {
    /// The body's mesh for a sprite of `size` cells, its origin `CAR_LIFT` above the road.
    pub fn mesh(self, size: [f32; 2]) -> Mesh {
        if self == Shape::Flat { sprite::quad(size[0], size[1], 0.0, 1.0) } else { self.faces(size).mesh() }
    }

    /// Height of the highest part above the vehicle's origin.
    pub fn roof(self) -> f32 {
        let h = match self {
            Shape::Flat => return 0.0,
            Shape::Saloon => 23.0,
            Shape::Police => 26.0,
            Shape::Sports => 17.0,
            Shape::Old => 24.0,
            Shape::Truck => 35.0,
            Shape::Van => 33.0,
            Shape::Motorbike => 17.0,
        };
        h * PX - CAR_LIFT
    }

    /// Heights above the vehicle's origin where lamps at `points` of the sprite shine: on top
    /// of what is there and right before and behind it.
    pub fn lamp_heights(self, size: [f32; 2], points: &[[f32; 2]]) -> Vec<f32> {
        if self == Shape::Flat {
            return vec![0.0; points.len()];
        }
        let f = self.faces(size);
        points.iter().map(|&[x, y]| [-5.0, 0.0, 5.0].into_iter().filter_map(|d| f.top(Vec2::new(x, y + d))).fold(0.0, f32::max)).collect()
    }

    fn faces(self, size: [f32; 2]) -> Faces {
        let mut f = Faces::new(size, CAR_LIFT);
        let v = Vec2::new;
        match self {
            Shape::Flat => {}
            Shape::Saloon => {
                f.hull(3.0, &[(1.0, 11.0, 8.0), (3.0, 12.0, 11.0), (16.0, 12.0, 13.0), (51.0, 12.0, 13.0), (61.0, 12.0, 12.0), (63.0, 11.0, 8.0)]);
                f.cabin([16.0, 24.0, 44.0, 51.0], [13.0, 23.0], [10.0, 8.0], v(21.5, 20.5));
                f.wheels(&[16.0, 48.0], 2.0, v(3.5, 16.5));
            }
            Shape::Police => {
                f.hull(3.0, &[(3.0, 6.0, 8.0), (5.0, 9.5, 11.0), (9.0, 11.0, 12.0), (17.0, 11.0, 13.0), (49.0, 11.0, 13.0), (55.0, 11.0, 12.0), (59.0, 9.5, 11.0), (61.0, 6.0, 8.0)]);
                f.cabin([17.0, 23.0, 44.0, 49.0], [13.0, 23.0], [9.5, 8.0], v(21.0, 20.5));
                f.block([9.0, 23.0], [30.0, 34.0], [23.0, 26.0], None);
                f.wheels(&[17.0, 49.0], 3.0, v(3.9, 17.5));
            }
            Shape::Sports => {
                f.hull(2.5, &[(2.0, 7.5, 6.0), (4.0, 8.5, 7.5), (14.0, 12.0, 9.0), (20.0, 12.0, 10.0), (55.0, 12.0, 11.0), (62.0, 12.0, 9.0)]);
                f.cabin([20.0, 32.0, 40.0, 54.0], [10.0, 17.0], [8.5, 7.0], v(21.5, 30.5));
                f.block([3.0, 29.0], [55.0, 59.0], [14.0, 16.0], None); // spoiler
                f.wheels(&[15.5, 49.5], 2.0, v(3.5, 16.5));
            }
            Shape::Old => {
                f.hull(3.0, &[(3.0, 4.0, 8.0), (5.0, 7.0, 10.0), (9.0, 9.5, 12.0), (20.0, 10.0, 14.0), (46.0, 10.0, 14.0), (55.0, 9.5, 12.0), (59.0, 7.0, 10.0), (61.0, 4.0, 8.0)]);
                f.cabin([20.0, 26.0, 42.0, 46.0], [14.0, 24.0], [9.0, 7.5], v(20.5, 23.5));
                for y in [17.0, 49.0] {
                    f.disc(v(16.0, y), v(12.5, 8.5), [4.0, 10.5], 1.0, 12); // fenders
                }
                for y in [1.0, 61.0] {
                    f.block([5.0, 27.0], [y, y + 2.0], [4.0, 7.0], None);
                }
                f.wheels(&[16.5, 48.5], 2.0, v(2.6, 16.5));
            }
            Shape::Truck => {
                f.hull(5.0, &[(2.0, 11.0, 14.0), (4.0, 14.0, 16.0), (6.0, 15.0, 17.0), (12.0, 15.0, 29.0), (22.0, 15.0, 29.0), (26.0, 11.0, 28.0)]);
                f.block([10.0, 30.0], [25.0, 30.0], [4.0, 9.0], Some(v(3.5, 14.5)));
                f.block([3.0, 37.0], [28.0, 94.0], [8.0, 35.0], None);
                f.wheels(&[14.5, 62.5, 76.5, 88.5], 2.0, v(2.6, 14.5));
            }
            Shape::Van => {
                f.hull(4.0, &[(2.0, 8.0, 14.0), (4.0, 11.5, 17.0), (8.5, 13.0, 18.0), (16.0, 13.0, 30.0), (66.0, 13.0, 30.0), (68.0, 11.5, 29.5), (70.0, 8.0, 28.0)]);
                f.block([9.0, 27.0], [17.0, 21.0], [30.0, 33.0], None);
                f.wheels(&[17.0, 57.0], 3.0, v(3.9, 17.0));
            }
            Shape::Motorbike => {
                for y in [1.0, 29.0] {
                    f.block([6.3, 9.7], [y, y + 10.0], [0.0, 10.0], None); // wheels
                }
                f.block([6.5, 9.5], [9.0, 31.0], [4.0, 9.0], None);
                f.block([6.3, 9.7], [3.0, 6.0], [10.0, 14.0], None); // headlight
                f.block([0.3, 15.7], [9.2, 10.8], [15.0, 17.0], None); // handlebar
                f.disc(v(8.0, 16.0), v(3.8, 4.8), [8.0, 15.0], 0.7, 8); // tank
                f.block([5.2, 10.8], [20.0, 30.7], [9.0, 13.0], None); // seat
            }
        }
        f
    }
}

/// How far above the ground a person's origin is (their `sprite::transform` lift).
pub const PERSON_LIFT: f32 = 0.03;
/// Height of a standing person's hips.
const HIPS: f32 = 12.0;
/// Riders are drawn a bit smaller, so the bike shows around them.
pub const RIDER_SCALE: f32 = 0.8;

/// Where the origin of a person on a motorbike is above the bike's: their hips on the seat, the
/// legs of the standing pose inside the bike.
pub fn saddle() -> f32 {
    12.0 * PX - CAR_LIFT - (HIPS * PX - PERSON_LIFT) * RIDER_SCALE
}

/// Half the width of a person's body as drawn (people.py); the player's can be 6 to 10
/// (character.py).
pub const BODY_HALF: f32 = 8.0;

/// Someone standing or walking, in frame `i` of the walk cycle (people.py: 4 frames of 32x32
/// side by side), the body `half` px wide each side.
pub fn walker(i: usize, half: f32) -> Mesh {
    let v = Vec2::new;
    let mut f = Faces::new([32.0 * PX; 2], PERSON_LIFT);
    (f.at, f.sheet) = (v(32.0 * i as f32, 0.0), v(128.0, 32.0));
    let step = [0.0, 1.0, 0.0, -1.0][i];
    // the sheet shows a shoe only in the second frame, behind the body
    let shoe = Some(v(32.0 + 19.0, 24.5));
    for (x, sgn) in [(13.0, -1.0), (19.0, 1.0)] {
        let y = 15.0 + sgn * step * 5.0;
        f.block([x - 2.0, x + 2.0], [y, y + 6.0], [0.0, 3.0], shoe);
        f.limb(Vec3::new(x, HIPS, 17.0), Vec3::new(x, 2.0, y + 3.5), 2.0, shoe);
        // the arm on this side swings the other way: from the shoulder down to the hand in front
        let (x, y) = (16.0 + sgn * half, -sgn * step * 2.0);
        f.limb(Vec3::new(x, 19.5, 20.5 + y), Vec3::new(x, 14.5, 9.5 + y), 2.0, None);
    }
    f.disc(v(16.0, 17.0), v(half, 5.0), [HIPS - 1.0, 22.0], 0.8, 10); // body
    f.disc(v(16.0, 15.0), v(4.9, 4.9), [21.0, 27.0], 0.95, 8); // head: hair or cap behind, face in front
    f.disc(v(16.0, 15.0), v(4.6, 4.6), [27.0, 30.0], 0.6, 8);
    f.block([13.2, 18.8], [7.2, 11.0], [25.5, 27.0], None); // a cap's visor; without one it's see-through there
    f.mesh()
}

/// Someone on the ground; the poses of the 48x48 sprites in people.py and melee.py.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lying {
    /// Knocked down, on their back.
    Down,
    /// Run over or shot.
    Dead,
    /// Beaten to death, curled up.
    Beaten,
}

/// Someone on the ground, on the flat sprite (its blood, its stars).
pub fn lying(pose: Lying) -> Mesh {
    let v = Vec2::new;
    // arms, legs; the middle of the head; half the body's width
    let (limbs, head, half) = match pose {
        Lying::Down => ([[18, 20, 10, 26], [30, 20, 38, 26], [21, 30, 19, 42], [27, 30, 30, 42]], v(24.0, 12.5), 8.0),
        Lying::Dead => ([[16, 18, 5, 10], [32, 18, 43, 13], [19, 30, 12, 43], [29, 30, 38, 41]], v(32.0, 11.5), 11.0),
        Lying::Beaten => ([[18, 20, 22, 12], [30, 20, 27, 11], [20, 30, 28, 36], [28, 30, 34, 37]], v(25.0, 12.5), 8.0),
    };
    let mut f = Faces::new([48.0 * PX; 2], PERSON_LIFT);
    let ground = 1.5;
    f.face(Vec3::new(24.0, 0.0, 24.0), [v(0.0, 0.0), v(48.0, 0.0), v(48.0, 48.0), v(0.0, 48.0)].map(|p| Vec3::new(p.x, ground, p.y)), None);
    for l in limbs {
        let [a, b] = [v(l[0] as f32, l[1] as f32), v(l[2] as f32, l[3] as f32)];
        let end = b + (b - a).normalize() * 1.8;
        f.limb(Vec3::new(a.x, 5.0, a.y), Vec3::new(end.x, 3.5, end.y), 1.9, None);
    }
    f.disc(v(24.0, 24.0), v(half, 7.0), [ground, 9.0], 0.75, 10);
    f.disc(head, v(4.9, 4.4), [ground, 7.0], 0.95, 8);
    f.disc(head, v(4.6, 4.1), [7.0, 9.5], 0.6, 8);
    f.mesh()
}

/// Flat-shaded faces, collected.
struct Faces {
    size: Vec2,
    /// The origin's height, cells.
    lift: f32,
    /// Where this sprite starts in its image, and the image's size, px.
    at: Vec2,
    sheet: Vec2,
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
}

impl Faces {
    fn new(size: [f32; 2], lift: f32) -> Faces {
        let size = Vec2::from(size);
        Faces { size, lift, at: Vec2::ZERO, sheet: size / PX, pos: vec![], uv: vec![] }
    }

    /// Half the sprite's width in pixels: the middle line.
    fn mid(&self) -> f32 {
        self.size.x / PX / 2.0
    }

    /// A four-cornered face (x, height, y) of a part around `middle`, facing away from it;
    /// textured from above, or all in the image's colour at `ink`.
    fn face(&mut self, middle: Vec3, mut c: [Vec3; 4], ink: Option<Vec2>) {
        if (c[2] - c[0]).cross(c[3] - c[1]).dot((c[0] + c[1] + c[2] + c[3]) / 4.0 - middle) < 0.0 {
            c.reverse();
        }
        for i in [0, 1, 2, 0, 2, 3] {
            let p = c[i];
            self.pos.push([p.x * PX - self.size.x / 2.0, p.y * PX - self.lift, p.z * PX - self.size.y / 2.0]);
            self.uv.push((ink.unwrap_or(p.xz() + self.at) / self.sheet).to_array());
        }
    }

    /// A body with bevelled top edges along the middle line, from height `sill` up: its
    /// cross-sections from front to back (y, half its width, height of its top).
    fn hull(&mut self, sill: f32, sections: &[(f32, f32, f32)]) {
        const BEVEL: f32 = 1.5;
        let mid = self.mid();
        let ring = |(y, half, top): (f32, f32, f32)| {
            [(-half, sill), (-half, top - BEVEL), (BEVEL - half, top), (half - BEVEL, top), (half, top - BEVEL), (half, sill)].map(|(x, h)| Vec3::new(mid + x, h, y))
        };
        for s in sections.windows(2) {
            let (a, b) = (ring(s[0]), ring(s[1]));
            let inside = Vec3::new(mid, sill, (s[0].0 + s[1].0) / 2.0);
            for i in 0..5 {
                self.face(inside, [a[i], a[i + 1], b[i + 1], b[i]], None);
            }
        }
        let inside = Vec3::new(mid, sill, (sections[0].0 + sections[sections.len() - 1].0) / 2.0);
        for &end in [&sections[0], &sections[sections.len() - 1]] {
            let r = ring(end);
            self.face(inside, [r[0], r[1], r[4], r[5]], None);
            self.face(inside, [r[1], r[2], r[3], r[4]], None);
        }
    }

    /// A cabin on the middle line: `y` of the windscreen's foot and top and the rear window's
    /// top and foot, as drawn; `h` its foot and roof; `half` its half width there; side windows
    /// in the colour at `glass`.
    fn cabin(&mut self, y: [f32; 4], h: [f32; 2], half: [f32; 2], glass: Vec2) {
        let mid = self.mid();
        let inside = Vec3::new(mid, (h[0] + h[1]) / 2.0, (y[1] + y[2]) / 2.0);
        let row = |side: f32| [(y[0], 0), (y[1], 1), (y[2], 1), (y[3], 0)].map(|(y, i): (f32, usize)| Vec3::new(mid + side * half[i], h[i], y));
        let (l, r) = (row(-1.0), row(1.0));
        for i in 0..3 {
            self.face(inside, [l[i], r[i], r[i + 1], l[i + 1]], None);
        }
        self.face(inside, l, Some(glass));
        self.face(inside, r, Some(glass));
    }

    /// A box without its underside.
    fn block(&mut self, x: [f32; 2], y: [f32; 2], h: [f32; 2], ink: Option<Vec2>) {
        let inside = Vec3::new(x[0] + x[1], h[0] + h[1], y[0] + y[1]) / 2.0;
        let c = |i: usize, j: usize, k: usize| Vec3::new(x[i], h[k], y[j]);
        self.face(inside, [c(0, 0, 1), c(1, 0, 1), c(1, 1, 1), c(0, 1, 1)], ink);
        for i in [0, 1] {
            self.face(inside, [c(i, 0, 0), c(i, 1, 0), c(i, 1, 1), c(i, 0, 1)], ink);
            self.face(inside, [c(0, i, 0), c(1, i, 0), c(1, i, 1), c(0, i, 1)], ink);
        }
    }

    /// A round part of `n` sides without its underside: radii `r`, `top` times as wide at the top.
    fn disc(&mut self, at: Vec2, r: Vec2, h: [f32; 2], top: f32, n: usize) {
        let p = |k: usize, r: Vec2, h: f32| {
            let (sin, cos) = (k as f32 / n as f32 * std::f32::consts::TAU).sin_cos();
            Vec3::new(at.x + r.x * cos, h, at.y + r.y * sin)
        };
        let inside = Vec3::new(at.x, h[0], at.y);
        let peak = Vec3::new(at.x, h[1], at.y);
        for k in 0..n {
            self.face(inside, [p(k, r, h[0]), p(k + 1, r, h[0]), p(k + 1, r * top, h[1]), p(k, r * top, h[1])], None);
        }
        for k in (0..n).step_by(2) {
            self.face(inside, [peak, p(k, r * top, h[1]), p(k + 1, r * top, h[1]), p(k + 2, r * top, h[1])], None);
        }
    }

    /// An arm or leg from `a` to `b` (x, height, y), `half` px thick each way.
    fn limb(&mut self, a: Vec3, b: Vec3, half: f32, ink: Option<Vec2>) {
        let along = (b - a).normalize();
        // across it, level; for one hanging straight down any way will do
        let side = along.cross(Vec3::Y).normalize_or(Vec3::X) * half;
        let up = side.cross(along).normalize() * half;
        let ring = |p: Vec3| [p - side - up, p - side + up, p + side + up, p + side - up];
        let (r, q, inside) = (ring(a), ring(b), (a + b) / 2.0);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.face(inside, [r[i], r[j], q[j], q[i]], ink);
        }
        self.face(inside, r, ink);
        self.face(inside, q, ink);
    }

    /// Wheels on both sides at each axle `y`, their outsides `edge` px from the sprite's edge.
    fn wheels(&mut self, axles: &[f32], edge: f32, tyre: Vec2) {
        let w = self.size.x / PX;
        for &y in axles {
            for x in [edge, w - edge - 5.0] {
                self.block([x, x + 5.0], [y - 4.8, y + 4.8], [0.0, 8.0], Some(tyre));
            }
        }
    }

    /// Height of the highest face over point `p` of the sprite.
    fn top(&self, p: Vec2) -> Option<f32> {
        let p = p * PX - self.size / 2.0;
        let over = |t: &[[f32; 3]]| {
            let [a, b, c] = [t[0], t[1], t[2]].map(Vec3::from);
            let (u, v, w) = (b.xz() - a.xz(), c.xz() - a.xz(), p - a.xz());
            let area = u.perp_dot(v);
            let (s, t) = (w.perp_dot(v) / area, u.perp_dot(w) / area);
            (area.abs() > 1e-9 && s >= -1e-4 && t >= -1e-4 && s + t <= 1.0001).then(|| a.y + s * (b.y - a.y) + t * (c.y - a.y))
        };
        self.pos.chunks(3).filter_map(over).reduce(f32::max)
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_computed_flat_normals()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vehicles_stand_on_the_road_under_their_sprites() {
        let defs = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap();
        for (name, def) in &defs.vehicles {
            let (shape, size) = (def.shape, def.size);
            assert_ne!(shape, Shape::Flat, "{name}");
            let mesh = shape.mesh(size);
            let get = |a| mesh.attribute(a).unwrap().as_float3().unwrap();
            let (pos, normals) = (get(Mesh::ATTRIBUTE_POSITION), get(Mesh::ATTRIBUTE_NORMAL));
            assert!(pos.len() / 3 < 250, "{name}: {} triangles", pos.len() / 3);
            let ys = || pos.iter().map(|p| p[1]);
            assert!((ys().fold(f32::MAX, f32::min) + CAR_LIFT).abs() < 1e-5, "{name}: wheels on the road");
            assert!((ys().fold(f32::MIN, f32::max) - shape.roof()).abs() < 1e-5, "{name}: roof()");
            assert!(pos.iter().all(|p| p[0].abs() <= size[0] / 2.0 && p[2].abs() <= size[1] / 2.0), "{name}: within its sprite");
            assert!(normals.iter().all(|n| n[1] > -1e-4), "{name}: a face looks down");
            // every lamp has the body under it
            for lamps in [&def.parts.headlights, &def.parts.tail_lights, &def.parts.roof_lights] {
                let h = shape.lamp_heights(size, lamps);
                assert!(h.iter().all(|&h| h > 0.0 && h <= shape.roof() + 1e-5), "{name}: lamps at {h:?}");
            }
        }
        // people (in this test: each test costs a start-up)
        let people = (0..4).map(|i| walker(i, BODY_HALF)).chain([Lying::Down, Lying::Dead, Lying::Beaten].map(lying));
        for (i, mesh) in people.enumerate() {
            let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            let ys = || pos.iter().map(|p| p[1] + PERSON_LIFT);
            assert!(pos.len() / 3 < 300, "person {i}: {} triangles", pos.len() / 3);
            assert!(ys().all(|y| y > -1e-5 && y < crate::common::PERSON_HEIGHT), "person {i}: on the ground, under a doorway");
        }
    }
}
