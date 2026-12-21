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
use crate::common::{Car, Health, PERSON_HEIGHT, PERSON_STEP, Player, RespawnPoint, Wanted};
use crate::damage::Wreck;
use crate::editor::MapRes;
use crate::events::Busted;
use crate::police::Police;
use crate::schedule::Stage;
use crate::traffic::CarAi;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

const SCENARIOS: [&str; 5] = [
    // 10 s of play: the player exists and nearly all AI traffic moves
    "smoke",
    // 60 s of traffic in 10 s windows: share of AI cars moving, share of time on the road
    "traffic",
    // every car set on fire at the start: after 8 s most are wrecks (fire, explosions, wrecks)
    "burning",
    // wanted 2 at the start, standing still: police cars turn up and one gets within 2 cells in 25 s
    "police",
    // wanted 1 at the start, standing still: the police stop next to the player and bust them in 40 s
    "busted",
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
                (smoke.run_if(is("smoke")), traffic.run_if(is("traffic")), burning.run_if(is("burning")), police.run_if(is("police")), busted.run_if(is("busted")), wrap_up)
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

/// The middle of the sidewalk cell (ground next to a road on the same level) nearest to `at`,
/// where a person can stand: police scenarios start there, so the police can drive up.
fn sidewalk_near(map: &crate::map::Map, at: Vec3) -> Option<Vec3> {
    let road = |k: [i32; 3]| map.blocks.get(&k).is_some_and(|b| b.surface.drivable());
    map.blocks
        .iter()
        .filter(|(k, b)| b.surface == crate::map::Surface::Ground && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| road([k[0] + d.0, k[1], k[2] + d.1])))
        .filter_map(|(k, _)| {
            let p = Vec3::new(k[0] as f32 + 0.5, k[1] as f32 + 1.0, k[2] as f32 + 0.5);
            Some(p.with_y(map.ground_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP)?))
        })
        .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
}

fn police(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut wanted: ResMut<Wanted>,
    mut player: Single<&mut Player>,
    police: Query<&Car, With<Police>>,
    mut started: Local<bool>,
    mut seen: Local<usize>,
) {
    if !*started {
        *started = true;
        wanted.level = 2;
        player.pos = sidewalk_near(&map.map, player.pos).unwrap_or(player.pos);
        scenario.log(&format!("standing at {:.1}", player.pos));
        return;
    }
    *seen = (*seen).max(police.iter().count());
    let nearest = police.iter().map(|c| c.pos.xz().distance(player.pos.xz())).fold(f32::INFINITY, f32::min);
    let t = scenario.clock(&time);
    if nearest < 2.0 {
        scenario.finish(&time, true, format!("{} police cars out, one {nearest:.2} cells away after {t:.1} s", *seen));
    } else if t > 25.0 {
        scenario.finish(&time, false, format!("{} police cars out, nearest {nearest:.1} cells away after 25 s", *seen));
    }
}

fn busted(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut wanted: ResMut<Wanted>,
    respawn: Res<RespawnPoint>,
    mut events: MessageReader<Busted>,
    mut player: Single<&mut Player>,
    mut started: Local<bool>,
) {
    if !*started {
        *started = true;
        wanted.level = 1;
        player.pos = sidewalk_near(&map.map, player.pos).unwrap_or(player.pos);
        return;
    }
    let t = scenario.clock(&time);
    if events.read().count() > 0 {
        let home = player.pos.distance(respawn.0) < 0.01;
        scenario.finish(&time, home && wanted.level == 0, format!("busted after {t:.1} s, back home: {home}, wanted {}", wanted.level));
    } else if t > 40.0 {
        scenario.finish(&time, false, format!("not busted in 40 s (wanted {})", wanted.level));
    }
}
