//! Stunt jumps: the flight, what it pays, and every ramp of both maps.

use super::*;
use crate::common::{Car, Money, tests::car_at};
use crate::jumps::{Airborne, Flight, JumpDefs, JumpsPlugin, Ramp};
use crate::missions::Missions;
use crate::toast::Toast;

const EAST: f32 = std::f32::consts::FRAC_PI_2;

fn defs() -> JumpDefs {
    crate::defs::settings(crate::defs::DEFS_DIR, "jumps.json", "jumps").unwrap()
}

/// Every ramp of the level: a clear run-up, and an ordinary car at its top speed flies far enough to
/// be paid and comes down on dry land; the fastest one doesn't end in the water or a wall either.
pub fn stunt_jumps_can_be_made(map: &Map, level: &str) {
    let defs = defs();
    assert!(defs.of(level).len() >= 5);
    let mut car = car_at(0.0, 0.0, 0.0); // one for all: it reads the defs
    for (n, r) in defs.of(level).iter().enumerate() {
        let way = r.way();
        car.heading = way.x.atan2(-way.y);
        // up to its edge from four and a half cells before
        let mut y = 1.0;
        for k in -22..10 {
            let p = r.foot() + way * k as f32 * 0.2;
            y = map.ground_at(p.x, y, p.y, car.handling.height, car.handling.step).unwrap();
            for side in [-0.1, 0.0, 0.1] {
                let p = p + way.perp() * side;
                for o in [car.half, car.half * Vec2::new(1.0, -1.0), -car.half, car.half * Vec2::new(-1.0, 1.0)] {
                    let q = p + way * o.x + way.perp() * o.y;
                    // (it only passes lamp posts)
                    assert!(map.ground_at(q.x, y, q.y, car.handling.height, car.handling.step).is_some(), "{level} {r:?}: something in the way at {q}");
                }
            }
        }
        assert!(y > 1.8, "{level} {r:?}: no ramp, {y}");
        for speed in [2.01, 3.16] {
            let mut air = Airborne::new(r, n, speed);
            car.pos = Vec3::new(air.from.x, 2.0, air.from.y);
            car.vel = way * speed;
            let end = (0..600).map(|_| air.step(map, &mut car, defs.gravity, DT)).find(|f| *f != Flight::Flying);
            let far = car.pos.xz().distance(air.from);
            assert_eq!(end, Some(Flight::Landed), "{level} {r:?} at {speed}: {far} on, {}", car.pos);
            assert!(!map.water_at(car.pos.x, car.pos.y, car.pos.z, car.handling.height, car.handling.step), "{level} {r:?} at {speed}: in the water");
            assert!(far >= defs.min_cells + 0.2, "{level} {r:?} at {speed}: only {far}");
        }
    }
}

#[test]
fn over_a_ramp_and_paid() {
    let mut map = maps::strip(40);
    for (x, corners) in [(12, [0, 4, 4, 0]), (13, [4, 8, 8, 4])] {
        map.blocks.insert([x, 1, 2], crate::map::Block { corners, ..maps::block(crate::map::Surface::Ground) });
    }
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.init_resource::<crate::levels::Level>().init_resource::<crate::character::PlayerLook>().add_plugins((crate::missions::MissionsPlugin, crate::dialog::DialogPlugin, JumpsPlugin));
    });
    game.res_mut::<JumpDefs>().ramps.insert("city".into(), vec![Ramp::new(12, 2, 'e')]);
    let car = game.car("car_red", Vec3::new(5.5, 1.0, 2.5), EAST, true);
    game.drive(Some(car));
    // from here at this speed: how high it got, and whether it flew
    let jump = |game: &mut Game, speed: f32| {
        let mut c = game.get_mut::<Car>(car);
        (c.pos, c.heading, c.vel) = (Vec3::new(11.0, 1.0, 2.5), EAST, Vec2::X * speed);
        let (mut top, mut flew) = (1.0f32, false);
        let landed = game.until(8.0, |g| {
            top = top.max(g.get::<Car>(car).pos.y);
            flew |= g.has::<Airborne>(car);
            g.get::<Car>(car).pos.x > 14.5 && !g.has::<Airborne>(car) && g.get::<Car>(car).pos.y == 1.0
        });
        assert!(landed, "at {speed}: {:?}, up to {top}, {flew}", game.get::<Car>(car).pos);
        (top, flew)
    };
    let start = game.res::<Money>().0;
    game.press(KeyCode::ArrowUp);
    let (top, flew) = jump(&mut game, 2.0);
    assert!(flew && (2.1..2.6).contains(&top), "up to {top}");
    let far = game.get::<Car>(car).pos.x - 14.0;
    assert!(game.res::<Money>().0 == start + 500 && far > 3.0, "{far}");
    assert!(game.res::<Missions>().unlocked.contains("jump:city:0"));
    let e = game.all::<Toast>()[0];
    assert!(game.get::<Text>(e).0.starts_with("Stunt jump: ") && game.get::<Text>(e).0.ends_with(" m, $500"));
    // again: less
    jump(&mut game, 2.0);
    assert_eq!(game.res::<Money>().0, start + 550);
    // slow: a hop off the edge, for nothing
    game.release(KeyCode::ArrowUp);
    game.world().get_mut::<Car>(car).unwrap().handling.drag = 0.0;
    jump(&mut game, 0.9);
    assert!(game.res::<Money>().0 == start + 550);
}
