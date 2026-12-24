//! Checks on New York's map (assets/newyork.ron, tools/newyork.py), with those of the city's
//! (map_data.rs) where they ask the same.

use super::map_data::*;
use crate::map::{Map, Surface};
use bevy::prelude::*;
use std::collections::BTreeSet;

/// One test: each on its own would load the map again (tools/test-times.sh).
#[test]
fn new_york_is_all_there() {
    let map = &Map::load("assets/newyork.ron").expect("assets/newyork.ron");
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
    let map = &Map::load("assets/newyork.ron").expect("assets/newyork.ron");
    let (_, roof, street, problems) = decoration_problems(map, &sprites_in("decorations.json"));
    assert!(problems.is_empty(), "{} problems: {:?}", problems.len(), &problems[..problems.len().min(10)]);
    assert!(roof >= 50 && street >= 100, "{roof} on roofs, {street} in the streets");
    println!("{roof} on roofs, {street} in the streets");
}
