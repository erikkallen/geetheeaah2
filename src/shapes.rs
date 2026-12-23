//! 3D shapes for vehicles: a low-poly body with the vehicle's own sprite laid over it from
//! above, so every colour, wreck and the 8-bit look fit without textures of their own. A
//! vehicle def names its shape (`"shape": "saloon"`); without one it is a flat sprite.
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
}

/// Height of the saloon's bonnet and boot, and of its roof.
const DECK: f32 = 13.0;
const ROOF: f32 = 23.0;
/// The hull from front to back: y, half its width, height of its top.
const HULL: [(f32, f32, f32); 6] = [(1.0, 11.0, 8.0), (3.0, 12.0, 11.0), (16.0, 12.0, DECK), (51.0, 12.0, DECK), (61.0, 12.0, 12.0), (63.0, 11.0, 8.0)];
/// The hull's underside, and how far its top edge is bevelled.
const SILL: f32 = 3.0;
const BEVEL: f32 = 1.5;
/// The cabin: y of the windscreen's foot and top, the rear window's top and foot, as drawn;
/// half its width at the foot and at the roof.
const CABIN: [f32; 4] = [16.0, 24.0, 44.0, 51.0];
const CABIN_HALF: [f32; 2] = [10.0, 8.0];
/// Where the sprite has dark window glass (side windows) and tyre.
const GLASS: Vec2 = Vec2::new(21.5, 20.5);
const TYRE: Vec2 = Vec2::new(3.5, 16.5);

impl Shape {
    /// The body's mesh for a sprite of `size` cells, its origin `CAR_LIFT` above the road.
    pub fn mesh(self, size: [f32; 2]) -> Mesh {
        match self {
            Shape::Flat => sprite::quad(size[0], size[1], 0.0, 1.0),
            Shape::Saloon => saloon(size),
        }
    }

    /// Height of the bonnet and boot above the car's origin: where its lights are.
    pub fn deck(self) -> f32 {
        self.above(DECK)
    }

    /// Height of the roof above the car's origin.
    pub fn roof(self) -> f32 {
        self.above(ROOF)
    }

    fn above(self, h: f32) -> f32 {
        if self == Shape::Flat { 0.0 } else { h * PX - CAR_LIFT }
    }
}

/// Flat-shaded faces, collected.
struct Faces {
    size: Vec2,
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
}

impl Faces {
    /// A four-cornered face (x, height, y) of a convex part around `middle`, facing away from
    /// it; textured from above, or all in the sprite's colour at `ink`.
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

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_computed_flat_normals()
    }
}

fn saloon(size: [f32; 2]) -> Mesh {
    let mut f = Faces { size: Vec2::from(size), pos: vec![], uv: vec![] };
    let mid = size[0] / PX / 2.0;
    let v = Vec3::new;

    // the hull: at each y a cross-section, left sill over the top to the right sill
    let inside = v(mid, (SILL + DECK) / 2.0, 32.0);
    let ring = |(y, half, top): (f32, f32, f32)| {
        [(-half, SILL), (-half, top - BEVEL), (BEVEL - half, top), (half - BEVEL, top), (half, top - BEVEL), (half, SILL)].map(|(x, h)| v(mid + x, h, y))
    };
    for s in HULL.windows(2) {
        let (a, b) = (ring(s[0]), ring(s[1]));
        for i in 0..5 {
            f.face(inside, [a[i], a[i + 1], b[i + 1], b[i]], None);
        }
    }
    for end in [HULL[0], HULL[5]] {
        let r = ring(end);
        f.face(inside, [r[0], r[1], r[4], r[5]], None);
        f.face(inside, [r[1], r[2], r[3], r[4]], None);
    }

    // the cabin: windscreen, roof and rear window as drawn, side windows of the same glass
    let inside = v(mid, (DECK + ROOF) / 2.0, 34.0);
    let [foot, top] = CABIN_HALF;
    let row = |side: f32| [(CABIN[0], foot, DECK), (CABIN[1], top, ROOF), (CABIN[2], top, ROOF), (CABIN[3], foot, DECK)].map(|(y, half, h)| v(mid + side * half, h, y));
    let (l, r) = (row(-1.0), row(1.0));
    for i in 0..3 {
        f.face(inside, [l[i], r[i], r[i + 1], l[i + 1]], None);
    }
    f.face(inside, l, Some(GLASS));
    f.face(inside, r, Some(GLASS));

    // wheels: their top and three sides, half in the hull
    for x in [4.5, 27.5] {
        for y in [16.0, 48.0] {
            let (at, w, l, h) = (v(x, 4.0, y), 2.5, 5.0, 8.0);
            let c = |sx: f32, sy: f32, h: f32| v(x + sx * w, h, y + sy * l);
            f.face(at, [c(-1.0, -1.0, h), c(1.0, -1.0, h), c(1.0, 1.0, h), c(-1.0, 1.0, h)], Some(TYRE));
            let out = (x - mid).signum();
            f.face(at, [c(out, -1.0, 0.0), c(out, 1.0, 0.0), c(out, 1.0, h), c(out, -1.0, h)], Some(TYRE));
            for end in [-1.0, 1.0] {
                f.face(at, [c(-1.0, end, 0.0), c(1.0, end, 0.0), c(1.0, end, h), c(-1.0, end, h)], Some(TYRE));
            }
        }
    }
    f.mesh()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saloon_stands_on_the_road_under_its_sprite() {
        let size = [0.25, 0.5];
        let mesh = Shape::Saloon.mesh(size);
        let get = |a| mesh.attribute(a).unwrap().as_float3().unwrap();
        let (pos, normals) = (get(Mesh::ATTRIBUTE_POSITION), get(Mesh::ATTRIBUTE_NORMAL));
        assert!(pos.len() / 3 < 150, "{} triangles", pos.len() / 3);
        let ys = || pos.iter().map(|p| p[1]);
        assert!((ys().fold(f32::MAX, f32::min) + CAR_LIFT).abs() < 1e-5, "wheels on the road");
        assert!((ys().fold(f32::MIN, f32::max) - Shape::Saloon.roof()).abs() < 1e-5);
        assert!(pos.iter().all(|p| p[0].abs() <= size[0] / 2.0 && p[2].abs() <= size[1] / 2.0), "within its sprite");
        // outward: nothing faces down, and the roof faces up
        assert!(normals.iter().all(|n| n[1] > -1e-4));
        assert!(pos.iter().zip(normals).filter(|(p, _)| p[1] > Shape::Saloon.roof() - 1e-5).any(|(_, n)| n[1] > 0.999));
    }
}
