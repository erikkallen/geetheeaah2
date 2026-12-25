//! The map screen: Tab opens it, pausing play, and what has the keys keeps them.

use super::*;
use crate::common::{Car, Driving};
use crate::dialog::{Dialog, DialogPlugin};
use crate::map_screen::{MAP_KEY, MapScreen, MapScreenPlugin};
use crate::menu::{Menu, MenuPlugin};

/// Whether the map is open; time stands still just then (or in a menu or dialog).
fn open(game: &mut Game) -> bool {
    let open = !game.all::<MapScreen>().is_empty();
    let other = !game.all::<Menu>().is_empty() || game.res::<Dialog>().is_open();
    assert_eq!(game.res::<Time<Virtual>>().is_paused(), open || other);
    open
}

/// One game for all of it: another costs its start-up again (AGENTS.md budget).
#[test]
fn the_map_pauses_play_and_gives_way() {
    let mut map = maps::strip(20);
    let sign = Vec3::new(3.5, 1.0, 0.5);
    map.objects.push(crate::map::Object { pos: sign.into(), angle: 0.0, sprite: "shop_guns".into(), size: [0.4; 2], lift: 0.0, radius: 0.0, trunk: 0.0 });
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.init_resource::<crate::levels::Level>()
            .init_resource::<crate::character::PlayerLook>()
            .add_message::<bevy::input::keyboard::KeyboardInput>()
            .add_plugins((crate::missions::MissionsPlugin, DialogPlugin, crate::shops::ShopsPlugin, crate::homes::HomesPlugin, MenuPlugin, MapScreenPlugin));
    });
    let state = |game: &Game| *game.res::<State<AppState>>().get();

    // it pauses: the car stands still and doesn't get the keys
    let car = game.car("car_red", Vec3::new(5.5, 1.0, 2.5), std::f32::consts::FRAC_PI_2, true);
    game.drive(Some(car));
    game.press(KeyCode::ArrowUp);
    game.seconds(0.3);
    game.press(MAP_KEY);
    game.frame();
    assert!(open(&mut game));
    let at = game.get::<Car>(car).pos;
    assert!(at.x > 5.5);
    game.press(KeyCode::KeyE);
    game.press(MAP_KEY); // its key repeat
    game.frames(5);
    assert!(open(&mut game), "Tab held on closes it");
    assert_eq!((game.get::<Car>(car).pos, game.res::<Driving>().0), (at, Some(car)));
    let texts: Vec<String> = game.world().query::<&Text>().iter(game.app.world()).map(|t| t.0.clone()).collect();
    assert!(["Gun shop", "You", "The city"].iter().all(|t| texts.iter().any(|x| x == t)), "{texts:?}");
    game.release(MAP_KEY);
    game.release(KeyCode::KeyE);

    // Tab again: on with it
    game.tap(MAP_KEY);
    assert!(!open(&mut game));
    game.press(KeyCode::ArrowUp);
    game.frames(5);
    assert!(game.get::<Car>(car).pos.x > at.x, "the car stays put after the map");
    game.release(KeyCode::ArrowUp);

    // Escape closes it too, without opening the pause menu; Tab does nothing in that menu
    game.tap(MAP_KEY);
    game.press(KeyCode::Escape);
    game.frames(3);
    game.release(KeyCode::Escape);
    assert!(!open(&mut game) && game.all::<Menu>().is_empty());
    game.tap(KeyCode::Escape);
    game.tap(MAP_KEY);
    assert!(!open(&mut game) && !game.all::<Menu>().is_empty());
    game.tap(KeyCode::Escape);

    // not over a dialog; one that opened just as the map did waits for it
    let line = || [("Jake".to_string(), "Hey".to_string())];
    game.res_mut::<Dialog>().open(line());
    game.tap(MAP_KEY);
    assert!(!open(&mut game));
    game.tap(KeyCode::Enter);
    assert!(!game.res::<Dialog>().is_open());
    game.tap(MAP_KEY);
    game.res_mut::<Dialog>().open(line());
    game.tap(KeyCode::Enter);
    assert!(open(&mut game) && game.res::<Dialog>().is_open(), "Enter isn't the dialog's now");
    game.tap(MAP_KEY);
    assert!(!open(&mut game) && game.res::<Dialog>().is_open());
    game.tap(KeyCode::Enter);
    assert!(!open(&mut game), "and time runs again");

    // not in a shop, whose Escape it would take; with its menu closed it does
    game.drive(None);
    game.place(sign);
    game.frames(2);
    game.tap(MAP_KEY);
    assert!(!open(&mut game) && game.res::<crate::shops::ShopMenu>().sign.is_some());
    game.tap(KeyCode::Escape);
    game.tap(MAP_KEY);
    assert!(open(&mut game));

    // F5 from the map: to the editor, where Tab is the editor's; back in play all is as ever
    game.tap(KeyCode::F5);
    assert!(state(&game) == AppState::Editor && !open(&mut game));
    game.tap(MAP_KEY);
    assert!(!open(&mut game));
    game.tap(KeyCode::F5);
    game.player = game.all::<Player>()[0];
    assert!(state(&game) == AppState::Play && !open(&mut game));

    // so does changing level with it open
    game.tap(MAP_KEY);
    assert!(open(&mut game));
    game.res_mut::<NextState<AppState>>().set(AppState::Play);
    game.frame();
    assert!(!open(&mut game));
}
