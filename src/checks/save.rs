//! Saving in a church and loading from the title screen (src/save.rs).

use super::*;
use crate::character::PlayerLook;
use crate::common::{Health, Money, Wanted};
use crate::daynight::TimeOfDay;
use crate::menu::{Item, Menu};
use crate::missions::Missions;
use crate::save::{Save, SaveFile, SaveText};
use crate::weapons::WeaponBar;

/// Found once, with a reward for the third; a save keeps which.
fn hidden_packages(game: &mut Game) {
    use crate::packages::{Package, PackageDefs, PackageText};
    let places = [Vec3::new(2.5, 1.0, 2.5), Vec3::new(4.5, 1.0, 2.5), Vec3::new(6.5, 1.0, 2.5), Vec3::new(8.5, 1.0, 2.5)];
    game.res_mut::<PackageDefs>().places.insert("city".into(), places.to_vec());
    let play = |game: &mut Game, item: Item| {
        game.world().write_message(Item::Title);
        game.frames(2);
        game.world().write_message(item);
        game.frames(3);
        game.player = game.all::<Player>()[0];
        game.all::<Package>().len()
    };
    assert_eq!(play(game, Item::Play), 4);
    let guns = |g: &Game| g.app.world().get::<WeaponBar>(g.player).map_or(vec![], |b| b.guns.iter().map(|w| w.kind.clone()).collect::<Vec<_>>());
    let (start, before) = (game.res::<Money>().0, guns(game));
    for (n, &at) in places[..3].iter().enumerate() {
        game.place(at);
        game.frames(3); // taken once
        assert_eq!(game.all::<Package>().len(), 3 - n);
        assert_eq!(game.res::<Money>().0 - start, [250, 500, 1750][n]);
    }
    assert!(!before.contains(&"smg".to_string()) && guns(game).contains(&"smg".to_string()));
    let e = game.all::<PackageText>()[0];
    assert_eq!(game.get::<Text>(e).0, "Package 3 of 4, smg, $1,250");
    game.world().write_message(Item::SaveSlot(1));
    game.frames(2);
    assert_eq!(play(game, Item::Play), 4, "a new game has them all");
    assert_eq!(play(game, Item::LoadSlot(1)), 1, "the found ones stay found");
    std::fs::remove_file(game.res::<SaveFile>().slot(1).unwrap()).unwrap();
}

/// Bought on its mat; saving there keeps the car in its bay.
fn a_safehouse(game: &mut Game) {
    use crate::homes::{HomeDefs, HomeText};
    *game.res_mut::<HomeDefs>() = HomeDefs::one("Hut", 3000, [4.5, 4.5], [0.0, 1.0], [6.5, 4.5]);
    game.res_mut::<crate::editor::MapRes>().map.parking.push(crate::map::ParkingSpace { pos: [6.5, 1.0, 4.5], angle: 0.0, size: [0.34, 0.8] });
    game.player = game.all::<Player>()[0];
    let home = Vec3::new(4.5, 1.0, 4.3);
    let sign = |game: &mut Game| {
        let e = game.all::<HomeText>()[0];
        game.get::<Text>(e).0.clone()
    };
    let owned = |game: &Game| game.res::<Missions>().unlocked.contains("home:Hut");
    // too poor, then not; the save menu opens on the mat you just bought
    game.res_mut::<Money>().0 = 2999;
    game.place(home);
    game.frame();
    game.tap(KeyCode::Enter);
    assert!(!owned(game) && sign(game) == "Hut, $3,000: you can't afford it");
    game.res_mut::<Money>().0 = 3500;
    game.frame();
    assert_eq!(sign(game), "Hut, $3,000: Enter buys it");
    game.tap(KeyCode::Enter);
    game.frames(2);
    assert!(owned(game) && game.res::<Money>().0 == 500 && game.all::<Menu>().len() == 1);
    game.tap(KeyCode::Escape);

    // a car in the bay with work done to it, saved with the game in the second slot
    let car = game.car("car_blue", Vec3::new(6.5, 1.0, 4.4), 0.0, true);
    let up = crate::garage::CarUpgrades { engine: 2, paint: 1, ..default() };
    game.world().entity_mut(car).insert(up);
    game.frames(2);
    game.world().write_message(Item::SaveSlot(1));
    game.frames(2);
    game.world().write_message(Item::Title);
    game.frames(2);
    game.world().write_message(Item::Play);
    game.frames(3);
    assert!(!owned(game) && game.all::<crate::common::Car>().is_empty(), "a new game has neither");
    game.world().write_message(Item::Title);
    game.frames(2);
    game.world().write_message(Item::LoadSlot(1));
    game.frames(3);
    game.player = game.all::<Player>()[0];
    assert!(owned(game) && game.player_pos().distance(home + Vec3::Z * 0.6) < 0.1, "at {}", game.player_pos());
    let car = game.all::<crate::common::Car>()[0];
    let c = game.get::<crate::common::Car>(car);
    assert!(c.pos.distance(Vec3::new(6.5, 1.0, 4.5)) < 0.05 && game.has::<crate::alarms::Stolen>(car), "at {}", c.pos);
    assert!(*game.get::<crate::garage::CarUpgrades>(car) == up && c.handling.max_speed > game.get::<crate::garage::StockCar>(car).handling.max_speed);
    let file = game.res::<SaveFile>().slot(1).unwrap();
    std::fs::remove_file(file).unwrap(); // the first is the last one saved again
    // driven off: the bay is empty
    game.world().entity_mut(car).despawn();
    game.frames(2);
    assert!(game.res::<crate::homes::Stored>().0.is_empty());
}

/// One game for all of it: another costs its start-up again (AGENTS.md budget).
#[test]
fn saved_in_a_church_and_loaded_from_the_title() {
    let dir = std::env::temp_dir().join(format!("geetheeaah2-save-test-{}", std::process::id()));
    let file = dir.join("save.json");
    // a room with its door to the south
    let mut map = maps::plain();
    maps::wall(&mut map, 7..10, 7..8);
    maps::wall(&mut map, 7..8, 8..9);
    maps::wall(&mut map, 9..10, 8..9);
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.add_plugins((
            crate::levels::LevelsPlugin("city".into()),
            crate::character::CharacterPlugin,
            crate::missions::MissionsPlugin,
            crate::dialog::DialogPlugin,
            crate::taxis::TaxisPlugin,
            crate::daynight::DayNightPlugin,
            crate::menu::MenuPlugin,
            crate::save::SavePlugin,
            crate::packages::PackagesPlugin,
        ))
        .add_message::<bevy::input::keyboard::KeyboardInput>()
        .insert_resource(SaveFile(Some(file.clone())));
    });
    let mat = Vec3::new(8.5, 1.0, 8.5);
    game.object("church", mat);
    let said = |game: &mut Game| {
        let e = game.all::<SaveText>()[0];
        game.get::<Text>(e).0.clone()
    };

    // what there is to keep
    game.res_mut::<Money>().0 = 1250;
    let jake = game.res::<Missions>().chains.iter().position(|c| c.name == "jake").unwrap();
    game.res_mut::<Missions>().done[jake] = 2;
    game.res_mut::<Missions>().unlocked.insert("gunshop:shotgun".into());
    game.res_mut::<PlayerLook>().shirt = 2;
    game.res_mut::<TimeOfDay>().hours = 20.0;
    let player = game.player;
    game.get_mut::<Health>(player).hp = 40.0;
    let mut bar = WeaponBar::default();
    bar.add("pistol", 33);
    game.world().entity_mut(player).insert(bar);

    // wanted, on a job, on a mission: no; each says why, and it saves by itself after
    game.res_mut::<Wanted>().level = 1;
    game.place(mat);
    game.frames(2);
    assert!(said(&mut game).contains("police") && !file.exists());
    game.res_mut::<Wanted>().level = 0;
    game.res_mut::<Missions>().run = Some(crate::missions::Run::new("jake_3_cop", None)); // no chain: a side job
    game.frame();
    assert!(said(&mut game).contains("job") && !file.exists());
    game.res_mut::<Missions>().run = Some(crate::missions::Run::new("jake_3_cop", Some(jake)));
    game.frame();
    assert!(said(&mut game).contains("mission") && !file.exists());
    game.res_mut::<Missions>().run = None;
    game.res_mut::<crate::dialog::Dialog>().close(); // Jake's
    game.frames(2);
    // it asks where: all empty, the first is offered; the game waits
    assert!(game.res::<Time<Virtual>>().is_paused() && !file.exists());
    let menu = game.all::<Menu>()[0];
    assert_eq!(game.get::<Menu>(menu).selected, 0);
    game.tap(KeyCode::Enter);
    game.frames(2);
    assert!(!game.res::<Time<Virtual>>().is_paused() && game.all::<Menu>().is_empty());
    assert_eq!(said(&mut game), "Game saved");
    assert_eq!(Save::read(&file).unwrap().summary(), "Sam, $1,250, 2 missions");

    // once per visit
    game.res_mut::<Money>().0 = 7;
    game.frames(5);
    assert_eq!(Save::read(&file).unwrap().money, 1250);
    assert!(game.all::<Menu>().is_empty(), "asked twice");

    // the next visit: this game's own slot again; Escape doesn't save, the third slot is another file
    let visit = |game: &mut Game, key: KeyCode, downs: u32| {
        game.place(mat + Vec3::Z * 3.0);
        game.frames(2);
        game.place(mat);
        game.frames(2);
        let menu = game.all::<Menu>()[0];
        assert_eq!(game.get::<Menu>(menu).selected, 0);
        (0..downs).for_each(|_| game.tap(KeyCode::ArrowDown));
        game.tap(key);
        game.frames(2);
        assert!(game.all::<Menu>().is_empty() && !game.res::<Time<Virtual>>().is_paused());
    };
    visit(&mut game, KeyCode::Escape, 0);
    assert_eq!(Save::read(&file).unwrap().money, 1250);
    visit(&mut game, KeyCode::Enter, 2);
    let third = dir.join("save-3.json");
    assert_eq!((Save::read(&third).unwrap().money, Save::read(&file).unwrap().money), (7, 1250));
    std::fs::remove_file(third).unwrap();

    // starting over forgets the missions; the save stays
    game.world().write_message(Item::Title);
    game.frames(2);
    let menu = game.all::<Menu>()[0];
    assert_eq!(game.get::<Menu>(menu).selected, 1, "Load game is chosen when there's a save");
    game.world().write_message(Item::Play);
    game.frames(3);
    assert!(game.res::<Missions>().done[jake] == 0 && game.res::<Missions>().unlocked.is_empty() && game.res::<Money>().0 == 0);
    game.res_mut::<PlayerLook>().shirt = 0;
    a_safehouse(&mut game);
    hidden_packages(&mut game);

    // loading brings it all back, outside the church's door
    game.world().write_message(Item::Title);
    game.frames(2);
    game.tap(KeyCode::Enter);
    game.frames(2);
    let menu = game.all::<Menu>()[0];
    assert_eq!((game.all::<Menu>().len(), game.get::<Menu>(menu).selected), (1, 0), "the saves, the last one chosen");
    game.tap(KeyCode::Escape);
    game.frames(2);
    game.tap(KeyCode::Enter); // back on the title, and in again
    game.frames(2);
    game.tap(KeyCode::Enter);
    game.frames(2);
    game.player = game.all::<Player>()[0];
    assert!(game.player_pos().distance(mat + Vec3::Z * 2.0) < 0.1, "at {}", game.player_pos());
    let m = game.res::<Missions>();
    assert!(m.done[jake] == 2 && m.unlocked.contains("gunshop:shotgun"));
    assert_eq!((game.res::<Money>().0, game.res::<PlayerLook>().shirt), (1250, 2));
    assert!((game.res::<TimeOfDay>().hours - 20.0).abs() < 0.2);
    let player = game.player;
    assert_eq!(game.get::<Health>(player).hp, 40.0);
    let bar = game.get::<WeaponBar>(player);
    assert!(bar.selected == 1 && bar.guns[0].kind == "pistol" && bar.guns[0].ammo == 33);

    // a save from before there were levels: the first city, with its guns and missions
    let old = r#"{ "at": [100.5, 1.0, -50.5], "missions": { "jake": 3 }, "unlocked": ["gunshop:shotgun"], "money": 99, "health": 70.0,
        "armor": 25.0, "guns": [["pistol", 5]], "selected": 1, "look": { "name": "Kim" }, "hours": 9.0 }"#;
    std::fs::write(&file, old).unwrap();
    assert_eq!(Save::read(&file).unwrap().summary(), "Kim, $99, 3 missions");
    game.world().write_message(Item::Title);
    game.frames(2);
    game.world().write_message(Item::LoadSlot(0));
    game.frames(3);
    game.player = game.all::<Player>()[0];
    assert_eq!(game.res::<crate::levels::Level>().name, "city");
    assert_eq!((game.res::<Missions>().done[jake], game.res::<Money>().0), (3, 99));
    let bar = game.get::<WeaponBar>(game.player);
    assert!(bar.guns[0].kind == "pistol" && bar.guns[0].ammo == 5 && game.get::<crate::common::Armor>(game.player).points == 25.0);
    assert!(game.player_pos().distance(mat + Vec3::Z * 2.0) < 0.1);

    // a broken save: Load game does nothing
    std::fs::write(&file, "{ not a save").unwrap();
    game.world().write_message(Item::Title);
    game.frames(2);
    game.world().write_message(Item::LoadSlot(0));
    game.frames(2);
    assert_eq!(*game.res::<State<AppState>>().get(), AppState::Title);
    std::fs::remove_dir_all(dir).unwrap();
}
