//! The ferry (ferry.rs) and New York's own map (assets/newyork.ron, tools/newyork.py).

use super::lola::{ended, objective, read, start};
use super::*;
use crate::common::{Car, Ferried, Money};
use crate::ferry::{Dock, FARE, FERRY, Ferry, FerryPlugin, SIZE, course, docks};
use crate::map::Object;
use crate::missions::Missions;
use crate::newyork;
use std::f32::consts::FRAC_PI_2;

/// Where jake_4_ferry's men wait (cells).
const MEN: [[i32; 2]; 3] = [[98, -57], [116, -69], [125, -39]];

fn sign(x: f32, z: f32, angle: f32) -> Object {
    Object { pos: [x, 1.0, z], angle, sprite: "ferry_dock".into(), size: [0.6, 0.6], lift: 0.02, radius: 0.0, trunk: 0.0 }
}

/// Two piers in the sea, where the real ones are.
fn piers() -> Map {
    let mut map = Map::default();
    for (x, z) in (36..46).flat_map(|x| [(x, 14), (x, 15)]).chain((85..95).flat_map(|x| [(x, -46), (x, -45)])) {
        map.blocks.insert([x, 0, z], maps::block(Surface::Ground));
    }
    map.objects = vec![sign(45.3, 15.0, FRAC_PI_2), sign(85.7, -45.0, -FRAC_PI_2)];
    map
}

/// Jake's fourth mission, all of it: the ferry runs, across with a car, the three men; then the way
/// back on foot.
#[test]
fn across_for_jake_and_back() {
    let mut map = piers();
    for [x, z] in MEN {
        maps::paint(&mut map, x - 1..x + 2, z - 1..z + 2, Surface::Ground);
    }
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.init_resource::<crate::character::PlayerLook>().add_plugins((crate::missions::MissionsPlugin, crate::dialog::DialogPlugin, FerryPlugin));
    });
    let car = game.car("car_red", Vec3::new(44.9, 1.0, 15.0), FRAC_PI_2, true);
    game.drive(Some(car));
    game.res_mut::<Money>().0 = FARE + 5;
    game.frames(2);
    game.tap(KeyCode::Enter);
    assert!(!game.has::<Ferried>(car), "not running before Jake's mission");

    start(&mut game, "jake_4_ferry");
    assert!(game.res::<Missions>().unlocked.contains(FERRY));
    game.tap(KeyCode::Enter);
    assert!(game.has::<Ferried>(car) && game.has::<Ferried>(game.player));
    assert_eq!(game.res::<Money>().0, 5);
    // at sea: over water, not sinking, and no getting out
    game.seconds(8.0);
    let at = game.get::<Car>(car).pos;
    assert!((50.0..84.0).contains(&at.x), "half way: {at}");
    game.tap(KeyCode::KeyE);
    assert!(game.res::<crate::common::Driving>().0 == Some(car));
    assert!(game.until(12.0, |g| !g.has::<Ferried>(car)), "never lands");
    let at = game.get::<Car>(car).pos;
    assert!(newyork::there(at.x, at.z) && at.distance(Vec3::new(87.1, 1.0, -45.0)) < 0.1, "put down at {at}");
    assert!(!game.has::<crate::common::Sinking>(car));
    assert_eq!(game.res::<Ferry>().at, 1);

    game.drive(None);
    for (i, [x, z]) in MEN.into_iter().enumerate() {
        game.place(Vec3::new(x as f32 + 0.5, 1.0, z as f32 + 0.8));
        if i == 0 {
            read(&mut game); // Jake, once you're in New York
        }
        let next = format!("{} of 3", i + 1);
        assert!(game.until(3.0, |g| i == 2 || objective(g).contains(&next)), "{}", objective(&game));
    }
    read(&mut game);
    assert_eq!(ended(&mut game, 1.0).map(|b| b.0), Some(true));

    // back, with an empty wallet
    game.res_mut::<Money>().0 = 0;
    game.place(Vec3::new(86.0, 1.0, -45.2));
    let me = game.player;
    game.world().entity_mut(me).insert(crate::common::Sinking(0.0));
    game.frames(2);
    game.tap(KeyCode::Enter);
    assert!(!game.has::<Ferried>(me), "a swimmer beside the pier can't board");
    game.world().entity_mut(me).remove::<crate::common::Sinking>();
    game.frames(2);
    game.tap(KeyCode::Enter);
    assert!(game.has::<Ferried>(me) && !game.has::<Ferried>(car), "the way back is free");
}

#[test]
fn jobs_stay_on_your_side_of_the_water() {
    let mut map = Map::default();
    for at in [[20, 0, 20], [100, 0, -50]] {
        map.blocks.insert(at, maps::block(Surface::Garage));
    }
    let from = |x: f32, z: f32| crate::missions::garages_on_this_side(&map, Vec3::new(x, 1.0, z));
    assert_eq!(from(30.0, 30.0), [Vec3::new(20.5, 1.0, 20.5)]);
    assert_eq!(from(110.0, -60.0), [Vec3::new(100.5, 1.0, -49.5)]);
}

/// The hull at every point of the way, only over water; the shops, the station and the church all reached
/// on foot from the pier, and every road joined.
#[test]
fn new_york_and_the_way_there() {
    let ny = Map::load(newyork::FILE).expect("assets/newyork.ron");
    assert!(ny.blocks.keys().all(|k| newyork::there(k[0] as f32, k[2] as f32)), "blocks outside New York's corner end up in the city's file");
    let [pier] = docks(&ny)[..] else { panic!("one pier") };

    let water = |m: &Map, p: Vec2| m.blocks.get(&[p.x.floor() as i32, 0, p.y.floor() as i32]).is_none_or(|b| b.surface == Surface::Water);
    let open: std::collections::HashSet<_> = super::map_data::on_foot_from(&ny, pier.sign - Vec3::new(pier.out.x, 0.0, pier.out.y));
    for s in ["shop_hospital", "shop_guns", "shop_police", "church"] {
        let o = ny.objects.iter().find(|o| o.sprite == s).unwrap_or_else(|| panic!("no {s}"));
        assert!(open.contains(&IVec2::new(o.pos[0].floor() as i32, o.pos[2].floor() as i32)), "{s} can't be reached");
    }
    // where a game saved in the church goes on (save.rs)
    let mat = Vec3::from(ny.objects.iter().find(|o| o.sprite == "church").unwrap().pos);
    let door = mat + ny.way_out(mat).expect("a way out of the church") * 2.0;
    assert!(open.contains(&door.xz().floor().as_ivec2()), "loading puts you at {door}, off the streets");
    assert!(ny.blocks.values().any(|b| b.surface == Surface::Garage), "no garage");
    assert!(crate::police::station(&ny, pier.sign).is_some());
    for at in MEN {
        assert!(open.contains(&IVec2::from(at)), "jake_4_ferry's man at {at:?}");
    }

    let roads: Vec<IVec3> = ny.blocks.keys().map(|&k| IVec3::from(k)).filter(|&k| ny.is_road(k)).collect();
    let (mut seen, mut todo) = (std::collections::HashSet::from([roads[0]]), vec![roads[0]]);
    while let Some(c) = todo.pop() {
        todo.extend(ny.exits(c).into_iter().map(|d| c + d.step()).filter(|&n| ny.is_road(n) && seen.insert(n)));
    }
    assert_eq!(seen.len(), roads.len(), "roads that aren't joined");

    // the way there: the New York end; the city's is checked with its map (map_data.rs)
    let city = Dock { sign: Vec3::new(45.3, 1.0, 15.0), out: Vec2::X };
    clear(&course(city, pier), |p| !newyork::there(p.x, p.y) || water(&ny, p));
}

/// The ferry's hull along `course` (its corners and sides) only where `wet`.
pub fn clear(course: &[Vec2], wet: impl Fn(Vec2) -> bool) {
    for w in course.windows(2) {
        let way = (w[1] - w[0]).normalize();
        for (u, v) in [(-0.5, 0.3), (-0.5, -0.3), (-0.3, 0.5), (-0.3, -0.5), (0.3, 0.5), (0.3, -0.5), (0.5, 0.3), (0.5, -0.3)] {
            let p = w[0] + way * u * SIZE[1] + way.perp() * v * SIZE[0];
            assert!(wet(p), "the ferry runs aground at {p}");
        }
    }
}
