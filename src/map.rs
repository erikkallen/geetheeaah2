//! Block map: data model, save/load and mesh building. No Bevy systems here,
//! so the editor and (later) the game share exactly the same code.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Tileset is a square grid of ATLAS_TILES x ATLAS_TILES tiles.
// ponytail: fixed atlas layout, put it in the map file when tilesets differ
pub const ATLAS_TILES: u32 = 8;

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

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Cube,
    /// Rises towards `dir`. `solid`: wedge with back and side walls; otherwise only the sloped surface.
    Ramp { dir: Dir, solid: bool },
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    pub shape: Shape,
    /// top, north, east, south, west. `None` = face not drawn.
    pub faces: [Option<Tile>; 5],
    /// For the physics step later; a street lamp would be `false`.
    pub collides: bool,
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
    /// Quad from its bottom-left corner plus right and up edges, as seen from outside.
    fn quad(&mut self, bl: Vec3, right: Vec3, up: Vec3, tile: Tile) {
        let n = right.cross(up).normalize();
        let base = self.pos.len() as u32;
        for (p, (u, v)) in [
            (bl, (0.0, 1.0)),
            (bl + right, (1.0, 1.0)),
            (bl + right + up, (1.0, 0.0)),
            (bl + up, (0.0, 0.0)),
        ] {
            self.pos.push(p.into());
            self.normal.push(n.into());
            self.uv.push(tile_uv(tile, u, v));
        }
        self.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// The bottom-right triangle (bl, br, tr) or bottom-left one (bl, br, tl) of a quad.
    fn tri(&mut self, bl: Vec3, right: Vec3, up: Vec3, tile: Tile, keep_right: bool) {
        let n = right.cross(up).normalize();
        let base = self.pos.len() as u32;
        let third = if keep_right { (bl + right + up, (1.0, 0.0)) } else { (bl + up, (0.0, 0.0)) };
        for (p, (u, v)) in [(bl, (0.0, 1.0)), (bl + right, (1.0, 1.0)), third] {
            self.pos.push(p.into());
            self.normal.push(n.into());
            self.uv.push(tile_uv(tile, u, v));
        }
        self.idx.extend([base, base + 1, base + 2]);
    }
}

/// (bottom-left corner, right, up) of a side face of the unit cell at the origin.
fn side(dir: Dir) -> (Vec3, Vec3, Vec3) {
    match dir {
        Dir::North => (Vec3::new(1., 0., 0.), Vec3::NEG_X, Vec3::Y),
        Dir::East => (Vec3::new(1., 0., 1.), Vec3::NEG_Z, Vec3::Y),
        Dir::South => (Vec3::new(0., 0., 1.), Vec3::X, Vec3::Y),
        Dir::West => (Vec3::new(0., 0., 0.), Vec3::Z, Vec3::Y),
    }
}

/// Rotate a point of the unit cell around its vertical centre line, `steps` quarter turns clockwise.
fn rot_point(p: Vec3, steps: u8) -> Vec3 {
    let (mut dx, mut dz) = (p.x - 0.5, p.z - 0.5);
    for _ in 0..steps {
        (dx, dz) = (-dz, dx);
    }
    Vec3::new(dx + 0.5, p.y, dz + 0.5)
}

fn rot_vec(v: Vec3, steps: u8) -> Vec3 {
    rot_point(v + Vec3::new(0.5, 0., 0.5), steps) - Vec3::new(0.5, 0., 0.5)
}

fn add_block(m: &mut MeshData, at: Vec3, b: &Block) {
    match b.shape {
        Shape::Cube => {
            if let Some(t) = b.faces[TOP] {
                m.quad(at + Vec3::new(0., 1., 1.), Vec3::X, Vec3::NEG_Z, t);
            }
            for d in Dir::ALL {
                if let Some(t) = b.faces[d.face()] {
                    let (bl, r, u) = side(d);
                    m.quad(at + bl, r, u, t);
                }
            }
        }
        Shape::Ramp { dir, solid } => {
            // Built as a ramp rising to the north, then turned to face `dir`.
            let s = dir as u8;
            let face = |local: Dir| b.faces[local.rotated(s).face()];
            let q = |m: &mut MeshData, bl: Vec3, r: Vec3, u: Vec3, t| {
                m.quad(at + rot_point(bl, s), rot_vec(r, s), rot_vec(u, s), t)
            };
            if let Some(t) = b.faces[TOP] {
                q(m, Vec3::new(0., 0., 1.), Vec3::X, Vec3::new(0., 1., -1.), t);
            }
            if solid {
                if let Some(t) = face(Dir::North) {
                    let (bl, r, u) = side(Dir::North);
                    q(m, bl, r, u, t);
                }
                for (local, keep_right) in [(Dir::East, true), (Dir::West, false)] {
                    if let Some(t) = face(local) {
                        let (bl, r, u) = side(local);
                        m.tri(at + rot_point(bl, s), rot_vec(r, s), rot_vec(u, s), t, keep_right);
                    }
                }
            }
        }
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

    fn block(shape: Shape) -> Block {
        Block { shape, faces: [Some(Tile::default()); 5], collides: true }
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
        for shape in [
            Shape::Cube,
            Shape::Ramp { dir: Dir::East, solid: true },
            Shape::Ramp { dir: Dir::South, solid: false },
        ] {
            let mut m = MeshData::default();
            add_block(&mut m, Vec3::ZERO, &block(shape));
            // a bit low, so the ramp slope (which passes through the cell centre) counts as outside
            let centre = Vec3::new(0.5, 0.4, 0.5);
            for tri in m.idx.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(m.pos[tri[i] as usize]));
                let n = (b - a).cross(c - a);
                // winding must match the stored normal and face away from the cell centre
                assert!(n.dot(m.normal[tri[0] as usize].into()) > 0.0, "{shape:?}");
                assert!(n.dot((a + b + c) / 3.0 - centre) > 0.0, "{shape:?}");
            }
            let verts = match shape {
                Shape::Cube => 20,
                Shape::Ramp { solid: true, .. } => 4 + 4 + 3 + 3,
                Shape::Ramp { solid: false, .. } => 4,
            };
            assert_eq!(m.pos.len(), verts, "{shape:?}");
        }
    }

    #[test]
    fn ramp_rises_towards_dir() {
        let mut m = MeshData::default();
        add_block(&mut m, Vec3::ZERO, &block(Shape::Ramp { dir: Dir::East, solid: false }));
        for p in &m.pos {
            assert_eq!(p[1], p[0], "east ramp: height equals x");
        }
    }

    #[test]
    fn sample_map_loads() {
        let map = Map::load("assets/map.ron").unwrap();
        assert!(!map.blocks.is_empty());
        let max = map.blocks.values().flat_map(|b| b.faces).flatten().map(|t| t.index).max().unwrap();
        assert!((max as u32) < ATLAS_TILES * ATLAS_TILES);
    }

    #[test]
    fn ron_round_trip() {
        let mut map = Map::default();
        map.blocks.insert([1, 2, -3], block(Shape::Ramp { dir: Dir::West, solid: true }));
        let text = ron::to_string(&map).unwrap();
        assert_eq!(ron::from_str::<Map>(&text).unwrap(), map);
    }
}
