//! Kerbs (sidewalk beside a road) and distances over the road, for the mission scripts'
//! `kerb_near` and `road_cells`: where taxi fares, the injured and Lola's people wait.

use crate::common::Rng;
use crate::map::{Dir, FULL, Map, Surface};
use crate::missions::{GARAGE_RANGE, road_near};
use bevy::prelude::*;
use bevy::platform::collections::HashMap;
use std::collections::VecDeque;

/// A stolen car goes to a garage at least this many road cells away (`wait_deliver`). A city block
/// is 6: with 24 most of the city has two or three garages to pick from.
pub const FAR_GARAGE: u32 = 24;

/// A sidewalk spot next to a road: where to stand, facing the road, and the road cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kerb {
    pub at: Vec3,
    pub heading: f32,
    pub road: IVec3,
}

/// Every kerb on the map: open ground (no roof over it) beside a road cell and no parking bay, one per side.
// ponytail: scans the whole map once per fare (every half minute or so); cache per map
// generation if it shows up in a profile
pub fn kerbs(map: &Map) -> Vec<Kerb> {
    let mut out = Vec::new();
    for (&[x, y, z], b) in &map.blocks {
        if b.surface != Surface::Ground || b.corners != [FULL; 4] || (y + 1..y + 16).any(|l| map.blocks.contains_key(&[x, l, z])) {
            continue;
        }
        let cell = IVec3::new(x, y, z);
        for d in Dir::ALL {
            let road = cell + d.step();
            if map.is_road(road) {
                let s = d.step().as_vec3();
                let at = Vec3::new(x as f32 + 0.5 + s.x * 0.3, y as f32 + 1.0, z as f32 + 0.5 + s.z * 0.3);
                if crate::parking::bay_at(map, at.xz()).is_none() {
                    out.push(Kerb { at, heading: heading_of(s.xz()), road });
                }
            }
        }
    }
    out
}

fn heading_of(v: Vec2) -> f32 {
    v.x.atan2(-v.y)
}

/// Road cells reachable from `from` the way traffic may drive (`Map::exits`), and how many cells
/// away.
pub fn road_distances(map: &Map, from: IVec3) -> HashMap<IVec3, u32> {
    let mut dist: HashMap<IVec3, u32> = [(from, 0)].into_iter().collect();
    let mut queue = VecDeque::from([from]);
    while let Some(c) = queue.pop_front() {
        let d = dist[&c];
        for e in map.exits(c) {
            dist.entry(c + e.step()).or_insert_with(|| {
                queue.push_back(c + e.step());
                d + 1
            });
        }
    }
    dist
}

/// How many road cells from the road nearest `from` to the one nearest each of `points`. Off the
/// roads (or on a map without any), the blocks between them.
fn road_cells(map: &Map, from: Vec3, points: &[Vec3]) -> Vec<u32> {
    let road = |at| road_near(map, at, 4).map(road_cell);
    let dist = road(from).map(|r| road_distances(map, r)).unwrap_or_default();
    let blocks = |p: Vec3| (p - from).xz().abs().element_sum().round() as u32;
    points.iter().map(|&p| road(p).and_then(|r| dist.get(&r).copied()).unwrap_or_else(|| blocks(p))).collect()
}

/// A random garage a drive away from `from`: `FAR_GARAGE` road cells or more; if none is, the
/// farthest. `garages`: the map's garage cells.
pub fn far_garage(map: &Map, from: Vec3, garages: &[Vec3], rng: &mut Rng) -> Option<Vec3> {
    let cells = road_cells(map, from, garages);
    // a garage is as near as the nearest of its cells
    let cells: Vec<u32> = garages.iter().map(|g| garages.iter().zip(&cells).filter(|(o, _)| o.distance(*g) < GARAGE_RANGE).map(|(_, &n)| n).min().unwrap_or(0)).collect();
    let least = FAR_GARAGE.min(*cells.iter().max()?);
    let far: Vec<Vec3> = garages.iter().zip(cells).filter(|(_, n)| *n >= least).map(|(g, _)| *g).collect();
    Some(far[rng.pick(far.len())])
}

/// Road cells from `from` past all of `stops`, each time to the nearest one left.
pub fn route_cells(map: &Map, mut from: Vec3, stops: &[Vec3]) -> u32 {
    let (mut stops, mut total) = (stops.to_vec(), 0);
    while !stops.is_empty() {
        let (i, cells) = road_cells(map, from, &stops).into_iter().enumerate().min_by_key(|c| c.1).unwrap();
        total += cells;
        from = stops.swap_remove(i);
    }
    total
}

/// A random kerb whose road is `range` road cells away (by `dist`), and how far.
pub fn pick_kerb(kerbs: &[Kerb], dist: &HashMap<IVec3, u32>, range: [u32; 2], rng: &mut Rng) -> Option<(Kerb, u32)> {
    let ok: Vec<(Kerb, u32)> = kerbs.iter().filter_map(|k| dist.get(&k.road).filter(|&&d| d >= range[0] && d <= range[1]).map(|&d| (*k, d))).collect();
    (!ok.is_empty()).then(|| ok[rng.pick(ok.len())])
}

/// The road cell a car is on.
pub fn road_cell(p: Vec3) -> IVec3 {
    IVec3::new(p.x.floor() as i32, (p.y - 0.5).floor() as i32, p.z.floor() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::maps;

    /// An east-west road at z = 2 (x 0..len), sidewalk either side; and an island of road at
    /// x = 100 nobody can drive to.
    fn map(len: i32) -> Map {
        let mut map = maps::strip(len);
        maps::paint(&mut map, 99..102, 0..5, Surface::Ground);
        maps::paint(&mut map, 100..101, 2..3, Surface::Road);
        map
    }

    #[test]
    fn destinations_are_reachable_kerbs_a_trip_away() {
        let map = map(60);
        let kerbs = kerbs(&map);
        // every road cell has a kerb on both sides (the island's road on all four)
        assert_eq!(kerbs.len(), 2 * 60 + 4);
        let mut bays = map.clone();
        bays.parking.push(crate::map::ParkingSpace { pos: [10.5, 1.0, 1.4], angle: 0.0, size: [0.6, 0.8] });
        assert_eq!(super::kerbs(&bays).len(), kerbs.len() - 1, "nobody waits in a parking bay");
        let from = IVec3::new(5, 0, 2);
        assert_eq!(road_cell(Vec3::new(5.5, 1.0, 2.5)), from);
        let dist = road_distances(&map, from);
        assert_eq!(dist.get(&IVec3::new(45, 0, 2)), Some(&40));
        assert!(!dist.contains_key(&IVec3::new(100, 0, 2)), "the island");
        let mut rng = Rng(7);
        for _ in 0..50 {
            let (k, cells) = pick_kerb(&kerbs, &dist, [15, 30], &mut rng).unwrap();
            assert!((15..=30).contains(&cells) && k.road.x - 5 == cells as i32, "{k:?} {cells}");
            // they stand at the kerb, facing the road
            assert!(((k.at.z - 2.5).abs() - 0.7).abs() < 1e-4, "{k:?}");
            assert!((k.at.z < 2.0) == (k.heading.abs() > 3.0), "{k:?}");
        }
        assert!(pick_kerb(&kerbs, &dist, [100, 200], &mut rng).is_none(), "nothing that far");

        // garages, two cells each
        let at = |x: f32| Vec3::new(x, 1.0, 3.5);
        let garages: Vec<Vec3> = [2.5, 3.5, 20.5, 21.5, 50.5, 51.5].map(at).into();
        let mut picks = |from: f32, garages: &[Vec3]| -> Vec<i32> {
            let mut p: Vec<i32> = (0..40).map(|_| far_garage(&map, at(from), garages, &mut rng).unwrap().x as i32).collect();
            p.sort();
            p.dedup();
            p
        };
        assert_eq!(picks(5.5, &garages), [50, 51], "only the far one");
        assert_eq!(picks(55.5, &garages), [2, 3, 20, 21], "any of the far ones");
        // 24 cells to one end of the first, but 23 to the other: that's near
        assert_eq!(picks(26.5, &garages), [50, 51]);
        assert_eq!(picks(26.5, &garages[..4]), [2, 3], "none far enough: the farthest");
        assert_eq!(picks(30.5, &garages[2..4]), [20, 21], "the only one");
        assert!(far_garage(&map, at(5.5), &[], &mut rng).is_none());
        // past all of them, the nearest first
        assert_eq!(route_cells(&map, at(10.5), &[at(40.5), at(8.5), at(15.5)]), 2 + 7 + 25);
    }
}
