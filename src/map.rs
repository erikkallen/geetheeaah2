//! Block map: data model, save/load, picking and mesh building. No Bevy systems here,
//! so the editor and (later) the game share exactly the same code.
//!
//! Every block has four top-corner heights, so one shape covers boxes, ramps, corner slopes
//! and flat plates. A block without side faces is a "surface only" block.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use bevy::math::{IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::RwLock;

/// Tileset is a square grid of ATLAS_TILES x ATLAS_TILES tiles.
// ponytail: fixed atlas layout, put it in the map file when tilesets differ
pub const ATLAS_TILES: u32 = 16;
/// Pixels per tile, and the border of copied edge pixels around each tile (must match tools/gen_map.py).
pub const ATLAS_TILE_PX: u32 = 128;
pub const ATLAS_GUTTER: u32 = 2;

/// Corner heights are in steps of 1/FULL of a level; FULL = a full box.
pub const FULL: u8 = 8;
/// How many levels a corner can reach above its block's floor.
// ponytail: 4 levels is plenty for hills; raise it if you need cliffs
pub const MAX_LEVELS: u8 = 4;
pub const MAX_CORNER: u8 = FULL * MAX_LEVELS;

/// Corner indices into `Block::corners`, with their (x, z) position in the cell.
pub const NW: usize = 0;
pub const NE: usize = 1;
pub const SE: usize = 2;
pub const SW: usize = 3;
pub const CORNER_POS: [(i32, i32); 4] = [(0, 0), (1, 0), (1, 1), (0, 1)];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dir {
    #[default]
    North, // -Z
    East,  // +X
    South, // +Z
    West,  // -X
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

    /// Rotate clockwise (seen from above) by `steps` quarter turns.
    pub fn rotated(self, steps: u8) -> Dir {
        Dir::ALL[(self as usize + steps as usize) % 4]
    }

    /// Index into `Block::faces`.
    pub fn face(self) -> usize {
        self as usize + 1
    }

    /// The neighbouring cell in this direction.
    pub fn step(self) -> IVec3 {
        [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X][self as usize]
    }

    /// Bit for this direction in `Block::flow`.
    pub fn bit(self) -> u8 {
        1 << self as u8
    }

    pub fn normal(self) -> Vec3 {
        [Vec3::NEG_Z, Vec3::X, Vec3::Z, Vec3::NEG_X][self as usize]
    }

    /// The two top corners of this side, left then right as seen from outside.
    pub fn corners(self) -> (usize, usize) {
        [(NE, NW), (SE, NE), (SW, SE), (NW, SW)][self as usize]
    }
}

/// Face indices into `Block::faces`.
pub const TOP: usize = 0;

/// A tile from the atlas, as drawn on one face.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tile {
    pub index: u16,
    /// Quarter turns clockwise, 0..=3.
    #[serde(default)]
    pub rot: u8,
    /// Mirror horizontally (applied before rotation).
    #[serde(default)]
    pub flip: bool,
}

/// A block's faces, the last ones left out if they aren't drawn: a shorter file loads faster.
fn faces<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[Option<Tile>; 5], D::Error> {
    struct Faces;
    impl<'de> serde::de::Visitor<'de> for Faces {
        type Value = [Option<Tile>; 5];

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("up to 5 faces")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = [None; 5];
            for face in &mut out {
                let Some(f) = seq.next_element()? else { break };
                *face = f;
            }
            Ok(out)
        }
    }
    d.deserialize_tuple(5, Faces)
}

fn solid() -> bool {
    true
}

fn full() -> [u8; 4] {
    [FULL; 4]
}

/// What a block's top is, for the people and cars on it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Surface {
    #[default]
    Ground,
    /// Traffic drives here; pedestrians keep off.
    Road,
    /// A road pedestrians may cross (zebra crossing).
    Crossing,
    /// You can swim in it near land, cars sink (water.rs).
    Water,
    /// Inside a garage: a car stopping here gets the repair and upgrade menu (garage.rs).
    Garage,
}

impl Surface {
    pub const ALL: [Surface; 5] = [Surface::Ground, Surface::Road, Surface::Crossing, Surface::Garage, Surface::Water];

    pub fn next(self) -> Surface {
        Surface::ALL[(Surface::ALL.iter().position(|&s| s == self).unwrap() + 1) % Surface::ALL.len()]
    }

    /// Traffic drives here.
    pub fn drivable(self) -> bool {
        matches!(self, Surface::Road | Surface::Crossing)
    }

    /// Pedestrians walk here.
    pub fn for_pedestrians(self) -> bool {
        matches!(self, Surface::Ground | Surface::Crossing)
    }
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    /// Top-corner heights NW, NE, SE, SW in 1/FULL of a level. Missing in a file = full box.
    #[serde(default = "full")]
    pub corners: [u8; 4],
    /// top, north, east, south, west. `None` = face not drawn.
    #[serde(deserialize_with = "faces")]
    pub faces: [Option<Tile>; 5],
    /// Blocks movement; a street lamp would be `false`.
    #[serde(default = "solid")]
    pub collides: bool,
    #[serde(default)]
    pub surface: Surface,
    /// Roads: the directions traffic may leave this cell by (`Dir::bit`s). 0 = automatic:
    /// every neighbouring road. Lets you make one-way streets and ban turns.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub flow: u8,
}

impl Block {
    pub fn height(&self, corner: usize) -> f32 {
        self.corners[corner] as f32 / FULL as f32
    }

    pub fn max_height(&self) -> f32 {
        *self.corners.iter().max().unwrap() as f32 / FULL as f32
    }

    /// Turned a quarter clockwise (seen from above): corners, walls and the top texture turn with it.
    pub fn rotated(mut self) -> Block {
        let c = self.corners;
        self.corners = [c[SW], c[NW], c[NE], c[SE]];
        let f = self.faces;
        for d in Dir::ALL {
            self.faces[d.rotated(1).face()] = f[d.face()];
        }
        if let Some(t) = &mut self.faces[TOP] {
            t.rot = (t.rot + 1) % 4;
        }
        self
    }

    /// Height of the top surface at (fx, fz) within the cell (0..1 each), matching the mesh.
    pub fn top_height(&self, fx: f32, fz: f32) -> f32 {
        let h = |i: usize| self.height(i);
        let (nw, ne, se, sw) = (h(NW), h(NE), h(SE), h(SW));
        if self.corners[NW].abs_diff(self.corners[SE]) <= self.corners[NE].abs_diff(self.corners[SW]) {
            // folded along NW-SE
            if fz >= fx { nw + (se - sw) * fx + (sw - nw) * fz } else { nw + (ne - nw) * fx + (se - ne) * fz }
        } else if fx + fz <= 1.0 {
            nw + (ne - nw) * fx + (sw - nw) * fz
        } else {
            se + (se - sw) * (fx - 1.0) + (se - ne) * (fz - 1.0)
        }
    }

    /// Texture "right" and "up" directions on a face for an unrotated tile.
    pub fn face_axes(face: usize) -> (Vec3, Vec3) {
        match face {
            TOP => (Vec3::X, Vec3::NEG_Z),
            f => {
                let d = Dir::ALL[f - 1];
                let (l, r) = d.corners();
                let p = |i: usize| Vec3::new(CORNER_POS[i].0 as f32, 0.0, CORNER_POS[i].1 as f32);
                (p(r) - p(l), Vec3::Y)
            }
        }
    }

    /// Corners for a ramp that rises a full level towards `dir`.
    pub fn ramp(dir: Dir) -> [u8; 4] {
        let (l, r) = dir.corners();
        let mut c = [0; 4];
        (c[l], c[r]) = (FULL, FULL);
        c
    }
}

/// A car placed in the map. `angle`: heading in radians, 0 = north, clockwise seen from above.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CarSpawn {
    pub pos: [f32; 3],
    pub angle: f32,
    /// Image name in assets/textures, e.g. "car_red".
    pub sprite: String,
    /// Stays put until someone drives it; otherwise it drives around on the roads.
    #[serde(default)]
    pub parked: bool,
    /// A parked car with someone at the wheel (AI-driven cars always have one).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub driver: bool,
}

/// A flat sprite placed freely in the map (trees, items, phones...), not tied to the grid,
/// so any number can share a block.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Object {
    /// On the ground, at the centre of the sprite.
    pub pos: [f32; 3],
    /// Radians, 0 = image top points north, clockwise seen from above.
    #[serde(default)]
    pub angle: f32,
    /// Image name in assets/textures, e.g. "tree_top".
    pub sprite: String,
    /// Width and length on the ground, in cells.
    pub size: [f32; 2],
    /// Drawn this far above the ground: a tree canopy above people's heads.
    #[serde(default)]
    pub lift: f32,
    /// Blocks movement within this distance of `pos` (a trunk) or, for a fence, of its middle line
    /// (`nearest`); 0 = walk through.
    #[serde(default)]
    pub radius: f32,
    /// Radius of a post from the ground up to the sprite (tree trunk, lamp post); 0 = none.
    #[serde(default)]
    pub trunk: f32,
}

impl Object {
    /// The ends of what blocks: a fence or railing (far longer than wide) blocks along its whole
    /// length, `radius` to either side; anything else is a circle around `pos`.
    pub fn ends(&self) -> [Vec2; 2] {
        let at = Vec2::new(self.pos[0], self.pos[2]);
        if !self.long() {
            return [at; 2];
        }
        let half = crate::common::right(self.angle) * self.size[0] / 2.0;
        [at - half, at + half]
    }

    pub fn long(&self) -> bool {
        self.radius > 0.0 && self.size[0] > 4.0 * self.size[1]
    }

    /// The point of it nearest to `p` (x, z): it blocks within `radius` of that.
    pub fn nearest(&self, p: Vec2) -> Vec2 {
        if !self.long() {
            return Vec2::new(self.pos[0], self.pos[2]);
        }
        let [a, b] = self.ends();
        a + (b - a) * ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0)
    }
}

/// A parking bay painted on the ground, one car each. Its length runs along `angle`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ParkingSpace {
    /// On the ground, at the centre of the bay.
    pub pos: [f32; 3],
    /// Radians, 0 = the bay's length points north, clockwise seen from above.
    pub angle: f32,
    /// Width and length, in cells.
    pub size: [f32; 2],
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Map {
    /// Key: [x, level, z]. One level is one block (1 unit) high.
    pub blocks: BTreeMap<[i32; 3], Block>,
    #[serde(default)]
    pub cars: Vec<CarSpawn>,
    #[serde(default)]
    pub objects: Vec<Object>,
    /// Painted parking bays (parking.rs draws them; parked cars stand in them).
    #[serde(default)]
    pub parking: Vec<ParkingSpace>,
    /// Indices of the objects with a blocking radius by every cell (x, z) their circle reaches,
    /// for `ground_at`, tagged with the number of objects. Rebuilt by itself when `objects` grows or
    /// shrinks; after changing an object in place, call `objects_changed`.
    #[serde(skip)]
    pub blocking: Cached<(usize, HashMap<(i32, i32), Vec<u32>>)>,
    /// The box around every block, for `raycast`; rebuilt by itself when blocks come or go
    /// (`objects_changed` renews it too).
    #[serde(skip)]
    pub bounds: Cached<((usize, [i32; 3], [i32; 3]), (IVec3, IVec3))>,
}

/// A value worked out from the map and kept until it is out of date. Copies start empty.
#[derive(Default)]
pub struct Cached<T>(RwLock<Option<T>>);

impl<T> Clone for Cached<T> {
    fn clone(&self) -> Self {
        Cached(RwLock::new(None))
    }
}
impl<T> PartialEq for Cached<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl<T> std::fmt::Debug for Cached<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Cached")
    }
}

fn index_objects(objects: &[Object]) -> HashMap<(i32, i32), Vec<u32>> {
    let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
    for (i, o) in objects.iter().enumerate().filter(|(_, o)| o.radius > 0.0) {
        let [a, b] = o.ends();
        let (lo, hi) = ((a.min(b) - o.radius).floor().as_ivec2(), (a.max(b) + o.radius).floor().as_ivec2());
        for cx in lo.x..=hi.x {
            for cz in lo.y..=hi.y {
                cells.entry((cx, cz)).or_default().push(i as u32);
            }
        }
    }
    cells
}

impl Map {
    pub fn load(path: &str) -> Result<Map, String> {
        let text = crate::files::read(path).map_err(|e| e.to_string())?;
        ron::from_str(&text).map_err(|e| e.to_string())
    }

    pub fn save(&self, path: &str) -> Result<(), String> {
        let text = ron::ser::to_string_pretty(self, Default::default()).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    /// The middle of its blocks, on the ground.
    pub fn middle(&self) -> Vec3 {
        let n = self.blocks.len().max(1) as f32;
        self.blocks.keys().fold(Vec3::ZERO, |s, &[x, _, z]| s + Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5)) / n
    }

    /// Call after changing an object of `objects` in place (adding or removing is noticed).
    pub fn objects_changed(&mut self) {
        *self.blocking.0.get_mut().unwrap() = None;
        *self.bounds.0.get_mut().unwrap() = None;
    }

    /// Lowest and highest cell of any block; `None` for an empty map.
    pub fn block_bounds(&self) -> Option<(IVec3, IVec3)> {
        let (first, last) = (*self.blocks.first_key_value()?.0, *self.blocks.last_key_value()?.0);
        let tag = (self.blocks.len(), first, last);
        if let Some((t, b)) = &*self.bounds.0.read().unwrap()
            && *t == tag
        {
            return Some(*b);
        }
        let b = self.blocks.keys().fold((IVec3::MAX, IVec3::MIN), |(lo, hi), &k| (lo.min(k.into()), hi.max(k.into())));
        *self.bounds.0.write().unwrap() = Some((tag, b));
        Some(b)
    }

    /// Whether a blocking object's radius covers (x, z) within `body` of height `y`.
    #[cfg(test)]
    fn in_object(&self, x: f32, y: f32, z: f32, body: f32) -> bool {
        self.in_object_past(x, y, z, body, &|_| false)
    }

    /// `in_object`, leaving out the objects `pass` lets through.
    fn in_object_past(&self, x: f32, y: f32, z: f32, body: f32, pass: &dyn Fn(&Object) -> bool) -> bool {
        self.with_blocking(|cells| {
            cells.get(&(x.floor() as i32, z.floor() as i32)).is_some_and(|list| {
                list.iter().map(|&i| &self.objects[i as usize]).any(|o| {
                    (o.pos[1] - y).abs() < body && o.nearest(Vec2::new(x, z)).distance(Vec2::new(x, z)) < o.radius && !pass(o)
                })
            })
        })
    }

    /// Indices of the blocking objects (radius > 0) whose circle reaches a cell of the box
    /// `lo`..`hi` (x, z), each once, in order.
    pub fn objects_in(&self, lo: Vec2, hi: Vec2) -> Vec<usize> {
        let mut found: Vec<usize> = self.with_blocking(|cells| {
            let (lo, hi) = (lo.floor().as_ivec2(), hi.floor().as_ivec2());
            (lo.x..=hi.x).flat_map(|x| (lo.y..=hi.y).map(move |z| (x, z))).filter_map(|c| cells.get(&c)).flatten().map(|&i| i as usize).collect()
        });
        found.sort_unstable();
        found.dedup();
        found
    }

    /// `f` on the blocking-object index, brought up to date first.
    fn with_blocking<R>(&self, f: impl FnOnce(&HashMap<(i32, i32), Vec<u32>>) -> R) -> R {
        if let Some((n, cells)) = &*self.blocking.0.read().unwrap()
            && *n == self.objects.len()
        {
            return f(cells);
        }
        let mut index = self.blocking.0.write().unwrap();
        let fresh = index.get_or_insert_with(|| (self.objects.len(), index_objects(&self.objects)));
        if fresh.0 != self.objects.len() {
            *fresh = (self.objects.len(), index_objects(&self.objects));
        }
        f(&fresh.1)
    }

    /// This map repeated `n` x `n` times side by side, east and south (bigger test maps).
    pub fn tiled(&self, n: i32) -> Map {
        let (min, max) = self.blocks.keys().fold((IVec3::MAX, IVec3::MIN), |(lo, hi), &k| (lo.min(k.into()), hi.max(k.into())));
        let size = max - min + IVec3::ONE;
        let mut big = Map::default();
        for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
            let (dx, dz) = (i * size.x, j * size.z);
            let shift = |p: [f32; 3]| [p[0] + dx as f32, p[1], p[2] + dz as f32];
            big.blocks.extend(self.blocks.iter().map(|(&[x, y, z], &b)| ([x + dx, y, z + dz], b)));
            big.cars.extend(self.cars.iter().map(|c| CarSpawn { pos: shift(c.pos), ..c.clone() }));
            big.objects.extend(self.objects.iter().map(|o| Object { pos: shift(o.pos), ..o.clone() }));
            big.parking.extend(self.parking.iter().map(|b| ParkingSpace { pos: shift(b.pos), ..b.clone() }));
        }
        big
    }

    /// Move the top corner of the block at `cell` that sits on grid point `vertex` (x, z) by
    /// `delta` steps. `shared`: also move the blocks at the same level that meet that point at
    /// the same height, so a slope stays joined. Returns whether anything changed.
    pub fn move_corner(&mut self, cell: IVec3, vertex: (i32, i32), delta: i8, shared: bool) -> bool {
        let corner_of = |c: IVec3| (0..4).find(|&i| (c.x + CORNER_POS[i].0, c.z + CORNER_POS[i].1) == vertex);
        let Some(b) = self.blocks.get(&cell.to_array()) else { return false };
        let Some(i) = corner_of(cell) else { return false };
        let old = b.corners[i];
        let new = (old as i16 + delta as i16).clamp(0, MAX_CORNER as i16) as u8;
        if new == old {
            return false;
        }
        let cells = if shared {
            [(-1, -1), (0, -1), (-1, 0), (0, 0)].map(|(dx, dz)| IVec3::new(vertex.0 + dx, cell.y, vertex.1 + dz)).to_vec()
        } else {
            vec![cell]
        };
        for c in cells {
            if let Some(b) = self.blocks.get_mut(&c.to_array())
                && let Some(j) = corner_of(c)
                && b.corners[j] == old
            {
                b.corners[j] = new;
            }
        }
        true
    }

    /// Floor height under something at (x, y, z) that is `body` tall and can step up `step`:
    /// the highest colliding block top it can stand on. `None` when a block is in the way
    /// (a wall, or a slope too steep to step up) or there is nothing within 8 levels below.
    // ponytail: one point per call; movers test a few points around their outline
    pub fn ground_at(&self, x: f32, y: f32, z: f32, body: f32, step: f32) -> Option<f32> {
        self.floor_block(x, y, z, body, step, &|_| false).map(|(top, _)| top)
    }

    /// `ground_at`, driving through the objects `pass` lets through (cars past lamp posts).
    pub fn ground_past(&self, x: f32, y: f32, z: f32, body: f32, step: f32, pass: &dyn Fn(&Object) -> bool) -> Option<f32> {
        self.floor_block(x, y, z, body, step, pass).map(|(top, _)| top)
    }

    /// Whether the floor at this point (see `ground_at`) is water.
    pub fn water_at(&self, x: f32, y: f32, z: f32, body: f32, step: f32) -> bool {
        self.surface_at(x, y, z, body, step) == Some(Surface::Water)
    }

    /// The surface of the floor at this point (see `ground_at`).
    pub fn surface_at(&self, x: f32, y: f32, z: f32, body: f32, step: f32) -> Option<Surface> {
        self.floor_block(x, y, z, body, step, &|_| false).map(|(_, b)| b.surface)
    }

    /// The way out of the one-cell room at `at` (a sign inside a door: the police desk, a church's
    /// mat): a unit step on the ground, towards the side of its cell with no wall. The doorway is
    /// `at + out`, outside the door `at + 2 * out`.
    pub fn way_out(&self, at: Vec3) -> Option<Vec3> {
        let cell = at.floor().as_ivec3().with_y(at.y.round() as i32);
        [Dir::North, Dir::East, Dir::South, Dir::West].iter().find(|d| !self.blocks.contains_key(&(cell + d.step()).to_array())).map(|d| d.normal())
    }

    /// Whether `cell` holds a road block (crossings included).
    pub fn is_road(&self, cell: IVec3) -> bool {
        self.blocks.get(&cell.to_array()).is_some_and(|b| b.surface.drivable())
    }

    /// Where traffic may go from road `cell`: its `flow` directions (or all, when automatic)
    /// that lead to another road.
    pub fn exits(&self, cell: IVec3) -> Vec<Dir> {
        let Some(b) = self.blocks.get(&cell.to_array()).filter(|b| b.surface.drivable()) else {
            return Vec::new();
        };
        Dir::ALL.into_iter().filter(|&d| (b.flow == 0 || b.flow & d.bit() != 0) && self.is_road(cell + d.step())).collect()
    }

    fn floor_block(&self, x: f32, y: f32, z: f32, body: f32, step: f32, pass: &dyn Fn(&Object) -> bool) -> Option<(f32, &Block)> {
        if self.in_object_past(x, y, z, body, pass) {
            return None;
        }
        let (cx, cz) = (x.floor() as i32, z.floor() as i32);
        let (fx, fz) = (x - cx as f32, z - cz as f32);
        let top_level = (y + body).floor() as i32;
        for level in (top_level - 8 - MAX_LEVELS as i32..=top_level).rev() {
            let Some(b) = self.blocks.get(&[cx, level, cz]) else { continue };
            if !b.collides {
                continue;
            }
            let top = level as f32 + b.top_height(fx, fz);
            if top <= y + step {
                return Some((top, b));
            }
            if (level as f32) < y + body {
                return None; // overlaps the body: in the way
            }
        }
        None
    }

    /// The lowest block over a point at height `y`, up to 15 levels on.
    pub fn roof_over(&self, x: f32, y: f32, z: f32) -> Option<[i32; 3]> {
        let level = (y + 0.01).floor() as i32;
        (level + 1..level + 16).map(|l| [x.floor() as i32, l, z.floor() as i32]).find(|k| self.blocks.contains_key(k))
    }

    /// The building (or bridge) over (x, y, z): every block above level `y` connected to the
    /// first block over that point. Empty in the open.
    pub fn building_above(&self, x: f32, y: f32, z: f32) -> BTreeSet<[i32; 3]> {
        let level = (y + 0.01).floor() as i32;
        let mut found = BTreeSet::new();
        let Some(start) = self.roof_over(x, y, z) else {
            return found;
        };
        let mut todo = vec![start];
        // ponytail: capped flood fill; a city made of one connected mega-block stops at the cap
        while let Some(k) = todo.pop() {
            if found.len() >= 4096 || k[1] <= level || !self.blocks.contains_key(&k) || !found.insert(k) {
                continue;
            }
            let [x, y, z] = k;
            todo.extend([[x + 1, y, z], [x - 1, y, z], [x, y + 1, z], [x, y - 1, z], [x, y, z + 1], [x, y, z - 1]]);
        }
        found
    }

    /// The grid point (x, z) of a corner of `cell`.
    pub fn vertex(cell: IVec3, corner: usize) -> (i32, i32) {
        (cell.x + CORNER_POS[corner].0, cell.z + CORNER_POS[corner].1)
    }
}

/// A block under a ray, where the ray hit it and the outward normal of that side.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Hit {
    pub cell: IVec3,
    /// Zero when the ray starts inside the block.
    pub normal: IVec3,
    pub point: Vec3,
}

impl Hit {
    /// Index into `Block::faces`; `None` for the bottom (never drawn) or no face.
    pub fn face(&self) -> Option<usize> {
        match self.normal.to_array() {
            [0, 1, 0] => Some(TOP),
            [0, 0, -1] => Some(Dir::North.face()),
            [1, 0, 0] => Some(Dir::East.face()),
            [0, 0, 1] => Some(Dir::South.face()),
            [-1, 0, 0] => Some(Dir::West.face()),
            _ => None,
        }
    }
}

/// Ray against an axis-aligned box: distance along the ray and the normal of the side it enters.
fn ray_box(o: Vec3, d: Vec3, min: Vec3, max: Vec3) -> Option<(f32, IVec3)> {
    let (mut near, mut far, mut normal) = (f32::NEG_INFINITY, f32::INFINITY, IVec3::ZERO);
    for a in 0..3 {
        if d[a] == 0.0 {
            if o[a] < min[a] || o[a] > max[a] {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((min[a] - o[a]) / d[a], (max[a] - o[a]) / d[a]);
        let (n, f) = (t1.min(t2), t1.max(t2));
        if n > near {
            near = n;
            normal = IVec3::ZERO;
            normal[a] = if d[a] > 0.0 { -1 } else { 1 };
        }
        far = far.min(f);
    }
    if far < near.max(0.0) {
        return None;
    }
    if near < 0.0 {
        return Some((0.0, IVec3::ZERO)); // started inside
    }
    Some((near, normal))
}

/// First block along the ray. Blocks above `max_level` are ignored. Walks the grid
/// (Amanatides & Woo) and tests each block as a box as tall as its highest corner.
// ponytail: sloped tops are picked as flat at their highest corner; test the triangles if that feels off
pub fn raycast(map: &Map, origin: Vec3, dir: Vec3, max_level: Option<i32>) -> Option<Hit> {
    let mut cell = origin.floor().as_ivec3();
    let step = IVec3::new(dir.x.signum() as i32, dir.y.signum() as i32, dir.z.signum() as i32);
    let axis = |o: f32, d: f32, c: i32| {
        if d == 0.0 {
            return (f32::INFINITY, f32::INFINITY);
        }
        let boundary = if d > 0.0 { c as f32 + 1.0 } else { c as f32 };
        ((boundary - o) / d, 1.0 / d.abs())
    };
    let (mut tx, dx) = axis(origin.x, dir.x, cell.x);
    let (mut ty, dy) = axis(origin.y, dir.y, cell.y);
    let (mut tz, dz) = axis(origin.z, dir.z, cell.z);
    let (lo, hi) = map.block_bounds()?;
    // tall blocks reach up into the levels above them
    let hi = hi + IVec3::Y * MAX_LEVELS as i32;
    for _ in 0..1024 {
        // past the blocks and moving on away from them: nothing more to hit
        if (0..3).any(|a| (cell[a] < lo[a] && step[a] <= 0) || (cell[a] > hi[a] && step[a] >= 0)) {
            return None;
        }
        // this cell's block, and blocks below tall enough to reach up into this cell
        for k in 0..MAX_LEVELS as i32 {
            let below = cell - IVec3::Y * k;
            if max_level.is_none_or(|m| below.y <= m)
                && let Some(b) = map.blocks.get(&below.to_array())
                && b.max_height() > k as f32
            {
                let min = below.as_vec3();
                let max = min + Vec3::new(1.0, b.max_height(), 1.0);
                if let Some((t, normal)) = ray_box(origin, dir, min, max) {
                    return Some(Hit { cell: below, normal, point: origin + dir * t });
                }
            }
        }
        if tx < ty && tx < tz {
            cell.x += step.x;
            tx += dx;
        } else if ty < tz {
            cell.y += step.y;
            ty += dy;
        } else {
            cell.z += step.z;
            tz += dz;
        }
    }
    None
}

/// UV (0..1 within a tile, v pointing down) for one corner, after flip and rotation.
pub fn tile_uv(tile: Tile, mut u: f32, mut v: f32) -> [f32; 2] {
    if tile.flip {
        u = 1.0 - u;
    }
    for _ in 0..tile.rot % 4 {
        // clockwise quarter turn of the image: the tile's top-left corner moves to top-right
        (u, v) = (v, 1.0 - u);
    }
    let col = (tile.index as u32 % ATLAS_TILES) as f32;
    let row = (tile.index as u32 / ATLAS_TILES) as f32;
    // each tile sits in a slot with a gutter of its own edge pixels (tools/gen_map.py): MSAA samples
    // a little outside a triangle at its edges, and must not pick up the neighbouring tile
    let (tile_px, gutter) = (ATLAS_TILE_PX as f32, ATLAS_GUTTER as f32);
    let slot = tile_px + 2.0 * gutter;
    let size = slot * ATLAS_TILES as f32;
    [(col * slot + gutter + u * tile_px) / size, (row * slot + gutter + v * tile_px) / size]
}

#[derive(Default)]
struct MeshData {
    pos: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

impl MeshData {
    /// Triangle, counter-clockwise seen from outside. `uv` is within the tile (0..1).
    fn tri(&mut self, p: [Vec3; 3], uv: [(f32, f32); 3], n: Vec3, tile: Tile) {
        let base = self.pos.len() as u32;
        for i in 0..3 {
            self.pos.push(p[i].into());
            self.normal.push(n.into());
            self.uv.push(tile_uv(tile, uv[i].0, uv[i].1));
        }
        self.idx.extend([base, base + 1, base + 2]);
    }
}

/// `covered[f]`: face f is hidden against a neighbour, skip it.
fn add_block(m: &mut MeshData, at: Vec3, b: &Block, covered: [bool; 5]) {
    let corner = |i: usize| {
        let (x, z) = CORNER_POS[i];
        (Vec3::new(x as f32, b.height(i), z as f32), (x as f32, z as f32))
    };
    if let Some(t) = b.faces[TOP].filter(|_| !covered[TOP]) {
        // fold along the diagonal whose ends are closest in height, so pulling up one
        // corner tilts only that corner's triangle
        let tris = if b.corners[NW].abs_diff(b.corners[SE]) <= b.corners[NE].abs_diff(b.corners[SW]) {
            [[SW, SE, NW], [SE, NE, NW]]
        } else {
            [[SW, SE, NE], [SW, NE, NW]]
        };
        for tri in tris {
            let [(a, ua), (b, ub), (c, uc)] = tri.map(corner);
            let n = (b - a).cross(c - a).normalize();
            m.tri([at + a, at + b, at + c], [ua, ub, uc], n, t);
        }
    }
    for d in Dir::ALL {
        let Some(t) = b.faces[d.face()].filter(|_| !covered[d.face()]) else { continue };
        let (l, r) = d.corners();
        let (hl, hr) = (b.height(l), b.height(r));
        if hl == 0.0 && hr == 0.0 {
            continue;
        }
        let (left, _) = corner(l);
        let (right, _) = corner(r);
        let (left, right, n) = (left.with_y(0.0), right.with_y(0.0), d.normal());
        // one tile per level, so tall walls repeat the texture instead of stretching it and a
        // low wall shows the bottom part of the tile. Wall outline in (along the side, height):
        let wall = [(0.0, 0.0), (1.0, 0.0), (1.0, hr), (0.0, hl)];
        for k in 0..hl.max(hr).ceil() as i32 {
            let (lo, hi) = (k as f32, k as f32 + 1.0);
            let band = clip_y(&clip_y(&wall, lo, true), hi, false);
            let pt = |(s, y): (f32, f32)| (at + left + (right - left) * s + Vec3::Y * y, (s, hi - y));
            for i in 1..band.len().saturating_sub(1) {
                let [(a, ua), (b, ub), (c, uc)] = [band[0], band[i], band[i + 1]].map(pt);
                m.tri([a, b, c], [ua, ub, uc], n, t);
            }
        }
    }
}

/// Keep the part of a convex polygon (points are (s, y)) above (`keep_above`) or below `limit`.
fn clip_y(poly: &[(f32, f32)], limit: f32, keep_above: bool) -> Vec<(f32, f32)> {
    let inside = |p: (f32, f32)| if keep_above { p.1 >= limit } else { p.1 <= limit };
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if inside(a) {
            out.push(a);
        }
        if inside(a) != inside(b) {
            let t = (limit - a.1) / (b.1 - a.1);
            out.push((a.0 + (b.0 - a.0) * t, limit));
        }
    }
    out
}

/// The map is drawn as one mesh per column of CHUNK x CHUNK cells (all levels), so an edit
/// rebuilds only its chunks and the renderer skips the chunks out of view.
pub const CHUNK: i32 = 16;

/// The chunk (x, z) holding cell column (x, z).
pub fn chunk_of(x: i32, z: i32) -> (i32, i32) {
    (x.div_euclid(CHUNK), z.div_euclid(CHUNK))
}

/// The cells of the map's blocks in `chunk`.
pub fn chunk_cells(map: &Map, chunk: (i32, i32)) -> impl Iterator<Item = &[i32; 3]> {
    let (x0, z0) = (chunk.0 * CHUNK, chunk.1 * CHUNK);
    map.blocks.range([x0, i32::MIN, i32::MIN]..[x0 + CHUNK, i32::MIN, i32::MIN]).map(|(k, _)| k).filter(move |k| (z0..z0 + CHUNK).contains(&k[2]))
}

/// Cells whose block differs between `old` and `new` (added, removed or changed).
pub fn changed_cells(old: &BTreeMap<[i32; 3], Block>, new: &BTreeMap<[i32; 3], Block>) -> Vec<[i32; 3]> {
    let changed = new.iter().filter(|(k, b)| old.get(*k) != Some(b)).map(|(k, _)| *k);
    changed.chain(old.keys().filter(|k| !new.contains_key(*k)).copied()).collect()
}

/// Chunks whose mesh may change when these cells change: their own, and a side neighbour's
/// (a block hides the faces of the blocks next to it).
pub fn chunks_touched(cells: impl IntoIterator<Item = [i32; 3]>) -> BTreeSet<(i32, i32)> {
    cells.into_iter().flat_map(|[x, _, z]| [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].map(|(dx, dz)| chunk_of(x + dx, z + dz))).collect()
}

/// One mesh of the blocks at `cells` that `keep` accepts (by their [x, level, z]); `keep` also
/// says which neighbours are in the same mesh, to hide the faces pressed against them.
pub fn build_mesh<'a>(map: &Map, cells: impl IntoIterator<Item = &'a [i32; 3]>, keep: impl Fn(&[i32; 3]) -> bool) -> Mesh {
    let mut m = MeshData::default();
    for &[x, y, z] in cells {
        let Some(b) = map.blocks.get(&[x, y, z]) else { continue };
        if !keep(&[x, y, z]) {
            continue;
        }
        // skip faces pressed against a full box in the same mesh: nobody sees them, and through
        // see-through buildings they'd show as a mess of inner walls
        // ponytail: full boxes count as opaque; one with see-through pixels would hide faces behind it
        let full_box = |k: [i32; 3]| keep(&k) && map.blocks.get(&k).is_some_and(|n| n.corners == [FULL; 4]);
        let mut covered = [false; 5];
        covered[TOP] = b.corners == [FULL; 4] && full_box([x, y + 1, z]);
        for d in Dir::ALL {
            let n = d.normal();
            let (l, r) = d.corners();
            covered[d.face()] = b.corners[l] <= FULL && b.corners[r] <= FULL && full_box([x + n.x as i32, y, z + n.z as i32]);
        }
        add_block(&mut m, Vec3::new(x as f32, y as f32, z as f32), b, covered);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.normal)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uv)
        .with_inserted_indices(Indices::U32(m.idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(corners: [u8; 4]) -> Block {
        Block { corners, faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Ground, flow: 0 }
    }

    fn mesh(b: Block) -> MeshData {
        let mut m = MeshData::default();
        add_block(&mut m, Vec3::ZERO, &b, [false; 5]);
        m
    }

    #[test]
    fn rotate_and_flip_round_trip() {
        let t = Tile { index: ATLAS_TILES as u16 + 1, rot: 0, flip: false };
        let p = tile_uv(t, 0.2, 0.7);
        assert_eq!(tile_uv(Tile { rot: 4, ..t }, 0.2, 0.7), p);
        // one clockwise turn: the top-left corner of the image lands top-right
        let tl = tile_uv(t, 0.0, 0.0);
        let tr = tile_uv(t, 1.0, 0.0);
        assert_eq!(tile_uv(Tile { rot: 1, ..t }, 1.0, 0.0), tl);
        assert_eq!(tile_uv(Tile { flip: true, ..t }, 0.0, 0.0), tr);
        // column 1, row 1: its image starts past slot 0 and its own gutter
        let size = ATLAS_TILES as f32 * 132.0;
        assert_eq!(tl, [134.0 / size, 134.0 / size]);
        assert_eq!(tile_uv(t, 1.0, 1.0), [262.0 / size, 262.0 / size]);
    }

    fn sample_map_roofs_have_borders() {
        // plain roofs in tools/gen_map.py's ATLAS order: roof, roof_tiles, roof_metal, roof_tar,
        // roof_gravel, roof_slate; their _edge/_corner versions go wherever a roof meets the sky
        const PLAIN_ROOFS: [u16; 6] = [4, 28, 29, 50, 51, 52];
        let map = island();
        let has = |x: i32, y: i32, z: i32| map.blocks.contains_key(&[x, y, z]);
        let bare: Vec<_> = (map.blocks.iter())
            .filter(|([x, y, z], b)| *y > 0 && !has(*x, y + 1, *z) && b.faces[TOP].is_some_and(|t| PLAIN_ROOFS.contains(&t.index)))
            .filter(|([x, y, z], _)| [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|(dx, dz)| !has(x + dx, *y, z + dz)))
            .map(|(k, _)| *k)
            .collect();
        assert!(bare.is_empty(), "roof edges without a border at {:?}", &bare[..bare.len().min(5)]);
    }

    #[test]
    fn hidden_faces_are_skipped() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], block(full()));
        map.blocks.insert([0, 1, 0], block(full()));
        map.blocks.insert([1, 0, 0], block(Block::ramp(Dir::East))); // not a full box
        let tris = |keep: &dyn Fn(&[i32; 3]) -> bool| build_mesh(&map, map.blocks.keys(), keep).indices().unwrap().len() / 3;
        // lower box: top hidden by the box above; its east side is not hidden by the ramp
        // 3 + 4 sides... lower: 0 top + 4 sides, upper: top + 4 sides, ramp: top + 3 walls
        assert_eq!(tris(&|_| true), (4 * 2) + (2 + 4 * 2) + (2 + 3 * 2));
        // the box above is in another mesh (or hidden): the lower top shows again
        assert_eq!(tris(&|k| k[1] == 0), (2 + 4 * 2) + (2 + 3 * 2));
    }

    #[test]
    fn faces_point_outwards() {
        for corners in [full(), Block::ramp(Dir::East), [0, FULL, 0, 0], [3, 5, 1, 0], [0; 4]] {
            let m = mesh(block(corners));
            let centre = Vec3::new(0.5, -0.5, 0.5); // below the cell, so every top counts as outside
            for tri in m.idx.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(m.pos[tri[i] as usize]));
                let n = Vec3::from(m.normal[tri[0] as usize]);
                // winding matches the normal (or the triangle is a zero-area wall tip)
                assert!((b - a).cross(c - a).dot(n) >= -1e-6, "{corners:?}");
                assert!(n.dot((a + b + c) / 3.0 - centre) > 0.0, "{corners:?}");
            }
        }
    }

    #[test]
    fn triangle_counts() {
        assert_eq!(mesh(block(full())).idx.len() / 3, 2 + 4 * 2);
        // ramp: the low side has no wall
        assert_eq!(mesh(block(Block::ramp(Dir::North))).idx.len() / 3, 2 + 3 * 2);
        // flat plate: only the top
        assert_eq!(mesh(block([0; 4])).idx.len() / 3, 2);
    }

    #[test]
    fn one_corner_up_keeps_rest_flat() {
        let m = mesh(Block { faces: [Some(Tile::default()), None, None, None, None], ..block([0, FULL, 0, 0]) });
        let normals: Vec<Vec3> = m.normal.iter().step_by(3).map(|&n| n.into()).collect();
        assert_eq!(normals.len(), 2);
        assert!(normals.contains(&Vec3::Y), "the triangle away from the raised corner stays flat");
    }

    #[test]
    fn ramp_rises_towards_dir() {
        let m = mesh(Block { faces: [Some(Tile::default()), None, None, None, None], ..block(Block::ramp(Dir::East)) });
        for p in &m.pos {
            assert_eq!(p[1], p[0], "east ramp: height equals x");
        }
    }

    #[test]
    fn raycast_finds_face() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], block(full()));
        map.blocks.insert([0, 1, 0], block(full()));
        let down = raycast(&map, Vec3::new(0.5, 10.0, 0.5), Vec3::NEG_Y, None).unwrap();
        assert_eq!((down.cell, down.face()), (IVec3::new(0, 1, 0), Some(TOP)));
        assert!((down.point.y - 2.0).abs() < 1e-5);
        let hidden = raycast(&map, Vec3::new(0.5, 10.0, 0.5), Vec3::NEG_Y, Some(0)).unwrap();
        assert_eq!(hidden.cell, IVec3::ZERO);
        let east = raycast(&map, Vec3::new(-5.0, 0.5, 0.5), Vec3::new(1.0, 0.0, 0.05).normalize(), None).unwrap();
        assert_eq!((east.cell, east.face()), (IVec3::ZERO, Some(Dir::West.face())));
        assert_eq!(raycast(&map, Vec3::new(5.5, 10.0, 0.5), Vec3::NEG_Y, None), None);
    }

    #[test]
    fn raycast_stops_past_the_blocks() {
        let mut map = Map::default();
        assert_eq!(raycast(&map, Vec3::new(0.5, 10.0, 0.5), Vec3::NEG_Y, None), None, "empty map");
        map.blocks.insert([0, 0, 0], block(full()));
        // from far outside, heading in: still found
        let hit = raycast(&map, Vec3::new(-500.0, 0.5, 0.5), Vec3::X, None).unwrap();
        assert_eq!(hit.cell, IVec3::ZERO);
        // a block added far away moves the bounds
        map.blocks.insert([900, 0, 0], block(full()));
        assert_eq!(raycast(&map, Vec3::new(1.5, 0.5, 0.5), Vec3::X, None).unwrap().cell, IVec3::new(900, 0, 0));
        // a tall block is hit from above its own level
        map.blocks.insert([0, 0, 5], block([4 * FULL; 4]));
        assert_eq!(raycast(&map, Vec3::new(-3.0, 3.5, 5.5), Vec3::X, None).unwrap().cell, IVec3::new(0, 0, 5));
    }

    #[test]
    fn raycast_uses_block_height() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], block([2; 4])); // quarter-height plate
        let down = raycast(&map, Vec3::new(0.5, 10.0, 0.5), Vec3::NEG_Y, None).unwrap();
        assert!((down.point.y - 0.25).abs() < 1e-5);
        // a ray at half height passes over it
        assert_eq!(raycast(&map, Vec3::new(-5.0, 0.5, 0.5), Vec3::X, None), None);
    }

    #[test]
    fn tall_walls_repeat_texture() {
        let m = mesh(block([2 * FULL; 4]));
        // top 2 triangles + 4 sides x 2 levels x 2 triangles
        assert_eq!(m.idx.len() / 3, 2 + 16);
        let tile = 1.0 / ATLAS_TILES as f32; // tile 0 covers 0..tile in both directions
        assert!(m.uv.iter().all(|&[u, v]| (0.0..=tile).contains(&u) && (0.0..=tile).contains(&v)));
        // a sloped wall from 0.5 to 1.5 levels: still inside the tile, highest point 1.5
        let m = mesh(block([FULL / 2, FULL / 2 * 3, FULL / 2 * 3, FULL / 2]));
        assert!(m.uv.iter().all(|&[u, v]| (0.0..=tile).contains(&u) && (0.0..=tile).contains(&v)));
        assert_eq!(m.pos.iter().map(|p| p[1]).fold(0.0, f32::max), 1.5);
    }

    #[test]
    fn raycast_finds_tall_block_from_above() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], block([2 * FULL; 4]));
        // enters the upper cell from the west at y=1.3 and leaves it east at y=1.2, never
        // visiting the block's own cell: only hits because tall blocks are checked from above
        let hit = raycast(&map, Vec3::new(-3.0, 1.6, 0.5), Vec3::new(1.0, -0.1, 0.0).normalize(), None).unwrap();
        assert_eq!((hit.cell, hit.face()), (IVec3::ZERO, Some(Dir::West.face())));
        assert!((hit.point.y - 1.3).abs() < 1e-4);
    }

    #[test]
    fn top_height_matches_mesh() {
        for corners in [full(), [0, FULL, 0, 0], [3, 5, 1, 0], [FULL, 0, FULL, 0], [0, FULL, 0, FULL], [12, 4, 0, 30]] {
            let b = block(corners);
            let m = mesh(Block { faces: [Some(Tile::default()), None, None, None, None], ..b });
            // every top vertex and every triangle centre lies on the surface
            for tri in m.pos.chunks(3) {
                let c = tri.iter().fold(Vec3::ZERO, |s, &p| s + Vec3::from(p)) / 3.0;
                for p in tri.iter().map(|&p| Vec3::from(p)).chain([c]) {
                    assert!((b.top_height(p.x, p.z) - p.y).abs() < 1e-5, "{corners:?} at {p}");
                }
            }
        }
    }

    #[test]
    fn ground_blocks_walls_and_follows_ramps() {
        let mut map = Map::default();
        for x in 0..4 {
            map.blocks.insert([x, 0, 0], block(full())); // floor, top at 1
        }
        map.blocks.insert([1, 1, 0], block(Block::ramp(Dir::East))); // ramp up to 2
        map.blocks.insert([2, 1, 0], block(full())); // platform at 2
        map.blocks.insert([3, 1, 0], block(full()));
        map.blocks.insert([3, 2, 0], block(full())); // wall on the platform
        let g = |x, y| map.ground_at(x, y, 0.5, 0.4, 0.3);
        assert_eq!(g(0.5, 1.0), Some(1.0));
        assert!((g(1.5, 1.4).unwrap() - 1.5).abs() < 1e-5, "half way up the ramp");
        assert_eq!(g(1.5, 1.0), None, "too big a step at once");
        assert!((g(1.1, 1.0).unwrap() - 1.1).abs() < 1e-5, "foot of the ramp: small step");
        assert_eq!(g(2.5, 2.0), Some(2.0), "on the platform");
        assert_eq!(g(2.5, 1.0), None, "platform side from the floor is a wall");
        assert_eq!(g(3.5, 2.0), None, "wall on the platform");
        assert_eq!(g(9.5, 1.0), None, "nothing to stand on");
        // non-colliding blocks are ignored
        map.blocks.get_mut(&[3, 2, 0]).unwrap().collides = false;
        assert_eq!(map.ground_at(3.5, 2.0, 0.5, 0.4, 0.3), Some(2.0));
        // water: you can go on it, and you know you're in it
        assert!(!map.water_at(0.5, 1.0, 0.5, 0.4, 0.3));
        map.blocks.get_mut(&[0, 0, 0]).unwrap().surface = Surface::Water;
        assert_eq!(map.ground_at(0.5, 1.0, 0.5, 0.4, 0.3), Some(1.0));
        assert!(map.water_at(0.5, 1.0, 0.5, 0.4, 0.3));
    }

    #[test]
    fn traffic_exits_follow_flow() {
        let mut map = Map::default();
        for (x, z) in [(1, 1), (1, 0), (2, 1), (0, 1)] {
            map.blocks.insert([x, 0, z], Block { surface: Surface::Road, ..block(full()) });
        }
        map.blocks.insert([1, 0, 2], block(full())); // plain ground south: not an exit
        let at = IVec3::new(1, 0, 1);
        assert_eq!(map.exits(at), vec![Dir::North, Dir::East, Dir::West], "automatic: every road around");
        map.blocks.get_mut(&[1, 0, 1]).unwrap().flow = Dir::East.bit() | Dir::South.bit();
        assert_eq!(map.exits(at), vec![Dir::East], "one way east; south is not a road");
        assert!(map.exits(IVec3::new(1, 0, 2)).is_empty(), "not a road");
        assert_eq!(Surface::Water.next(), Surface::Ground);
    }

    #[test]
    fn building_above_is_the_connected_part() {
        let mut map = Map::default();
        for x in 0..6 {
            map.blocks.insert([x, 0, 0], block(full())); // ground
        }
        for x in 0..3 {
            map.blocks.insert([x, 2, 0], block(full())); // building: room at level 1 under x=1
            map.blocks.insert([x, 3, 0], block(full()));
        }
        map.blocks.insert([0, 1, 0], block(full())); // wall
        map.blocks.insert([4, 2, 0], block(full())); // other building, not connected
        let inside = map.building_above(1.5, 1.0, 0.5);
        assert_eq!(inside.len(), 6, "the two floors above: {inside:?}");
        assert!(!inside.contains(&[0, 1, 0]), "walls on your own level stay solid");
        assert!(!inside.contains(&[4, 2, 0]) && !inside.contains(&[1, 0, 0]));
        assert!(map.building_above(3.5, 1.0, 0.5).is_empty(), "in the open");
    }

    #[test]
    fn objects_block_within_radius() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], block(full()));
        let tree = |radius| Object { pos: [0.5, 1.0, 0.5], angle: 0.0, sprite: "tree_top".into(), size: [0.5, 0.5], lift: 0.5, radius, trunk: 0.03 };
        map.objects.push(tree(0.1));
        assert_eq!(map.ground_at(0.55, 1.0, 0.5, 0.4, 0.3), None, "trunk");
        assert_eq!(map.ground_at(0.75, 1.0, 0.5, 0.4, 0.3), Some(1.0), "under the canopy");
        map.objects[0] = tree(0.0);
        map.objects_changed();
        assert_eq!(map.ground_at(0.5, 1.0, 0.5, 0.4, 0.3), Some(1.0), "radius 0: walk through");
    }

    #[test]
    fn rotate_block() {
        let mut b = block(Block::ramp(Dir::North));
        b.faces[Dir::West.face()] = None;
        let r = b.rotated();
        assert_eq!(r.corners, Block::ramp(Dir::East));
        assert_eq!(r.faces[Dir::North.face()], None, "the missing west wall is now north");
        assert_eq!(r.faces[TOP].unwrap().rot, 1);
        assert_eq!(b.rotated().rotated().rotated().rotated(), b);
    }

    #[test]
    fn move_shared_corner() {
        let mut map = Map::default();
        for (x, z) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            map.blocks.insert([x, 0, z], block([0; 4]));
        }
        map.blocks.insert([2, 0, 1], block([0; 4]));
        let at = |map: &Map, x, z| map.blocks[&[x, 0, z]].corners;

        // the middle point of the 2x2 patch: one corner of each of the four blocks
        assert!(map.move_corner(IVec3::ZERO, (1, 1), 3, true));
        assert_eq!(at(&map, 0, 0), [0, 0, 3, 0]);
        assert_eq!(at(&map, 1, 0), [0, 0, 0, 3]);
        assert_eq!(at(&map, 0, 1), [0, 3, 0, 0]);
        assert_eq!(at(&map, 1, 1), [3, 0, 0, 0]);
        assert_eq!(at(&map, 2, 0 + 1), [0; 4], "not touching that point");

        // unshared: only the clicked block; can go above a full level, up to MAX_CORNER
        assert!(map.move_corner(IVec3::ZERO, (1, 1), 100, false));
        assert_eq!(at(&map, 0, 0)[SE], MAX_CORNER);
        assert_eq!(at(&map, 1, 1)[NW], 3);
        assert!(!map.move_corner(IVec3::ZERO, (1, 1), 1, false), "already at the maximum");

        // shared only moves neighbours at the same height as the clicked corner
        assert!(map.move_corner(IVec3::ZERO, (1, 1), -1, true));
        assert_eq!(at(&map, 0, 0)[SE], MAX_CORNER - 1);
        assert_eq!(at(&map, 1, 1)[NW], 3);
    }

    /// assets/map.ron, loaded once for all the tests here (about 650 M instructions a load).
    fn island() -> &'static Map {
        static MAP: std::sync::LazyLock<Map> = std::sync::LazyLock::new(|| Map::load("assets/map.ron").unwrap());
        &MAP
    }

    #[test]
    fn sample_map_loads() {
        let map = island();
        assert!(!map.blocks.is_empty());
        let max = map.blocks.values().flat_map(|b| b.faces).flatten().map(|t| t.index).max().unwrap();
        assert!((max as u32) < ATLAS_TILES * ATLAS_TILES);
        // the generator leaves corners out (they load as full boxes), except on its ramps (the stunt jumps' are half as steep)
        assert!(map.blocks.values().all(|b| b.corners == full() || b.corners.contains(&(FULL / 2)) || Dir::ALL.iter().any(|&d| b.corners == Block::ramp(d))));
        assert!(map.blocks.values().any(|b| b.corners != full()), "the industrial area has ramps");
        assert!(!map.cars.is_empty());
        sample_map_roofs_have_borders(); // here: another test would load the map again
    }

    #[test]
    fn ron_round_trip() {
        let mut map = Map::default();
        map.blocks.insert([1, 2, -3], block([1, 2, 3, 4]));
        let text = ron::to_string(&map).unwrap();
        assert_eq!(ron::from_str::<Map>(&text).unwrap(), map);
    }

    #[test]
    fn object_index_matches_a_scan() {
        let map = island();
        // the scan: every object, but only those within the largest radius in x need a look
        let mut by_x: Vec<&Object> = map.objects.iter().filter(|o| o.radius > 0.0).collect();
        by_x.sort_by(|a, b| a.pos[0].total_cmp(&b.pos[0]));
        let reach = by_x.iter().map(|o| if o.long() { o.radius + o.size[0] / 2.0 } else { o.radius }).fold(0.0, f32::max);
        let scan = |x: f32, y: f32, z: f32| {
            let from = by_x.partition_point(|o| o.pos[0] < x - reach);
            by_x[from..].iter().take_while(|o| o.pos[0] <= x + reach).any(|o| (o.pos[1] - y).abs() < 0.4 && o.nearest(Vec2::new(x, z)).distance(Vec2::new(x, z)) < o.radius)
        };
        let mut hits = 0;
        // every object's centre and points around it, plus a coarse grid
        let points = map.objects.iter().flat_map(|o| {
            let r = o.radius + 0.02;
            [(0.0, 0.0), (r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r), (r * 0.7, r * 0.7), (o.radius * 0.99, 0.0)].map(|(dx, dz)| Vec3::new(o.pos[0] + dx, o.pos[1], o.pos[2] + dz))
        });
        for p in points.chain((0..400).map(|i| Vec3::new(i as f32 * 0.27, 1.0, i as f32 * 0.23))) {
            assert_eq!(map.in_object(p.x, p.y, p.z, 0.4), scan(p.x, p.y, p.z), "at {p}");
            hits += scan(p.x, p.y, p.z) as usize;
        }
        assert!(hits > 1000, "the test points hit objects: {hits}");
    }

    #[test]
    fn object_index_follows_changes() {
        let mut map = Map::default();
        let post = |x: f32| Object { pos: [x, 1.0, 0.5], angle: 0.0, sprite: "post".into(), size: [0.2, 0.2], lift: 0.0, radius: 0.1, trunk: 0.0 };
        assert!(!map.in_object(0.5, 1.0, 0.5, 0.4));
        map.objects.push(post(0.5));
        assert!(map.in_object(0.5, 1.0, 0.5, 0.4), "added");
        map.objects[0] = post(3.5);
        map.objects_changed();
        assert!(!map.in_object(0.5, 1.0, 0.5, 0.4) && map.in_object(3.5, 1.0, 0.5, 0.4), "moved");
        // a post on a cell corner reaches into all four cells
        map.objects[0] = post(4.0);
        map.objects_changed();
        assert!(map.in_object(3.95, 1.0, 0.5, 0.4) && map.in_object(4.05, 1.0, 0.5, 0.4));
        // knocked over (crash damage): no longer in the way, then standing again after play
        map.objects[0].radius = 0.0;
        map.objects_changed();
        assert!(!map.in_object(4.0, 1.0, 0.5, 0.4), "knocked over");
        map.objects[0].radius = 0.1;
        map.objects_changed();
        assert!(map.in_object(4.05, 1.0, 0.5, 0.4), "stands again");
        // on two cells, listed once; a box elsewhere finds nothing
        assert_eq!(map.objects_in(Vec2::new(3.0, 0.0), Vec2::new(4.9, 0.9)), vec![0]);
        assert!(map.objects_in(Vec2::new(5.0, 0.0), Vec2::new(6.0, 1.0)).is_empty());
        map.objects.clear();
        assert!(!map.in_object(4.0, 1.0, 0.5, 0.4), "removed");
    }

    #[test]
    fn chunks_add_up_to_the_whole_mesh() {
        let map = island();
        let tris = |m: &Mesh| m.indices().map_or(0, |i| i.len() / 3);
        let keep = |k: &[i32; 3]| k[1] != 2; // a gap, so faces next to hidden blocks show
        let chunks: BTreeSet<_> = map.blocks.keys().map(|k| chunk_of(k[0], k[2])).collect();
        assert!(chunks.len() > 4);
        let total: usize = chunks.iter().map(|&c| tris(&build_mesh(&map, chunk_cells(&map, c), keep))).sum();
        assert_eq!(total, tris(&build_mesh(&map, map.blocks.keys(), keep)));
        let cells: usize = chunks.iter().map(|&c| chunk_cells(&map, c).count()).sum();
        assert_eq!(cells, map.blocks.len(), "every block in exactly one chunk");
    }

    #[test]
    fn chunk_bookkeeping() {
        assert_eq!(chunk_of(0, 0), (0, 0));
        assert_eq!(chunk_of(CHUNK - 1, CHUNK), (0, 1));
        assert_eq!(chunk_of(-1, -CHUNK), (-1, -1));
        // a cell in the middle of a chunk touches only that chunk; on its edge, the neighbour too
        assert_eq!(chunks_touched([[5, 3, 5]]), [(0, 0)].into());
        assert_eq!(chunks_touched([[0, 0, CHUNK - 1]]), [(-1, 0), (0, 0), (0, 1)].into());
        let mut old = BTreeMap::new();
        old.insert([1, 0, 1], block(full()));
        old.insert([2, 0, 1], block(full()));
        let mut new = old.clone();
        new.remove(&[1, 0, 1]);
        new.get_mut(&[2, 0, 1]).unwrap().surface = Surface::Road;
        new.insert([3, 0, 1], block(full()));
        let mut changed = changed_cells(&old, &new);
        changed.sort();
        assert_eq!(changed, vec![[1, 0, 1], [2, 0, 1], [3, 0, 1]]);
        assert!(changed_cells(&new, &new).is_empty());
    }

    /// CPU cost of the map work, on the island and on it tiled 2x2:
    /// `cargo test --release timings -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn timings() {
        let island = Map::load("assets/map.ron").unwrap();
        for (name, map) in [("island", island.tiled(1)), ("4x", island.tiled(2))] {
            let t = std::time::Instant::now();
            let whole = build_mesh(&map, map.blocks.keys(), |_| true);
            let whole_ms = t.elapsed().as_secs_f32() * 1000.0;
            let t = std::time::Instant::now();
            let one = build_mesh(&map, chunk_cells(&map, chunk_of(20, 20)), |_| true);
            let chunk_ms = t.elapsed().as_secs_f32() * 1000.0;
            let t = std::time::Instant::now();
            let n = 20000;
            let mut found = 0;
            for i in 0..n {
                let (x, z) = (5.0 + (i % 997) as f32 * 0.05, 5.0 + (i % 991) as f32 * 0.045);
                found += map.ground_at(x, 1.0, z, 0.4, 0.3).is_some() as usize;
            }
            let ground_us = t.elapsed().as_secs_f32() * 1e6 / n as f32;
            // what each ground_at point cost before the index: a scan of every object
            let t = std::time::Instant::now();
            let mut scanned = 0;
            for i in 0..n {
                let (x, z) = (5.0 + (i % 997) as f32 * 0.05, 5.0 + (i % 991) as f32 * 0.045);
                scanned += map.objects.iter().any(|o| o.radius > 0.0 && (o.pos[1] - 1.0).abs() < 0.4 && Vec3::new(o.pos[0] - x, 0.0, o.pos[2] - z).length() < o.radius) as usize;
            }
            let scan_us = t.elapsed().as_secs_f32() * 1e6 / n as f32;
            let t = std::time::Instant::now();
            for i in 0..1000 {
                let o = Vec3::new(5.0 + (i % 40) as f32, 1.5, 5.0 + (i % 37) as f32);
                raycast(&map, o, Vec3::new(1.0, 0.0, 0.3).normalize(), None);
            }
            let ray_us = t.elapsed().as_secs_f32() * 1000.0;
            println!(
                "{name}: {} blocks, whole mesh {} tris in {whole_ms:.1} ms, one chunk {} tris in {chunk_ms:.2} ms, ground_at {ground_us:.2} us ({found} found; the object scan alone was {scan_us:.2} us, {scanned} hits), raycast {ray_us:.2} us",
                map.blocks.len(), whole.indices().unwrap().len() / 3, one.indices().unwrap().len() / 3
            );
        }
    }
}
