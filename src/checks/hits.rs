//! Ramona's chain (assets/missions/ramona_*.luau) played through by script on a road strip, each
//! also lost once, and the armed guards in it (guards.rs).

use super::lola::{ended, marked, money, objective, read, start};
use super::*;
use crate::common::{Car, Dead, Health, Pedestrian};
use crate::damage::Wreck;
use crate::events::{Damage, ShotFired};
use crate::guards::{Aboard, Guard, GunDrop};
use crate::missions::{Guidance, Missions};
use crate::pedestrians::Panic;
use crate::weapons::{FIRE_KEY, WeaponBar};

fn game() -> Game {
    super::taxis::mission_game(maps::strip(60))
}

fn at(game: &Game, e: Entity) -> Vec3 {
    game.get::<Pedestrian>(e).pos
}

/// Starts `script`: the target (marked), and the guards.
fn hit(game: &mut Game, script: &str) -> (Entity, Vec<Entity>) {
    start(game, script);
    game.frames(1);
    let man = marked(game)[0];
    let guards = game.all::<Guard>().into_iter().filter(|&e| e != man && game.has::<Pedestrian>(e) && !game.has::<Dead>(e)).collect();
    // unseen so far: whatever gun they gave out is put away
    let p = game.player;
    game.get_mut::<WeaponBar>(p).select(0);
    game.get_mut::<Health>(p).hp = 100.0;
    game.frames(1);
    (man, guards)
}

fn alarmed(game: &Game, e: Entity) -> bool {
    game.get::<Guard>(e).alarmed()
}

/// The player shoots `e` dead.
fn kill(game: &mut Game, e: Entity) {
    let p = game.player;
    game.world().write_message(Damage { target: e, amount: 1000.0, source: Some(p) });
    game.frames(2);
}

/// Away from where the target died: paid, and Ramona's last word.
fn leave(game: &mut Game, x: f32) -> Option<(bool, String)> {
    assert_eq!(objective(game), "Get away from there");
    game.place(Vec3::new(x, 1.0, 0.5));
    read(game);
    ended(game, 0.2)
}

#[test]
fn a_bookkeeper_and_his_guards() {
    let mut game = game();
    game.record::<ShotFired>();
    let p = game.player;
    let (man, guards) = hit(&mut game, "ramona_1_bookkeeper");
    assert_eq!((guards.len(), objective(&game)), (2, "Kill Salazar's bookkeeper".into()));
    assert_eq!(game.get::<WeaponBar>(p).guns[0].kind, "pistol", "she gave you one");
    let post = at(&game, man);
    assert!(game.res::<Guidance>().target.is_some_and(|t| t.distance(post) < 0.01), "the arrow at him");

    // near them without a gun out: nothing; with one: they shoot, and he runs
    let side = if post.x > 30.0 { -1.0 } else { 1.0 };
    let near = post + Vec3::X * side * 3.2;
    game.place(near);
    game.frames(20);
    assert!(!alarmed(&game, man) && !guards.iter().any(|&g| alarmed(&game, g)), "nobody minds you");
    game.get_mut::<WeaponBar>(p).select(1);
    game.frames(3);
    assert!(alarmed(&game, man) && guards.iter().all(|&g| alarmed(&game, g)), "the alarm reaches everyone");
    assert!(game.until(4.0, |g| g.get::<Health>(p).hp < 100.0), "they never hit you");
    let shots = game.seen::<ShotFired>();
    assert!(shots.iter().all(|s| guards.contains(&s.shooter)), "only the guards shoot");
    assert!(game.has::<Panic>(man) && (at(&game, man).x - post.x) * side < -0.5, "he runs from you");
    // too close: they back off, and don't come nearer than that
    let g = guards[0];
    let close = at(&game, g) + Vec3::X * side * 0.5;
    game.place(close);
    game.seconds(1.0);
    assert!(at(&game, g).distance(close) > 0.8, "keeps some distance: {}", at(&game, g).distance(close));

    // away from him: he's gone
    game.place(Vec3::new(if side < 0.0 { 1.5 } else { 58.5 }, 1.0, 0.5));
    assert_eq!(ended(&mut game, 0.2), Some((false, "The bookkeeper got away".into())));
    // nobody left of a mission that's over
    game.frames(2);
    assert!(game.all::<Guard>().is_empty(), "gone once out of view");

    // again: a dead guard's gun, then the target
    game.place(Vec3::new(30.5, 1.0, 2.5));
    let (man, guards) = hit(&mut game, "ramona_1_bookkeeper");
    let body = at(&game, guards[0]);
    game.place(body + Vec3::Z);
    kill(&mut game, guards[0]);
    assert_eq!(game.all::<GunDrop>().len(), 1);
    let ammo = game.get::<WeaponBar>(p).guns[0].ammo;
    game.place(body + Vec3::X * 0.2);
    game.frames(2);
    assert_eq!((game.get::<WeaponBar>(p).guns[0].ammo - ammo, game.all::<GunDrop>().len()), (12, 0), "taken");
    let before = money(&game);
    kill(&mut game, man);
    assert!(marked(&mut game).is_empty(), "the mark goes with him");
    let x = game.player_pos().x;
    assert_eq!(leave(&mut game, x + if x > 30.0 { -11.0 } else { 11.0 }), Some((true, "$ 1,500".into())));
    assert!(money(&game) - before >= 1500);
}

#[test]
fn a_getaway_by_car() {
    let mut game = game();
    let (man, guards) = hit(&mut game, "ramona_2_brother");
    assert_eq!(guards.len(), 3);
    let car = game.all::<Car>()[0];
    // a shot, heard but not seen: he's driven off, the arrow and the ring go with him
    let there = at(&game, man);
    let scare = |game: &mut Game, from: Vec3| {
        let p = game.player;
        game.place(from);
        game.world().write_message(ShotFired { shooter: p, from, heading: 0.0 });
    };
    let near = |x: f32| Vec3::new(x + if x > 30.0 { -5.0 } else { 5.0 }, 1.0, 0.5);
    scare(&mut game, near(there.x));
    assert!(game.until(4.0, |g| g.has::<Aboard>(man)), "he doesn't get in");
    assert!(!game.has::<Pedestrian>(man) && marked(&mut game) == [man]);
    let start_at = game.get::<Car>(car).pos;
    assert!(game.until(4.0, |g| g.get::<Car>(car).pos.distance(start_at) > 1.5), "the car doesn't leave");
    assert!(game.res::<Guidance>().target.is_some_and(|t| t.distance(game.get::<Car>(car).pos) < 0.1), "the arrow at the car");
    assert!(guards.iter().all(|&g| alarmed(&game, g)), "they heard it too");
    // on fire: out he gets, and runs
    game.world().entity_mut(car).insert(crate::damage::Burning);
    game.frames(2);
    assert!(game.has::<Pedestrian>(man) && !game.has::<Aboard>(man), "out of the burning car");
    game.frames(5);
    assert!(game.has::<Panic>(man));
    let far = Vec3::new(if at(&game, man).x > 30.0 { 1.5 } else { 58.5 }, 1.0, 0.5);
    game.place(far);
    assert_eq!(ended(&mut game, 0.2), Some((false, "Nando got away".into())));

    // again: blown up in the car
    for c in game.all::<Car>() {
        game.world().entity_mut(c).despawn();
    }
    game.place(Vec3::new(30.5, 1.0, 2.5));
    let (man, _) = hit(&mut game, "ramona_2_brother");
    let from = near(at(&game, man).x);
    game.place(from);
    game.world().write_message(crate::events::Exploded { at: from, radius: 1.0 }); // a blast does it too
    assert!(game.until(4.0, |g| g.has::<Aboard>(man)));
    let car = game.get::<Aboard>(man).0;
    game.world().entity_mut(car).insert(Wreck);
    game.frames(3);
    assert!(game.has::<Dead>(man));
    let x = game.player_pos().x;
    assert_eq!(leave(&mut game, x + if x > 30.0 { -11.0 } else { 11.0 }), Some((true, "$ 2,500".into())));
}

#[test]
fn salazar_stands_his_ground() {
    let mut game = game();
    let p = game.player;
    let (man, guards) = hit(&mut game, "ramona_3_salazar");
    assert_eq!(guards.len(), 5);
    let post = at(&game, man);
    let spot = post + Vec3::X * if post.x > 30.0 { -3.0 } else { 3.0 };
    game.place(spot);
    // aim at him and fire: he takes more than one bullet, and shoots back
    game.get_mut::<WeaponBar>(p).select(1);
    game.press(FIRE_KEY);
    let mut shot_at = false;
    let dead = game.until(6.0, |g| {
        let to = (at(g, man) - g.player_pos()).xz();
        g.get_mut::<crate::common::Player>(p).heading = to.x.atan2(-to.y);
        shot_at |= g.get::<Health>(p).hp < 100.0;
        g.get_mut::<Health>(p).hp = 100.0;
        g.has::<Dead>(man)
    });
    game.release(FIRE_KEY);
    assert!(dead && shot_at, "dead: {dead}, shot at: {shot_at}");
    assert!(!game.has::<Panic>(man), "he doesn't run");
    let x = post.x;
    assert_eq!(leave(&mut game, x + if x > 30.0 { -13.0 } else { 13.0 }), Some((true, "Hector can rest".into())));
    let m = game.res::<Missions>();
    assert_eq!(m.done[m.chains.iter().position(|c| c.name == "ramona").unwrap()], 1);
}
