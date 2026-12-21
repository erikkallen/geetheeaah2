//! Scripted runs of the real game, to check a feature without a keyboard:
//!
//!     SCENARIO=smoke cargo run
//!
//! The game starts, switches to play mode, runs the scenario and prints progress lines and then
//! `SCENARIO <name>: PASS ...` or `SCENARIO <name>: FAIL ...`. It saves a screenshot to
//! `target/scenario-<name>.png` and exits, with exit code 1 on FAIL. Without SCENARIO set,
//! nothing here runs.
//!
//! Add a scenario: write a system below that calls `Scenario::finish`, add its name to
//! `SCENARIOS` and register it in `ScenarioPlugin::build`.

use crate::AppState;
use crate::common::{Car, Dead, Health, Pedestrian, Player, Weapon, forward};
use crate::damage::Wreck;
use crate::editor::MapRes;
use crate::schedule::Stage;
use crate::traffic::CarAi;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

const SCENARIOS: [&str; 4] = [
    // 10 s of play: the player exists and nearly all AI traffic moves
    "smoke",
    // 60 s of traffic in 10 s windows: share of AI cars moving, share of time on the road
    "traffic",
    // every car set on fire at the start: after 8 s most are wrecks (fire, explosions, wrecks)
    "burning",
    // walk onto an SMG pickup, shoot a pedestrian dead, then shoot a car until it explodes
    "shooting",
];

#[derive(Resource)]
pub struct Scenario {
    name: String,
    /// Seconds since the game started when play mode began.
    started: Option<f32>,
    /// PASS/FAIL and the message, once decided; and when.
    result: Option<(bool, String, f32)>,
}

impl Scenario {
    /// Seconds of play so far.
    fn clock(&self, time: &Time) -> f32 {
        self.started.map_or(0.0, |s| time.elapsed_secs() - s)
    }

    fn finish(&mut self, time: &Time, pass: bool, message: String) {
        if self.result.is_none() {
            self.result = Some((pass, message, time.elapsed_secs()));
        }
    }

    fn log(&self, message: &str) {
        println!("SCENARIO {}: {message}", self.name);
    }
}

fn is(name: &'static str) -> impl Fn(Res<Scenario>) -> bool {
    move |s: Res<Scenario>| s.name == name
}

pub struct ScenarioPlugin;

impl Plugin for ScenarioPlugin {
    fn build(&self, app: &mut App) {
        let Ok(name) = std::env::var("SCENARIO") else { return };
        assert!(SCENARIOS.contains(&name.as_str()), "SCENARIO={name}: unknown, pick one of {SCENARIOS:?}");
        app.insert_resource(Scenario { name, started: None, result: None })
            .add_systems(Update, start_play.run_if(in_state(AppState::Editor)))
            .add_systems(
                Update,
                (smoke.run_if(is("smoke")), traffic.run_if(is("traffic")), burning.run_if(is("burning")), shooting.run_if(is("shooting")), wrap_up)
                    .chain()
                    .after(Stage::Presentation)
                    .run_if(in_state(AppState::Play)),
            );
    }
}

/// Into play mode once the editor has loaded the map.
fn start_play(time: Res<Time>, mut scenario: ResMut<Scenario>, mut next: ResMut<NextState<AppState>>) {
    if time.elapsed_secs() > 1.0 && scenario.started.is_none() {
        scenario.started = Some(time.elapsed_secs());
        next.set(AppState::Play);
    }
}

/// Screenshot, verdict, exit.
fn wrap_up(mut commands: Commands, time: Res<Time>, scenario: Res<Scenario>, mut shot: Local<bool>, mut exit: MessageWriter<AppExit>) {
    let Some((pass, message, at)) = &scenario.result else { return };
    if !*shot {
        *shot = true;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("target/scenario-{}.png", scenario.name)));
        scenario.log(&format!("{} {message}", if *pass { "PASS" } else { "FAIL" }));
    }
    // give the screenshot a moment to be written
    if time.elapsed_secs() - at > 0.7 {
        exit.write(if *pass { AppExit::Success } else { AppExit::from_code(1) });
    }
}

/// AI cars that moved more than a cell since the last call; resets the starting points.
fn moved(cars: &Query<(Entity, &Car, Has<CarAi>)>, last: &mut Vec<(Entity, Vec2)>) -> (usize, usize) {
    let moved = last.iter().filter(|(e, from)| cars.get(*e).is_ok_and(|(_, c, _)| c.pos.xz().distance(*from) > 1.0)).count();
    let total = last.len();
    *last = cars.iter().filter(|(_, _, ai)| *ai).map(|(e, c, _)| (e, c.pos.xz())).collect();
    (moved, total)
}

fn smoke(
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    player: Query<&Player>,
    cars: Query<(Entity, &Car, Has<CarAi>)>,
    mut last: Local<Vec<(Entity, Vec2)>>,
) {
    if last.is_empty() {
        moved(&cars, &mut last);
        return;
    }
    if scenario.clock(&time) > 10.0 {
        let (m, n) = moved(&cars, &mut last);
        let ok = player.single().is_ok() && n > 0 && m * 10 >= n * 8;
        scenario.finish(&time, ok, format!("{m}/{n} AI cars moved more than a cell in 10 s"));
    }
}

fn traffic(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    cars: Query<(Entity, &Car, Has<CarAi>)>,
    mut last: Local<Vec<(Entity, Vec2)>>,
    mut window: Local<u32>,
    mut on_road: Local<(u32, u32)>,
) {
    if last.is_empty() {
        moved(&cars, &mut last);
        return;
    }
    for (_, c, ai) in &cars {
        if ai {
            on_road.1 += 1;
            on_road.0 += map.map.surface_at(c.pos.x, c.pos.y, c.pos.z, 0.3, 0.2).is_some_and(|s| s.drivable()) as u32;
        }
    }
    if scenario.clock(&time) > (*window + 1) as f32 * 10.0 {
        *window += 1;
        let (m, n) = moved(&cars, &mut last);
        let road = 100.0 * on_road.0 as f32 / on_road.1.max(1) as f32;
        scenario.log(&format!("{}-{} s: {m}/{n} AI cars moving, {road:.0}% of the time on the road", *window * 10 - 10, *window * 10));
        *on_road = (0, 0);
        if *window == 6 {
            scenario.finish(&time, m * 10 >= n * 7, format!("last window {m}/{n} moving (needs 70%)"));
        }
    }
}

fn burning(
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut cars: Query<(&mut Health, Has<Wreck>), With<Car>>,
    mut lit: Local<bool>,
) {
    if !*lit {
        *lit = true;
        // low enough for every kind to catch fire; the fire does the rest
        for (mut h, _) in &mut cars {
            h.hp = 1.0;
        }
        return;
    }
    if scenario.clock(&time) > 8.0 {
        let total = cars.iter().count();
        let wrecks = cars.iter().filter(|(_, w)| *w).count();
        scenario.finish(&time, total > 0 && wrecks * 2 >= total, format!("{wrecks}/{total} cars burnt out"));
    }
}

/// Steps of the shooting scenario.
#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Shoot {
    #[default]
    ToPickup,
    Aim,
    AtPedestrian,
    AtCar,
}

/// Fire (Left Ctrl) at a target in front of the player: `dist` ahead, along the first of the
/// four directions with no wall that close. The heading, or `None` if walls are everywhere.
fn clear_heading(map: &crate::map::Map, p: &Player, dist: f32) -> Option<f32> {
    let hand = p.pos + Vec3::Y * crate::weapons::HAND_HEIGHT;
    (0..4).map(|i| i as f32 * std::f32::consts::FRAC_PI_2).find(|&h| crate::weapons::wall_distance(map, hand, forward(h), dist + 0.5) > dist + 0.4)
}

#[allow(clippy::too_many_arguments)]
fn shooting(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut player: Single<(&mut Player, Option<&Weapon>)>,
    mut pedestrians: Query<(Entity, &mut Pedestrian, Has<Dead>)>,
    mut cars: Query<(Entity, &mut Car, &Health, Has<Wreck>)>,
    mut crimes: MessageReader<crate::events::Crime>,
    mut shots: MessageReader<crate::events::ShotFired>,
    mut step: Local<Shoot>,
    mut target: Local<Option<(Entity, f32)>>,
    mut counts: Local<(u32, u32)>,
    sprites: Query<(&crate::editor::ObjectSprite, &Visibility)>,
) {
    use crate::events::CrimeKind;
    counts.0 += shots.read().count() as u32;
    counts.1 += crimes.read().filter(|c| c.kind == CrimeKind::Murder).count() as u32;
    let (p, weapon) = &mut *player;
    if scenario.clock(&time) > 20.0 {
        keys.release(crate::weapons::FIRE_KEY);
        scenario.finish(&time, false, format!("stuck at {:?} after {} shots", *step, counts.0));
        return;
    }
    match *step {
        Shoot::ToPickup => {
            // let the world load and the camera settle first, for the screenshot
            if scenario.clock(&time) < 3.0 {
                return;
            }
            let Some(gun) = map.map.objects.iter().find(|o| o.sprite == "gun_smg") else {
                scenario.finish(&time, false, "no gun_smg pickup on the map".into());
                return;
            };
            p.pos = Vec3::from(gun.pos);
            *step = Shoot::Aim;
        }
        Shoot::Aim => {
            let Some(w) = weapon else { return }; // picked up next frame
            scenario.log(&format!("picked up {} with {} ammo", w.kind, w.ammo));
            let Some(h) = clear_heading(&map.map, p, 0.8) else {
                scenario.finish(&time, false, "walls all around the pickup".into());
                return;
            };
            p.heading = h;
            let Some((e, _, _)) = pedestrians.iter().find(|(_, _, dead)| !dead) else { return };
            *target = Some((e, h));
            keys.press(crate::weapons::FIRE_KEY);
            *step = Shoot::AtPedestrian;
        }
        Shoot::AtPedestrian => {
            let Some((e, h)) = *target else { return };
            let Ok((_, mut ped, dead)) = pedestrians.get_mut(e) else { return };
            if !dead {
                // keep them standing in the line of fire
                let f = forward(h) * 0.8;
                ped.pos = p.pos + Vec3::new(f.x, 0.0, f.y);
                return;
            }
            scenario.log(&format!("pedestrian dead after {} shots, {} murder crime(s)", counts.0, counts.1));
            // now a car, side on, a bit further out (clear of its blast)
            let Some(h) = clear_heading(&map.map, p, 1.6) else {
                scenario.finish(&time, false, "no room for the car".into());
                return;
            };
            p.heading = h;
            let Some((car, _, _, _)) = cars.iter().find(|(_, _, _, wreck)| !wreck) else { return };
            commands.entity(car).remove::<CarAi>();
            *target = Some((car, h));
            *step = Shoot::AtCar;
        }
        Shoot::AtCar => {
            let Some((e, h)) = *target else { return };
            let Ok((_, mut car, health, wreck)) = cars.get_mut(e) else { return };
            if !wreck {
                let f = forward(h) * 1.6;
                car.pos = p.pos + Vec3::new(f.x, 0.0, f.y);
                car.heading = h + std::f32::consts::FRAC_PI_2;
                car.vel = Vec2::ZERO;
                car.input = default();
                return;
            }
            keys.release(crate::weapons::FIRE_KEY);
            let hidden = sprites.iter().filter(|(_, v)| **v == Visibility::Hidden).count();
            let ok = counts.1 >= 1 && health.hp < health.max && hidden == 1;
            let message = format!("car wrecked (hp {:.0}/{:.0}) after {} shots in total; {} murder crime(s); {hidden} pickup hidden", health.hp, health.max, counts.0, counts.1);
            scenario.finish(&time, ok, message);
        }
    }
}
