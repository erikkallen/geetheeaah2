//! Checks on the generated map's data (assets/map.ron): parking bays, decorations, pickups and
//! the areas around the city. No game runs: the map is loaded and looked at.

use crate::common::{PERSON_HEIGHT, PERSON_STEP, forward, right};
use crate::map::{Block, FULL, Map, Object, Surface};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::LazyLock;

static MAP: LazyLock<Map> =
    LazyLock::new(|| Map::load(crate::editor::MAP_FILE).expect("assets/map.ron"));
static DEFS: LazyLock<crate::defs::Defs> =
    LazyLock::new(|| crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap());

/// What's wrong with the map's decorations (objects drawn with a sprite in `decorations.json`):
/// counts by kind, rooftop and street, and a list of problems.
fn decoration_problems(
    map: &crate::map::Map,
    sprites: &std::collections::BTreeSet<String>,
) -> (
    std::collections::BTreeMap<String, usize>,
    usize,
    usize,
    Vec<String>,
) {
    use crate::common::{floor_for, person_outline};
    use crate::parking::bay_at;
    let deco = |o: &crate::map::Object| sprites.contains(&o.sprite);
    let block = |x: i32, y: i32, z: i32| map.blocks.get(&[x, y, z]);
    // the doorway into a ground-floor room, and the sidewalk cell in front of it
    let doorway = |x: i32, z: i32| {
        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
            let gap = |x: i32, z: i32| {
                block(x, 1, z).is_none()
                    && block(x + dz, 1, z + dx).is_some()
                    && block(x - dz, 1, z - dx).is_some()
                    && block(x + dx, 1, z + dz).is_none()
            };
            gap(x, z) || gap(x + dx, z + dz)
        }) && block(x, 1, z).is_none()
    };
    let fp = |o: &crate::map::Object| {
        if o.radius > 0.0 {
            o.radius
        } else {
            o.size[0].max(o.size[1]) / 2.0
        }
    };
    let (mut counts, mut roof, mut street, mut problems) =
        (std::collections::BTreeMap::new(), 0, 0, Vec::new());
    let mut local = map.clone();
    for (i, o) in map.objects.iter().enumerate().filter(|(_, o)| deco(o)) {
        *counts.entry(o.sprite.clone()).or_insert(0) += 1;
        let at = Vec3::from(o.pos);
        let level = o.pos[1].round() as i32 - 1;
        if level > 0 {
            roof += 1
        } else {
            street += 1
        }
        let (f, r) = (
            forward(o.angle) * o.size[1] / 2.0,
            right(o.angle) * o.size[0] / 2.0,
        );
        let corners = [Vec2::ZERO, f + r, f - r, -f - r, -f + r].map(|c| at.xz() + c);
        for c in corners {
            let (x, z) = (c.x.floor() as i32, c.y.floor() as i32);
            let what = match block(x, level, z) {
                None => Some("off the ground or roof"),
                Some(b) if b.surface != Surface::Ground => Some("on a road, crossing or water"),
                _ if block(x, level + 1, z).is_some() => Some("inside a wall"),
                _ if level == 0 && doorway(x, z) => Some("in a doorway"),
                _ if bay_at(map, c).is_some() => Some("on a parking bay"),
                _ => None,
            };
            if let Some(what) = what {
                problems.push(format!("{} at {at}: {what}", o.sprite));
                break;
            }
        }
        if let Some(other) = map.objects.iter().enumerate().find(|&(j, p)| {
            j != i
                && (p.pos[1] - o.pos[1]).abs() < 0.5
                && Vec2::new(p.pos[0] - o.pos[0], p.pos[2] - o.pos[2]).length() < fp(o) + fp(p)
        }) {
            problems.push(format!(
                "{} at {at} overlaps {} at {:?}",
                o.sprite, other.1.sprite, other.1.pos
            ));
        }
        // the walkable sidewalk around it, on a 0.1 grid over the 3x3 cells around it: no more
        // separate pieces with it than without it (bays count as taken: a parked car may be there).
        // Slivers left between it and the curb or a wall don't count: pieces under 1/4 cell.
        if level == 0 && o.radius > 0.0 {
            let pieces = |local: &crate::map::Map| {
                const N: usize = 30;
                let origin = at.floor().xz() - Vec2::ONE;
                let free: Vec<bool> = (0..N * N)
                    .map(|k| {
                        let p =
                            origin + Vec2::new((k % N) as f32 + 0.5, (k / N) as f32 + 0.5) * 0.1;
                        let p3 = Vec3::new(p.x, at.y, p.y);
                        floor_for(local, p3, &person_outline(), PERSON_HEIGHT, PERSON_STEP)
                            .is_some_and(|y| (y - at.y).abs() < 0.1)
                            && local.surface_at(p.x, at.y, p.y, PERSON_HEIGHT, PERSON_STEP)
                                == Some(Surface::Ground)
                            && bay_at(local, p).is_none()
                    })
                    .collect();
                let (mut seen, mut count) = (vec![false; N * N], 0);
                for start in 0..N * N {
                    if !free[start] || seen[start] {
                        continue;
                    }
                    let (mut todo, mut size) = (vec![start], 0);
                    seen[start] = true;
                    while let Some(k) = todo.pop() {
                        size += 1;
                        let (x, z) = (k % N, k / N);
                        for (nx, nz) in [
                            (x.wrapping_sub(1), z),
                            (x + 1, z),
                            (x, z.wrapping_sub(1)),
                            (x, z + 1),
                        ] {
                            if nx < N && nz < N && free[nz * N + nx] && !seen[nz * N + nx] {
                                seen[nz * N + nx] = true;
                                todo.push(nz * N + nx);
                            }
                        }
                    }
                    count += (size >= N * N / 36) as usize;
                }
                count
            };
            local.objects = map
                .objects
                .iter()
                .filter(|p| Vec2::new(p.pos[0] - o.pos[0], p.pos[2] - o.pos[2]).length() < 3.0)
                .cloned()
                .collect();
            local.objects_changed();
            let with = pieces(&local);
            // one piece can't be more than without it (at least one): no need to count again
            let without = if with > 1 {
                local.objects.retain(|p| !deco(p));
                local.objects_changed();
                pieces(&local)
            } else {
                with
            };
            if with > without {
                problems.push(format!(
                    "{} at {at} cuts the sidewalk into {with} pieces (was {without})",
                    o.sprite
                ));
            }
        }
    }
    (counts, roof, street, problems)
}

/// The sprites of the presets in `assets/defs/<file>`.
fn sprites_in(file: &str) -> BTreeSet<String> {
    let text = std::fs::read_to_string(format!("assets/defs/{file}")).unwrap();
    crate::defs::Defs::parse_all([(file, text.as_str())])
        .unwrap()
        .objects
        .values()
        .map(|o| o.sprite.clone())
        .collect()
}

/// was part of `decorations-map`: rooftop and street decorations of every kind; none on a road,
/// crossing, doorway or parking bay, overlapping another object or cutting off a bit of sidewalk.
#[test]
fn decorations_stand_where_they_should() {
    let sprites = sprites_in("decorations.json");
    let (counts, roof, street, problems) = decoration_problems(&MAP, &sprites);
    assert!(
        problems.is_empty(),
        "{} problems: {:?}",
        problems.len(),
        &problems[..problems.len().min(10)]
    );
    assert!(
        roof >= 50 && street >= 100,
        "{roof} on roofs, {street} in the streets"
    );
    let missing: Vec<_> = sprites
        .iter()
        .filter(|s| !counts.contains_key(*s))
        .collect();
    assert!(missing.is_empty(), "no {missing:?} on the map");
}

/// was part of `decorations`: every decoration preset has a texture.
#[test]
fn every_decoration_has_a_texture() {
    let missing: Vec<_> = sprites_in("decorations.json")
        .into_iter()
        .filter(|s| !std::path::Path::new(&format!("assets/textures/{s}.png")).exists())
        .collect();
    assert!(missing.is_empty(), "no texture for {missing:?}");
}

/// was part of `pickups-map`: pickups of every kind, placed like the decorations.
#[test]
fn pickups_of_every_kind_stand_where_they_should() {
    let sprites: BTreeSet<String> = DEFS.pickups.values().map(|p| p.sprite.clone()).collect();
    let (counts, _, _, problems) = decoration_problems(&MAP, &sprites);
    assert!(
        problems.is_empty(),
        "{} problems: {:?}",
        problems.len(),
        &problems[..problems.len().min(10)]
    );
    let kinds: BTreeSet<String> = MAP
        .objects
        .iter()
        .filter_map(|o| DEFS.pickup(&o.sprite))
        .map(|p| format!("{:?}", p.kind))
        .collect();
    let n: usize = counts.values().sum();
    assert!(
        counts.len() == sprites.len() && kinds.len() >= 5 && n >= 30,
        "{n} pickups, {counts:?}, kinds {kinds:?}"
    );
}

/// was `parking`: every parked car stands lined up in a bay; bays are off the roads, don't
/// overlap, and there are more of them than parked cars.
#[test]
fn parked_cars_stand_in_bays_off_the_road() {
    use crate::parking::bay_at;
    let map = &*MAP;
    let parked: Vec<_> = map.cars.iter().filter(|c| c.parked).collect();
    let out: Vec<_> = parked
        .iter()
        .filter(|c| {
            !bay_at(map, Vec2::new(c.pos[0], c.pos[2]))
                .is_some_and(|b| (c.angle - b.angle).sin().abs() < 0.05)
        })
        .map(|c| c.pos)
        .collect();
    assert!(
        !parked.is_empty() && out.is_empty(),
        "{}/{} parked cars not lined up in a bay: {out:?}",
        out.len(),
        parked.len()
    );
    assert!(
        map.parking.len() > parked.len(),
        "{} bays for {} parked cars",
        map.parking.len(),
        parked.len()
    );
    let on_road = map.parking.iter().filter(|b| {
        let mut spots = b.corners().to_vec();
        spots.push(Vec2::new(b.pos[0], b.pos[2]));
        spots.iter().any(|p| {
            map.surface_at(p.x, b.pos[1], p.y, 0.3, 0.2)
                .is_some_and(|s| s.drivable())
        })
    });
    assert_eq!(on_road.count(), 0, "bays touching a road");
    let bays = &map.parking;
    let overlapping = (0..bays.len())
        .filter(|&i| (0..bays.len()).any(|j| i != j && bays[i].overlaps(&bays[j])))
        .count();
    assert_eq!(overlapping, 0, "overlapping bays");
}

/// Which area of the generated map a cell is in (tools/gen_map.py: the city's island is 0..55,
/// the mainland's ring road runs at -10 and 64).
fn map_area(x: i32, z: i32) -> &'static str {
    if (0..55).contains(&x) && (0..55).contains(&z) {
        "city"
    } else if z < -10 {
        "farms"
    } else if x > 64 {
        "industry"
    } else {
        "suburbs"
    }
}

/// was `map-areas`: the farms, suburbs and industry can each be reached by road from the city;
/// the industry has ramps and a walkway on level 2 to stand on.
#[test]
fn every_area_is_reached_by_road() {
    let map = &*MAP;
    let start = map
        .blocks
        .keys()
        .find(|k| k[1] == 0 && map_area(k[0], k[2]) == "city" && map.is_road(IVec3::from(**k)))
        .expect("a road in the city");
    let (mut seen, mut todo) = (
        HashSet::from([IVec3::from(*start)]),
        vec![IVec3::from(*start)],
    );
    while let Some(c) = todo.pop() {
        for d in crate::map::Dir::ALL {
            let n = c + d.step();
            if map.is_road(n) && seen.insert(n) {
                todo.push(n);
            }
        }
    }
    let mut reached = BTreeMap::new();
    for c in &seen {
        *reached.entry(map_area(c.x, c.z)).or_insert(0) += 1;
    }
    assert!(
        ["farms", "suburbs", "industry"]
            .iter()
            .all(|a| reached.get(a).is_some_and(|&n| n >= 50)),
        "road cells reached by area: {reached:?}"
    );
    let ramps = map
        .blocks
        .values()
        .filter(|b| b.corners != [crate::map::FULL; 4])
        .count();
    assert!(ramps >= 2, "{ramps} ramps");
    let walkway = map.blocks.keys().find(|k| {
        k[1] == 2
            && !map.blocks.contains_key(&[k[0], 1, k[2]])
            && map_area(k[0], k[2]) == "industry"
    });
    let &[x, _, z] = walkway.expect("a walkway in the industry");
    assert_eq!(
        map.ground_at(
            x as f32 + 0.5,
            3.0,
            z as f32 + 0.5,
            PERSON_HEIGHT,
            PERSON_STEP
        ),
        Some(3.0),
        "can't stand on the walkway"
    );
}

#[test]
fn a_decoration_across_a_corridor_cuts_it() {
    // a corridor 2 cells wide (z = 1..3) between walls
    let mut map = Map::default();
    let block = Block {
        corners: [FULL; 4],
        faces: [None; 5],
        collides: true,
        surface: Surface::Ground,
        flow: 0,
    };
    for x in -1..4 {
        for z in 0..4 {
            map.blocks.insert([x, 0, z], block);
        }
        map.blocks.insert([x, 1, 0], block);
        map.blocks.insert([x, 1, 3], block);
    }
    let bin = |radius| Object {
        pos: [1.5, 1.0, 2.0],
        angle: 0.0,
        sprite: "bin".into(),
        size: [0.1, 0.1],
        lift: 0.1,
        radius,
        trunk: 0.0,
    };
    let sprites = ["bin".to_string()].into();
    map.objects.push(bin(0.05));
    let problems = decoration_problems(&map, &sprites).3;
    assert!(problems.is_empty(), "a small bin leaves room: {problems:?}");
    map.objects[0] = bin(0.95);
    map.objects_changed();
    let problems = decoration_problems(&map, &sprites).3;
    assert!(problems.iter().any(|p| p.contains("cuts")), "{problems:?}");
}
