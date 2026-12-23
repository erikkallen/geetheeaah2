//! 3D shapes for vehicles: a low-poly body with the vehicle's own sprite laid over it from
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
        let mut f = Faces { size: Vec2::from(size), pos: vec![], uv: vec![] };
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

/// Flat-shaded faces, collected.
struct Faces {
    size: Vec2,
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
}

impl Faces {
    /// Half the sprite's width in pixels: the middle line.
    fn mid(&self) -> f32 {
        self.size.x / PX / 2.0
    }

    /// A four-cornered face (x, height, y) of a part around `middle`, facing away from it;
    /// textured from above, or all in the sprite's colour at `ink`.
    fn face(&mut self, middle: Vec3, mut c: [Vec3; 4], ink: Option<Vec2>) {
        if (c[2] - c[0]).cross(c[3] - c[1]).dot((c[0] + c[1] + c[2] + c[3]) / 4.0 - middle) < 0.0 {
            c.reverse();
        }
        for i in [0, 1, 2, 0, 2, 3] {
            let p = c[i];
            self.pos.push([p.x * PX - self.size.x / 2.0, p.y * PX - CAR_LIFT, p.z * PX - self.size.y / 2.0]);
            self.uv.push((ink.unwrap_or(p.xz()) * PX / self.size).to_array());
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
    }
}
