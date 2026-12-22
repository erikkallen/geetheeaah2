//! Day and night in play: car lights follow it, the HUD shows the time, the key
//! jumps ahead. (How it looks: the `daynight` scenario's screenshots.)

use super::*;
use crate::car_lights::LightsOn;
use crate::common::SpawnSettings;
use crate::daynight::{TIME_KEY, TimeOfDay};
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
}
