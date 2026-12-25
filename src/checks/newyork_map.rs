//! Checks on New York's map (assets/newyork.ron, tools/newyork.py), with those of the city's
//! (map_data.rs) where they ask the same.

use super::map_data::*;
use crate::common::{PERSON_HEIGHT, PERSON_STEP};
use crate::map::{Map, Surface};
use bevy::prelude::*;
use std::collections::BTreeSet;
use std::sync::LazyLock;

pub(super) static NEW_YORK: LazyLock<Map> = LazyLock::new(|| Map::load("assets/newyork.ron").expect("assets/newyork.ron"));

/// Walks from place to place in small steps, up and down what a person can; how high it ends.
pub(super) fn walk(map: &Map, way: &[Vec2]) -> f32 {
    let mut y = 1.0;
    for w in way.windows(2) {
        let n = (w[0].distance(w[1]) / 0.1).ceil();
        for p in (0..=n as i32).map(|i| w[0].lerp(w[1], i as f32 / n)) {
            y = map.ground_at(p.x, y, p.y, PERSON_HEIGHT, PERSON_STEP).unwrap_or_else(|| panic!("no way on at {p}, y {y}"));
        }
    }
    y
}

/// The safehouses, packages, jumps, races and rampages. Not in the test below: that one is at its budget.
#[test]
fn new_york_has_things_to_do() {
    let map = &*NEW_YORK;
    let on_foot = on_foot_from(map, Vec3::new(24.5, 1.0, 24.5));
    safehouses_are_at_doors(map, &on_foot, "newyork");
    packages_can_be_found(map, &on_foot, "newyork");
    super::jumps::stunt_jumps_can_be_made(map, "newyork");
    super::street_jobs::spots_are_in_order(map, "newyork", &roads_join_up(map), &on_foot);
}

/// One test: each on its own would load the map again (tools/test-times.sh).
#[test]
fn new_york_is_all_there() {
    let map = &*NEW_YORK;
    roads_fit_together(map);
    let roads = roads_join_up(map);
    assert!(roads.iter().filter(|c| c.x > 65).count() > 300, "Brooklyn's roads");
    let on_foot = on_foot_from(map, Vec3::new(24.5, 1.0, 24.5));
    parking_is_in_order(map, &on_foot);
    assert!(churches_can_be_walked_into(map, &on_foot).len() >= 4);

    // as big as the city, and you start near the middle of it
    let (x, z) = (map.blocks.keys().map(|k| k[0]), map.blocks.keys().map(|k| k[2]));
    assert!(x.clone().max().unwrap() - x.min().unwrap() >= 150 && z.clone().max().unwrap() - z.min().unwrap() >= 130);
    let n = map.blocks.len() as f32;
    let middle = map.blocks.keys().map(|k| Vec2::new(k[0] as f32 + 0.5, k[2] as f32 + 0.5) / n).sum::<Vec2>();
    assert!(middle.distance(Vec2::splat(24.0)) < 8.0, "the middle is {middle}");

    // what the game looks for, reached on foot from there
    let reached = |sprites: &[&str]| map.objects.iter().filter(|o| sprites.contains(&o.sprite.as_str()) && on_foot.contains(&IVec2::new(o.pos[0].floor() as i32, o.pos[2].floor() as i32))).count();
    for (what, want) in [("ferry_dock", 1), ("shop_hospital", 3), ("shop_police", 1), ("shop_guns", 3), ("shop_clothes", 2)] {
        assert_eq!(reached(&[what]), want, "{what}");
        assert_eq!(map.objects.iter().filter(|o| o.sprite == what).count(), want, "{what} out of reach");
    }
    assert!(reached(&["phone_booth", "phone_pole"]) >= 10, "phones");
    let garages: BTreeSet<(i32, i32)> = map.blocks.iter().filter(|(_, b)| b.surface == Surface::Garage).map(|(k, _)| (k[0], k[2] / 4)).collect();
    assert!(garages.len() >= 5, "garages at {garages:?}");

    super::newyork_missions::places_are_there(map, &on_foot);
    super::ferry::clear(map, crate::ferry::dock(map).expect("a pier"));

    // up to where the big guns are: the parking deck, the el and the roof beside it, the containers, the freighter
    let climbs: [(&[[f32; 2]], f32); 4] = [
        (&[[-20.9, 34.5], [-14.5, 34.5]], 3.0),
        (&[[36.5, 9.5], [36.5, 5.5], [35.5, 5.5], [38.4, 5.8]], 3.0),
        (&[[-43.9, 41.5], [-35.8, 41.5]], 4.0),
        (&[[-48.5, 36.0], [-51.5, 36.0], [-51.5, 28.5], [-53.2, 28.5]], 2.0),
    ];
    for (way, top) in climbs {
        let y = walk(map, &way.iter().map(|&p| p.into()).collect::<Vec<_>>());
        assert!((y - top).abs() < 0.01, "{way:?} ends at {y}");
    }

    // pickups of every kind, nothing in their way
    let sprites: BTreeSet<String> = DEFS.pickups.values().map(|p| p.sprite.clone()).collect();
    let (counts, _, _, problems) = decoration_problems(map, &sprites);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(counts.len(), sprites.len(), "every kind of pickup: {counts:?}");
}

/// The 1,000 things in the streets and on the roofs cost too much to look at every time: run it after
/// tools/newyork.py with `cargo test every_decoration_in_new_york -- --ignored`.
#[test]
#[ignore]
fn every_decoration_in_new_york_stands_where_it_should() {
    let map = &*NEW_YORK;
    let (_, roof, street, problems) = decoration_problems(map, &sprites_in("decorations.json"));
    assert!(problems.is_empty(), "{} problems: {:?}", problems.len(), &problems[..problems.len().min(10)]);
    assert!(roof >= 50 && street >= 100, "{roof} on roofs, {street} in the streets");
    println!("{roof} on roofs, {street} in the streets");
}
