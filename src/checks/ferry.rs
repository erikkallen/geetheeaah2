//! The ferry (ferry.rs) between two levels (levels.rs), a game saved in the other one (save.rs), and
//! New York's own map (assets/newyork.ron, tools/newyork.py).

use super::lola::start;
use super::*;
use crate::common::{Armor, Car, Ferried, Health, Money};
use crate::ferry::{Curtain, Dock, FARE, FERRY, FerryPlugin, SAIL, SIZE, dock};
use crate::levels::{Edited, Level, Levels, LevelsPlugin};
use crate::map::Object;
use crate::menu::Item;
use crate::missions::{Guidance, Missions};
use crate::save::{Save, SaveFile, SavePlugin};
use crate::weapons::WeaponBar;
use bevy::ecs::system::RunSystemOnce;
use std::f32::consts::FRAC_PI_2;

/// A pier in the sea, `out` to the east or the west, with a church's mat on it.
fn pier(angle: f32) -> Map {
    let mut map = maps::ground(9, 2);
    let object = |x: f32, sprite: &str| Object { pos: [x, 1.0, 1.0], angle, sprite: sprite.into(), size: [0.6, 0.6], lift: 0.02, radius: 0.0, trunk: 0.0 };
    let sign = if angle > 0.0 { 8.3 } else { 0.7 };
    map.objects = vec![object(sign, "ferry_dock"), object(4.5, "church")];
    map
}

fn guns(game: &Game) -> Vec<(String, u32)> {
    let me = game.player;
    if !game.has::<WeaponBar>(me) {
        return Vec::new();
    }
    game.get::<WeaponBar>(me).guns.iter().map(|g| (g.kind.clone(), g.ammo)).collect()
}

/// Until play has started again in the level called `name`; its player.
fn land(game: &mut Game, name: &str) {
    assert!(game.until(8.0, |g| g.res::<Level>().name == name), "never gets to {name}");
    game.frame();
    game.player = game.all::<Player>()[0];
}

/// One game for all of it (each costs its start-up): Jake's fourth mission takes you across, you
/// come back and go again, save in New York, start over, and load.
#[test]
fn across_and_back_and_loading_there() {
    let dir = std::env::temp_dir().join(format!("geetheeaah2-ferry-test-{}", std::process::id()));
    let (ny_map, file) = (dir.join("ny.ron"), dir.join("save.json"));
    std::fs::create_dir_all(&dir).unwrap();
    pier(-FRAC_PI_2).save(ny_map.to_str().unwrap()).unwrap();
    let city_map = dir.join("city.ron");
    pier(FRAC_PI_2).save(city_map.to_str().unwrap()).unwrap();
    let mut game = Game::build(pier(FRAC_PI_2), SpawnSettings::none(), |app| {
        app.add_plugins((
            LevelsPlugin("city".into()),
            crate::character::CharacterPlugin,
            crate::missions::MissionsPlugin,
            crate::dialog::DialogPlugin,
            crate::taxis::TaxisPlugin,
            crate::daynight::DayNightPlugin,
            crate::menu::MenuPlugin,
            FerryPlugin,
            SavePlugin,
        ))
        .add_message::<bevy::input::keyboard::KeyboardInput>()
        .insert_resource(SaveFile(Some(file.clone())));
        let mut levels = app.world_mut().resource_mut::<Levels>();
        levels.0[0].map = city_map.to_str().unwrap().into();
        levels.0[1].map = ny_map.to_str().unwrap().into();
    });
    let at_sign = Vec3::new(7.9, 1.0, 1.0);
    let car = game.car("car_red", at_sign, FRAC_PI_2, true);
    game.drive(Some(car));
    game.res_mut::<Money>().0 = FARE + 5;
    let me = game.player;
    let mut bar = WeaponBar::default();
    bar.add("pistol", 33);
    game.world().entity_mut(me).insert((bar, Armor { points: 40.0, max: 100.0 }));
    game.frames(2);
    game.tap(KeyCode::Enter);
    assert!(!game.has::<Ferried>(me), "not running before Jake's mission");

    // no way out in the middle of another mission; Jake's own is one that waits for the other side
    let jake = game.res::<Missions>().chains.iter().position(|c| c.name == "jake").unwrap();
    game.res_mut::<Missions>().unlocked.insert(FERRY.into());
    game.res_mut::<Missions>().run = Some(crate::missions::Run::new("jake_2_cars", Some(jake)));
    game.press(KeyCode::Enter);
    game.frame();
    assert!(!game.has::<Ferried>(me), "leaving would lose the mission");
    game.release(KeyCode::Enter);
    game.res_mut::<Missions>().run = None;
    game.res_mut::<Missions>().unlocked.clear();
    game.res_mut::<Missions>().done[jake] = 3;
    start(&mut game, "jake_4_ferry");
    game.res_mut::<Missions>().run.as_mut().unwrap().chain = Some(jake); // a story mission, not a side job

    game.tap(KeyCode::Enter);
    assert!(game.has::<Ferried>(me) && game.res::<crate::common::Driving>().0.is_none(), "aboard, out of the car");
    assert_eq!(game.res::<Money>().0, 5);
    game.seconds(3.0);
    assert!(game.player_pos().x > 10.0 && game.get::<Car>(car).pos.distance(at_sign) < 0.1, "at sea, the car on the pier");
    assert!(!game.has::<crate::common::Sinking>(me));
    let dark = |game: &mut Game| {
        let e = game.all::<Curtain>()[0];
        *game.get::<Visibility>(e) != Visibility::Hidden
    };

    land(&mut game, "newyork");
    assert!(dark(&mut game) && game.has::<Ferried>(game.player));
    let ashore = dock(&game.res::<crate::editor::MapRes>().map).unwrap().ashore().0;
    assert!(game.player_pos().distance(ashore) < 0.1 && ashore.x > 2.0, "put down at {}", game.player_pos());
    assert!(game.all::<Car>().is_empty(), "the car stayed behind");
    assert_eq!((game.res::<Money>().0, guns(&game)), (1005, vec![]));
    assert!(!game.has::<Armor>(game.player));
    let m = game.res::<Missions>();
    assert!(m.unlocked.contains(FERRY) && m.run.is_none() && !m.chains.iter().any(|c| c.name == "jake"), "Jake stays at home");
    // its tiles never load here: light after the longest wait, and then MISSION PASSED
    assert!(game.until(8.0, |g| !g.has::<Ferried>(g.player)));
    assert_eq!(game.res::<Guidance>().banner, Some((true, "$ 1,000".into())));
    assert!(game.until(1.0, |g| !dark(g)));

    // back, for nothing; what was in the city is there again, what's in New York stays there
    let me = game.player;
    let mut bar = WeaponBar::default();
    bar.add("shotgun", 7);
    game.world().entity_mut(me).insert(bar);
    game.res_mut::<Money>().0 = 0;
    game.res_mut::<crate::editor::MapRes>().generation += 1; // an unsaved edit
    let sign = Vec3::new(1.0, 1.0, 1.0);
    game.place(sign);
    game.world().entity_mut(me).insert(crate::common::Sinking(0.0));
    game.tap(KeyCode::Enter);
    assert!(!game.has::<Ferried>(me), "a swimmer beside the pier can't board");
    game.world().entity_mut(me).remove::<crate::common::Sinking>();
    game.tap(KeyCode::Enter);
    land(&mut game, "city");
    assert_eq!(guns(&game), [("pistol".to_string(), 33)]);
    assert_eq!(game.get::<Armor>(game.player).points, 40.0);
    assert_eq!(game.res::<Missions>().done[jake], 4);
    assert!(game.res::<Edited>().0.contains_key("newyork"), "unsaved edits aren't lost on the way");

    // and there again
    game.until(8.0, |g| !g.has::<Ferried>(g.player));
    game.res_mut::<Money>().0 = 200;
    game.place(at_sign);
    game.tap(KeyCode::Enter);
    land(&mut game, "newyork");
    assert_eq!((guns(&game), game.res::<Money>().0), (vec![("shotgun".to_string(), 7)], 150));
    let (map, ed) = (game.res::<crate::editor::MapRes>(), game.res::<crate::editor::Editor>());
    assert!(ed.saved != map.generation && game.res::<Edited>().0.is_empty(), "the edits are back, still unsaved");

    // saved there: starting over is in the city, loading in New York
    let player = game.player;
    game.get_mut::<Health>(player).hp = 40.0;
    game.place(Vec3::new(4.5, 1.0, 1.0));
    game.frames(2);
    let save = Save::read(&file).unwrap();
    assert_eq!((save.level.as_str(), save.summary().as_str()), ("newyork", "Sam, $150, 4 missions"));
    game.world().write_message(Item::Title);
    game.frames(2);
    game.world().write_message(Item::Play);
    land(&mut game, "city");
    assert_eq!((game.res::<Missions>().done[jake], game.res::<Money>().0, guns(&game)), (0, 0, vec![]));
    game.world().write_message(Item::Title);
    game.frames(2);
    game.world().write_message(Item::Load);
    land(&mut game, "newyork");
    assert_eq!((guns(&game), game.res::<Money>().0), (vec![("shotgun".to_string(), 7)], 150));
    assert_eq!(game.get::<Health>(game.player).hp, 40.0);
    assert!(!game.has::<Ferried>(game.player) && !dark(&mut game));
    let back = game.world().run_system_once(|now: crate::save::Now| now.save(Vec3::ZERO)).unwrap().cross("city");
    assert_eq!(back.here.missions["jake"], 4, "the city's missions are kept");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The ferry's way in and out only over water; the shops, the station and the church all reached
/// on foot from the pier, and every road joined.
#[test]
fn new_york_is_a_whole_city() {
    let ny = Map::load("assets/newyork.ron").expect("assets/newyork.ron");
    let pier = dock(&ny).expect("a pier");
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

    let roads: Vec<IVec3> = ny.blocks.keys().map(|&k| IVec3::from(k)).filter(|&k| ny.is_road(k)).collect();
    let (mut seen, mut todo) = (std::collections::HashSet::from([roads[0]]), vec![roads[0]]);
    while let Some(c) = todo.pop() {
        todo.extend(ny.exits(c).into_iter().map(|d| c + d.step()).filter(|&n| ny.is_road(n) && seen.insert(n)));
    }
    assert_eq!(seen.len(), roads.len(), "roads that aren't joined");

    clear(&ny, pier);
}

/// The ferry's hull (its corners and sides) on the way straight out of its berth, only over water.
pub fn clear(map: &Map, pier: Dock) {
    for i in 0..=14 {
        let at = pier.berth() + pier.out * SAIL * i as f32 / 14.0;
        for (u, v) in [(-0.5, 0.3), (-0.5, -0.3), (-0.3, 0.5), (-0.3, -0.5), (0.3, 0.5), (0.3, -0.5), (0.5, 0.3), (0.5, -0.3)] {
            let p = at + pier.out * u * SIZE[1] + pier.out.perp() * v * SIZE[0];
            let wet = map.blocks.get(&[p.x.floor() as i32, 0, p.y.floor() as i32]).is_none_or(|b| b.surface == Surface::Water);
            assert!(wet, "the ferry runs aground at {p}");
        }
    }
}
