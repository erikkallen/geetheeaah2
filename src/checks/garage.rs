//! The garage: its menu, repairs, upgrades and resprays.

use super::*;
use crate::common::{Car, Health, Money, Wanted};
use crate::damage::Burning;
use crate::defs::Defs;
use crate::garage::{CarUpgrades, GarageMenu};
use crate::map::Surface;

/// 12x12 cells of ground with a garage at x 9..12, z 4..8 (open to the west).
fn garage_map() -> Map {
    let mut map = maps::ground(12, 12);
    maps::paint(&mut map, 9..12, 4..8, Surface::Garage);
    map
}

/// was `garage`: driving in opens the menu, driving out closes it; back in, a repair, an engine
/// and a respray bought with the keys.
#[test]
fn repair_upgrade_and_respray() {
    let mut game = Game::new(garage_map());
    let door = Vec3::new(9.5, 1.0, 5.5);
    let west = -std::f32::consts::FRAC_PI_2;
    let car = game.car("car_red", door, west, true);
    game.drive(Some(car));
    game.res_mut::<Money>().0 = 5000;
    game.res_mut::<Wanted>().level = 3;
    game.frames(2);
    assert_eq!(game.res::<GarageMenu>().car, Some(car), "no menu in the garage");

    game.press(KeyCode::KeyW);
    let out = game.until(3.0, |g| g.res::<GarageMenu>().car.is_none());
    game.release(KeyCode::KeyW);
    assert!(out && game.get::<Car>(car).pos.x < 9.0, "driving out doesn't close the menu: at {}", game.get::<Car>(car).pos);

    {
        let mut c = game.get_mut::<Car>(car);
        (c.pos, c.vel) = (door, Vec2::ZERO);
    }
    game.frames(2);
    assert_eq!(game.res::<GarageMenu>().car, Some(car), "no menu back in the garage");
    let stock = game.get::<Car>(car).handling;
    game.get_mut::<Health>(car).hp = 22.0;
    game.frames(2);
    assert!(game.has::<Burning>(car), "the car doesn't burn at 22 hp");

    // repair (the first line), then the engine, then down to the respray
    use KeyCode::{ArrowDown as D, Enter as E};
    game.tap(E);
    let h = *game.get::<Health>(car);
    assert!(h.hp == h.max && !game.has::<Burning>(car), "after the repair: {h:?}, burning {}", game.has::<Burning>(car));
    for k in [D, E, D, D, D, D, E] {
        game.tap(k);
    }
    let g = &game.res::<Defs>().garage;
    let cost = g["repair"].prices[0] + g["engine"].prices[0] + g["respray"].prices[0];
    let c = game.get::<Car>(car).handling;
    let up = game.get::<CarUpgrades>(car);
    assert_eq!((up.engine, up.paint), (1, 1));
    assert_eq!(game.res::<Money>().0, 5000 - cost);
    assert!(c.max_speed > stock.max_speed && c.accel > stock.accel, "the engine does nothing");
    assert!(game.wanted() < 3, "the respray didn't lower the wanted level");
    assert_eq!(game.res::<GarageMenu>().car, Some(car));
}
