//! Tutorial hints: shown once per first time, kept on disk (a temp file here), off by default.

use super::{Game, maps};
use crate::common::SpawnSettings;
use crate::hints::{CLOSE_KEY, HintSettings, Hints};
use bevy::prelude::*;
use std::path::PathBuf;

/// A fresh seen-file path of this test (never the user's data folder).
fn temp_file(name: &str) -> PathBuf {
    let f = std::env::temp_dir().join(format!("geetheeaah2-hints-{}-{name}.json", std::process::id()));
    let _ = std::fs::remove_file(&f);
    f
}

fn game_with_hints(file: &PathBuf) -> Game {
    let settings = HintSettings { enabled: true, file: Some(file.clone()) };
    Game::build(maps::ground(4, 4), SpawnSettings::none(), |app| {
        app.insert_resource(settings);
    })
}

fn showing(game: &Game) -> Option<&str> {
    game.res::<Hints>().showing.as_ref().map(|(id, _)| id.as_str())
}

fn on_screen(game: &mut Game, s: &str) -> bool {
    game.world().query::<&Text>().iter(game.app.world()).any(|t| t.0.contains(s))
}

#[test]
fn hints_are_off_by_default() {
    let mut game = Game::new(maps::ground(4, 4));
    let car = game.car("car_red", Vec3::new(2.0, 1.0, 2.0), 0.0, true);
    game.drive(Some(car));
    game.frames(2);
    let h = game.res::<Hints>();
    assert!(h.showing.is_none() && h.queue.is_empty() && h.seen.is_empty());
    assert!(game.res::<HintSettings>().file.is_none(), "tests never touch the data folder");
}

#[test]
fn a_first_time_shows_its_hint_once() {
    let file = temp_file("once");
    let mut game = game_with_hints(&file);
    game.frame();
    assert_eq!(showing(&game), Some("start"), "play starts with the walking hint");
    assert!(on_screen(&mut game, "Walk with WASD"), "placeholders filled");
    let car = game.car("car_red", Vec3::new(2.0, 1.0, 2.0), 0.0, true);
    game.drive(Some(car));
    game.frame();
    assert_eq!(showing(&game), Some("start"), "one at a time: the car hint waits");
    game.tap(CLOSE_KEY);
    assert_eq!(showing(&game), Some("map"));
    game.tap(CLOSE_KEY);
    assert_eq!(showing(&game), Some("car"));
    assert!(on_screen(&mut game, "[H] close"));
    game.tap(CLOSE_KEY);
    assert_eq!(showing(&game), None);
    // a second time: nothing
    game.drive(None);
    game.frame();
    game.drive(Some(car));
    game.frames(2);
    assert!(showing(&game).is_none() && game.res::<Hints>().queue.is_empty());
    let saved: Vec<String> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved, ["car", "map", "start"]);
    let _ = std::fs::remove_file(&file);
}

#[test]
fn the_seen_list_on_disk_suppresses_hints() {
    let file = temp_file("suppress");
    std::fs::write(&file, r#"["start", "map", "car"]"#).unwrap();
    let mut game = game_with_hints(&file);
    let car = game.car("car_red", Vec3::new(2.0, 1.0, 2.0), 0.0, true);
    game.drive(Some(car));
    game.frames(2);
    assert!(showing(&game).is_none() && game.res::<Hints>().queue.is_empty());
    let _ = std::fs::remove_file(&file);
}
