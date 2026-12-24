//! The title screen, the pause menu and F5 (how they look: the `menu` scenario).

use super::*;
use crate::audio::{Requests, Sfx, SoundPlugin};
use crate::character::{Action, CharacterScreen};
use crate::common::{Car, Driving};
use crate::dialog::{Dialog, DialogPlugin};
use crate::menu::{Item, Menu, MenuPlugin};
use bevy::input::keyboard::KeyboardInput;

fn state(game: &Game) -> AppState {
    *game.res::<State<AppState>>().get()
}

fn paused(game: &Game) -> bool {
    game.res::<Time<Virtual>>().is_paused()
}

/// `tap`, and whether it clicked.
fn clicks(game: &mut Game, key: KeyCode) -> bool {
    game.press(key);
    game.frame();
    let click = game.res::<Requests>().once.contains(&(Sfx::Click, None));
    game.release(key);
    game.frame();
    click
}

/// Whether an engine, a banner's jingle and a click wait now.
fn held(game: &Game) -> [bool; 3] {
    [Sfx::Engine, Sfx::Passed, Sfx::Click].map(|s| game.res::<Requests>().holds(s))
}

/// One game for all of it: another costs its start-up again (AGENTS.md budget).
#[test]
fn title_play_pause_and_editor() {
    let mut game = Game::build(maps::plain(), SpawnSettings::none(), |app| {
        // (the callers: the dialog colours its speaker, without the missions here)
        app.insert_resource(crate::missions::Callers::load(&crate::levels::Level::default())).add_message::<KeyboardInput>().add_plugins((crate::character::CharacterPlugin, DialogPlugin, MenuPlugin, SoundPlugin));
    });
    assert!(game.all::<Menu>().is_empty() && game.all::<CharacterScreen>().is_empty(), "play starts at once");

    // Escape pauses: time stands still and the car doesn't get the keys
    let car = game.car("car_red", Vec3::new(8.5, 1.0, 16.5), std::f32::consts::FRAC_PI_2, true);
    game.drive(Some(car));
    game.press(KeyCode::ArrowUp);
    game.seconds(0.5);
    game.tap(KeyCode::Escape);
    assert!(state(&game) == AppState::Play && !game.all::<Menu>().is_empty() && paused(&game));
    let at = game.get::<Car>(car).pos;
    game.press(KeyCode::KeyE);
    game.frames(10);
    assert_eq!(game.get::<Car>(car).pos, at, "the car drives on");
    assert_eq!(game.res::<Driving>().0, Some(car), "E got you out of the car");
    assert_eq!(held(&game), [true, true, false], "sound in the pause menu");

    // Escape again: on with it; the key held on doesn't pause again
    game.press(KeyCode::Escape);
    game.frames(3);
    game.press(KeyCode::Escape); // its key repeat
    game.frames(3);
    game.release(KeyCode::Escape);
    assert!(game.all::<Menu>().is_empty() && !paused(&game), "still paused");
    assert_eq!(held(&game), [false; 3], "sound goes on");
    game.release(KeyCode::ArrowUp);
    game.press(KeyCode::ArrowUp);
    game.frames(10);
    assert!(game.get::<Car>(car).pos.x > at.x, "the car stays put after the pause");
    game.release(KeyCode::ArrowUp);

    // a dialog that opened as you paused still waits when you go on; Escape doesn't pause in one
    game.tap(KeyCode::Escape);
    game.res_mut::<Dialog>().open([("Jake".to_string(), "Hey".to_string())]);
    game.frame();
    game.tap(KeyCode::Enter); // Continue, not the dialog's next line
    assert!(game.all::<Menu>().is_empty() && game.res::<Dialog>().is_open() && paused(&game));
    game.tap(KeyCode::Escape);
    assert!(game.all::<Menu>().is_empty());
    assert_eq!(held(&game), [true, false, false], "sound in a dialog");
    assert!(clicks(&mut game, KeyCode::Enter), "the dialog's own click");
    assert!(!game.res::<Dialog>().is_open() && !paused(&game));

    // pause, down to the title screen: the game is gone, time runs
    assert!(!clicks(&mut game, KeyCode::Escape), "opening isn't a move");
    assert!(clicks(&mut game, KeyCode::ArrowDown) && clicks(&mut game, KeyCode::Enter), "the pause menu clicks");
    assert_eq!(state(&game), AppState::Title);
    assert!(game.all::<Player>().is_empty() && !paused(&game));
    assert_eq!(game.all::<Menu>().len(), 1);
    game.tap(KeyCode::Escape);
    assert_eq!(state(&game), AppState::Title, "Escape does nothing on the title");

    // choose the player and back
    assert!(!clicks(&mut game, KeyCode::KeyX));
    assert!(clicks(&mut game, KeyCode::ArrowDown));
    game.tap(KeyCode::ArrowDown);
    assert!(clicks(&mut game, KeyCode::Enter), "the title clicks");
    assert!(!game.all::<CharacterScreen>().is_empty());
    game.tap(KeyCode::Enter);
    game.tap(KeyCode::F5);
    assert!(!game.all::<CharacterScreen>().is_empty() && state(&game) == AppState::Title, "keys go to the character screen");
    game.world().write_message(Action::Play);
    game.frame();
    assert!(game.res::<Requests>().once.contains(&(Sfx::Click, None)), "the character screen clicks");
    assert!(game.all::<CharacterScreen>().is_empty() && state(&game) == AppState::Title && !paused(&game));

    // up to Play
    game.tap(KeyCode::KeyW);
    game.tap(KeyCode::KeyW);
    game.tap(KeyCode::Enter);
    assert_eq!(state(&game), AppState::Play);
    assert!(game.all::<Menu>().is_empty() && game.all::<Player>().len() == 1);

    // F5: to the editor (from the pause menu too), and back; from the title to the editor
    game.tap(KeyCode::Escape);
    game.tap(KeyCode::F5);
    assert!(state(&game) == AppState::Editor && game.all::<Menu>().is_empty() && !paused(&game));
    game.tap(KeyCode::F5);
    assert_eq!(state(&game), AppState::Play);
    game.tap(KeyCode::F5);
    assert_eq!(state(&game), AppState::Editor);
    game.world().write_message(Item::Title); // what a click sends
    game.frames(2);
    assert_eq!(state(&game), AppState::Title);
    game.tap(KeyCode::F5);
    assert_eq!(state(&game), AppState::Editor);

    // unsaved map edits: Quit warns first
    game.world().write_message(Item::Title);
    game.frames(2);
    game.res_mut::<crate::editor::MapRes>().generation += 1;
    game.world().write_message(Item::Quit);
    game.frame();
    assert_eq!(game.app.should_exit(), None, "no warning");
    game.world().write_message(Item::Quit);
    game.frame();
    assert_eq!(game.app.should_exit(), Some(AppExit::Success));
}
