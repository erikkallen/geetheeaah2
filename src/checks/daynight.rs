//! Day and night in play: car lights follow it, the HUD shows the time, the key
//! jumps ahead. (How it looks: the `daynight` scenario's screenshots.)

use super::*;
use crate::car_lights::LightsOn;
use crate::common::SpawnSettings;
use crate::AppState;
use crate::daynight::{EditorClock, TIME_KEY, TimeOfDay, light_at};
use crate::hud::HudClock;

#[test]
fn lights_follow_the_clock_and_the_hud_shows_it() {
    let mut game = Game::build(maps::plain(), SpawnSettings::none(), |app| {
        app.add_plugins((crate::hud::HudPlugin, crate::daynight::DayNightPlugin));
    });
    game.frame();
    let clock = game.all::<HudClock>()[0];
    assert!(!game.res::<LightsOn>().0, "late morning: lights off");
    assert_eq!(game.get::<Text>(clock).0, "11:00");

    game.res_mut::<TimeOfDay>().hours = 21.5;
    game.frame();
    assert!(game.res::<LightsOn>().0, "night: lights on");
    assert_eq!(game.get::<Text>(clock).0, "21:30");

    game.res_mut::<TimeOfDay>().hours = 6.9;
    game.tap(TIME_KEY);
    assert_eq!(game.get::<Text>(clock).0, "07:54");
    assert!(!game.res::<LightsOn>().0, "morning: lights off");
    game.press(KeyCode::ShiftLeft);
    game.tap(TIME_KEY);
    game.release(KeyCode::ShiftLeft);
    assert_eq!(game.get::<Text>(clock).0, "06:54", "Shift: an hour back");
    // (the editor in the same test: a second game costs its start-up again; AGENTS.md budget)
    the_editor_sets_the_time_and_it_carries_into_play(&mut game);
}

fn the_editor_sets_the_time_and_it_carries_into_play(game: &mut Game) {
    let sun = game.world().spawn((DirectionalLight::default(), Transform::default())).id();
    game.res_mut::<NextState<AppState>>().set(AppState::Editor);
    game.frame();
    let h = game.res::<TimeOfDay>().hours;
    game.frames(30);
    assert_eq!(game.res::<TimeOfDay>().hours, h, "the editor's clock starts stopped");

    game.res_mut::<TimeOfDay>().hours = 22.0; // the panel's slider
    game.frame();
    assert!(game.res::<LightsOn>().0, "night in the editor: lights on");
    assert_eq!(game.get::<DirectionalLight>(sun).illuminance, light_at(22.0).sun);

    game.res_mut::<EditorClock>().running = true;
    game.seconds(1.0);
    let h = game.res::<TimeOfDay>().hours;
    assert!((h - 22.0 - 24.0 / 720.0).abs() < 0.002, "a running clock: 2 game minutes a second, {h}");

    game.res_mut::<NextState<AppState>>().set(AppState::Play);
    game.frame();
    let played = game.res::<TimeOfDay>().hours;
    assert!((played - h).abs() < 0.001, "F5 keeps the time: {h} -> {played}");
}
