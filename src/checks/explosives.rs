//! The missile launcher, grenades and petrol bombs (explosives.rs).

use super::*;
use crate::common::{Dead, Health, Weapon};
use crate::damage::{Burning, Wreck};
use crate::events::{Crime, CrimeKind, Died};
use crate::explosives::{Fire, Projectile};
use crate::pedestrians::Panic;
use crate::weapons::FIRE_KEY;

/// Stands the player at `at` facing north with one `kind`, and fires it.
fn fire(g: &mut Game, kind: &str, at: Vec3) {
    let p = g.player;
    g.place(at);
    g.get_mut::<Player>(p).heading = 0.0;
    g.world().entity_mut(p).insert(Weapon { kind: kind.into(), ammo: 1 });
    g.seconds(0.7); // the last shot's cooldown
    g.press(FIRE_KEY);
    // thrown: held for about 2.5 cells
    g.seconds(if kind == "launcher" { 0.02 } else { 0.47 });
    g.release(FIRE_KEY);
    g.frames(2);
    assert!(!g.all::<Projectile>().is_empty(), "no {kind} fired");
}

/// A rocket wrecks the car it hits; a grenade waits for its fuse, then kills and hurts its
/// thrower; a petrol bomb burns who is in it and the car over it, and scares who is near. All of
/// it is the player's doing.
#[test]
fn rockets_grenades_and_petrol_bombs() {
    let mut map = maps::ground(16, 9);
    maps::wall(&mut map, 6..9, 2..3);
    let mut g = Game::new(map);
    g.record::<Died>();
    g.record::<Crime>();
    let p = g.player;
    let at = |x: f32, z: f32| Vec3::new(x, 1.0, z);
    let hp = |g: &Game| g.get::<Health>(p).hp;
    let full = hp(&g);

    let car = g.car("car_red", at(2.5, 3.5), std::f32::consts::FRAC_PI_2, true);
    fire(&mut g, "launcher", at(2.5, 7.5));
    assert!(g.until(0.6, |g| g.has::<Wreck>(car)), "the rocket didn't wreck the car");
    assert_eq!(hp(&g), full, "well out of the blast");

    // off the wall at z = 3 and back
    let ped = g.pedestrian(at(7.5, 3.6));
    fire(&mut g, "grenade", at(7.5, 5.0));
    let thrown = g.all::<Projectile>()[0];
    g.place(at(7.5, 4.5));
    g.seconds(1.5);
    assert!(g.has::<Projectile>(thrown) && !g.has::<Dead>(ped), "went off before its fuse");
    let z = g.get::<Projectile>(thrown).pos.z;
    assert!(z > 3.0 && z < 4.6, "the wall didn't stop it: z = {z}");
    g.get_mut::<crate::common::Pedestrian>(ped).pos = at(7.5, z);
    g.place(at(7.5, z + 0.8));
    assert!(g.until(0.7, |g| g.has::<Dead>(ped)), "the grenade didn't kill");
    assert!(hp(&g) < full, "the thrower stood in the blast");

    let car = g.car("car_red", at(13.0, 3.9), 0.0, true);
    let (inside, near) = (g.pedestrian(at(12.5, 4.0)), g.pedestrian(at(11.4, 4.0)));
    fire(&mut g, "molotov", at(12.5, 6.5));
    assert!(g.until(1.0, |g| !g.all::<Fire>().is_empty()), "no fire where it landed");
    g.get_mut::<crate::common::Pedestrian>(inside).pos = at(12.5, 4.0);
    g.frames(20);
    assert!(g.has::<Dead>(inside) && g.has::<Burning>(car) && g.has::<Panic>(near) && !g.has::<Dead>(near));
    let before = hp(&g);
    g.place(at(12.5, 4.4));
    g.frames(10);
    assert!(hp(&g) < before, "the fire doesn't hurt the player");

    let killers: Vec<_> = g.seen::<Died>().iter().map(|d| d.source).collect();
    assert_eq!(killers, [Some(p); 2]);
    let count = |k| g.seen::<Crime>().iter().filter(|c| c.kind == k && c.by == p).count();
    assert_eq!((count(CrimeKind::Shooting), count(CrimeKind::Murder)), (3, 2));
}

/// A tap of either key throws a bottle just ahead, holding it further, up to a limit; the ring is
/// there only meanwhile. Let go on the ground (knocked over), nothing is thrown.
#[test]
fn holding_longer_throws_further() {
    let mut g = Game::new(maps::ground(8, 12));
    let p = g.player;
    let mut throw = |key, secs: f32| {
        g.place(Vec3::new(4.5, 1.0, 10.5));
        g.get_mut::<Player>(p).heading = 0.0;
        g.world().entity_mut(p).insert(Weapon { kind: "molotov".into(), ammo: 1 });
        g.seconds(1.0);
        g.press(key);
        g.seconds(secs);
        assert!(g.all::<Projectile>().is_empty() && g.res::<crate::weapons::Windup>().0.is_some(), "thrown before letting go");
        g.release(key);
        assert!(g.until(1.5, |g| !g.all::<Fire>().is_empty()), "no fire");
        assert!(g.res::<crate::weapons::Windup>().0.is_none());
        let fire = g.all::<Fire>()[0];
        let far = 10.5 - g.get::<Fire>(fire).pos.z;
        g.world().entity_mut(fire).despawn();
        far
    };
    let far = [throw(FIRE_KEY, 0.05), throw(KeyCode::ControlLeft, 0.5), throw(FIRE_KEY, 1.0), throw(FIRE_KEY, 2.0)];
    assert!((far[0] - 1.3).abs() < 0.2 && (far[1] - 2.6).abs() < 0.2 && (far[2] - 4.0).abs() < 0.2 && (far[3] - far[2]).abs() < 0.1, "{far:?}");

    g.world().entity_mut(p).insert(Weapon { kind: "molotov".into(), ammo: 1 });
    g.seconds(1.0);
    g.press(FIRE_KEY);
    g.seconds(0.2);
    g.world().entity_mut(p).insert(crate::common::Fallen { left: 0.3, vel: Vec2::ZERO });
    g.frames(2);
    g.release(FIRE_KEY);
    g.seconds(0.5);
    assert!(g.all::<Projectile>().is_empty() && g.get::<Weapon>(p).ammo == 1, "thrown lying down");
}
