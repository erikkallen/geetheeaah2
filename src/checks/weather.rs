//! Weather on the rest of the game: none by default, slippery roads in the rain, and its sounds.

use super::*;
use crate::audio::{Requests, Sfx, SoundPlugin};
use crate::common::Car;
use crate::levels::Level;
use crate::weather::{Effects, Forced, Kind, Weather, WeatherDefs, WeatherPlugin};

fn hears(game: &Game, sfx: Sfx) -> bool {
    game.res::<Requests>().loops.iter().any(|l| l.sfx == sfx)
}

/// How far a car at top speed rolls on when it brakes, and how fast it slides 0.2 s after it was knocked sideways.
fn slip(game: &mut Game) -> (f32, f32) {
    let car = game.car("car_red", Vec3::new(4.5, 1.0, 2.5), std::f32::consts::FRAC_PI_2, true);
    game.drive(Some(car));
    let top = game.get::<Car>(car).handling.max_speed;
    game.get_mut::<Car>(car).vel = Vec2::X * top;
    game.press(KeyCode::ArrowDown);
    assert!(game.until(2.0, |g| g.get::<Car>(car).vel.x <= 0.05));
    game.release(KeyCode::ArrowDown);
    let far = game.get::<Car>(car).pos.x - 4.5;
    game.get_mut::<Car>(car).vel = Vec2::new(0.0, 1.0);
    game.frames(12);
    let slide = game.get::<Car>(car).vel.y;
    game.world().entity_mut(car).despawn();
    game.drive(None);
    (far, slide)
}

#[test]
fn rain_makes_roads_slippery_and_the_first_city_has_none() {
    let mut game = Game::build(maps::strip(20), SpawnSettings::none(), |app| {
        app.add_plugins((SoundPlugin, WeatherPlugin));
    });
    game.place(Vec3::new(2.5, 1.0, 0.5));
    let dry = slip(&mut game);
    assert_eq!((game.res::<Weather>(), game.res::<Effects>()), (&Weather::default(), &Effects::default()), "the city: no weather");
    assert!(hears(&game, Sfx::Street) && !hears(&game, Sfx::Rain));

    game.res_mut::<Forced>().0 = Some(Kind::Rain);
    game.frames(2);
    let defs = game.res::<WeatherDefs>().clone();
    assert_eq!(game.res::<Effects>().grip, defs.rain.grip);
    assert_eq!(game.res::<Effects>().sight, defs.rain.sight);
    assert!(hears(&game, Sfx::Rain));
    let wet = slip(&mut game);
    assert!(wet.0 > dry.0 * 1.05 && wet.1 > dry.1 * 1.1, "dry {dry:?}, wet {wet:?}");

    // a level with weather, the radio at the wheel; and the weather gone again
    game.res_mut::<Forced>().0 = None;
    game.res_mut::<Level>().weather = vec!["rain".into(), "snow".into()];
    let car = game.car("car_red", Vec3::new(4.5, 1.0, 2.5), 0.0, true);
    game.drive(Some(car));
    game.frames(2);
    assert!(hears(&game, Sfx::Street) && hears(&game, Sfx::Radio));
    game.res_mut::<Level>().weather.clear();
    game.frames(2);
    assert_eq!((game.res::<Weather>(), game.res::<Effects>()), (&Weather::default(), &Effects::default()));
    assert!(hears(&game, Sfx::Radio) && !hears(&game, Sfx::Rain), "the radio stays on");
}
