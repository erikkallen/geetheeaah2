//! Block map: data model, save/load, picking and mesh building. No Bevy systems here,
//! so the editor and (later) the game share exactly the same code.
//!
//! Every block has four top-corner heights, so one shape covers boxes, ramps, corner slopes
//! and flat plates. A block without side faces is a "surface only" block.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Tileset is a square grid of ATLAS_TILES x ATLAS_TILES tiles.
// ponytail: fixed atlas layout, put it in the map file when tilesets differ
pub const ATLAS_TILES: u32 = 8;

/// Corner heights are in steps of 1/FULL of a level; FULL = a full box.
pub const FULL: u8 = 8;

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
    pub rot: u8,
    /// Mirror horizontally (applied before rotation).
    pub flip: bool,
}

fn full() -> [u8; 4] {
    [FULL; 4]
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    /// Top-corner heights NW, NE, SE, SW in 1/FULL of a level. Missing in a file = full box.
    #[serde(default = "full")]
    pub corners: [u8; 4],
    /// top, north, east, south, west. `None` = face not drawn.
    pub faces: [Option<Tile>; 5],
    /// For the physics step later; a street lamp would be `false`.
    pub collides: bool,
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

    /// Corners for a ramp that rises a full level towards `dir`.
    pub fn ramp(dir: Dir) -> [u8; 4] {
        let (l, r) = dir.corners();
        let mut c = [0; 4];
        (c[l], c[r]) = (FULL, FULL);
        c
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Map {
    /// Key: [x, level, z]. One level is one block (1 unit) high.
    pub blocks: BTreeMap<[i32; 3], Block>,
}

impl Map {
    pub fn load(path: &str) -> Result<Map, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        ron::from_str(&text).map_err(|e| e.to_string())
    }

    pub fn save(&self, path: &str) -> Result<(), String> {
        let text = ron::ser::to_string_pretty(self, Default::default()).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    /// Move the top corner of the block at `cell` that sits on grid point `vertex` (x, z) by
    /// `delta` steps. `shared`: also move the blocks at the same level that meet that point at
    /// the same height, so a slope stays joined. Returns whether anything changed.
    pub fn move_corner(&mut self, cell: IVec3, vertex: (i32, i32), delta: i8, shared: bool) -> bool {
        let corner_of = |c: IVec3| (0..4).find(|&i| (c.x + CORNER_POS[i].0, c.z + CORNER_POS[i].1) == vertex);
        let Some(b) = self.blocks.get(&cell.to_array()) else { return false };
        let Some(i) = corner_of(cell) else { return false };
        let old = b.corners[i];
        let new = (old as i16 + delta as i16).clamp(0, FULL as i16) as u8;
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
    for _ in 0..1024 {
        if max_level.is_none_or(|m| cell.y <= m)
            && let Some(b) = map.blocks.get(&cell.to_array())
        {
            let min = cell.as_vec3();
            let max = min + Vec3::new(1.0, b.max_height(), 1.0);
            if let Some((t, normal)) = ray_box(origin, dir, min, max) {
                return Some(Hit { cell, normal, point: origin + dir * t });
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
    // small inset so neighbouring tiles don't bleed in at the edges
    let inset = 0.001;
    let u = inset + u * (1.0 - 2.0 * inset);
    let v = inset + v * (1.0 - 2.0 * inset);
    [(col + u) / ATLAS_TILES as f32, (row + v) / ATLAS_TILES as f32]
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

fn add_block(m: &mut MeshData, at: Vec3, b: &Block) {
    let corner = |i: usize| {
        let (x, z) = CORNER_POS[i];
        (Vec3::new(x as f32, b.height(i), z as f32), (x as f32, z as f32))
    };
    if let Some(t) = b.faces[TOP] {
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
        let Some(t) = b.faces[d.face()] else { continue };
        let (l, r) = d.corners();
        let (hl, hr) = (b.height(l), b.height(r));
        if hl == 0.0 && hr == 0.0 {
            continue;
        }
        let (tl, _) = corner(l);
        let (tr, _) = corner(r);
        let (bl, br) = (tl.with_y(0.0), tr.with_y(0.0));
        // texture keeps its scale: a lower wall shows the bottom part of the tile
        let n = d.normal();
        m.tri([at + bl, at + br, at + tr], [(0.0, 1.0), (1.0, 1.0), (1.0, 1.0 - hr)], n, t);
        m.tri([at + bl, at + tr, at + tl], [(0.0, 1.0), (1.0, 1.0 - hr), (0.0, 1.0 - hl)], n, t);
    }
}

/// One mesh for the whole map. `max_level` hides everything above it (editor "see inside").
// ponytail: whole-map rebuild, no hidden-face culling; split into chunks when maps get big
pub fn build_mesh(map: &Map, max_level: Option<i32>) -> Mesh {
    let mut m = MeshData::default();
    for (&[x, y, z], b) in &map.blocks {
        if max_level.is_some_and(|max| y > max) {
            continue;
        }
        add_block(&mut m, Vec3::new(x as f32, y as f32, z as f32), b);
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
        Block { corners, faces: [Some(Tile::default()); 5], collides: true }
    }

    fn mesh(b: Block) -> MeshData {
        let mut m = MeshData::default();
        add_block(&mut m, Vec3::ZERO, &b);
        m
    }

    #[test]
    fn rotate_and_flip_round_trip() {
        let t = Tile { index: 9, rot: 0, flip: false };
        let p = tile_uv(t, 0.2, 0.7);
        assert_eq!(tile_uv(Tile { rot: 4, ..t }, 0.2, 0.7), p);
        // one clockwise turn: the top-left corner of the image lands top-right
        let tl = tile_uv(t, 0.0, 0.0);
        let tr = tile_uv(t, 1.0, 0.0);
        assert_eq!(tile_uv(Tile { rot: 1, ..t }, 1.0, 0.0), tl);
        assert_eq!(tile_uv(Tile { flip: true, ..t }, 0.0, 0.0), tr);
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
    fn raycast_uses_block_height() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], block([2; 4])); // quarter-height plate
        let down = raycast(&map, Vec3::new(0.5, 10.0, 0.5), Vec3::NEG_Y, None).unwrap();
        assert!((down.point.y - 0.25).abs() < 1e-5);
        // a ray at half height passes over it
        assert_eq!(raycast(&map, Vec3::new(-5.0, 0.5, 0.5), Vec3::X, None), None);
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

        // unshared: only the clicked block; clamped at FULL
        assert!(map.move_corner(IVec3::ZERO, (1, 1), 100, false));
        assert_eq!(at(&map, 0, 0)[SE], FULL);
        assert_eq!(at(&map, 1, 1)[NW], 3);
        assert!(!map.move_corner(IVec3::ZERO, (1, 1), 1, false), "already full");

        // shared only moves neighbours at the same height as the clicked corner
        assert!(map.move_corner(IVec3::ZERO, (1, 1), -1, true));
        assert_eq!(at(&map, 0, 0)[SE], FULL - 1);
        assert_eq!(at(&map, 1, 1)[NW], 3);
    }

    #[test]
    fn sample_map_loads() {
        let map = Map::load("assets/map.ron").unwrap();
        assert!(!map.blocks.is_empty());
        let max = map.blocks.values().flat_map(|b| b.faces).flatten().map(|t| t.index).max().unwrap();
        assert!((max as u32) < ATLAS_TILES * ATLAS_TILES);
        // old files have no corners: they load as full boxes
        assert!(map.blocks.values().all(|b| b.corners == full()));
    }

    #[test]
    fn ron_round_trip() {
        let mut map = Map::default();
        map.blocks.insert([1, 2, -3], block([1, 2, 3, 4]));
        let text = ron::to_string(&map).unwrap();
        assert_eq!(ron::from_str::<Map>(&text).unwrap(), map);
    }
}
