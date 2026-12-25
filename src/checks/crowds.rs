//! The crowd around the player (pedestrians.rs `keep_crowd`, sim_area.rs) and what scares it.

use super::*;
use crate::common::{Dead, Pedestrian, RespawnPoint};
use crate::events::Damage;
use crate::pedestrians::Panic;
use crate::sim_area::{Frozen, SimAreaPlugin};

fn crowd(map: Map, pedestrians: Option<usize>) -> Game {
    Game::build(map, SpawnSettings { pedestrians, ..SpawnSettings::none() }, |app| {
        app.add_plugins(SimAreaPlugin);
    })
}

/// (in the area, in all) living pedestrians.
fn count(game: &mut Game) -> (usize, usize) {
    let all: Vec<(bool, bool)> = game.world().query_filtered::<(Has<Frozen>, Has<Dead>), With<Pedestrian>>().iter(game.app.world()).collect();
    let living: Vec<bool> = all.into_iter().filter(|p| !p.1).map(|p| p.0).collect();
    (living.iter().filter(|&&f| !f).count(), living.len())
}

#[test]
fn the_crowd_follows_the_player_across_a_big_map() {
    const TARGET: usize = 20;
    // 6 x 6 chunks of sidewalk
    let mut game = crowd(maps::ground(96, 96), Some(TARGET));
    game.place(Vec3::new(8.5, 1.0, 8.5));
    game.frames(3);
    assert_eq!(count(&mut game), (TARGET, TARGET), "the area filled at the start");
    let unseen = game.res::<crate::pedestrians::CrowdDefs>().unseen;
    // a chunk each way at a time, like a very fast car
    for hop in 1..6 {
        let at = Vec3::new(8.5 + hop as f32 * 16.0, 1.0, 8.5 + hop as f32 * 16.0);
        game.place(at);
        let before: Vec<(Entity, Vec3)> = game.world().query::<(Entity, &Pedestrian)>().iter(game.app.world()).map(|(e, p)| (e, p.pos)).collect();
        game.frames(3);
        let (here, all) = count(&mut game);
        assert!(here >= TARGET - 2, "hop {hop}: {here} in the area");
        assert!(all <= TARGET + TARGET / 4, "hop {hop}: {all} in all, the ones left behind should be reused");
        for (e, was) in before {
            let now = game.get::<Pedestrian>(e).pos;
            if now.distance(was) > 2.0 {
                assert!(now.xz().distance(at.xz()) >= unseen, "hop {hop}: someone moved into view at {now}");
            }
        }
    }
}

#[test]
fn nothing_spawns_when_spawn_settings_say_none() {
    let mut game = crowd(maps::ground(48, 48), Some(0));
    game.frames(10);
    assert_eq!(count(&mut game), (0, 0));
}

#[test]
fn pedestrians_flee_from_where_the_player_died() {
    let mut game = Game::new(maps::ground(40, 40));
    let at = Vec3::new(20.5, 1.0, 20.5);
    game.place(at);
    game.res_mut::<RespawnPoint>().0 = Vec3::new(3.5, 1.0, 3.5);
    let near: Vec<Entity> = (0..4).map(|n| game.pedestrian(at + Quat::from_rotation_y(n as f32 * 1.57).mul_vec3(Vec3::X * 2.0))).collect();
    let far = game.pedestrian(Vec3::new(36.5, 1.0, 36.5));
    game.frame();
    let p = game.player;
    game.world().write_message(Damage { target: p, amount: 10_000.0, source: None });
    game.frames(3);
    assert!(game.player_pos().distance(at) > 10.0, "respawned elsewhere");
    for &e in &near {
        let panic = game.get::<Panic>(e);
        assert!(panic.from.distance(at.xz()) < 0.01, "runs from where the player died, not from {}", panic.from);
    }
    assert!(!game.has::<Panic>(far));
    game.seconds(1.0);
    for &e in &near {
        // most of a second at full panic speed
        assert!(game.get::<Pedestrian>(e).pos.xz().distance(at.xz()) > 2.0 + 0.8 * crate::pedestrians::PANIC_SPEED, "didn't get away");
    }
}

/// While a dialog, a menu or the map pauses play nobody moves or turns (a step of no length
/// looked like a blocked one, so they spun).
#[test]
fn nobody_turns_while_play_is_paused() {
    let mut game = Game::new(maps::ground(20, 20));
    let e = game.pedestrian(Vec3::new(10.5, 1.0, 10.5));
    game.frames(2);
    game.res_mut::<Time<Virtual>>().pause();
    game.frame();
    let was = game.get::<Transform>(e).rotation;
    game.frames(5);
    assert_eq!(game.get::<Transform>(e).rotation, was);
}
