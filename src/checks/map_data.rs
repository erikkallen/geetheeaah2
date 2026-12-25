//! Checks on the generated map's data (assets/map.ron): parking bays, decorations, pickups and
//! the areas around the city. No game runs: the map is loaded and looked at.

use crate::common::{PERSON_HEIGHT, PERSON_STEP, forward, right};
use crate::map::{Block, FULL, Map, Object, Surface};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

static MAP: LazyLock<Map> =
    LazyLock::new(|| Map::load(&crate::levels::Level::default().map).expect("assets/map.ron"));
pub(super) static DEFS: LazyLock<crate::defs::Defs> =
    LazyLock::new(|| crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap());

/// What's wrong with the map's decorations (objects drawn with a sprite in `decorations.json`):
/// counts by kind, rooftop and street, and a list of problems.
pub fn decoration_problems(
    map: &crate::map::Map,
    sprites: &std::collections::BTreeSet<String>,
) -> (
    std::collections::BTreeMap<String, usize>,
    usize,
    usize,
    Vec<String>,
) {
    use crate::common::person_outline;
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
    // every object by the cell it stands in, to look only at the ones near another
    let mut by_cell: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, o) in map.objects.iter().enumerate() {
        by_cell
            .entry((o.pos[0].floor() as i32, o.pos[2].floor() as i32))
            .or_default()
            .push(i);
    }
    let widest = map.objects.iter().map(fp).fold(0.0, f32::max);
    let near = |o: &crate::map::Object, r: f32| {
        let (x0, x1) = ((o.pos[0] - r).floor() as i32, (o.pos[0] + r).floor() as i32);
        let (z0, z1) = ((o.pos[2] - r).floor() as i32, (o.pos[2] + r).floor() as i32);
        let by_cell = &by_cell;
        (x0..=x1).flat_map(move |x| {
            (z0..=z1).flat_map(move |z| by_cell.get(&(x, z)).into_iter().flatten().copied())
        })
    };
    // the blocks; the objects and bays near a decoration are filled in below
    let mut local = Map {
        blocks: map.blocks.clone(),
        ..default()
    };
    // the floor of each cell without objects (street level is flat: one look per cell)
    let bare = local.clone();
    let cells: std::cell::RefCell<HashMap<(i32, i32), Option<Option<(f32, Surface)>>>> =
        Default::default();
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
        if let Some(other) =
            near(o, fp(o) + widest)
                .map(|j| (j, &map.objects[j]))
                .find(|&(j, p)| {
                    j != i
                        && (p.pos[1] - o.pos[1]).abs() < 0.5
                        && Vec2::new(p.pos[0] - o.pos[0], p.pos[2] - o.pos[2]).length()
                            < fp(o) + fp(p)
                })
        {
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
                // the floor of the 5x5 cells the points and outlines reach, without objects (from
                // the shared cache; None where a ramp makes it vary inside the cell), and what
                // blocks around: floor_for and surface_at, much cheaper
                let (ox, oz) = (origin.x as i32 - 1, origin.y as i32 - 1);
                let flat: Vec<Option<Option<(f32, Surface)>>> = (0..25)
                    .map(|i| {
                        let (cx, cz) = (ox + i % 5, oz + i / 5);
                        *cells.borrow_mut().entry((cx, cz)).or_insert_with(|| {
                            let (x, z) = (cx as f32 + 0.5, cz as f32 + 0.5);
                            (0..3)
                                .all(|l| {
                                    map.blocks
                                        .get(&[cx, l, cz])
                                        .is_none_or(|b| b.corners == [FULL; 4])
                                })
                                .then(|| {
                                    bare.ground_at(x, at.y, z, PERSON_HEIGHT, PERSON_STEP).zip(
                                        bare.surface_at(x, at.y, z, PERSON_HEIGHT, PERSON_STEP),
                                    )
                                })
                        })
                    })
                    .collect();
                let solids: Vec<(&crate::map::Object, f32)> = local
                    .objects
                    .iter()
                    .filter(|o| o.radius > 0.0 && (o.pos[1] - at.y).abs() < PERSON_HEIGHT)
                    // reaching into the 3x3 cells (and the outlines just past them)
                    .filter(|o| {
                        let d = (Vec2::new(o.pos[0], o.pos[2]) - origin - Vec2::splat(1.5)).abs();
                        d.max_element() < 1.6 + if o.long() { o.size[0] / 2.0 } else { 0.0 } + o.radius
                    })
                    .map(|o| (o, o.radius * o.radius))
                    .collect();
                let floor = |q: Vec2| -> Option<(f32, Surface)> {
                    let (cx, cz) = (q.x.floor() as i32 - ox, q.y.floor() as i32 - oz);
                    match flat[(cz * 5 + cx) as usize] {
                        Some(f) => {
                            f.filter(|_| !solids.iter().any(|(o, r2)| o.nearest(q).distance_squared(q) < *r2))
                        }
                        None => local
                            .ground_at(q.x, at.y, q.y, PERSON_HEIGHT, PERSON_STEP)
                            .zip(local.surface_at(q.x, at.y, q.y, PERSON_HEIGHT, PERSON_STEP)),
                    }
                };
                let free: Vec<bool> = (0..N * N)
                    .map(|k| {
                        let p =
                            origin + Vec2::new((k % N) as f32 + 0.5, (k / N) as f32 + 0.5) * 0.1;
                        let p3 = Vec3::new(p.x, at.y, p.y);
                        floor(p).is_some_and(|(y, s)| {
                            (y - p3.y).abs() < 0.1 && s == Surface::Ground
                        }) && bay_at(local, p).is_none()
                            && person_outline().iter().all(|&d| floor(p + d).is_some())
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
            local.objects = near(o, 3.0)
                .map(|j| &map.objects[j])
                .filter(|p| Vec2::new(p.pos[0] - o.pos[0], p.pos[2] - o.pos[2]).length() < 3.0)
                .cloned()
                .collect();
            local.parking = map
                .parking
                .iter()
                .filter(|b| Vec2::new(b.pos[0] - o.pos[0], b.pos[2] - o.pos[2]).length() < 3.0)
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
pub fn sprites_in(file: &str) -> BTreeSet<String> {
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
    missions_take_a_drive(); // here because this test has room in the budget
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
/// overlap, and there are more of them than parked cars. The police station and the churches too.
#[test]
fn parked_cars_stand_in_bays_off_the_road() {
    let map = &*MAP;
    let city = Vec3::new(24.5, 1.0, 24.5);
    let on_foot = on_foot_from(map, city);
    parking_is_in_order(map, &on_foot);
    safehouses_are_at_doors(map, &on_foot, "city");
    packages_can_be_found(map, &on_foot, "city");
    super::jumps::stunt_jumps_can_be_made(map, "city");
    // here, not a test of its own: loading the map again would cost more than all of this
    let mats = churches_can_be_walked_into(map, &on_foot);
    assert!(mats.len() >= 5, "churches at {mats:?}");
    let in_city = mats.iter().filter(|m| m.distance(city) < 25.0).count();
    assert_eq!(in_city, 1, "churches in the city, of {mats:?}");
}

/// Every hidden package of the level: you can walk there from the ground around it, nothing else is
/// on the spot, and it's not in a street; the rewards are there to be had.
pub fn packages_can_be_found(map: &Map, on_foot: &HashSet<IVec2>, level: &str) {
    let defs: crate::packages::PackageDefs = crate::defs::settings(crate::defs::DEFS_DIR, "packages.json", "packages").unwrap();
    let places = defs.of(level);
    assert!(defs.rewards.iter().all(|r| DEFS.weapons.contains_key(&r.gun) && r.found <= places.len()));
    assert!(defs.rewards.iter().any(|r| r.found == places.len()), "nothing for all of them");
    let outline = crate::common::person_outline();
    // a step of one cell on foot, up stairs and ramps or down a ledge
    let walk = |from: Vec3, d: IVec2| {
        (1..=10).try_fold(from, |p, _| {
            let next = p + Vec3::new(d.x as f32, 0.0, d.y as f32) * 0.1;
            crate::common::floor_for(map, next, &outline, PERSON_HEIGHT, PERSON_STEP).map(|y| next.with_y(y))
        })
    };
    for (n, &at) in places.iter().enumerate() {
        assert!(places[..n].iter().all(|p| p.distance(at) > 10.0), "two close together at {at}");
        assert!(map.objects.iter().all(|o| (o.pos[0] - at.x).abs() > 0.4 || (o.pos[2] - at.z).abs() > 0.4 || (o.pos[1] - at.y).abs() > 0.4), "something on {at}");
        assert!(!map.is_road((at - Vec3::Y * 0.5).floor().as_ivec3()), "{at} is in the street");
        let cell = |p: Vec3| p.floor().with_y((p.y * 4.0).round()).as_ivec3();
        if at.y == 1.0 && on_foot.contains(&at.xz().floor().as_ivec2()) {
            continue;
        }
        let around = (-8..=8).flat_map(|x| (-8..=8).map(move |z| at.xz().floor().as_ivec2() + IVec2::new(x, z)));
        let mut todo: Vec<Vec3> = around.filter(|c| on_foot.contains(c)).map(|c| Vec3::new(c.x as f32 + 0.5, 1.0, c.y as f32 + 0.5)).collect();
        let mut seen: HashSet<IVec3> = todo.iter().map(|&p| cell(p)).collect();
        while let Some(p) = todo.pop() {
            for d in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                // (from the ground only up onto something: the rest of the ground is in `todo`)
                let up = map.blocks.contains_key(&(p.floor().as_ivec3().with_y(1) + IVec3::new(d.x, 0, d.y)).to_array());
                if (p.y > 1.0 || up)
                    && let Some(q) = walk(p, d).filter(|q| q.xz().distance(at.xz()) < 9.0)
                    && seen.insert(cell(q))
                {
                    todo.push(q);
                }
            }
        }
        assert!(seen.contains(&cell(at)), "can't walk to {at}");
    }
}

/// Every safehouse of the level: its mat before a front door you can walk to, with room to stand
/// on it and a step outside, and a free bay of its own a few steps away.
pub fn safehouses_are_at_doors(map: &Map, on_foot: &HashSet<IVec2>, level: &str) {
    use crate::homes::HomeDefs;
    let all: std::collections::BTreeMap<String, Vec<crate::homes::Home>> = crate::defs::settings(crate::defs::DEFS_DIR, "homes.json", "homes").unwrap();
    let mut names: Vec<_> = all.values().flatten().map(|h| &h.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), all.values().flatten().count(), "names used once");
    let _: HomeDefs = crate::defs::settings(crate::defs::DEFS_DIR, "homes.json", "homes").unwrap();
    let homes = &all[level];
    assert!(homes.len() >= 3);
    for h in homes {
        let (mat, name) = (h.mat(), &h.name);
        let out = (h.outside() - mat).normalize();
        assert!(on_foot.contains(&mat.xz().floor().as_ivec2()), "{name}: can't walk there");
        let wall = map.blocks.get(&(mat - out).floor().as_ivec3().to_array()).unwrap_or_else(|| panic!("{name}: no wall"));
        assert!(wall.faces.iter().skip(1).flatten().next().is_some(), "{name}: no door");
        for k in 0..=6 {
            let p = mat + out * k as f32 * 0.1;
            let fits = crate::common::person_outline().iter().all(|d| map.ground_at(p.x + d.x, p.y, p.z + d.y, PERSON_HEIGHT, PERSON_STEP).is_some());
            assert!(fits, "{name}: something in the way at {p}");
        }
        let bay = crate::parking::bay_at(map, h.bay.into()).unwrap_or_else(|| panic!("{name}: no bay"));
        assert!(!map.cars.iter().any(|c| bay.covers(Vec2::new(c.pos[0], c.pos[2]))), "{name}: a car in its bay");
        let to_bay = Vec2::new(bay.pos[0], bay.pos[2]).distance(mat.xz());
        assert!((0.6..2.5).contains(&to_bay), "{name}: {to_bay} from its bay");
        let start = h.outside();
        assert!(!bay.covers(start.xz()) && !map.is_road((start - Vec3::Y * 0.5).floor().as_ivec3()), "{name}: you'd stand in the bay or on the road after loading");
    }
}

/// `on_foot`: what you can walk to from the middle of the map.
pub fn parking_is_in_order(map: &Map, on_foot: &HashSet<IVec2>) {
    use crate::parking::bay_at;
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
    // the police station: police cars in the two bays in front of it, and on foot from its desk
    // out of the door to the middle of the city (ground that isn't water, no wall on it)
    let (desk, out) = crate::police::station(map, Vec3::ZERO).expect("a police station");
    let road = (desk + out * 3.0).xz();
    let cops = parked
        .iter()
        .filter(|c| c.sprite.ends_with("police_car") && Vec2::new(c.pos[0], c.pos[2]).distance(road) < 2.0)
        .count();
    assert_eq!(
        cops, 2,
        "police cars in the bays in front of the station at {desk}"
    );
    assert!(
        on_foot.contains(&desk.xz().floor().as_ivec2()),
        "can't walk from the police station's desk to the middle of the city"
    );
}

/// The cells you can walk to from `at`, on ground level: ground that isn't water, no wall on it.
pub fn on_foot_from(map: &Map, at: Vec3) -> HashSet<IVec2> {
    let open = |c: IVec2| {
        map.blocks
            .get(&[c.x, 0, c.y])
            .is_some_and(|b| b.surface != Surface::Water)
            && !map.blocks.contains_key(&[c.x, 1, c.y])
    };
    let start = at.xz().floor().as_ivec2();
    let (mut seen, mut todo) = (HashSet::from([start]), vec![start]);
    while let Some(c) = todo.pop() {
        for d in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
            if open(c + d) && seen.insert(c + d) {
                todo.push(c + d);
            }
        }
    }
    seen
}

/// The churches (where their mats are), far apart; each with its mat (the
/// `church` preset: the spot for saving the game) in a room whose door leads out to a road, on
/// foot from the middle of the city, with nothing solid in the way.
pub fn churches_can_be_walked_into(map: &Map, seen: &HashSet<IVec2>) -> Vec<Vec3> {
    let sprite = &DEFS.objects["church"].sprite;
    let mats: Vec<Vec3> = map
        .objects
        .iter()
        .filter(|o| o.sprite == *sprite)
        .map(|o| o.pos.into())
        .collect();
    for (i, &mat) in mats.iter().enumerate() {
        assert!(
            mats[..i].iter().all(|m| m.distance(mat) > 25.0),
            "two churches close together at {mat}"
        );
        assert!(
            seen.contains(&mat.xz().floor().as_ivec2()),
            "can't walk to the church at {mat}"
        );
        let out = map.way_out(mat).expect("a way out");
        assert!(
            map.is_road((mat + out * 3.0 - Vec3::Y).floor().as_ivec3()),
            "no road in front of the church at {mat}"
        );
        // the last steps in: a person fits all the way from the kerb to the mat
        for k in 0..=25 {
            let p = mat + out * k as f32 * 0.1;
            assert!(
                crate::common::person_outline().iter().all(|d| map
                    .ground_at(p.x + d.x, p.y, p.z + d.y, PERSON_HEIGHT, PERSON_STEP)
                    .is_some()),
                "something in the way at {p}"
            );
        }
    }
    mats
}

/// Tile indices from `ATLAS` in tools/gen_map.py (its order is the atlas's: append only).
mod tiles {
    /// The second is New York's cobbled one (`ATLAS` in tools/newyork.py).
    pub const CROSSWALK: [u16; 2] = [10, 112];
    pub const FIELDS: [u16; 2] = [24, 25];
    pub const CONTAINERS: [u16; 3] = [31, 32, 33];
    /// The Pink Flamingo's ground floor.
    pub const MURAL: u16 = 79;
    pub const STONE: u16 = 44;
    pub const HOUSES: [u16; 6] = [36, 37, 38, 39, 48, 49];
}

/// The directions a paved road tile (from 104 on: only in New York's atlas) is drawn joining (bits of `Dir::bit`), from its canonical
/// tile turned `rot` quarters clockwise, as gen_map.py's `road_tile`; `None` for other tiles.
fn drawn_exits(t: crate::map::Tile) -> Option<u8> {
    use crate::map::Dir::*;
    let canon: &[crate::map::Dir] = match t.index {
        5 | 10 | 104..=107 | 112 => &[North, South],
        6 | 108 => &[North, East],
        7 | 109 => &[North, East, South],
        8 | 110 => &[North, East, South, West],
        9 | 111 => &[North],
        _ => return None,
    };
    Some(canon.iter().fold(0, |m, d| m | d.rotated(t.rot).bit()))
}

/// Every paved road cell on level 0: (cell, the exits its tile draws, the roads beside it).
fn road_tiles(map: &Map) -> Vec<(IVec3, u8, u8)> {
    map.blocks
        .iter()
        .filter(|(k, b)| k[1] == 0 && b.surface.drivable())
        .filter_map(|(k, b)| {
            let c = IVec3::from(*k);
            let drawn = drawn_exits(b.faces[0]?)?;
            let beside = crate::map::Dir::ALL
                .iter()
                .filter(|d| map.is_road(c + d.step()))
                .fold(0, |m, d| m | d.bit());
            Some((c, drawn, beside))
        })
        .collect()
}

/// Every road is continuous: each way a road tile is drawn going leads onto another road cell
/// (no sidewalk, grass or sand between two pieces of a road). One test with the next two and the bridges: each
/// test on its own loads the map again (tools/test-times.sh).
#[test]
fn road_tiles_fit_together() {
    missions_ring_at_phones_on_the_map();
    roads_fit_together(&MAP);
}

pub fn roads_fit_together(map: &Map) {
    let tiles = road_tiles(map);
    roads_are_continuous(&tiles);
    junctions_are_complete(&tiles);
    crossings_sit_on_straight_roads_turned_to_match(map, &tiles);
    bridges_have_railings_that_block(map, &tiles);
}

fn roads_are_continuous(tiles: &[(IVec3, u8, u8)]) {
    let broken: Vec<_> = tiles
        .iter()
        .filter(|&&(_, drawn, beside)| drawn & !beside != 0)
        .map(|r| r.0)
        .collect();
    assert!(
        broken.is_empty(),
        "{} road tiles run into something else: {:?}",
        broken.len(),
        &broken[..broken.len().min(10)]
    );
}

/// Every junction is complete: a road cell beside another is drawn joining it.
fn junctions_are_complete(tiles: &[(IVec3, u8, u8)]) {
    let open: Vec<_> = tiles
        .iter()
        .filter(|&&(_, drawn, beside)| beside & !drawn != 0)
        .map(|r| r.0)
        .collect();
    assert!(
        open.is_empty(),
        "{} road tiles not joined to the road beside them: {:?}",
        open.len(),
        &open[..open.len().min(10)]
    );
}

/// Every zebra crossing sits on a straight road (two roads beside it, opposite each other) and
/// its tile is turned to run with it; crossings are where pedestrians may cross (`Crossing`).
fn crossings_sit_on_straight_roads_turned_to_match(map: &Map, roads: &[(IVec3, u8, u8)]) {
    use crate::map::Dir;
    let ns = Dir::North.bit() | Dir::South.bit();
    let ew = Dir::East.bit() | Dir::West.bit();
    let (mut n, mut wrong) = ((0, 0), Vec::new());
    for &(c, drawn, beside) in roads {
        let b = &map.blocks[&c.to_array()];
        if !tiles::CROSSWALK.contains(&b.faces[0].unwrap().index) {
            continue;
        }
        if beside == ew {
            n.1 += 1
        } else {
            n.0 += 1
        }
        if (beside != ns && beside != ew) || drawn != beside || b.surface != Surface::Crossing {
            wrong.push(c);
        }
    }
    assert!(
        wrong.is_empty(),
        "{} crossings not on a straight road or turned wrong: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(10)]
    );
    assert!(
        n.0 >= 20 && n.1 >= 20,
        "{} north-south and {} east-west crossings",
        n.0,
        n.1
    );
}

/// Every road cell can be reached by road from the middle of the city (the city's island is
/// 0..55 in gen_map.py). In the same pass: no road runs under a building, and every dead end has
/// room to turn round: the cell past its end and the two beside that one are ground, not water,
/// with no block on level 1 and no solid object (fence or railing post, hay bale) in them.
#[test]
fn every_road_can_be_reached_from_the_city() {
    vinces_places_are_on_the_map(); // here because this test has room in the budget
    let map = &*MAP;
    the_ferry_can_leave(map);
    let seen = roads_join_up(map);
    super::street_jobs::spots_are_in_order(map, "city", &seen, &on_foot_from(map, Vec3::new(24.5, 1.0, 24.5)));
    let outside = seen
        .iter()
        .filter(|c| !(0..55).contains(&c.x) || !(0..55).contains(&c.z))
        .count();
    assert!(
        outside >= 500,
        "only {outside} road cells outside the city's island"
    );
}

/// Every road cell, all of them reached from the middle.
pub fn roads_join_up(map: &Map) -> HashSet<IVec3> {
    let start = IVec3::new(24, 0, 24);
    assert!(map.is_road(start), "no road in the middle of the city");
    let (mut seen, mut todo) = (HashSet::from([start]), vec![start]);
    while let Some(c) = todo.pop() {
        for d in crate::map::Dir::ALL {
            let n = c + d.step();
            if map.is_road(n) && seen.insert(n) {
                todo.push(n);
            }
        }
    }
    let roads: Vec<IVec3> = map
        .blocks
        .iter()
        .filter(|(k, b)| k[1] == 0 && b.surface.drivable())
        .map(|(k, _)| IVec3::from(*k))
        .collect();
    let solid: HashSet<IVec2> = map
        .objects
        .iter()
        .filter(|o| o.radius >= 0.15 || o.long())
        .map(|o| IVec2::new(o.pos[0].floor() as i32, o.pos[2].floor() as i32))
        .collect();
    let blocked = |c: IVec3| {
        map.blocks
            .get(&c.to_array())
            .is_none_or(|b| b.surface == Surface::Water)
            || map.blocks.contains_key(&(c + IVec3::Y).to_array())
            || solid.contains(&c.xz())
    };
    let (mut dead_ends, mut bad) = (0, Vec::new());
    for &c in &roads {
        let ways: Vec<_> = crate::map::Dir::ALL
            .iter()
            .filter(|d| map.is_road(c + d.step()))
            .collect();
        if map.blocks.contains_key(&(c + IVec3::Y).to_array()) {
            bad.push(c);
        } else if let [d] = ways[..] {
            dead_ends += 1;
            let (past, side) = (c - d.step(), IVec3::new(d.step().z, 0, d.step().x));
            if [past - side, past, past + side].into_iter().any(blocked) {
                bad.push(c);
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} roads under a building or dead ends with no room to turn round: {:?}",
        bad.len(),
        &bad[..bad.len().min(10)]
    );
    assert!(
        dead_ends <= 2,
        "{dead_ends} dead ends: join roads up instead"
    );
    let cut_off: Vec<_> = roads.iter().filter(|c| !seen.contains(c)).collect();
    assert!(
        cut_off.is_empty(),
        "{} road cells cut off from the city: {:?}",
        cut_off.len(),
        &cut_off[..cut_off.len().min(10)]
    );
    seen
}

/// The islands: pieces of land (not water; a road with water beside it is a bridge, not land).
/// Each big one (over 200 cells; islands joined by land count as one) has roads, a phone and pickups; together they have farms,
/// suburbs and industry (with ramps and a walkway on level 2 to stand on), and outside the
/// city a garage and a shop.
#[test]
fn each_island_has_its_parts() {
    let map = &*MAP;
    let at = |c: IVec3| map.blocks.get(&c.to_array());
    let water = |c: IVec3| at(c).is_some_and(|b| b.surface == Surface::Water);
    let land = |c: IVec3| {
        at(c).is_some_and(|b| b.surface != Surface::Water)
            && !(map.is_road(c) && crate::map::Dir::ALL.iter().any(|d| water(c + d.step())))
    };
    // island number of every land cell
    let mut island: HashMap<IVec3, usize> = HashMap::new();
    let mut sizes = Vec::new();
    for k in map.blocks.keys().filter(|k| k[1] == 0) {
        let c = IVec3::from(*k);
        if island.contains_key(&c) || !land(c) {
            continue;
        }
        let i = sizes.len();
        let (mut todo, mut n) = (vec![c], 1);
        island.insert(c, i);
        while let Some(c) = todo.pop() {
            for d in crate::map::Dir::ALL {
                let m = c + d.step();
                if !island.contains_key(&m) && land(m) {
                    island.insert(m, i);
                    todo.push(m);
                    n += 1;
                }
            }
        }
        sizes.push(n);
    }
    let city = island[&IVec3::new(24, 0, 24)];
    let big: Vec<usize> = (0..sizes.len()).filter(|&i| sizes[i] > 200).collect();
    // the isthmus and the causeway join two islands each: the city and two more
    assert!(big.len() >= 3, "{} big islands, sizes {sizes:?}", big.len());
    // what each island has
    let mut has: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    let mut note = |c: IVec3, what| {
        if let Some(&i) = island.get(&c.with_y(0)) {
            has.entry(i).or_default().insert(what);
        }
    };
    for (k, b) in &map.blocks {
        let c = IVec3::from(*k);
        let faces = || b.faces.iter().flatten().map(|t| t.index);
        if k[1] == 0 && b.surface.drivable() {
            note(c, "roads")
        }
        if k[1] == 0 && b.surface == Surface::Garage {
            note(c, "garage")
        }
        if k[1] == 0 && faces().any(|t| tiles::FIELDS.contains(&t)) {
            note(c, "fields")
        }
        if k[1] == 1 && faces().any(|t| tiles::HOUSES.contains(&t)) {
            note(c, "houses")
        }
        if k[1] >= 1 && faces().any(|t| tiles::CONTAINERS.contains(&t)) {
            note(c, "containers")
        }
        if b.corners != [FULL; 4] {
            note(c, "ramps")
        }
        if k[1] == 2
            && !map.blocks.contains_key(&[k[0], 1, k[2]])
            && map.ground_at(
                k[0] as f32 + 0.5,
                3.0,
                k[2] as f32 + 0.5,
                PERSON_HEIGHT,
                PERSON_STEP,
            ) == Some(3.0)
        {
            note(c, "walkway")
        }
    }
    for o in &map.objects {
        let c = Vec3::from(o.pos).floor().as_ivec3();
        if ["phone_booth", "phone_pole"].contains(&o.sprite.as_str()) {
            note(c, "phone")
        } else if DEFS.pickup(&o.sprite).is_some() || o.sprite == "pill" {
            note(c, "pickups")
        } else if o.sprite.starts_with("shop_") {
            note(c, "shop")
        }
    }
    for &i in &big {
        let missing: Vec<_> = ["roads", "phone", "pickups"]
            .into_iter()
            .filter(|w| !has.get(&i).is_some_and(|h| h.contains(w)))
            .collect();
        assert!(
            missing.is_empty(),
            "island {i} ({} cells): no {missing:?}",
            sizes[i]
        );
    }
    for (what, n) in [
        ("fields", 1),
        ("houses", 2),
        ("containers", 1),
        ("ramps", 1),
        ("walkway", 1),
        ("garage", 1),
        ("shop", 2),
    ] {
        let on = big
            .iter()
            .filter(|&&i| i != city && has.get(&i).is_some_and(|h| h.contains(what)))
            .count();
        assert!(
            on >= n,
            "{what} on {on} islands besides the city, want {n}: {has:?}"
        );
    }
}

/// Bridges have railings that block: along both sides of every road cell with water either side,
/// nobody gets from the road to the water (posts across every way straight out), and the lanes
/// stay clear.
fn bridges_have_railings_that_block(map: &Map, roads: &[(IVec3, u8, u8)]) {
    use crate::map::Dir;
    let water = |c: IVec3| {
        map.blocks
            .get(&c.to_array())
            .is_some_and(|b| b.surface == Surface::Water)
    };
    let mut cells = 0;
    let mut leaks = Vec::new();
    for &(c, drawn, _) in roads {
        for (along, across) in [(Dir::North, Dir::East), (Dir::East, Dir::South)] {
            if drawn != along.bit() | along.rotated(2).bit()
                || !water(c + across.step())
                || !water(c - across.step())
            {
                continue;
            }
            cells += 1;
            let mid = c.as_vec3() + Vec3::new(0.5, 1.0, 0.5);
            let (a, x) = (along.normal(), across.normal());
            for k in 0..10 {
                let u = (k as f32 + 0.5) / 10.0 - 0.5;
                // walking straight out to the water, from the bridge's edge on: blocked on the way
                for side in [-1.0, 1.0] {
                    let p = |out: f32| mid + a * u + x * side * out;
                    if (0..8).all(|i| {
                        map.ground_at(
                            p(0.5 + 0.05 * i as f32).x,
                            1.0,
                            p(0.5 + 0.05 * i as f32).z,
                            PERSON_HEIGHT,
                            PERSON_STEP,
                        )
                        .is_some()
                    }) {
                        leaks.push(p(0.5));
                    }
                }
            }
            for lane in [-0.3, 0.0, 0.3] {
                let p = mid + x * lane;
                assert!(
                    map.ground_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP)
                        .is_some(),
                    "bridge lane blocked at {p}"
                );
            }
        }
    }
    assert!(cells >= 20, "only {cells} bridge cells");
    assert!(
        leaks.is_empty(),
        "{} gaps in the railings: {:?}",
        leaks.len(),
        &leaks[..leaks.len().min(10)]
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

/// Every story mission names the phones it rings at; each name is a phone on this map, close to
/// where assets/defs/missions.json says, and not also another name's. Two chains never want the
/// same phone, so they can ring at once. Run by `road_tiles_fit_together`: a test of its own would
/// load the map once more (tools/test-times.sh).
fn missions_ring_at_phones_on_the_map() {
    callers_have_phones(&MAP, &crate::levels::Level::default());
    ramonas_places_are_on_the_map();
}

/// Those checks for the story of `level`, on its `map`.
pub fn callers_have_phones(map: &Map, level: &crate::levels::Level) {
    use crate::missions::{Phones, chains};
    let spots = Phones::spots(level);
    let phones = Phones::find(map, &spots);
    let mut taken: HashMap<usize, &String> = HashMap::new();
    for (name, &spot) in &spots {
        let i = phones.names[name];
        let off = phones.at[i].xz().distance(spot.into());
        assert!(off < 6.0, "{name:?}: the nearest phone is {off:.1} cells from {spot:?}: move it in assets/defs/{}", level.phones);
        if let Some(other) = taken.insert(i, name) {
            panic!("{name:?} and {other:?} are the same phone, at {}", phones.at[i]);
        }
    }
    let scripts = crate::script::Scripts::load(&level.missions).unwrap();
    let mut whose: HashMap<String, String> = HashMap::new();
    for chain in chains(scripts.names()) {
        for script in &chain.missions {
            let names = scripts.rings(script).0;
            assert!(!names.is_empty(), "{script} names no phone (rings_at)");
            for n in names {
                assert!(spots.contains_key(&n), "{script}: no phone {n:?} in assets/defs/{}", level.phones);
                let owner = whose.entry(n.clone()).or_insert_with(|| chain.name.clone());
                assert_eq!(*owner, chain.name, "both ring at {n:?}");
            }
        }
    }
}

/// The fixed places in Lola's missions (`vec(x, 1, z)`: the club's door, where people wait): someone
/// can stand there, beside a road and off the parking bays; and the club is the building behind its door.
fn lolas_places_are_on_the_map() -> Vec<(&'static str, Vec3)> {
    use crate::missions::MISSIONS_DIR;
    let map = &*MAP;
    let mut places = Vec::new();
    for name in ["lola_2_singer", "lola_3_packages", "lola_4_icecream"] {
        let text = std::fs::read_to_string(format!("{MISSIONS_DIR}/{name}.luau")).unwrap();
        for at in text.split("vec(").skip(1) {
            let n: Vec<f32> = at.split(')').next().unwrap().split(',').map(|v| v.trim().parse().unwrap()).collect();
            places.push((name, Vec3::new(n[0], n[1], n[2])));
        }
    }
    assert_eq!(places.len(), 8, "{places:?}");
    people_can_wait_at(&MAP, &places);
    let door = places[0].1.floor().as_ivec3() + IVec3::NEG_X;
    let front = |c: IVec3| map.blocks.get(&c.to_array()).and_then(|b| b.faces[crate::map::Dir::East.face()]).map(|t| t.index);
    assert!(front(door).is_none(), "the club's door is open");
    for side in [IVec3::Z, IVec3::NEG_Z] {
        assert_eq!(front(door + side), Some(tiles::MURAL), "the club's front");
    }
    places
}

/// Someone can stand at each of these, beside a road and off the parking bays.
pub fn people_can_wait_at(map: &Map, places: &[(&str, Vec3)]) {
    for &(name, p) in places {
        let stands = crate::common::person_outline().iter().all(|d| {
            let q = p.xz() + d;
            map.ground_at(q.x, p.y, q.y, PERSON_HEIGHT, PERSON_STEP) == Some(1.0) && crate::parking::bay_at(map, q).is_none()
        });
        let c = (p - Vec3::Y).floor().as_ivec3();
        let by_road = !map.is_road(c) && crate::map::Dir::ALL.iter().any(|d| map.is_road(c + d.step()));
        assert!(stands && by_road, "{name}: nobody can wait at {p}");
    }
}

/// The fixed places in Vince's missions: where people wait and cars stop; the way in at the bank and
/// the video store (2.3 cells east of the kerb, as the scripts walk it) is open, with room for a
/// guard; the timers suit the drive there; and the hideout is a long way from the bank.
fn vinces_places_are_on_the_map() {
    use crate::kerbs::{road_cell, road_distances};
    let map = &*MAP;
    let places = |script: &'static str| -> Vec<(&'static str, Vec3)> {
        let text = std::fs::read_to_string(format!("{}/{script}.luau", crate::missions::MISSIONS_DIR)).unwrap();
        // up to the first function: offsets come later
        let (top, _) = text.split_once("local function").unwrap();
        top.split("vec(")
            .skip(1)
            .map(|at| {
                let n: Vec<f32> = at.split(')').next().unwrap().split(',').map(|v| v.trim().parse().unwrap()).collect();
                (script, Vec3::new(n[0], n[1], n[2]))
            })
            .collect()
    };
    let (small, big) = (places("vince_1_stickup"), places("vince_2_bank"));
    assert_eq!((small.len(), big.len()), (3, 5));
    people_can_wait_at(map, &small);
    people_can_wait_at(map, &big);
    let (store, bank) = (small[1].1, big[0].1);
    for front in [store, bank] {
        for i in 0..=23 {
            for side in [-0.1, 0.1] {
                let p = front + Vec3::new(i as f32 * 0.1, 0.0, side);
                assert_eq!(map.ground_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP), Some(1.0), "no way in at {p}");
            }
        }
        let inside = front + Vec3::X * 2.3;
        assert_eq!(crate::guards::free_spot(map, inside), inside);
    }
    let front = |z: i32| map.blocks[&[26, 1, z]].faces[crate::map::Dir::West.face()].map(|t| t.index);
    assert_eq!((front(32), front(34)), (Some(tiles::STONE), Some(tiles::STONE)), "the bank's front");

    let timers: BTreeMap<String, BTreeMap<String, f32>> = crate::defs::settings(crate::defs::DEFS_DIR, "mission_timers.json", "mission_timers").unwrap();
    // the streets are two-way: one search from each end does for the ways there and on
    let road = |p: Vec3| road_cell(crate::missions::road_near(map, p, 1).unwrap());
    let (to_bank, to_store) = (road_distances(map, road(bank)), road_distances(map, road(store)));
    // from whoever got in last; the slowest car that will do
    let legs = big[2..].iter().map(|p| ("vince_2_bank", p.1, &to_bank, "old")).chain([("vince_1_stickup", small[0].1, &to_store, "car")]);
    for (script, from, to, kind) in legs {
        let cells = to[&road(from)] as f32;
        let need = cells / (0.7 * DEFS.vehicles[kind].handling.max_speed) + 3.0;
        let given = timers[script]["base"] + timers[script]["per_cell"] * cells;
        println!("{script}: {cells} cells from {from}: {need:.0} s in a {kind}, given {given:.0} s");
        assert!((1.15..1.6).contains(&(given / need)), "{script}: {given:.0} s for a drive of {need:.0} s");
    }
    let away = (to_bank[&road(big[1].1)], to_store[&road(small[2].1)]);
    println!("from the bank to the hideout: {} cells, from the store to Eddie's home: {}", away.0, away.1);
    assert!(away.0 >= 45 && away.1 >= 15, "too near: {away:?}");
}

/// From phones all over the city the garage for a stolen car is a drive
/// away; and the timers (assets/defs/mission_timers.json) suit the routes: a decent driver in the
/// slowest car meant for it makes it with some time to spare, but not by dawdling. Shows the
/// numbers with `cargo test pickups_of_every -- --nocapture`.
fn missions_take_a_drive() {
    let places = lolas_places_are_on_the_map();
    let phones = crate::missions::Phones::find(&MAP, &crate::missions::Phones::spots(&crate::levels::Level::default()));
    use crate::kerbs::{FAR_GARAGE, far_garage, route_cells};
    let map = &*MAP;
    let garages: Vec<Vec3> = map.blocks.iter().filter(|(_, b)| b.surface == Surface::Garage).map(|(k, _)| Vec3::from(IVec3::from(*k).as_vec3()) + Vec3::new(0.5, 1.0, 0.5)).collect();
    let mut rng = crate::common::Rng(7);
    // a few corners of the city: each costs two searches of the whole map's roads
    for from in ["city centre", "west side", "pond", "harbour"].map(|n| phones.at[phones.names[n]]) {
        let to = far_garage(map, from, &garages, &mut rng).unwrap();
        let cells = route_cells(map, from, &[to]);
        assert!(cells >= FAR_GARAGE, "from {from} the garage at {to} is only {cells} cells away");
    }

    let timers: BTreeMap<String, BTreeMap<String, f32>> = crate::defs::settings(crate::defs::DEFS_DIR, "mission_timers.json", "mission_timers").unwrap();
    let phone = |name: &str| phones.at[phones.names[name]];
    let stops = |script: &str| places.iter().filter(|p| p.0 == script).map(|p| p.1).collect::<Vec<_>>();
    // seconds before the first metre: a car to find
    for (script, from, kind, extra) in [("lola_2_singer", "west side", "car", 0.0), ("lola_3_packages", "hospital", "car", 15.0), ("lola_4_icecream", "gun shop", "truck", 0.0)] {
        let stops = stops(script);
        let cells = route_cells(map, phone(from), &stops);
        // corners and traffic leave 0.7 of the top speed on average; 3 s to brake, stop and pull up
        let need = cells as f32 / (0.7 * DEFS.vehicles[kind].handling.max_speed) + 3.0 * stops.len() as f32 + extra;
        let given = timers[script]["base"] + timers[script]["per_cell"] * cells as f32;
        println!("{script}: {cells} cells, {} stops: {need:.0} s in a {kind}, given {given:.0} s", stops.len());
        assert!((1.15..1.6).contains(&(given / need)), "{script}: {given:.0} s for a drive of {need:.0} s");
    }
}

/// The fixed places in Ramona's missions: a street (`SPOT`) with sidewalk for Nando and his guards
/// and no junction where his car stands, and a park (`PARK`) with room for Salazar and his guards.
fn ramonas_places_are_on_the_map() {
    let map = &*MAP;
    let place = |script: &str, name: &str| {
        let text = std::fs::read_to_string(format!("{}/{script}.luau", crate::missions::MISSIONS_DIR)).unwrap();
        let at = text.split(&format!("local {name} = vec(")).nth(1).unwrap().split(')').next().unwrap();
        let n: Vec<f32> = at.split(',').map(|v| v.trim().parse().unwrap()).collect();
        Vec3::new(n[0], n[1], n[2])
    };
    let spot = (place("ramona_2_brother", "SPOT") - Vec3::Y).floor().as_ivec3();
    for dx in -2..=2 {
        let c = spot + IVec3::X * dx;
        assert_eq!(map.exits(c).len(), 2, "{c}: no straight street for Nando's car");
        assert!([IVec3::Z, IVec3::NEG_Z].iter().all(|&d| map.blocks.get(&(c + d).to_array()).is_some_and(|b| b.surface == Surface::Ground)), "{c}: no sidewalk");
    }
    let all = crate::kerbs::kerbs(map);
    // near enough to their phones: the bookkeeper's corner in the suburb, Vince's wagon by the quay
    let phones = crate::missions::Phones::find(map, &crate::missions::Phones::spots(&crate::levels::Level::default()));
    for (name, range) in [("south suburb", 12.0..=20.0), ("marina", 3.0..=8.0)] {
        let at = phones.at[phones.names[name]].xz();
        assert!(all.iter().any(|k| range.contains(&k.at.xz().distance(at))), "no kerb {range:?} cells from the phone at {name}");
    }
    let kerbs: Vec<_> = all.into_iter().filter(|k| k.road == spot).collect();
    assert!(!kerbs.is_empty());
    for k in &kerbs {
        for dx in [-0.5, 0.0, 0.5] {
            let p = k.at + Vec3::X * dx;
            assert!(crate::parking::bay_at(map, p.xz()).is_none(), "{p} is in a parking bay");
        }
    }
    let park = place("ramona_3_salazar", "PARK");
    for (x, z) in [(0.0, 0.0), (0.0, -0.9), (0.8, 0.45), (-0.8, 0.45), (2.5, 0.0), (0.0, -2.0)] {
        let p = park + Vec3::new(x, 0.0, z);
        assert!(crate::guards::free_spot(map, p).distance(p) < 0.6, "nobody can stand near {p}");
    }
}

/// The ferry's way out of the city (New York's is in checks/ferry.rs), and its pier on foot.
fn the_ferry_can_leave(map: &Map) {
    let pier = crate::ferry::dock(map).expect("a pier");
    assert!(
        on_foot_from(map, pier.sign - Vec3::new(pier.out.x, 0.0, pier.out.y))
            .contains(&IVec2::new(24, 24)),
        "no way to the pier from the city"
    );
    super::ferry::clear(map, pier);
}
