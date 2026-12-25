//! 3D shapes for vehicles, people and map objects: a low-poly body with its own sprite laid over it from
//! above, so every colour, and wreck fits without textures of their own. A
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
    // New York's, all of ny_cars.py
    /// The big square 70s saloon (36x72).
    Sedan,
    /// That with a light bar.
    Cruiser,
    /// That with its roof to the back and a rack on it.
    Wagon,
    /// The delivery van, short nose, graffiti all over (36x72).
    Delivery,
    /// The stretched saloon (36x96).
    Limo,
    /// The garbage truck: a cab, a ribbed body and a hopper with bags (40x96).
    Garbage,
    /// The muscle car: long bonnet with a scoop, fastback (32x64).
    Muscle,
    // the gangsters', gangster_cars.py
    /// Miami's: long and low, the spare wheel on the boot (36x80).
    Lowrider,
    /// New York's: wide and square, an upright grille (40x80).
    Brougham,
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
            Shape::Sedan | Shape::Limo => 24.0,
            Shape::Cruiser => 27.0,
            Shape::Wagon => 26.0,
            Shape::Delivery => 33.0,
            Shape::Garbage => 36.0,
            Shape::Muscle => 20.5,
            Shape::Lowrider => 20.0,
            Shape::Brougham => 25.5,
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
            Shape::Sedan | Shape::Cruiser | Shape::Wagon => {
                f.hull(3.0, &[(1.0, 12.5, 9.0), (3.0, 13.0, 12.0), (20.0, 13.0, 14.0), (56.0, 13.0, 14.0), (69.0, 13.0, 13.0), (71.0, 12.5, 9.0)]);
                let back = if self == Shape::Wagon { [64.0, 69.0] } else { [48.0, 56.0] };
                f.cabin([20.0, 28.0, back[0], back[1]], [14.0, 24.0], [11.0, 9.0], v(22.0, 25.0));
                match self {
                    Shape::Cruiser => f.block([9.0, 27.0], [36.0, 40.0], [24.0, 27.0], None),
                    Shape::Wagon => {
                        for x in [9.0, 25.0] {
                            f.block([x, x + 2.0], [31.0, 62.0], [24.0, 26.0], None);
                        }
                    }
                    _ => {}
                }
                f.wheels(&[16.0, 54.0], 2.0, v(3.0, 16.0));
            }
            Shape::Delivery => {
                f.hull(4.0, &[(1.0, 12.0, 12.0), (3.0, 13.0, 16.0), (9.0, 13.5, 18.0), (17.0, 13.0, 33.0), (68.0, 13.0, 33.0), (71.0, 12.5, 32.0)]);
                // the doors' windows, and tags in the colours of those on the roof
                let (pink, blue, yellow) = (v(12.0, 34.0), v(20.0, 50.0), v(26.0, 36.0));
                for side in [-1.0, 1.0] {
                    f.panel(side * 13.6, [18.0, 27.0], [20.0, 29.0], v(22.0, 12.0));
                    for (y, h, ink) in [([32.0, 44.0], [20.0, 24.0], pink), ([32.0, 36.0], [11.0, 20.0], pink), ([40.0, 44.0], [11.0, 20.0], pink), ([47.0, 51.0], [10.0, 26.0], blue), ([51.0, 60.0], [10.0, 14.0], blue), ([56.0, 65.0], [20.0, 25.0], yellow)] {
                        f.panel(side * 13.4, y, h, ink);
                    }
                }
                f.wheels(&[15.0, 57.0], 2.0, v(3.0, 15.0));
            }
            Shape::Limo => {
                f.hull(3.0, &[(1.0, 12.5, 9.0), (3.0, 13.0, 12.0), (20.0, 13.0, 14.0), (80.0, 13.0, 14.0), (93.0, 13.0, 13.0), (95.0, 12.5, 9.0)]);
                f.cabin([20.0, 28.0, 72.0, 80.0], [14.0, 24.0], [11.0, 9.0], v(22.0, 25.0));
                for y in [38.0, 50.0, 62.0] {
                    // the posts between its windows
                    for side in [-1.0, 1.0] {
                        let at = |x: f32, h: f32, y: f32| Vec3::new(18.0 + side * x, h, y);
                        f.face(Vec3::new(18.0, 19.0, y), [at(11.3, 14.0, y), at(9.3, 24.0, y), at(9.3, 24.0, y + 3.0), at(11.3, 14.0, y + 3.0)], Some(v(24.0, 34.0)));
                    }
                }
                f.block([12.0, 24.0], [85.0, 87.0], [13.0, 18.0], None); // the aerial
                f.wheels(&[16.0, 78.0], 2.0, v(3.0, 16.0));
            }
            Shape::Garbage => {
                f.hull(5.0, &[(2.5, 14.0, 14.0), (4.0, 15.0, 17.0), (8.0, 15.4, 20.0), (14.0, 15.4, 31.0), (25.5, 15.4, 31.0)]);
                f.block([3.6, 36.4], [28.0, 78.0], [8.0, 36.0], None);
                f.block([4.6, 35.4], [78.0, 94.5], [8.0, 23.0], None); // the hopper
                for (x, y) in [(13.0, 85.0), (20.0, 84.0), (27.0, 86.0)] {
                    f.disc(v(x, y), v(4.0, 4.0), [22.0, 28.0], 0.5, 6);
                }
                f.wheels(&[14.5, 64.0, 78.0], 2.0, v(3.0, 14.5));
            }
            Shape::Muscle => {
                f.hull(2.5, &[(1.0, 10.5, 8.0), (3.0, 11.5, 11.0), (24.0, 11.5, 12.5), (50.0, 11.5, 14.0), (61.0, 11.5, 13.0), (63.0, 10.5, 9.0)]);
                f.cabin([24.0, 31.0, 42.0, 55.0], [12.5, 20.5], [9.5, 8.0], v(20.0, 27.0));
                f.block([12.0, 20.0], [10.0, 16.0], [11.0, 14.5], None); // the scoop
                f.block([5.0, 27.0], [60.0, 62.0], [12.0, 16.0], None); // a lip on the boot
                f.wheels(&[14.0, 50.0], 2.0, v(3.0, 14.0));
            }
            Shape::Lowrider => {
                f.hull(2.0, &[(1.0, 12.5, 7.0), (3.0, 13.0, 9.5), (24.0, 13.0, 11.0), (57.0, 13.0, 11.0), (77.0, 13.0, 9.5), (79.0, 12.5, 7.0)]);
                f.cabin([24.0, 32.0, 50.0, 57.0], [11.0, 20.0], [11.0, 9.0], v(22.0, 28.5));
                f.disc(v(18.0, 67.0), v(7.0, 7.0), [9.5, 14.0], 0.9, 10); // the spare wheel
                f.wheels(&[16.0, 62.0], 2.0, v(3.0, 16.0));
            }
            Shape::Brougham => {
                f.hull(3.0, &[(1.0, 14.5, 10.0), (3.0, 15.0, 13.0), (22.0, 15.0, 15.0), (61.0, 15.0, 15.0), (77.0, 15.0, 14.0), (79.0, 14.5, 10.0)]);
                f.cabin([22.0, 30.0, 54.0, 61.0], [15.0, 25.5], [12.5, 11.0], v(26.0, 26.5));
                f.block([13.0, 27.0], [0.5, 5.0], [4.0, 15.5], None); // the grille
                f.wheels(&[16.0, 62.0], 2.0, v(3.0, 16.0));
            }
        }
        f
    }
}

/// The ferry (ferry.rs; newyork.py's 96x224 px, both ends the same), `size` cells, its origin at the
/// height of the piers: a hull down into the water, an open car deck through it, a cabin down each side
/// and a wheelhouse on one of them.
pub fn ferry(size: [f32; 2]) -> Mesh {
    let v = Vec3::new;
    let mut f = Faces::new(size, 0.0);
    (f.sheet, f.cell) = (Vec2::new(96.0, 224.0), f.size / Vec2::new(96.0, 224.0));
    const EDGE: [(f32, f32); 8] = [(28.0, 0.0), (67.0, 0.0), (95.0, 36.0), (95.0, 187.0), (67.0, 223.0), (28.0, 223.0), (0.0, 187.0), (0.0, 36.0)];
    const RAIL: f32 = 14.0;
    const DECK: f32 = 3.0;
    let middle = v(47.5, 0.0, 111.5);
    let below = v(47.5, -500.0, 111.5);
    // a little way in: the inner edge of the bulwark
    let inner = |(x, y): (f32, f32)| (x + (47.5 - x) * 0.09, y + (111.5 - y) * 0.03);
    for i in 0..8 {
        let (a, b) = (EDGE[i], EDGE[(i + 1) % 8]);
        let (c, d) = (inner(a), inner(b));
        // the ends are ramps, open for cars
        let top = if i % 4 == 0 { DECK } else { RAIL };
        f.face(middle, [v(a.0, -20.0, a.1), v(b.0, -20.0, b.1), v(b.0, top, b.1), v(a.0, top, a.1)], None);
        f.face(below, [v(a.0, top, a.1), v(b.0, top, b.1), v(d.0, top, d.1), v(c.0, top, c.1)], None);
        if top > DECK {
            let out = v(c.0 + d.0 - 47.5, DECK, c.1 + d.1 - 111.5) * 5.0;
            f.face(out, [v(c.0, top, c.1), v(d.0, top, d.1), v(d.0, DECK, d.1), v(c.0, DECK, c.1)], Some(Vec2::new(14.0, 47.0)));
        }
        f.face(below, [v(47.5, DECK, 111.5), v(a.0, DECK, a.1), v(b.0, DECK, b.1), v(b.0, DECK, b.1)], None);
    }
    for x in [[4.0, 24.0], [72.0, 92.0]] {
        f.block(x, [44.0, 180.0], [DECK, 44.0], None);
    }
    let (white, glass) = (Some(Vec2::new(6.0, 58.0)), Some(Vec2::new(40.0, 60.0)));
    f.block([5.0, 23.0], [98.0, 126.0], [44.0, 54.0], glass); // the wheelhouse: windows all round
    f.block([4.0, 24.0], [96.0, 128.0], [54.0, 58.0], white);
    f.disc(Vec2::new(82.0, 112.0), Vec2::new(7.0, 9.0), [44.0, 66.0], 0.9, 10); // the funnel
    f.mesh()
}

/// How far above the ground a person's origin is (their `sprite::transform` lift).
pub const PERSON_LIFT: f32 = 0.03;
/// Height of a person's hips above their own feet, standing.
const HIPS: f32 = 12.0;
/// Riders are drawn a bit smaller, so the bike shows around them.
pub const RIDER_SCALE: f32 = 0.8;

/// Where the origin of a person on a motorbike (`rider`) is above the bike's: their hips on the seat.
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
        if sgn > 0.0 {
            // a briefcase in this hand; see-through, so not there, for those without (ny_people.py)
            f.block([x - 1.3, x + 1.3], [5.0 + y, 15.0 + y], [5.0, 13.0], Some(v(30.0, 14.0)));
        }
        f.limb(Vec3::new(x, 19.5, 20.5 + y), Vec3::new(x, 14.5, 9.5 + y), 2.0, None);
    }
    f.torso(half);
    f.mesh()
}

/// Someone sitting on a motorbike, on the first frame of the same sheet: hands on the handlebar,
/// knees bent beside the tank, feet on the pegs. For an origin `saddle()` above the bike's,
/// `RIDER_SCALE` big, straight over its middle.
pub fn rider(half: f32) -> Mesh {
    let v = Vec2::new;
    let mut f = Faces::new([32.0 * PX; 2], PERSON_LIFT);
    f.sheet = v(128.0, 32.0);
    let shoe = Some(v(32.0 + 19.0, 24.5)); // as in `walker`
    let (sleeve, skin) = (Some(v(15.0 - half, 18.0)), Some(v(16.0 - half, 11.0)));
    for sgn in [-1.0, 1.0] {
        let at = |x: f32, h: f32, y: f32| Vec3::new(16.0 + sgn * x, h, y);
        let (knee, foot) = (at(6.0, 12.0, 8.5), at(5.0, 4.5, 17.0));
        f.limb(at(3.5, HIPS, 19.0), knee, 2.0, shoe);
        f.limb(knee, foot, 1.8, shoe);
        f.block([foot.x - 2.0, foot.x + 2.0], [13.0, 19.0], [2.5, 5.5], shoe);
        let (shoulder, grip) = (at(half - 0.5, 19.5, 15.0), at(8.0, 18.0, 4.0));
        let wrist = shoulder.lerp(grip, 0.7);
        f.limb(shoulder, wrist, 2.0, sleeve);
        f.limb(wrist, grip, 1.8, skin);
    }
    f.torso(half);
    f.mesh()
}

/// Someone swimming a front crawl, in frame `i` of the stroke, for an origin `PERSON_LIFT` above the
/// water: what is below 0 is under it. Coloured like `walker`, from the same sheet.
pub fn swimmer(i: usize, half: f32) -> Mesh {
    let v = Vec2::new;
    let mut f = Faces::new([32.0 * PX; 2], PERSON_LIFT);
    f.sheet = v(128.0, 32.0);
    let (shoe, sleeve, skin) = (Some(v(32.0 + 19.0, 23.0)), Some(v(10.0, 17.0)), Some(v(16.0 - half, 11.0)));
    f.block([17.0 - half, 15.0 + half], [13.0, 26.0], [-3.0, 3.0], sleeve);
    for (k, sgn) in [(i, -1.0), (i + 2, 1.0)] {
        let at = |x: f32, h: f32, y: f32| Vec3::new(16.0 + sgn * x, h, y);
        // the hand: reaching ahead, pulling back beside you, at the hip, swinging over the water
        let (out, h, y) = [(0.0, 1.5, 0.0), (6.0, 0.0, 12.0), (3.0, 0.5, 24.0), (6.0, 7.0, 13.0)][k % 4];
        let (shoulder, hand) = (at(half - 1.0, 2.5, 14.5), at(half - 1.0 + out, h, y));
        let wrist = shoulder.lerp(hand, 0.65);
        f.limb(shoulder, wrist, 1.8, sleeve);
        // not every body has hands in the sheet: a sleeve all the way inside the skin
        f.limb(wrist, hand, 1.4, sleeve);
        f.limb(wrist, hand, 1.7, skin);
        // legs kicking, the foot up breaks the surface
        let kick = [2.0, 0.0, -1.5, 0.0][k % 4];
        f.limb(at(3.2, 0.0, 25.0), at(3.4, kick, 38.0), 2.0, shoe);
    }
    // the head ahead of the body, drawn as in the sheet
    f.at = v(0.0, 6.0);
    f.disc(v(16.0, 9.0), v(4.9, 4.9), [-1.0, 7.0], 0.95, 8);
    f.disc(v(16.0, 9.0), v(4.6, 4.6), [7.0, 9.5], 0.6, 8);
    f.mesh()
}

/// A shark's back fin and the tip of its tail, on shark.png (48x112), for an origin at the water:
/// swept back, and leaning over so you see it from above.
pub fn fin() -> Mesh {
    let v = Vec3::new;
    let mut f = Faces::new([48.0 * PX, 112.0 * PX], 0.0);
    let (light, dark) = (Some(Vec2::new(24.0, 36.0)), Some(Vec2::new(24.0, 52.0)));
    let top = 20.0;
    for (front, back, h, lean) in [(38.0, 60.0, top, 7.0), (92.0, 104.0, top * 0.5, 4.0)] {
        let (nose, tail, tip) = (v(24.0, 0.0, front), v(24.0, 0.0, back), v(24.0 + lean, h, back + 3.0));
        let (l, r) = (v(21.5, 0.0, (front + back) / 2.0), v(26.5, 0.0, (front + back) / 2.0));
        let inside = (nose + tail + tip) / 3.0;
        for (side, ink) in [(l, light), (r, dark)] {
            f.face(inside, [nose, side, tip, tip], ink);
            f.face(inside, [side, tail, tip, tip], ink);
        }
    }
    f.mesh()
}

/// Someone on the ground; the poses of the 48x48 sprites in people.py and melee.py.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lying {
    /// Knocked down, on their back.
    Down,
    /// Run over.
    Dead,
    /// Shot: on their back, a hand on the wound.
    Shot,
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
        Lying::Shot => ([[18, 20, 8, 15], [30, 20, 26, 25], [21, 30, 17, 43], [27, 30, 35, 40]], v(22.0, 12.0), 8.0),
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

/// How far above its `lift` the editor draws an object.
pub const OBJECT_LIFT: f32 = 0.02;

/// The mesh of a map object of `size` cells, for an origin `lift` above the ground. Points are
/// in px of its image (tools/textures/*.py), heights in 1/128 cell from the ground (a person is
/// 30, a car 23). What isn't listed is a flat sprite (towels, the signs at shop doors).
pub fn object(sprite: &str, size: [f32; 2], lift: f32) -> Mesh {
    let v = Vec2::new;
    let mut f = Faces::new(size, lift);
    let mut image = |w: f32, h: f32| (f.sheet, f.cell) = (v(w, h), f.size / v(w, h));
    let mid = v(64.0, 64.0);
    // the origin's height: what stands on a post or hangs in the air is drawn around it
    let top = lift / PX;
    match sprite {
        // boxes and bins
        "aircon_large" => {
            image(128.0, 80.0);
            f.block([4.0, 124.0], [4.0, 76.0], [0.0, 17.0], None);
        }
        "aircon_unit" => {
            image(128.0, 128.0);
            f.block([6.0, 122.0], [6.0, 122.0], [0.0, 17.0], None);
        }
        "aircon_small" => {
            image(128.0, 96.0);
            f.block([8.0, 120.0], [8.0, 88.0], [0.0, 10.0], None);
        }
        "dumpster" => {
            image(128.0, 80.0);
            f.block([5.0, 123.0], [7.0, 73.0], [0.0, 20.0], None);
        }
        "mailbox" | "newspaper_box" => {
            image(128.0, 112.0);
            f.block([7.0, 121.0], [7.0, 105.0], [0.0, 19.0], None);
        }
        "phone_booth" => {
            image(128.0, 128.0);
            f.block([21.0, 107.0], [21.0, 107.0], [0.0, 36.0], None);
            f.block([44.0, 84.0], [107.0, 111.0], [0.0, 30.0], None);
        }
        "roof_fan" | "roof_hatch" => {
            image(128.0, 128.0);
            f.block([6.0, 122.0], [6.0, 122.0], [0.0, if sprite == "roof_fan" { 13.0 } else { 7.0 }], None);
        }
        "skylight" => {
            image(96.0, 128.0);
            f.block([4.0, 92.0], [4.0, 124.0], [0.0, 6.0], None);
        }
        // round things
        "bollard" => {
            image(128.0, 128.0);
            f.disc(mid, v(59.0, 59.0), [0.0, 13.0], 0.9, 8);
        }
        "trash_bags" => {
            image(128.0, 128.0);
            for (x, y, r) in [(38.0, 70.0, 30.0), (84.0, 44.0, 28.0), (84.0, 96.0, 32.0)] {
                f.disc(v(x, y), v(r, r), [0.0, 13.0], 0.5, 8);
            }
        }
        "burn_barrel" => {
            image(128.0, 128.0);
            f.disc(mid, v(51.0, 51.0), [0.0, 16.0], 1.0, 12);
        }
        "crates" => {
            image(128.0, 96.0);
            f.block([4.0, 40.0], [8.0, 72.0], [0.0, 13.0], None);
            f.block([52.0, 88.0], [20.0, 84.0], [0.0, 9.0], None);
            f.block([92.0, 124.0], [4.0, 68.0], [0.0, 17.0], None);
        }
        "subway_entrance" => {
            image(96.0, 192.0);
            f.layers(0.5, 0.5, 1); // the steps, dark towards the bottom
            for x in [[0.0, 8.0], [88.0, 96.0]] {
                f.block(x, [0.0, 192.0], [0.0, 14.0], None);
            }
            f.block([8.0, 88.0], [0.0, 8.0], [0.0, 14.0], None);
            for x in [4.0, 92.0] {
                f.disc(v(x, 180.0), v(4.0, 4.0), [14.0, 28.0], 1.0, 8); // the green lamps
            }
        }
        "wreck_car" => {
            image(32.0, 64.0);
            f.hull(1.0, &[(1.0, 11.0, 7.0), (16.0, 12.0, 11.0), (51.0, 12.0, 11.0), (63.0, 11.0, 7.0)]);
            f.block([7.0, 25.0], [22.0, 46.0], [11.0, 18.0], None);
        }
        "trash_can" => {
            image(128.0, 128.0);
            f.disc(mid, v(59.0, 59.0), [0.0, 14.0], 0.95, 10);
        }
        "trash_can_full" => {
            image(128.0, 128.0);
            f.layers(1.0, 1.0, 1); // litter around it
            f.disc(mid, v(45.0, 45.0), [0.0, 14.0], 0.97, 10);
        }
        "roof_vent" => {
            image(128.0, 128.0);
            f.disc(mid, v(57.0, 57.0), [0.0, 9.0], 0.7, 10);
        }
        "hay_bale" => {
            image(64.0, 64.0);
            f.disc(v(32.0, 32.0), v(27.5, 27.5), [0.0, 22.0], 0.95, 12);
        }
        "hydrant" => {
            image(128.0, 128.0);
            f.layers(5.0, 7.0, 3); // nozzles
            f.disc(mid, v(43.0, 43.0), [0.0, 9.0], 0.95, 8);
            f.disc(mid, v(38.0, 38.0), [9.0, 12.0], 0.4, 8);
        }
        "satellite_dish" => {
            image(128.0, 128.0);
            f.layers(9.0, 12.0, 3);
        }
        "water_tank" => {
            image(128.0, 128.0);
            for (x, y) in [(10.0, 10.0), (118.0, 10.0), (10.0, 118.0), (118.0, 118.0)] {
                f.block([x - 2.5, x + 2.5], [y - 2.5, y + 2.5], [0.0, 20.0], None);
            }
            f.disc(mid, v(60.0, 60.0), [8.0, 34.0], 1.0, 14);
            f.disc(mid, v(60.0, 60.0), [34.0, 42.0], 0.1, 14);
        }
        "planter" | "planter_round" => {
            image(128.0, 128.0);
            if sprite == "planter" {
                f.block([2.5, 125.5], [2.5, 125.5], [0.0, 9.0], None);
            } else {
                f.disc(mid, v(61.0, 61.0), [0.0, 9.0], 0.98, 12);
            }
            f.disc(v(70.0, 64.0), v(40.0, 50.0), [9.0, 17.0], 0.55, 8); // the plants
        }
        // on posts (the editor draws the post)
        "tree_top" => {
            image(128.0, 128.0);
            f.disc(mid, v(64.0, 64.0), [top - 15.0, top + 5.0], 0.25, 12); // palm leaves droop
        }
        "pine_top" => {
            image(128.0, 128.0);
            f.disc(mid, v(58.0, 58.0), [top - 6.0, top + 12.0], 0.6, 8);
            f.disc(mid, v(38.0, 38.0), [top + 10.0, top + 30.0], 0.1, 8);
        }
        "tree_bare" => {
            image(128.0, 128.0);
            f.bare_tree(top);
        }
        "umbrella_pink" | "umbrella_cyan" => {
            image(64.0, 64.0);
            f.disc(v(32.0, 32.0), v(30.0, 30.0), [top - 7.0, top + 4.0], 0.08, 8);
        }
        "street_light" | "street_light_double" | "antenna" | "phone_pole" => {
            image(128.0, 128.0);
            f.layers(top - if sprite == "phone_pole" { 10.0 } else { 3.0 }, top, 5);
        }
        "crane" => {
            image(256.0, 768.0);
            f.layers(top - 18.0, top, 7);
        }
        // the rest
        "bus_shelter" => {
            image(128.0, 56.0);
            for x in [5.0, 121.0] {
                for y in [5.0, 51.0] {
                    f.block([x - 1.5, x + 1.5], [y - 1.5, y + 1.5], [0.0, 36.0], None);
                }
            }
            f.block([2.5, 125.5], [2.5, 53.5], [36.0, 39.0], None);
        }
        "bench" => {
            image(128.0, 48.0);
            for x in [4.5, 112.5] {
                f.block([x, x + 11.0], [3.0, 45.0], [0.0, 8.0], None);
            }
            f.layers(8.0, 10.0, 3);
            f.block([8.5, 119.5], [6.5, 12.5], [10.0, 18.0], None); // back rest, along the north edge
        }
        "roadblock_barrier" => {
            image(64.0, 32.0);
            for x in [4.0, 52.0] {
                f.block([x, x + 8.0], [0.0, 32.0], [0.0, 3.0], None);
            }
            f.block([0.0, 64.0], [6.0, 26.0], [3.0, 20.0], None);
            f.block([28.0, 36.0], [12.0, 20.0], [20.0, 24.0], None); // the lamp
        }
        "money_bag" => {
            image(64.0, 64.0);
            f.disc(v(32.0, 32.0), v(27.0, 27.0), [0.0, 13.0], 0.6, 10);
        }
        "bank_sign" => {
            image(128.0, 128.0);
            f.block([60.0, 68.0], [60.0, 68.0], [0.0, top - 2.0], None); // the post
            f.layers(top - 2.0, top + 2.0, 4);
        }
        "fence_chain" => {
            image(128.0, 16.0);
            f.layers(0.5, 24.0, 9);
        }
        "fence" => {
            image(128.0, 16.0);
            f.layers(0.5, 14.0, 8);
        }
        "railing" => {
            image(128.0, 12.0);
            for x in [[0.0, 4.0], [62.0, 66.0], [124.0, 128.0]] {
                f.block(x, [0.5, 11.5], [0.0, 15.0], None);
            }
            f.layers(12.5, 14.0, 2);
        }
        "boat_motor" | "boat_motor_blue" | "boat_sail" => {
            image(40.0, 96.0);
            f.boat(sprite == "boat_sail");
        }
        "surfboard" => {
            image(16.0, 64.0);
            f.layers(1.5, 3.5, 3);
        }
        // items to pick up: they float, as thick as their outline
        "gun_pistol" | "gun_shotgun" | "gun_smg" | "gun_launcher" | "gun_grenade" | "gun_molotov" | "ammo" | "armor_vest" | "health_pack" | "cash" | "pill" => {
            image(64.0, 64.0);
            f.layers(top - 1.0, top + 5.0, 7);
        }
        // New York's (tools/textures/newyork.py)
        "water_tower" => {
            image(128.0, 128.0);
            for (x, y) in [(12.0, 12.0), (116.0, 12.0), (12.0, 116.0), (116.0, 116.0)] {
                f.block([x - 4.0, x + 4.0], [y - 4.0, y + 4.0], [0.0, 44.0], None);
            }
            f.disc(mid, v(55.0, 55.0), [40.0, 92.0], 1.0, 14);
            f.disc(mid, v(56.0, 56.0), [92.0, 112.0], 0.1, 14);
        }
        "hot_dog_cart" => {
            image(128.0, 96.0);
            for x in [30.0, 94.0] {
                f.block([x - 10.0, x + 10.0], [12.0, 84.0], [0.0, 9.0], None);
            }
            f.block([0.0, 128.0], [20.0, 76.0], [7.0, 20.0], None);
            f.disc(v(43.5, 47.5), v(43.0, 43.0), [36.0, 47.0], 0.1, 8);
        }
        "news_stand" => {
            image(128.0, 80.0);
            f.block([0.0, 128.0], [0.0, 60.0], [0.0, 38.0], None);
            f.block([0.0, 128.0], [60.0, 80.0], [0.0, 15.0], None);
        }
        "traffic_light" => {
            image(128.0, 128.0);
            f.disc(mid, v(9.0, 9.0), [0.0, 92.0], 0.7, 6);
            f.block([60.0, 68.0], [30.0, 64.0], [84.0, 89.0], None); // the arm
            f.block([40.0, 88.0], [0.0, 36.0], [68.0, 90.0], None);
        }
        "parking_meter" => {
            image(32.0, 32.0);
            f.disc(v(16.0, 16.0), v(5.0, 5.0), [0.0, 17.0], 1.0, 6);
            f.disc(v(16.0, 16.0), v(14.0, 14.0), [17.0, 25.0], 0.8, 8);
        }
        "fire_escape" => {
            // three landings, a floor apart, the first over a doorway; a ladder up to each next one
            image(128.0, 48.0);
            for floor in [10.0, 138.0, 266.0] {
                let c = [(0.0, 0.0), (128.0, 0.0), (128.0, 48.0), (0.0, 48.0)].map(|(x, y)| Vec3::new(x, floor, y));
                f.face(Vec3::new(64.0, floor - 1.0, 24.0), c, None);
                let iron = Some(v(64.0, 46.0));
                f.block([0.0, 128.0], [45.0, 48.0], [floor + 24.0, floor + 28.0], iron); // the rail
                for x in [1.5, 126.5] {
                    f.block([x - 1.5, x + 1.5], [44.0, 47.0], [floor, floor + 24.0], iron);
                }
            }
            for floor in [10.0, 138.0] {
                f.limb(Vec3::new(80.0, floor, 26.0), Vec3::new(20.0, floor + 128.0, 26.0), 4.0, Some(v(64.0, 46.0)));
            }
        }
        "subway_car" => {
            image(48.0, 280.0);
            f.block([5.0, 43.0], [6.0, 274.0], [0.0, 10.0], Some(v(22.0, 20.0)));
            f.hull(9.0, &[(1.0, 21.0, 52.0), (6.0, 23.0, 56.0), (274.0, 23.0, 56.0), (279.0, 21.0, 52.0)]);
        }
        "el_pillar" => {
            image(32.0, 32.0);
            f.block([8.0, 24.0], [8.0, 24.0], [0.0, 128.0], None);
            f.block([1.0, 31.0], [1.0, 31.0], [0.0, 8.0], None);
            f.block([1.0, 31.0], [1.0, 31.0], [112.0, 128.0], None);
        }
        "bridge_cable" => {
            // hanging between two towers, with ropes down to the deck
            image(16.0, 512.0);
            const N: usize = 6;
            let at = |i: usize| {
                let t = i as f32 / N as f32;
                Vec3::new(8.0, 60.0 + 300.0 * (2.0 * t - 1.0).powi(2), 512.0 * t)
            };
            for i in 0..N {
                f.limb(at(i), at(i + 1), 5.0, None);
            }
            for p in (1..N).map(at) {
                f.block([6.0, 10.0], [p.z - 1.5, p.z + 1.5], [8.0, p.y], None);
            }
        }
        "dock_crane" => {
            image(256.0, 640.0);
            for x in [[16.0, 48.0], [208.0, 240.0]] {
                for y in [332.0, 580.0] {
                    f.block(x, [y, y + 28.0], [0.0, 150.0], None);
                }
                f.block(x, [320.0, 624.0], [150.0, 166.0], None);
            }
            for y in [332.0, 580.0] {
                f.block([16.0, 240.0], [y, y + 28.0], [166.0, 180.0], None);
            }
            f.block([88.0, 168.0], [420.0, 516.0], [180.0, 226.0], None);
            f.block([104.0, 152.0], [0.0, 600.0], [226.0, 236.0], None);
        }
        "park_statue" => {
            image(128.0, 128.0);
            f.block([24.0, 104.0], [4.0, 124.0], [0.0, 32.0], None);
            f.disc(v(64.0, 66.0), v(12.0, 37.0), [44.0, 62.0], 0.8, 10); // the horse
            f.block([58.0, 70.0], [14.0, 40.0], [54.0, 74.0], None);
            for y in [40.0, 92.0] {
                f.block([56.0, 72.0], [y - 3.0, y + 3.0], [32.0, 48.0], Some(v(64.0, 90.0)));
            }
            f.disc(v(64.0, 60.0), v(10.0, 11.0), [60.0, 86.0], 0.5, 8);
        }
        "harbour_buoy" => {
            image(64.0, 64.0);
            f.disc(v(32.0, 32.0), v(27.0, 27.0), [0.0, 12.0], 0.8, 10);
            f.disc(v(32.0, 32.0), v(15.0, 15.0), [12.0, 34.0], 0.4, 8);
        }
        _ => return sprite::quad(size[0], size[1], 0.0, 1.0),
    }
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
    /// Cells per px of the sprite; heights are always in 1/128 cell.
    cell: Vec2,
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
}

impl Faces {
    fn new(size: [f32; 2], lift: f32) -> Faces {
        let size = Vec2::from(size);
        Faces { size, lift, at: Vec2::ZERO, sheet: size / PX, cell: Vec2::splat(PX), pos: vec![], uv: vec![] }
    }

    /// Half the sprite's width in pixels: the middle line.
    fn mid(&self) -> f32 {
        self.sheet.x / 2.0
    }

    /// A four-cornered face (x, height, y) of a part around `middle`, facing away from it;
    /// textured from above, or all in the image's colour at `ink`.
    fn face(&mut self, middle: Vec3, mut c: [Vec3; 4], ink: Option<Vec2>) {
        if (c[2] - c[0]).cross(c[3] - c[1]).dot((c[0] + c[1] + c[2] + c[3]) / 4.0 - middle) < 0.0 {
            c.reverse();
        }
        for t in [[0, 1, 2], [0, 2, 3]].map(|t| t.map(|i| c[i])) {
            // a corner given twice makes one triangle
            if (t[1] - t[0]).cross(t[2] - t[0]).length_squared() > 1e-6 {
                t.into_iter().for_each(|p| self.corner(p, ink));
            }
        }
    }

    fn corner(&mut self, p: Vec3, ink: Option<Vec2>) {
            self.pos.push([p.x * self.cell.x - self.size.x / 2.0, p.y * PX - self.lift, p.z * self.cell.y - self.size.y / 2.0]);
            self.uv.push((ink.unwrap_or(p.xz() + self.at) / self.sheet).to_array());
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

    /// An upright rectangle along the side, `x` px from the middle line, in the colour at `ink`.
    fn panel(&mut self, x: f32, y: [f32; 2], h: [f32; 2], ink: Vec2) {
        let mid = self.mid();
        let c = |y: f32, h: f32| Vec3::new(mid + x, h, y);
        self.face(Vec3::new(mid, h[0], y[0]), [c(y[0], h[0]), c(y[1], h[0]), c(y[1], h[1]), c(y[0], h[1])], Some(ink));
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

    /// The whole sprite `n` times above each other: any outline gets thick, close enough
    /// together to look solid from above.
    fn layers(&mut self, from: f32, to: f32, n: usize) {
        let s = self.sheet;
        for i in 0..n {
            let h = if n == 1 { from } else { from + (to - from) * i as f32 / (n - 1) as f32 };
            let c = [(0.0, 0.0), (s.x, 0.0), (s.x, s.y), (0.0, s.y)].map(|(x, y)| Vec3::new(x, h, y));
            self.face(Vec3::new(s.x / 2.0, h - 1.0, s.y / 2.0), c, None);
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

    /// The body and head of someone upright, `half` px wide each side, where people.py draws them.
    fn torso(&mut self, half: f32) {
        let v = Vec2::new;
        self.disc(v(16.0, 17.0), v(half, 5.0), [HIPS - 1.0, 22.0], 0.8, 10); // body
        self.disc(v(16.0, 15.0), v(4.9, 4.9), [21.0, 27.0], 0.95, 8); // head: hair or cap behind, face in front
        self.disc(v(16.0, 15.0), v(4.6, 4.6), [27.0, 30.0], 0.6, 8);
        self.block([13.2, 18.8], [7.2, 11.0], [25.5, 27.0], None); // a cap's visor; without one it's see-through there
        self.block([14.7, 17.3], [9.5, 21.0], [27.0, 34.0], Some(v(2.0, 14.0))); // a mohawk, likewise (ny_people.py)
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

    /// A branch from `a` to `b`, three-sided, `half` px thick at its foot; to a point, or half as
    /// thick at its end if more grows there.
    fn branch(&mut self, a: Vec3, b: Vec3, half: f32, on: bool, ink: Vec2) {
        let along = (b - a).normalize();
        let side = along.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(along);
        let ring = |p: Vec3, r: f32| [up, side * 0.87 - up * 0.5, -side * 0.87 - up * 0.5].map(|o| p + o * r);
        let (r, q) = (ring(a, half), ring(b, if on { half * 0.55 } else { 0.0 }));
        for i in 0..3 {
            let j = (i + 1) % 3;
            self.face((a + b) / 2.0, [r[i], r[j], q[j], q[i]], Some(ink));
        }
    }

    /// The crown of a tree without leaves (128 x 128 px) on a trunk `top` high: limbs of
    /// different lengths, going up more than out, each with branches and twigs along it.
    fn bare_tree(&mut self, top: f32) {
        // (turn, how far out, how far up): no two alike
        const LIMBS: [(f32, f32, f32); 5] = [(0.2, 36.0, 34.0), (1.35, 27.0, 46.0), (2.75, 40.0, 26.0), (3.9, 24.0, 52.0), (5.2, 33.0, 38.0)];
        // on a limb: (how far along, turn from its way, how long, going up by, its own twig's turn)
        const BRANCHES: [(f32, f32, f32, f32, f32); 3] = [(0.55, 0.85, 22.0, 9.0, -0.7), (0.8, -0.8, 19.0, 10.0, 0.6), (1.0, 0.25, 23.0, 14.0, -0.65)];
        let bark = Vec2::splat(64.0);
        let out = |turn: f32, r: f32, up: f32| Vec3::new(turn.cos() * r, up, turn.sin() * r);
        let foot = Vec3::new(64.0, top - 5.0, 64.0);
        for (i, (turn, far, up)) in LIMBS.into_iter().enumerate() {
            let end = foot + out(turn, far, up);
            self.branch(foot, end, 5.0, true, bark);
            for (k, (at, bend, long, rise, twig)) in BRANCHES.into_iter().enumerate() {
                // left and right by turns, longer and shorter
                let hand = if i % 2 == 0 { 1.0 } else { -1.0 };
                let long = long * (0.8 + 0.12 * ((i * 2 + k) % 4) as f32);
                let (a, way) = (foot.lerp(end, at), turn + bend * hand);
                let b = a + out(way, long, rise);
                self.branch(a, b, 2.6, false, bark);
                if (i, k) != (1, 0) {
                    let c = a.lerp(b, 0.45);
                    self.branch(c, c + out(way + twig * hand, long * 0.55, rise * 0.8), 1.7, false, bark);
                }
            }
        }
    }

    /// A boat of vehicles.py's `boat` (40x96, bow up): a flared hull rising to the bow, a deck
    /// below its gunwale; a cabin and an outboard motor, or a mast with two sails.
    fn boat(&mut self, sail: bool) {
        let v = Vec3::new;
        // the hull's edge and the deck's as drawn, corner by corner
        const EDGE: [(f32, f32); 9] = [(20.0, 2.5), (31.5, 22.0), (34.5, 40.0), (34.5, 88.0), (30.8, 93.5), (9.2, 93.5), (5.5, 88.0), (5.5, 40.0), (8.5, 22.0)];
        const DECK: [(f32, f32); 9] = [(20.0, 8.0), (29.0, 24.0), (31.0, 40.0), (31.0, 84.0), (29.0, 86.0), (11.0, 86.0), (9.0, 84.0), (9.0, 40.0), (11.0, 24.0)];
        // the gunwale rises towards the bow
        let rail = |y: f32| 19.0 + 9.0 * ((44.0 - y) / 42.0).max(0.0).powi(2);
        // deck colours from places without a cabin or sail drawn on them
        let plank = Some(Vec2::new(11.5, 64.0));
        let floor = 9.0;
        let inside = v(20.0, 12.0, 50.0);
        for i in 0..9 {
            let j = (i + 1) % 9;
            let [(ax, ay), (bx, by)] = [EDGE[i], EDGE[j]];
            let [(cx, cy), (dx, dy)] = [DECK[i], DECK[j]];
            // narrower at the waterline
            let keel = |x: f32, y: f32| v(20.0 + (x - 20.0) * 0.72, 0.0, 52.0 + (y - 52.0) * 0.9);
            self.face(inside, [keel(ax, ay), keel(bx, by), v(bx, rail(by), by), v(ax, rail(ay), ay)], None);
            self.face(inside, [v(ax, rail(ay), ay), v(bx, rail(by), by), v(dx, rail(dy), dy), v(cx, rail(cy), cy)], None);
            // the inner side, facing in
            let out = v(20.0 + (cx + dx - 40.0) * 5.0, floor, 50.0 + (cy + dy - 100.0) * 5.0);
            self.face(out, [v(cx, rail(cy), cy), v(dx, rail(dy), dy), v(dx, floor, dy), v(cx, floor, cy)], plank);
            self.face(v(20.0, 0.0, 50.0), [v(20.0, floor, 50.0), v(cx, floor, cy), v(dx, floor, dy), v(dx, floor, dy)], plank);
        }
        let below = v(20.0, -500.0, 50.0);
        // the foredeck, closed and a little crowned
        let ridge = [v(20.0, rail(8.0), 8.0), v(20.0, rail(24.0) + 2.5, 24.0), v(20.0, rail(40.0) + 3.0, 40.0)];
        for side in [-1.0, 1.0] {
            let edge = [v(20.0, rail(8.0), 8.0), v(20.0 + side * 9.0, rail(24.0), 24.0), v(20.0 + side * 11.0, rail(40.0), 40.0)];
            for i in 0..2 {
                self.face(below, [ridge[i], edge[i], edge[i + 1], ridge[i + 1]], if sail { plank } else { None });
            }
        }
        if !sail {
            let white = Some(Vec2::new(20.0, 54.0));
            self.cabin([40.0, 48.0, 58.5, 60.0], [18.0, 34.0], [9.5, 7.8], Vec2::new(20.0, 45.0));
            self.block([11.0, 29.0], [57.0, 60.0], [floor, 20.0], white); // its back wall
            self.block([11.0, 29.0], [77.0, 84.0], [floor, 15.0], white); // the bench at the stern
            self.block([15.0, 25.0], [87.0, 94.5], [8.0, 27.0], Some(Vec2::new(20.0, 92.0))); // outboard motor
            return;
        }
        let steel = Some(Vec2::new(20.0, 36.0));
        self.block([12.5, 27.5], [40.0, 56.0], [floor, 24.0], plank); // the low cabin
        const MAST: f32 = 36.0;
        self.block([19.0, 21.0], [MAST - 1.0, MAST + 1.0], [floor, 98.0], steel);
        // the mainsail: rows up the mast, each shorter and swung further out, bellied in the middle
        let cloth = Some(Vec2::new(22.5, 60.0));
        let row = |t: f32| {
            let (sin, cos) = (0.3 + 0.55 * t).sin_cos();
            let long = 44.0 * (1.0 - t);
            [(0.0, 0.0), (0.5, 0.16), (1.0, 0.0)].map(|(along, belly)| {
                v(20.0 + long * (along * sin + belly * cos), 34.0 + 60.0 * t, MAST + long * (along * cos - belly * sin))
            })
        };
        for k in 0..4 {
            let (a, b) = (row(k as f32 / 4.0), row((k + 1) as f32 / 4.0));
            for i in 0..2 {
                self.face(below, [a[i], a[i + 1], b[i + 1], b[i]], cloth);
            }
        }
        self.limb(v(20.0, 33.0, MAST), row(0.0)[2], 0.8, steel); // the boom
        // the jib, from the bow up the mast
        let (bow, head, clew) = (v(20.0, rail(4.0) + 1.0, 4.0), v(20.0, 82.0, MAST - 1.0), v(29.5, 31.0, 38.0));
        self.face(below, [bow, clew, head, head], Some(Vec2::new(6.8, 60.0)));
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
    fn shapes_stand_on_the_ground_under_their_sprites() {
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
        // objects: light (there are thousands), and nothing under the ground
        for (name, o) in &defs.objects {
            let lift = o.lift + OBJECT_LIFT;
            let mesh = object(&o.sprite, [o.size, o.size], lift);
            let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            assert!(pos.len() / 3 <= 140, "{name}: {} triangles", pos.len() / 3);
            assert!(pos.iter().all(|p| p[1] + lift > -1e-5), "{name}: under the ground");
        }
        // people (in this test: each test costs a start-up)
        let people = (0..4).map(|i| walker(i, BODY_HALF)).chain([6.0, BODY_HALF, 10.0].map(rider)).chain([Lying::Down, Lying::Dead, Lying::Shot, Lying::Beaten].map(lying));
        for (i, mesh) in people.enumerate() {
            let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            let ys = || pos.iter().map(|p| p[1] + PERSON_LIFT);
            assert!(pos.len() / 3 < 300, "person {i}: {} triangles", pos.len() / 3);
            assert!(ys().all(|y| y > -1e-5 && y < crate::common::PERSON_HEIGHT), "person {i}: on the ground, under a doorway");
        }
        // a rider's hands are where the bike has its handlebar (9.2 to 10.8 px down its sprite,
        // 15 to 17 high), the feet above the road
        let mesh = rider(BODY_HALF);
        let on_bike = |p: &[f32; 3]| (p[2] * RIDER_SCALE / PX + 20.0, (p[1] * RIDER_SCALE + saddle() + CAR_LIFT) / PX);
        let pos: Vec<_> = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().iter().map(on_bike).collect();
        assert!(pos.iter().all(|p| p.1 > 3.0), "feet on the pegs, off the road");
        let hands = pos.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        assert!(pos.iter().filter(|p| p.0 < 10.8).all(|p| (13.0..19.0).contains(&p.1)) && (8.5..10.8).contains(&hands), "hands on the handlebar: {hands}");
    }
}
