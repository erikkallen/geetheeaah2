//! Dying, shooting, panic and burning: damage and what follows from it.

use super::*;
use crate::common::{Dead, Health, Pedestrian, Wanted, Weapon, forward};
use crate::damage::{HurtBy, Wreck};
use crate::events::{Crime, CrimeKind, Damage, ShotFired};
use crate::pedestrians::Panic;
use crate::weapons::FIRE_KEY;

/// was the `wasted` scenario: dying at wanted 3 with a pistol clears both.
#[test]
fn wasted_clears_wanted_and_weapon() {
    let mut game = Game::new(maps::plain());
    let p = game.player;
    game.res_mut::<Wanted>().level = 3;
    game.world().entity_mut(p).insert(Weapon { kind: "pistol".into(), ammo: 12 });
    game.frame();
    game.world().write_message(Damage { target: p, amount: 10_000.0, source: None });
    assert!(game.until(0.5, |g| g.wanted() == 0), "wanted still {}", game.wanted());
    game.frames(2);
    assert!(!game.has::<Weapon>(p), "the pistol is gone");
    assert_eq!(game.get::<Health>(p).hp, game.get::<Health>(p).max, "respawned healed");
}

/// was `burning`: one car of every kind, nearly dead, burns out.
#[test]
fn every_kind_of_car_burns_out() {
    let mut game = Game::new(maps::plain());
    let sprites: Vec<String> = game.res::<crate::defs::Defs>().vehicles.values().map(|v| v.sprites[0].clone()).collect();
    let cars: Vec<Entity> = sprites.iter().enumerate().map(|(i, s)| game.car(s, Vec3::new(3.0 + (i % 9) as f32 * 2.5, 1.0, 5.5 + (i / 9) as f32 * 3.0), 0.0, true)).collect();
    game.frame();
    for &c in &cars {
        game.get_mut::<Health>(c).hp = 1.0;
    }
    let all = game.until(8.0, |g| cars.iter().all(|&c| g.has::<Wreck>(c)));
    let wrecks = cars.iter().filter(|&&c| game.has::<Wreck>(c)).count();
    assert!(all, "{wrecks}/{} wrecks after 8 s", cars.len());
}

/// was `panic`: a shot scares the people around it, not those far away.
#[test]
fn a_shot_scares_people_nearby_only() {
    let mut game = Game::new(maps::ground(40, 40));
    let at = Vec3::new(20.5, 1.0, 20.5);
    game.place(Vec3::new(20.5, 1.0, 22.5));
    let near: Vec<(Entity, f32)> = (0..6)
        .map(|n| {
            let a = n as f32 * std::f32::consts::TAU / 6.0;
            let d = 1.5 + n as f32 * 0.3;
            (game.pedestrian(at + Vec3::new(a.cos(), 0.0, a.sin()) * d), d)
        })
        .collect();
    // well off the shot's line (it goes north)
    let far: Vec<Entity> = [Vec3::X * 13.0, Vec3::NEG_X * 13.0, Vec3::Z * 13.0].map(|d| game.pedestrian(at + d)).to_vec();
    game.frame();
    let p = game.player;
    game.world().write_message(ShotFired { shooter: p, from: at, heading: 0.0 });
    game.frames(3);
    for &(e, _) in &near {
        assert!(game.has::<Panic>(e), "a pedestrian near the shot doesn't panic");
    }
    for &e in &far {
        assert!(!game.has::<Panic>(e), "a pedestrian far away panics");
    }
    game.seconds(1.5);
    let ran = near.iter().filter(|&&(e, d)| game.get::<Pedestrian>(e).pos.xz().distance(at.xz()) > d + 1.0).count();
    assert!(ran >= 5, "only {ran}/6 ran more than a cell further away in 1.5 s");
}

/// Keeps `e` standing `dist` north of the player.
fn hold_in_front(g: &mut Game, e: Entity, dist: f32) {
    let p = g.player_pos();
    if let Some(mut ped) = g.world().get_mut::<Pedestrian>(e) {
        ped.pos = p + Vec3::new(0.0, 0.0, -dist);
    }
}

/// was `shooting`: an SMG kills a pedestrian (a murder) and wrecks a car.
#[test]
fn shooting_kills_a_pedestrian_and_wrecks_a_car() {
    let mut game = Game::new(maps::ground(20, 20));
    game.record::<Crime>();
    let p = game.player;
    game.place(Vec3::new(10.5, 1.0, 12.5));
    game.get_mut::<crate::common::Player>(p).heading = 0.0;
    game.world().entity_mut(p).insert(Weapon { kind: "smg".into(), ammo: 500 });
    let ped = game.pedestrian(Vec3::new(10.5, 1.0, 11.7));
    game.frame();
    assert!(forward(0.0).y < 0.0, "heading 0 faces north (-z)");
    game.press(FIRE_KEY);
    let dead = game.until(3.0, |g| {
        hold_in_front(g, ped, 0.8);
        g.has::<Dead>(ped)
    });
    assert!(dead, "the pedestrian isn't dead after 3 s of fire");
    assert!(game.seen::<Crime>().iter().any(|c| c.kind == CrimeKind::Murder), "no murder reported");
    // a car side on, a bit further out (clear of its blast)
    game.release(FIRE_KEY);
    let car = game.car("car_red", Vec3::new(10.5, 1.0, 10.9), std::f32::consts::FRAC_PI_2, true);
    game.frame();
    game.press(FIRE_KEY);
    let wrecked = game.until(30.0, |g| g.has::<Wreck>(car));
    assert!(wrecked, "the car isn't a wreck after 30 s of fire: {:?}", game.get::<Health>(car));
}

/// `Died::source` says who did it: the player for a run-over with their car and for the blast
/// of a car they shot or crashed into; someone else's car is to blame itself.
#[test]
fn a_death_names_the_killer() {
    use crate::events::Died;
    let mut game = Game::new(maps::ground(20, 20));
    game.record::<Died>();
    let p = game.player;
    let mine = game.car("car_red", Vec3::new(3.5, 1.0, 3.5), 0.0, true);
    let theirs = game.car("car_red", Vec3::new(3.5, 1.0, 8.5), 0.0, true);
    let target = game.car("car_red", Vec3::new(15.5, 1.0, 15.5), 0.0, true);
    // one crash short of burning, with the player's car about to hit it
    let rammed = game.car("car_red", Vec3::new(3.5, 1.0, 2.6), 0.0, true);
    let [run_over, by_ai, blown_up, by_rammed] = [(10.5, 3.5), (10.5, 8.5), (15.5, 14.7), (4.2, 2.6)].map(|(x, z)| game.pedestrian(Vec3::new(x, 1.0, z)));
    game.drive(Some(mine));
    game.frame();
    game.get_mut::<crate::common::Car>(mine).vel = Vec2::new(0.0, -2.5);
    assert!(game.until(1.0, |g| g.has::<HurtBy>(rammed)), "no crash");
    // (its own crash count: checks in damage.rs)
    game.get_mut::<Health>(rammed).hp = 0.0;
    game.world().write_message(Damage { target: run_over, amount: 1000.0, source: Some(mine) });
    game.world().write_message(Damage { target: by_ai, amount: 1000.0, source: Some(theirs) });
    game.world().write_message(Damage { target, amount: 10_000.0, source: Some(p) });
    assert!(game.until(1.0, |g| g.has::<Dead>(blown_up)), "the blast doesn't kill");
    let by = |e: Entity| game.seen::<Died>().iter().find(|d| d.entity == e).map(|d| d.source);
    assert_eq!(by(run_over), Some(Some(p)));
    assert_eq!(by(by_ai), Some(Some(theirs)));
    assert_eq!(by(blown_up), Some(Some(p)));
    assert_eq!(by(by_rammed), Some(Some(p)), "the blast of a car the player crashed into");
}

/// Only who a car drives into gets its tyre print; who is shot lies on the shot sprite.
#[test]
fn the_dead_lie_the_way_they_died() {
    let mut game = Game::new(maps::ground(20, 20));
    let car = game.car("car_red", Vec3::new(3.5, 1.0, 3.5), 0.0, true);
    let shooter = game.pedestrian(Vec3::new(16.5, 1.0, 16.5));
    let [run_over, shot] = [8.5, 12.5].map(|x| game.pedestrian(Vec3::new(x, 1.0, 10.5)));
    for (target, source) in [(run_over, car), (shot, shooter)] {
        game.world().write_message(crate::events::Damage { target, amount: 1000.0, source: Some(source) });
    }
    game.frames(3);
    for (e, sprite) in [(run_over, "_dead.png"), (shot, "_shot.png")] {
        let material = &game.get::<MeshMaterial3d<StandardMaterial>>(e).0;
        let image = game.res::<Assets<StandardMaterial>>().get(material).unwrap().base_color_texture.clone().unwrap();
        let path = image.path().unwrap().to_string();
        assert!(path.ends_with(sprite), "{path}, not {sprite}");
    }
}
