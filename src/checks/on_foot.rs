//! On foot: punching, running and stamina, the weapon bar, the police on foot.

use super::*;
use crate::common::{Car, Dead, Driver, Health, Pedestrian, RUN_SPEED, SpawnSettings, WALK_SPEED, Wanted};
use crate::events::{Busted, Punched, ShotFired};
use crate::hud::{HudSlot, HudSlotAmmo, HudSlotIcon, HudStamina, SLOT_SELECTED, icon_path};
use crate::pedestrians::{Down, Panic};
use crate::player::{Stamina, StaminaDefs};
use crate::police::{Officer, Police, SIGHT};
use crate::weapons::{FIRE_KEY, NEXT_KEY, PREV_KEY, SLOT_KEYS, WeaponBar};

const EAST: f32 = std::f32::consts::FRAC_PI_2;

fn with_hud(map: Map) -> Game {
    Game::build(map, SpawnSettings::none(), |app| {
        app.add_plugins(crate::hud::HudPlugin);
    })
}

/// Facing north (W for a frame, then let go).
fn face_north(game: &mut Game) {
    game.tap(KeyCode::KeyW);
}

/// Presses and lets go of the fire key every other frame (one punch per press), `n` frames.
fn punch_for(game: &mut Game, frames: u32, mut each: impl FnMut(&mut Game)) {
    for i in 0..frames {
        each(game);
        if i % 2 == 0 { game.press(FIRE_KEY) } else { game.release(FIRE_KEY) }
        game.frame();
    }
    game.release(FIRE_KEY);
}

fn hold_north_of_player(g: &mut Game, e: Entity, dist: f32) {
    let p = g.player_pos();
    if !g.has::<Down>(e) && !g.has::<Dead>(e) {
        g.get_mut::<Pedestrian>(e).pos = p + Vec3::new(0.0, 0.0, -dist);
    }
}

/// was `punching`: a car in front can't be punched; a pedestrian punched once falls and gets
/// up; punched on, they die after 3-5 punches and lie on the beaten sprite.
#[test]
fn punches_floor_then_kill_a_pedestrian_not_a_car() {
    let mut game = Game::new(maps::ground(20, 20));
    game.record::<Punched>();
    game.place(Vec3::new(10.5, 1.0, 10.5));
    face_north(&mut game);
    let p = game.player_pos();
    let car = game.car("car_red", p + Vec3::new(0.0, 0.0, -0.3), EAST, true);
    game.frame();
    let half = game.get::<Car>(car).half.y;
    game.get_mut::<Car>(car).pos = p + Vec3::new(0.0, 0.0, -0.12 - half);
    punch_for(&mut game, 60, |_| {});
    assert!(game.seen::<Punched>().is_empty(), "something got punched");
    assert_eq!(game.get::<Health>(car).hp, game.get::<Health>(car).max, "the car got hurt");
    game.world().entity_mut(car).despawn();

    let ped = game.pedestrian(p + Vec3::new(0.0, 0.0, -0.25));
    game.frame();
    let mut down = false;
    for _ in 0..30 {
        punch_for(&mut game, 2, |g| hold_north_of_player(g, ped, 0.25));
        if game.has::<Down>(ped) {
            down = true;
            break;
        }
    }
    assert!(down, "one punch doesn't floor them");
    assert!(game.until(6.0, |g| !g.has::<Down>(ped)), "still down after 6 s");
    let max = game.get::<Health>(ped).max;
    for _ in 0..300 {
        punch_for(&mut game, 2, |g| hold_north_of_player(g, ped, 0.25));
        if game.has::<Dead>(ped) {
            break;
        }
    }
    assert!(game.has::<Dead>(ped), "not dead after 10 s of punches");
    let punches = game.seen::<Punched>().iter().filter(|h| h.target == ped).count();
    assert!((3..=5).contains(&punches) && punches as f32 == max, "dead after {punches} punches (health {max})");
    game.frames(2);
    let mat = game.get::<MeshMaterial3d<StandardMaterial>>(ped).0.clone();
    let texture = game.res::<Assets<StandardMaterial>>().get(&mat).and_then(|m| m.base_color_texture.clone()).expect("a texture");
    let path = game.res::<AssetServer>().get_path(&texture).map(|p| p.to_string()).unwrap_or_default();
    assert!(path.ends_with("_beaten.png"), "lying on {path}");
}

/// was `catch`: running after a pedestrian fleeing a cell ahead, the player catches up and
/// punches them.
#[test]
fn running_catches_a_fleeing_pedestrian() {
    let mut game = Game::new(maps::strip(80));
    game.record::<Punched>();
    let start = Vec3::new(20.5, 1.0, 1.5);
    game.place(start);
    let ped = game.pedestrian(start + Vec3::X * 1.0);
    game.frame();
    game.world().entity_mut(ped).insert(Panic { from: start.xz(), left: 60.0 });
    for k in [KeyCode::KeyD, KeyCode::ShiftLeft, FIRE_KEY] {
        game.press(k);
    }
    let caught = game.until(15.0, |g| g.seen::<Punched>().iter().any(|h| h.target == ped));
    let gap = game.get::<Pedestrian>(ped).pos.distance(game.player_pos());
    assert!(caught, "not caught in 15 s: {gap:.2} cells ahead");
}

/// A police car parked far behind, and an officer out of it at `at`.
fn officer_at(game: &mut Game, at: Vec3, car_at: Vec3) -> Entity {
    let car = game.car("police_car", car_at, EAST, true);
    game.world().entity_mut(car).insert(Police::default());
    let o = crate::police::spawn_officer(&mut game.world().commands(), at, EAST, car);
    game.world().flush();
    o
}

/// was `outrun-foot`: wanted 1, an officer on foot 1.5 cells behind: walking away the gap
/// doesn't grow; running it does, out of their sight before the stamina is gone.
#[test]
fn running_outruns_an_officer_walking_does_not() {
    let mut game = Game::new(maps::strip(120));
    game.record::<Busted>();
    let start = Vec3::new(20.5, 1.0, 1.5);
    game.place(start);
    let o = officer_at(&mut game, start - Vec3::X * 1.5, start - Vec3::new(10.0, 0.0, -2.0));
    game.res_mut::<Wanted>().level = 1;
    game.press(KeyCode::KeyD);
    let gap = |g: &Game| g.player_pos().x - g.get::<Pedestrian>(o).pos.x;
    let mut widest: f32 = 0.0;
    for _ in 0..(1.5 / DT) as u32 {
        game.frame();
        widest = widest.max(gap(&game));
    }
    assert!(widest <= 1.8, "got away walking: gap up to {widest:.2}");
    game.press(KeyCode::ShiftLeft);
    let away = game.until(20.0, |g| gap(g) > SIGHT + 0.5);
    assert!(away, "only {:.1} cells ahead after 20 s of running", gap(&game));
    let p = game.player;
    let s = *game.get::<Stamina>(p);
    assert!(s.left > 0.0 && s.left < s.max, "stamina {}/{}", s.left, s.max);
    assert!(game.seen::<Busted>().is_empty(), "busted");
}

/// The player's speed over `s` seconds, cells per second.
fn speed_over(game: &mut Game, s: f32) -> f32 {
    let from = game.player_pos();
    game.seconds(s);
    game.player_pos().xz().distance(from.xz()) / s
}

/// was `stamina`: running drains it (the HUD bar too); run dry, Shift only walks until
/// `run_again` is back; standing, it fills up.
#[test]
fn stamina_runs_dry_and_comes_back() {
    let mut game = with_hud(maps::ground(40, 10));
    let p = game.player;
    let n = game.res::<StaminaDefs>().player;
    let bar = |g: &mut Game| match { let e = g.all::<HudStamina>()[0]; g.get::<Node>(e) }.width {
        Val::Percent(w) => w,
        _ => -1.0,
    };
    game.place(Vec3::new(3.5, 1.0, 5.5));
    game.press(KeyCode::ShiftLeft);
    game.press(KeyCode::KeyD);
    assert!((speed_over(&mut game, 0.5) - RUN_SPEED).abs() < 0.05, "not running");
    // nearly out: 0.2 s of running left
    game.get_mut::<Stamina>(p).left = n.drain * 0.2;
    game.seconds(0.3);
    assert!(game.get::<Stamina>(p).spent, "not out of breath");
    assert!(bar(&mut game) < 1.0, "the HUD bar shows {}%", bar(&mut game));
    assert!((speed_over(&mut game, 0.5) - WALK_SPEED).abs() < 0.05, "out of breath but not walking");
    // nearly back to `run_again`
    game.get_mut::<Stamina>(p).left = n.run_again - n.regen * 0.1;
    game.seconds(0.2);
    assert!(!game.get::<Stamina>(p).spent, "can't run again at run_again");
    assert!((speed_over(&mut game, 0.3) - RUN_SPEED).abs() < 0.05, "not running again");
    game.release(KeyCode::ShiftLeft);
    game.release(KeyCode::KeyD);
    game.get_mut::<Stamina>(p).left = n.max - n.regen * 0.1;
    game.seconds(0.2);
    assert_eq!(game.get::<Stamina>(p).left, n.max);
    assert!((bar(&mut game) - 100.0).abs() < 0.01, "the HUD bar shows {}%", bar(&mut game));
}

/// The HUD weapon bar: per shown slot, its icon, whether it is in hand and its ammo.
fn hud_bar(game: &mut Game) -> Vec<String> {
    let mut slots = game.all::<HudSlot>();
    slots.sort_by_key(|&s| game.get::<HudSlot>(s).0);
    let mut shown = Vec::new();
    for s in slots {
        if game.get::<Node>(s).display == Display::None {
            continue;
        }
        let children: Vec<Entity> = game.get::<Children>(s).to_vec();
        let icon = children.iter().find(|&&c| game.has::<HudSlotIcon>(c)).map(|&c| game.get::<ImageNode>(c).image.clone());
        let icon = icon.and_then(|i| game.res::<AssetServer>().get_path(&i)).map(|p| p.to_string()).unwrap_or_default();
        let text = children.iter().find(|&&c| game.has::<HudSlotAmmo>(c)).map_or(String::new(), |&c| game.get::<Text>(c).0.clone());
        let selected = game.get::<BackgroundColor>(s).0 == SLOT_SELECTED;
        shown.push(format!("{}:{icon}{}{}", game.get::<HudSlot>(s).0, if selected { "*" } else { "" }, if text.is_empty() { String::new() } else { format!("({text})") }));
    }
    shown
}

/// was `weapon-bar`: a pistol and an SMG picked up (the pistol stays in hand); X to the SMG and
/// fire it (only its ammo goes down), 1 to the fists and punch (no shots), the wheel to the
/// pistol, Z back to the fists, 3 to the SMG; the HUD bar shows all three.
#[test]
fn the_weapon_bar() {
    let mut game = with_hud(maps::ground(20, 20));
    game.record::<ShotFired>();
    game.record::<Punched>();
    let p = game.player;
    let start = Vec3::new(10.5, 1.0, 10.5);
    let (pistol_at, smg_at) = (Vec3::new(4.5, 1.0, 4.5), Vec3::new(6.5, 1.0, 4.5));
    game.object("gun_pistol", pistol_at);
    game.object("gun_smg", smg_at);
    let bar = |g: &Game| g.app.world().get::<WeaponBar>(p).cloned().unwrap_or_default();
    let held = |g: &Game| bar(g).held().map(|w| w.kind.clone());
    let ammo = |g: &Game, k: &str| bar(g).guns.iter().find(|w| w.kind == k).map_or(0, |w| w.ammo);
    game.place(pistol_at);
    game.frames(2);
    game.place(smg_at);
    game.frames(2);
    assert_eq!((bar(&game).guns.len(), held(&game).as_deref()), (2, Some("pistol")), "both guns, the pistol in hand");

    game.place(start);
    face_north(&mut game);
    game.tap(NEXT_KEY);
    assert_eq!(held(&game).as_deref(), Some("smg"));
    let before = (ammo(&game, "pistol"), ammo(&game, "smg"));
    game.press(FIRE_KEY);
    game.seconds(0.5);
    game.release(FIRE_KEY);
    game.frame();
    let shots = game.seen::<ShotFired>().len() as u32;
    assert!(shots > 0 && ammo(&game, "pistol") == before.0 && ammo(&game, "smg") + shots == before.1, "{shots} shots: ammo {before:?} -> {}, {}", ammo(&game, "pistol"), ammo(&game, "smg"));

    game.tap(SLOT_KEYS[0]);
    assert_eq!(held(&game), None, "1 isn't the fists");
    let here = game.player_pos();
    let ped = game.pedestrian(here + Vec3::new(0.0, 0.0, -0.25));
    game.frame();
    punch_for(&mut game, 10, |g| hold_north_of_player(g, ped, 0.25));
    assert!(game.seen::<Punched>().iter().any(|h| h.target == ped), "the fists didn't punch");
    assert_eq!(game.seen::<ShotFired>().len() as u32, shots, "punching fired shots");

    game.res_mut::<bevy::input::mouse::AccumulatedMouseScroll>().delta.y = -1.0;
    game.frame();
    game.res_mut::<bevy::input::mouse::AccumulatedMouseScroll>().delta.y = 0.0;
    assert_eq!(held(&game).as_deref(), Some("pistol"), "the wheel");
    game.tap(PREV_KEY);
    assert_eq!(bar(&game).selected, 0, "Z back to the fists");
    game.tap(SLOT_KEYS[2]);
    assert_eq!(held(&game).as_deref(), Some("smg"));
    game.frames(2);
    let smg = ammo(&game, "smg");
    let want = [format!("0:{}", icon_path("icon_fist")), format!("1:{}", icon_path("icon_pistol")), format!("2:{}*({smg})", icon_path("icon_smg"))];
    assert_eq!(hud_bar(&mut game), want);
}

/// A park: 30x30 ground with a road along its west edge (x 0..2).
fn park() -> Map {
    let mut map = maps::ground(30, 30);
    maps::paint(&mut map, 0..2, 0..30, crate::map::Surface::Road);
    map
}

/// was `police-foot` (1/2): a police car that can't drive up to you: the crew gets out.
#[test]
fn police_get_out_where_the_car_cant_go() {
    let mut game = Game::new(park());
    game.place(Vec3::new(4.5, 1.0, 15.5));
    let car = game.car("police_car", Vec3::new(1.0, 1.0, 15.5), 0.0, true);
    game.world().entity_mut(car).insert((Police::default(), Driver));
    game.res_mut::<Wanted>().level = 2;
    let out = game.until(5.0, |g| !g.all::<Officer>().is_empty());
    assert!(out, "nobody got out in 5 s");
}

/// was `police-foot` (2/2): an officer on foot walks up and busts you.
#[test]
fn officers_on_foot_bust_you() {
    let mut game = Game::new(park());
    game.record::<Busted>();
    let at = Vec3::new(15.5, 1.0, 15.5);
    game.place(at);
    let o = officer_at(&mut game, at - Vec3::X * 2.0, Vec3::new(1.0, 1.0, 3.5));
    game.res_mut::<Wanted>().level = 2;
    let mut last = at;
    let busted = game.until(8.0, |g| {
        if g.seen::<Busted>().is_empty() {
            last = g.get::<Pedestrian>(o).pos;
            false
        } else {
            true
        }
    });
    assert!(busted, "not busted in 8 s");
    assert!(last.xz().distance(at.xz()) < 0.5, "busted, but the officer was at {last}");
}

/// Walking into a bin: a pedestrian heading for it a bit off its middle walks round it and on,
/// and so does the player walking diagonally (S + D) into one; nobody goes through it.
#[test]
fn people_get_round_a_bin() {
    let mut game = Game::new(maps::ground(12, 12));
    let ped_bin = Vec3::new(4.5, 1.0, 5.5);
    let player_bin = Vec3::new(8.5, 1.0, 6.5);
    let radius = game.res::<crate::defs::Defs>().object("trash_can").expect("a bin").radius;
    game.object("trash_can", ped_bin);
    game.object("trash_can", player_bin);
    // heading north (the way they are spawned), never turning on their own
    let ped = game.pedestrian(ped_bin + Vec3::new(0.03, 0.0, 0.3));
    game.get_mut::<Pedestrian>(ped).turn_in = 100.0;
    game.place(player_bin + Vec3::new(-0.5, 0.0, -0.45));
    game.press(KeyCode::KeyS);
    game.press(KeyCode::KeyD);
    let reach = radius + crate::common::PERSON_RADIUS - 1e-3;
    let mut closest = (f32::INFINITY, f32::INFINITY);
    let past = game.until(6.0, |g| {
        let (p, me) = (g.get::<Pedestrian>(ped).pos, g.player_pos());
        closest = (closest.0.min(p.xz().distance(ped_bin.xz())), closest.1.min(me.xz().distance(player_bin.xz())));
        p.z < ped_bin.z - 0.2 && me.x > player_bin.x + 0.3 && me.z > player_bin.z + 0.3
    });
    let (p, me) = (game.get::<Pedestrian>(ped).pos, game.player_pos());
    assert!(past, "stuck: the pedestrian at {p}, the player at {me}");
    assert!(closest.0 > reach && closest.1 > reach, "went through a bin: {closest:?}");
}
