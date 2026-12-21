//! Parking bays: painted outlines on the ground (in the editor and the game alike), and the
//! geometry the rest of the game needs (is a spot in a bay, do bays overlap, nearest free bay).
//! The bays themselves are map data (`Map::parking`), placed by tools/gen_map.py and the
//! editor's Parking tool. Parked cars (`CarSpawn::parked`) stand in them.

use crate::common::{forward, right};
use crate::editor::MapRes;
use crate::map::{Map, ParkingSpace};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Width of the painted lines, in cells.
const LINE: f32 = 0.02;
/// Size of a bay: fits the biggest vehicle (a truck, 0.3125 x 0.75) with a little room.
pub const BAY_SIZE: [f32; 2] = [0.34, 0.8];

pub struct ParkingPlugin;

impl Plugin for ParkingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, sync_bays);
    }
}

impl ParkingSpace {
    /// Centre on the ground plane, and the half-length and half-width axes.
    fn axes(&self) -> (Vec2, Vec2, Vec2) {
        let c = Vec2::new(self.pos[0], self.pos[2]);
        (c, forward(self.angle) * self.size[1] / 2.0, right(self.angle) * self.size[0] / 2.0)
    }

    /// The four corners on the ground plane.
    pub fn corners(&self) -> [Vec2; 4] {
        let (c, l, w) = self.axes();
        [c + l + w, c + l - w, c - l - w, c - l + w]
    }

    /// Whether the ground point `p` lies inside the bay.
    pub fn covers(&self, p: Vec2) -> bool {
        let (c, l, w) = self.axes();
        let d = p - c;
        d.dot(l).abs() <= l.length_squared() && d.dot(w).abs() <= w.length_squared()
    }

    /// Whether two bays overlap (separating axis test on the two rectangles).
    pub fn overlaps(&self, other: &ParkingSpace) -> bool {
        let (a, b) = (self.corners(), other.corners());
        let axes = [forward(self.angle), right(self.angle), forward(other.angle), right(other.angle)];
        axes.iter().all(|n| {
            let span = |cs: &[Vec2; 4]| cs.iter().map(|c| c.dot(*n)).fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let ((a0, a1), (b0, b1)) = (span(&a), span(&b));
            // touching edges don't count
            a0 < b1 - 1e-4 && b0 < a1 - 1e-4
        })
    }
}

/// The bay a car at `pos` stands in, if any.
pub fn bay_at(map: &Map, pos: Vec2) -> Option<&ParkingSpace> {
    map.parking.iter().find(|b| b.covers(pos))
}

/// The nearest bay to `at` with none of `cars` (ground positions) in it.
/// Hook for AI drivers pulling in (needs the lane-following traffic AI): drive to it, stop,
/// and drop `CarAi`; pulling out is the reverse.
pub fn nearest_free_bay<'a>(map: &'a Map, cars: &[Vec2], at: Vec2) -> Option<&'a ParkingSpace> {
    map.parking
        .iter()
        .filter(|b| !cars.iter().any(|&c| b.covers(c)))
        .min_by(|a, b| a.axes().0.distance(at).total_cmp(&b.axes().0.distance(at)))
}

/// A bay's painted outline: four thin strips, as one flat mesh centred on the bay.
fn outline_mesh(size: [f32; 2]) -> Mesh {
    let (w, l) = (size[0] / 2.0, size[1] / 2.0);
    // (centre x, centre z, half width, half length) of each strip
    let strips = [(-w, 0.0, LINE / 2.0, l), (w, 0.0, LINE / 2.0, l), (0.0, -l, w, LINE / 2.0), (0.0, l, w, LINE / 2.0)];
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for (x, z, hw, hl) in strips {
        let i = positions.len() as u32;
        positions.extend([[x - hw, 0.0, z + hl], [x + hw, 0.0, z + hl], [x + hw, 0.0, z - hl], [x - hw, 0.0, z - hl]]);
        indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    let n = positions.len();
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
}

/// A drawn bay outline.
#[derive(Component)]
struct BayLines;

/// Draw the map's bays. Rebuilt when the map changes.
// ponytail: respawns every bay on any map edit, like the editor's objects
fn sync_bays(
    mut commands: Commands,
    map: Res<MapRes>,
    existing: Query<Entity, With<BayLines>>,
    mut built: Local<Option<u64>>,
    mut paint: Local<Option<Handle<StandardMaterial>>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if *built == Some(map.generation) {
        return;
    }
    *built = Some(map.generation);
    for e in &existing {
        commands.entity(e).despawn();
    }
    let paint = paint
        .get_or_insert_with(|| materials.add(StandardMaterial { base_color: Color::srgb(0.92, 0.92, 0.88), perceptual_roughness: 1.0, ..default() }))
        .clone();
    for b in &map.map.parking {
        commands.spawn((
            BayLines,
            NotShadowCaster,
            Mesh3d(meshes.add(outline_mesh(b.size))),
            MeshMaterial3d(paint.clone()),
            crate::sprite::transform(Vec3::from(b.pos), b.angle, 0.005),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bay(x: f32, z: f32, angle: f32) -> ParkingSpace {
        ParkingSpace { pos: [x, 1.0, z], angle, size: BAY_SIZE }
    }

    #[test]
    fn bays_cover_and_overlap() {
        let a = bay(0.5, 0.5, 0.0); // long axis north-south
        assert!(a.covers(Vec2::new(0.5, 0.5 + 0.39)) && !a.covers(Vec2::new(0.5 + 0.18, 0.5)));
        let turned = bay(0.5, 0.5, std::f32::consts::FRAC_PI_2);
        assert!(turned.covers(Vec2::new(0.89, 0.5)) && !turned.covers(Vec2::new(0.5, 0.89)));
        assert!(a.overlaps(&turned));
        assert!(!a.overlaps(&bay(0.5 + BAY_SIZE[0], 0.5, 0.0)), "side by side, touching");
        assert!(a.overlaps(&bay(0.5 + BAY_SIZE[0] - 0.05, 0.5, 0.0)));
        assert!(a.overlaps(&bay(1.0, 0.5, std::f32::consts::FRAC_PI_2)), "T shape");
        assert!(!a.overlaps(&bay(2.0, 0.5, std::f32::consts::FRAC_PI_2)));
    }

    #[test]
    fn nearest_free_bay_skips_taken_ones() {
        let map = Map { parking: vec![bay(0.5, 0.5, 0.0), bay(3.5, 0.5, 0.0)], ..default() };
        let free = nearest_free_bay(&map, &[Vec2::new(0.5, 0.6)], Vec2::ZERO).unwrap();
        assert_eq!(free.pos[0], 3.5);
        assert!(bay_at(&map, Vec2::new(0.5, 0.6)).is_some() && bay_at(&map, Vec2::new(2.0, 0.5)).is_none());
    }
}
