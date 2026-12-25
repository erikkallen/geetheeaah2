//! Scripted runs of the real game, for what needs the screen (textures, the HUD and
//! other UI in a screenshot); everything else is a test in `cargo test` (src/checks):
//!
//!     SCENARIO=smoke cargo run
//!
//! The game starts, switches to play mode, runs the scenario and prints progress lines and then
//! `SCENARIO <name>: PASS ...` or `SCENARIO <name>: FAIL ...`. It saves a screenshot to
//! `target/scenario-<name>.png` and exits, with exit code 1 on FAIL. Without SCENARIO set,
//! nothing here runs.
//!
//! Add a scenario: write a system below that calls `Scenario::finish` as soon as what it shows
//! is loaded, add its name to `SCENARIOS` and register it in `ScenarioPlugin::build`. A small
//! test map with nothing random in it goes in `TEST_MAPS`.

use crate::AppState;
use crate::common::{Car, Health, PERSON_HEIGHT, PERSON_STEP, Player, SpawnSettings, Wanted, Weapon};
use crate::editor::{MapFile, MapRes};
use crate::hud::{HudHealthIcon, HudSlot, HudInHand, HudSlotIcon, icon_path};
use crate::map::Surface;
use crate::schedule::Stage;
use crate::traffic::CarAi;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

const SCENARIOS: [&str; 21] = [
    // 4 s of play: the player starts outdoors and most AI traffic moves
    "smoke",
    // half health, wanted 3 and a pistol: its icon and the health icon show on the HUD
    // (screenshot; the values are checked in checks::hud), and the first hint (hints.rs) at the
    // bottom
    "hud",
    // the same in New York's style. HUD=meter shows any other scenario in it
    "hud-meter",
    // one of each object preset (but the crane) on open ground around the player: each
    // has a texture file that loads and gets drawn
    "decorations",
    // the generated map's busiest roof, its decorations drawn (screenshot; where they stand is
    // checked in checks::map_data)
    "decorations-map",
    // frame times on the island: 2 s idle in the editor, 2 s of editor edits (a block added and
    // removed every 10 frames), then 10 s of play. Prints mean and worst; fails only on a gross
    // regression. PERF_AI=0: nothing random spawned, to see what the AI costs
    "perf",
    // the same on a 4x map: the island tiled 2x2 (target/perf-big.ron, made at startup)
    "perf-big",
    // the same on the "town" test map (96x96 cells, nothing random spawned)
    "perf-town",
    // the character screen (screenshot target/scenario-character-screen.png): a look picked
    // with its buttons' actions and a name typed, Enter: the player's sprite has the look and
    // the name is kept; opened again, Skip gives the default look and "Sam"
    "character",
    // a parked taxi beside the player with its alarm going: only its headlights and indicators
    // glow orange (screenshot), the car itself keeps its colours
    "alarm",
    // a handbrake turn on the road: fresh tyre marks behind the car (screenshot)
    "skid",
    // a street on the island at noon (target/scenario-daynight-noon.png), then at 22:00: windows,
    // street lights and car lights on (screenshot)
    "daynight",
    // the player on a motorbike beside a ridden one (someone sits on it) and an empty parked one
    // (screenshot)
    "riders",
    // the title screen (target/scenario-menu-title.png), choose player from it and back
    // (target/scenario-menu-player.png), play with the mouse, Escape: the pause menu (screenshot)
    "menu",
    // Jake's phone and two of Lola's ring: arrows beside the player, one over the near phone
    // (target/scenario-arrows-phones.png); Jake's call (target/scenario-arrows-dialog.png);
    // then his mission's target, a car a few cells off (screenshot)
    "arrows",
    // pairs of cars rolling along, the left one coasting and the right one braking, from the
    // driving camera: at noon (target/scenario-brake-lights-noon.png), then at 22:00 (screenshot)
    "brake-lights",
    // every kind of vehicle and regular car in 3D, one dented, one on fire and three
    // burnt out, from the height of a car standing still (target/scenario-cars-3d-city.png); then
    // New York's with its people, a few of the first city's between them: -ny-day.png, and at night
    // (screenshot)
    "cars-3d",
    // the ferry to New York: at the city's pier (target/scenario-newyork-pier.png), the dark between
    // the levels (-crossing.png), and ashore there (screenshot)
    "newyork",
    // the map screen: the city's with its phones ringing and with a mission on
    // (target/scenario-map-city-phones.png, -mission.png), New York's the same (-newyork-phones.png
    // and the screenshot)
    "map",
    // a race and a rampage in both cities, at their sign, on the start grid and under way (New York's
    // race only up to the grid): target/scenario-street-jobs-<city|newyork>-<race|rampage>-<sign|count|on>.png;
    // New York's rampage under way is the screenshot
    "street-jobs",
    // rain and snow where the player starts (`--level newyork --play` for there), by day and by night
    // (target/scenario-weather-<rain|snow>-<day|night>.png)
    "weather",
];

/// Scenarios that run on a test map, `assets/maps/test/<map>.ron` (made by
/// tools/gen_test_maps.py), with nothing random spawned (`SpawnSettings::none`). The others
/// run on the island with everything, like the game.
const TEST_MAPS: &[(&str, &str)] = &[
    ("hud", "plain"),
    ("hud-meter", "plain"),
    ("decorations", "plain"),
    ("perf-town", "town"),
    ("character", "plain"),
    ("alarm", "plain"),
    ("skid", "plain"),
    ("riders", "plain"),
    ("arrows", "plain"),
    ("brake-lights", "plain"),
    ("cars-3d", "plain"),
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
        if let Some((_, map)) = TEST_MAPS.iter().find(|(n, _)| *n == name) {
            let file = format!("assets/maps/test/{map}.ron");
            if let Err(e) = crate::map::Map::load(&file) {
                panic!("SCENARIO={name}: {file}: {e} (python3 tools/gen_test_maps.py makes it)");
            }
            app.insert_resource(MapFile(file)).insert_resource(SpawnSettings::none());
        }
        if name.starts_with("perf") {
            if std::env::var("PERF_AI").is_ok_and(|v| v == "0") {
                app.insert_resource(SpawnSettings::none());
            }
            if name == "perf-big" {
                let file = "target/perf-big.ron";
                big_map().save(file).unwrap_or_else(|e| panic!("{file}: {e}"));
                app.insert_resource(MapFile(file.into()));
            }
            app.add_systems(Update, perf.after(Stage::Presentation).before(wrap_up));
        }
        if name == "hud-meter" || std::env::var("HUD").is_ok_and(|v| v == "meter") {
            app.world_mut().resource_mut::<crate::levels::Level>().hud = crate::style::Style::Meter;
        }
        if name.starts_with("hud") {
            app.insert_resource(crate::hints::HintSettings { enabled: true, file: None });
        }
        if name == "character" {
            app.insert_resource(crate::character::CharacterSelect { pending: true });
        }
        app.init_resource::<NyCast>();
        app.insert_resource(Scenario { name, started: None, result: None })
            .add_systems(OnEnter(AppState::Play), arrows_phones.run_if(is("arrows")).before(crate::missions::spawn_rings))
            .add_systems(Update, start_play.run_if(in_state(AppState::Editor)))
            .add_systems(Update, character.run_if(is("character")).run_if(in_state(AppState::Play)).after(Stage::Presentation).before(wrap_up))
            .add_systems(Update, menu.run_if(is("menu")).before(wrap_up))
            .add_systems(
                Update,
                (
                    smoke.run_if(is("smoke")),
                    hud.run_if(|s: Res<Scenario>| s.name.starts_with("hud")),
                    decorations.run_if(is("decorations")),
                    decorations_map.run_if(is("decorations-map")),
                    alarm.run_if(is("alarm")),
                    skid.run_if(is("skid")),
                    daynight.run_if(is("daynight")),
                    riders.run_if(is("riders")),
                    arrows.run_if(is("arrows")),
                    brake_lights.run_if(is("brake-lights")),
                    (cars_3d, cars_3d_ny).chain().run_if(is("cars-3d")),
                    newyork.run_if(is("newyork")),
                    weather.run_if(is("weather")),
                    map_screen.run_if(is("map")),
                    street_jobs.run_if(is("street-jobs")),
                    wrap_up,
                )
                    .chain()
                    .after(Stage::Presentation)
                    .run_if(in_state(AppState::Play)),
            );
    }
}

/// Into play mode once the editor has loaded the map.
fn start_play(time: Res<Time>, mut scenario: ResMut<Scenario>, mut next: ResMut<NextState<AppState>>) {
    // perf scenarios measure the editor first
    let wait = if scenario.name.starts_with("perf") { PERF_EDITOR_END } else { 1.0 };
    if time.elapsed_secs() > wait && scenario.started.is_none() {
        scenario.started = Some(time.elapsed_secs());
        next.set(if scenario.name == "menu" { AppState::Title } else { AppState::Play });
    }
}

/// The verdict's screenshot: 0 none yet, 1 saved (`save_to_disk` writes it first), 2 black
/// or one colour (nothing drawn yet: shaders still compiling), take another.
static SHOT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Each weather by day and by night.
fn weather(
    mut commands: Commands,
    time: Res<Time>,
    (assets, level): (Res<AssetServer>, Res<crate::levels::Level>),
    mut scenario: ResMut<Scenario>,
    mut tod: ResMut<crate::daynight::TimeOfDay>,
    mut forced: ResMut<crate::weather::Forced>,
    w: Res<crate::weather::Weather>,
    mut step: Local<(usize, f32)>,
) {
    use crate::weather::Kind;
    let clock = scenario.clock(&time);
    let (i, since) = &mut *step;
    if *i == 4 {
        return;
    }
    if clock > 60.0 {
        return scenario.finish(&time, false, format!("stuck at step {i}"));
    }
    let (kind, name) = [(Kind::Rain, "rain"), (Kind::Snow, "snow")][*i / 2];
    let night = *i % 2 == 1;
    forced.0 = Some(kind);
    tod.hours = if night { 22.0 } else { 12.0 };
    let loaded = ["textures/snow.png".to_string(), level.atlas.clone()].into_iter().all(|p| assets.is_loaded_with_dependencies(&assets.load::<Image>(p)));
    // the camera down from the editor's height, the sheets made
    let falls = if kind == Kind::Rain { w.rain } else { w.snow } == 1.0;
    if !loaded || !falls || clock < *since + if *i == 0 { 3.0 } else { 0.7 } {
        return;
    }
    let file = format!("target/scenario-weather-{name}-{}.png", if night { "night" } else { "day" });
    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file));
    (*i, *since) = (*i + 1, clock);
    if *i == 4 {
        scenario.finish(&time, true, "rain and snow by day and night".into());
    }
}

/// The ferry, from Enter on the city's pier to the other one.
#[allow(clippy::too_many_arguments)]
fn newyork(
    mut commands: Commands,
    (real, assets): (Res<Time<Real>>, Res<AssetServer>),
    time: Res<Time>,
    (map, level, ferry): (Res<MapRes>, Res<crate::levels::Level>, Res<crate::ferry::Ferry>),
    mut scenario: ResMut<Scenario>,
    mut tod: ResMut<crate::daynight::TimeOfDay>,
    window: Single<Entity, With<bevy::window::PrimaryWindow>>,
    mut keys: MessageWriter<bevy::input::keyboard::KeyboardInput>,
    mut missions: ResMut<crate::missions::Missions>,
    mut money: ResMut<crate::common::Money>,
    mut player: Single<&mut Player>,
    mut step: Local<(usize, f32)>,
) {
    let (step, since) = &mut *step;
    let clock = time.elapsed_secs();
    let now = *step;
    let started = *since;
    let mut next = || (*step, *since) = (now + 1, clock);
    let dock = crate::ferry::dock(&map.map).expect("a pier");
    let shot = |name: &str| (Screenshot::primary_window(), save_to_disk(format!("target/scenario-newyork-{name}.png")));
    match now {
        0 => {
            tod.hours = 12.0;
            missions.unlocked.insert(crate::ferry::FERRY.into());
            money.0 = 1000;
            player.pos = dock.sign - Vec3::new(dock.out.x, 0.0, dock.out.y) * 0.2;
            next();
        }
        1 if clock > started + 1.0 && ["textures/ferry.png", "tiles.png"].iter().all(|p| assets.is_loaded_with_dependencies(&assets.load::<Image>(*p))) => {
            let (at, save) = shot("pier");
            commands.spawn(at).observe(save);
            type_key(&mut keys, *window, KeyCode::Enter, bevy::input::keyboard::Key::Enter);
            next();
        }
        // dark, with where you're going
        2 if clock > started + 5.2 => {
            let (at, save) = shot("crossing");
            commands.spawn(at).observe(save);
            next();
        }
        3 if level.name == "newyork" && ferry.landing.is_none() => next(),
        4 if clock > started + 0.5 => {
            let off = player.pos.distance(dock.ashore().0);
            let ok = off < 0.5 && money.0 == 1000 - crate::ferry::FARE;
            scenario.finish(&time, ok, format!("in {}, {off:.1} cells from where the ferry puts you down, ${}", level.title, money.0));
        }
        _ => {}
    }
    if real.elapsed_secs() > 90.0 {
        let message = format!("stuck at step {now} in {}", level.title);
        scenario.finish(&time, false, message);
    }
}

/// The map in the city and then in New York, each with its phones ringing and with a mission on.
#[allow(clippy::too_many_arguments)]
fn map_screen(
    mut commands: Commands,
    (real, time): (Res<Time<Real>>, Res<Time>),
    (assets, level, levels): (Res<AssetServer>, Res<crate::levels::Level>, Res<crate::levels::Levels>),
    mut edited: ResMut<crate::levels::Edited>,
    mut scenario: ResMut<Scenario>,
    (mut missions, guidance): (ResMut<crate::missions::Missions>, Res<crate::missions::Guidance>),
    mut dialog: ResMut<crate::dialog::Dialog>,
    screen: Query<(), With<crate::map_screen::MapScreen>>,
    window: Single<Entity, With<bevy::window::PrimaryWindow>>,
    mut keys: MessageWriter<bevy::input::keyboard::KeyboardInput>,
    mut next: ResMut<NextState<AppState>>,
    mut test: Local<(u32, u32)>,
) {
    use crate::levels::GoTo;
    use bevy::input::keyboard::Key;
    if scenario.result.is_some() {
        return;
    }
    let (step, frames) = &mut *test;
    *frames += 1;
    if real.elapsed_secs() > 60.0 {
        return scenario.finish(&time, false, format!("stuck at step {step} in {}", level.title));
    }
    let new_york = level.name != crate::levels::CITY;
    let loaded = ["textures/church.png", "textures/shop_guns.png", "textures/phone_booth.png", &level.atlas].into_iter().all(|p| assets.is_loaded_with_dependencies(&assets.load::<Image>(p.to_string())));
    let open = !screen.is_empty();
    let mut tab = || type_key(&mut keys, *window, crate::map_screen::MAP_KEY, Key::Tab);
    let mut shot = |name: &str| {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("target/scenario-map-{}-{name}.png", level.name)));
    };
    // whose first missions the others call after: Jake's three, in New York Moe's one
    let chain = missions.chains.iter().position(|c| c.name == if new_york { "moe" } else { "jake" }).unwrap();
    let done = match *step {
        0 | 5 if loaded && *frames > 30 => {
            missions.done[chain] = if new_york { 1 } else { 3 };
            missions.unlocked.extend(crate::street_jobs::UNLOCKS.map(String::from));
            true
        }
        1 | 6 if *frames > 3 => {
            tab();
            true
        }
        2 | 7 if open && guidance.calls.len() > 2 && *frames > 10 => {
            shot("phones");
            tab();
            let script = missions.chains[chain].missions[1].clone();
            missions.run = Some(crate::missions::Run::new(&script, Some(chain)));
            true
        }
        3 | 8 if !open && dialog.is_open() => {
            dialog.close();
            false
        }
        3 | 8 if !open && guidance.target.is_some() => {
            tab();
            true
        }
        4 if open && *frames > 10 => {
            shot("mission");
            match GoTo::new(levels.get("newyork"), &mut edited) {
                Ok(go) => commands.insert_resource(go),
                Err(e) => return scenario.finish(&time, false, e),
            }
            next.set(AppState::Play);
            true
        }
        9 if open && *frames > 10 => {
            scenario.finish(&time, new_york, "both maps, with phones ringing and with a mission on".into());
            true
        }
        _ => false,
    };
    if done {
        (*step, *frames) = (*step + 1, 0);
    }
}

/// The first race and the first rampage of the city and then of New York.
#[allow(clippy::too_many_arguments)]
fn street_jobs(
    mut commands: Commands,
    (real, time): (Res<Time<Real>>, Res<Time>),
    (assets, level, levels): (Res<AssetServer>, Res<crate::levels::Level>, Res<crate::levels::Levels>),
    mut edited: ResMut<crate::levels::Edited>,
    mut scenario: ResMut<Scenario>,
    (mut missions, jobs): (ResMut<crate::missions::Missions>, Res<crate::street_jobs::StreetJobs>),
    mut driving: ResMut<crate::common::Driving>,
    mut player: Single<&mut Player>,
    mut cars: Query<&mut Car>,
    window: Single<Entity, With<bevy::window::PrimaryWindow>>,
    mut keys: MessageWriter<bevy::input::keyboard::KeyboardInput>,
    mut next: ResMut<NextState<AppState>>,
    mut test: Local<(u32, u32)>,
) {
    use crate::street_jobs::{GIVE_UP_KEY, START_KEY};
    use bevy::input::keyboard::Key;
    if scenario.result.is_some() {
        return;
    }
    let (step, frames) = &mut *test;
    *frames += 1;
    if real.elapsed_secs() > 90.0 {
        return scenario.finish(&time, false, format!("stuck at step {step} in {}", level.title));
    }
    let new_york = level.name != crate::levels::CITY;
    if *step == 0 && *frames == 1 {
        missions.unlocked.extend(crate::street_jobs::UNLOCKS.map(String::from));
    }
    let spots = &jobs.levels[&level.name];
    let at = |[x, z]: [f32; 2]| Vec3::new(x, 1.0, z);
    let loaded = ["textures/race_start.png", "textures/rampage_start.png", "textures/checkpoint.png", &level.atlas].into_iter().all(|p| assets.is_loaded_with_dependencies(&assets.load::<Image>(p.to_string())));
    let mut shot = |what: &str| {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("target/scenario-street-jobs-{}-{what}.png", level.name)));
    };
    let race = missions.side_job() == Some("race");
    let done = match *step {
        0 | 8 if loaded && *frames > 10 && new_york == (*step == 8) => {
            let r = &spots.races[0];
            let car = crate::map::CarSpawn { pos: at(r.at).into(), angle: r.heading.to_radians(), sprite: if new_york { "ny_muscle" } else { "car_sport" }.into(), parked: true, driver: false };
            driving.0 = Some(crate::vehicles::spawn_car(&mut commands, car));
            true
        }
        1 | 9 if *frames > 30 => {
            shot("race-sign");
            type_key(&mut keys, *window, START_KEY, Key::Enter);
            true
        }
        // counting down
        2 | 10 if race && *frames > 30 => {
            shot("race-count");
            // under way it's the same race as the city's: on to the rampage
            if new_york {
                type_key(&mut keys, *window, GIVE_UP_KEY, Key::Backspace);
                *step = 11;
            }
            true
        }
        // the others are off, you just before the first checkpoint
        3 if race && *frames == 240 => {
            if let Some(mut c) = driving.0.and_then(|e| cars.get_mut(e).ok()) {
                let to = at(spots.races[0].course[0]);
                c.pos = to - (to - c.pos).normalize() * 2.0;
            }
            false
        }
        3 if race && *frames > 300 => {
            shot("race-on");
            type_key(&mut keys, *window, GIVE_UP_KEY, Key::Backspace);
            true
        }
        4 | 12 if missions.run.is_none() && *frames > 3 => {
            if let Some(car) = driving.0.take() {
                commands.entity(car).despawn();
            }
            player.pos = at(spots.rampages[0].at);
            true
        }
        5 | 13 if *frames > 30 => {
            shot("rampage-sign");
            type_key(&mut keys, *window, START_KEY, Key::Enter);
            true
        }
        6 | 14 if missions.side_job() == Some("rampage") && *frames > 30 => {
            if new_york {
                scenario.finish(&time, true, "a race and a rampage in both cities".into());
            } else {
                shot("rampage-on");
            }
            true
        }
        7 if *frames > 5 => {
            match crate::levels::GoTo::new(levels.get("newyork"), &mut edited) {
                Ok(go) => commands.insert_resource(go),
                Err(e) => return scenario.finish(&time, false, e),
            }
            next.set(AppState::Play);
            true
        }
        _ => false,
    };
    if done {
        (*step, *frames) = (*step + 1, 0);
    }
}

/// Screenshot, verdict, exit as soon as a screenshot with something on it is saved.
fn wrap_up(mut commands: Commands, time: Res<Time>, scenario: Res<Scenario>, mut shot: Local<bool>, mut exit: MessageWriter<AppExit>) {
    use bevy::render::view::screenshot::ScreenshotCaptured;
    use std::sync::atomic::Ordering::Relaxed;
    let Some((pass, message, at)) = &scenario.result else { return };
    if !*shot {
        scenario.log(&format!("{} {message}", if *pass { "PASS" } else { "FAIL" }));
    }
    if !*shot || SHOT.load(Relaxed) == 2 {
        *shot = true;
        SHOT.store(0, Relaxed);
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("target/scenario-{}.png", scenario.name))).observe(|c: On<ScreenshotCaptured>| {
            // the world too, not just the HUD at the edges: the middle has many colours
            let (w, h) = (c.image.width() as usize, c.image.height() as usize);
            let drawn = c.image.data.as_ref().is_some_and(|d| {
                let middle = d.chunks(4 * w).skip(h / 4).take(h / 2).flat_map(|row| row[w..3 * w].chunks(4));
                middle.map(|p| [p[0], p[1], p[2]]).collect::<std::collections::HashSet<_>>().len() > 16
            });
            SHOT.store(if drawn { 1 } else { 2 }, Relaxed);
        });
    }
    // ponytail: gives up on a drawn screenshot after 10 s
    if SHOT.load(Relaxed) == 1 || time.elapsed_secs() - at > 10.0 {
        exit.write(if *pass { AppExit::Success } else { AppExit::from_code(1) });
    }
}

/// AI cars that moved more than a cell since the last call; resets the starting points.
fn moved(cars: &Query<(Entity, &Car, Option<&CarAi>), Without<crate::sim_area::Frozen>>, last: &mut Vec<(Entity, Vec2)>) -> (usize, usize) {
    let moved = last.iter().filter(|(e, from)| cars.get(*e).is_ok_and(|(_, c, _)| c.pos.xz().distance(*from) > 1.0)).count();
    let total = last.len();
    // only the simulated cars near the player: far ones are frozen (sim_area.rs)
    *last = cars.iter().filter(|(_, _, ai)| ai.is_some()).map(|(e, c, _)| (e, c.pos.xz())).collect();
    (moved, total)
}

fn smoke(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    player: Query<&Player>,
    cars: Query<(Entity, &Car, Option<&CarAi>), Without<crate::sim_area::Frozen>>,
    mut last: Local<Vec<(Entity, Vec2)>>,
) {
    if last.is_empty() {
        // the player starts outdoors: plain ground, nothing overhead
        if let Ok(p) = player.single() {
            let (pos, map) = (p.pos, &map.map);
            let over = map.building_above(pos.x, pos.y, pos.z).len();
            let surface = map.surface_at(pos.x, pos.y, pos.z, PERSON_HEIGHT, PERSON_STEP);
            scenario.log(&format!("start at {pos:.1} on {surface:?}, {over} blocks overhead"));
            if over > 0 || surface != Some(Surface::Ground) {
                return scenario.finish(&time, false, format!("bad start at {pos:.1}: on {surface:?}, {over} blocks overhead"));
            }
        }
        moved(&cars, &mut last);
        return;
    }
    if scenario.clock(&time) > 4.0 {
        let (m, n) = moved(&cars, &mut last);
        let ok = player.single().is_ok() && n > 0 && m * 10 >= n * 7;
        scenario.finish(&time, ok, format!("{m}/{n} AI cars moved more than a cell in 4 s"));
    }
}

/// The HUD at the wheel with half health, some armor, wanted 3 and two guns, once the icons and
/// the map's tiles are loaded and shown: with MISSION PASSED (-passed.png), dead (-wasted.png),
/// then for the verdict's screenshot with the first hint (the values are checked in `checks::hud`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hud(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    (mut wanted, mut money, mut driving): (ResMut<Wanted>, ResMut<crate::common::Money>, ResMut<crate::common::Driving>),
    mut guidance: ResMut<crate::missions::Guidance>,
    mut player: Single<(Entity, &Player, &mut Health), Without<Car>>,
    mut cars: Query<&mut Car>,
    mut message: Single<(&mut crate::hud::HudMessage, &mut Text)>,
    look: crate::style::Look,
    slots: Query<(&HudInHand, &Children), With<HudSlot>>,
    slot_icons: Query<(&ImageNode, &InheritedVisibility), With<HudSlotIcon>>,
    health_icon: Single<(&ImageNode, &InheritedVisibility), With<HudHealthIcon>>,
    (assets, images): (Res<AssetServer>, Res<Assets<Image>>),
    (mut step, mut place): (Local<(usize, f32)>, Local<Vec3>),
) {
    // an icon is right when it is visible and shows that texture, loaded
    let icon_ok = |(image, vis): (&ImageNode, &InheritedVisibility), name: &str| {
        vis.get() && image.image == assets.load::<Image>(icon_path(name)) && images.contains(&image.image)
    };
    let held = slots.iter().find(|(held, _)| held.0).map(|(_, c)| c);
    let held_icon = held.and_then(|c| c.iter().find_map(|e| slot_icons.get(e).ok()));
    let (pistol_icon, health_icon) = (held_icon.is_some_and(|i| icon_ok(i, "icon_pistol")), icon_ok(*health_icon, "icon_health"));
    let loaded = pistol_icon && health_icon && assets.is_loaded_with_dependencies(&assets.load::<Image>("tiles.png"));
    let t = scenario.clock(&time);
    let shot = |name: &str| (Screenshot::primary_window(), save_to_disk(format!("target/scenario-{}-{name}.png", scenario.name)));
    // two thirds of an ordinary car's top speed, going nowhere
    if let Some(mut car) = driving.0.and_then(|c| cars.get_mut(c).ok()) {
        car.vel = crate::common::forward(car.heading) * 2.0;
        car.pos = *place;
    }
    let (now, since) = *step;
    match now {
        0 => {
            let (e, p, h) = &mut *player;
            h.hp = h.max / 2.0;
            (wanted.level, money.0) = (3, 12450);
            let mut bar = crate::weapons::WeaponBar::default();
            bar.guns = [("pistol", 12), ("smg", 48)].map(|(k, ammo)| Weapon { kind: k.into(), ammo }).into();
            bar.selected = 1;
            *place = p.pos;
            commands.entity(*e).insert((bar, crate::common::Armor { points: 40.0, max: 100.0 }));
            let spawn = crate::map::CarSpawn { pos: p.pos.into(), angle: 0.0, sprite: "car_red".into(), parked: true, driver: false };
            driving.0 = Some(crate::vehicles::spawn_car(&mut commands, spawn));
            *step = (1, t);
        }
        // the fonts, the shaders and the camera on its way down
        1 if loaded && t > since + 1.0 => {
            guidance.banner = Some((true, "$5,000".into()));
            *step = (2, t);
        }
        2 if t > since + 0.3 => {
            let (at, save) = shot("passed");
            commands.spawn(at).observe(save);
            *step = (3, t);
        }
        3 if t > since + 4.0 => {
            (message.0.left, message.1.0) = (0.5, look.kit().words("wasted"));
            *step = (4, t);
        }
        4 if t > since + 0.2 => {
            let (at, save) = shot("wasted");
            commands.spawn(at).observe(save);
            *step = (5, t);
        }
        5 if t > since + 1.0 => {
            scenario.finish(&time, loaded, format!("pistol icon {pistol_icon}, health icon {health_icon} after {t:.1} s"));
            *step = (6, t);
        }
        _ if t > 2.0 * SETTLE => scenario.finish(&time, false, format!("stuck at step {now}: pistol icon {pistol_icon}, health icon {health_icon}")),
        _ => {}
    }
}

/// A taxi with its alarm held on (in the lit half of a blink); done once its texture is loaded
/// and its lights show.
fn alarm(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    player: Single<&Player>,
    assets: Res<AssetServer>,
    lamps: Query<(&crate::car_lights::Lamp, &Visibility)>,
    cam: Single<&Transform, With<Camera3d>>,
    mut car: Local<Option<Entity>>,
) {
    let Some(e) = *car else {
        let pos = player.pos + Vec3::new(0.6, 0.0, 0.0);
        let spawn = crate::map::CarSpawn { pos: pos.into(), angle: 0.0, sprite: "car_yellow".into(), parked: true, driver: false };
        *car = Some(crate::vehicles::spawn_car(&mut commands, spawn));
        return;
    };
    commands.entity(e).insert(crate::alarms::Alarm(1.1));
    let lit = lamps.iter().filter(|(_, v)| **v != Visibility::Hidden).count();
    let loaded = ["textures/car_yellow.png", "tiles.png"].iter().all(|p| assets.is_loaded_with_dependencies(&assets.load::<Image>(*p)));
    // the camera eases down from the editor's height to the player's
    let close = cam.translation.y - player.pos.y < 6.5;
    if (loaded && lit > 0 && close) || scenario.clock(&time) > SETTLE {
        let t = scenario.clock(&time);
        scenario.finish(&time, lit > 0, format!("{lit} lamps lit after {t:.1} s"));
    }
}

/// Three motorbikes by the player: one the player rides, one with a rider, one parked empty;
/// done once each ridden one shows someone and the textures are loaded.
fn riders(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    player: Single<(&Player, &Visibility)>,
    mut driving: ResMut<crate::common::Driving>,
    riders: Query<(), With<crate::vehicles::Rider>>,
    assets: Res<AssetServer>,
    cam: Single<&Transform, With<Camera3d>>,
    mut bikes: Local<Vec<Entity>>,
) {
    let (p, vis) = *player;
    if bikes.is_empty() {
        for (i, driver) in [false, true, false].into_iter().enumerate() {
            let pos = p.pos + Vec3::new(i as f32 * 0.4 - 0.4, 0.0, 0.0);
            let spawn = crate::map::CarSpawn { pos: pos.into(), angle: 0.0, sprite: "motorbike".into(), parked: true, driver };
            bikes.push(crate::vehicles::spawn_car(&mut commands, spawn));
        }
        driving.0 = Some(bikes[0]);
        // and people: standing, walking, lying hurt, run over
        for i in 0..4 {
            let e = crate::pedestrians::spawn_pedestrian(&mut commands, p.pos + Vec3::new(i as f32 * 0.45 - 0.7, 0.0, 0.6), i as f32 * 0.6);
            match i {
                2 => crate::pedestrians::lie_down(&mut commands, e),
                3 => commands.queue(move |world: &mut World| world.get_mut::<Health>(e).unwrap().hp = 0.0),
                _ => {}
            }
        }
        return;
    }
    let seated = riders.iter().count();
    let loaded = ["textures/motorbike.png", "textures/player_walk.png", "tiles.png"].iter().all(|p| assets.is_loaded_with_dependencies(&assets.load::<Image>(*p)));
    let close = cam.translation.y - p.pos.y < 6.5;
    let ok = seated == 1 && *vis != Visibility::Hidden;
    if (loaded && ok && close) || scenario.clock(&time) > SETTLE {
        scenario.finish(&time, ok, format!("{seated} AI rider(s), the player {vis:?}"));
    }
}

/// A sports car flat out east along the road, 0.8 s of handbrake and full right, then the
/// brakes; done once it has nearly stopped and the textures are loaded.
fn skid(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut driving: ResMut<crate::common::Driving>,
    mut cars: Query<&mut Car>,
    marks: Res<crate::tracks::Marks>,
    assets: Res<AssetServer>,
    mut car: Local<Option<(Entity, f32)>>,
) {
    let Some((e, at)) = *car else {
        let spawn = crate::map::CarSpawn { pos: [5.5, 1.0, 16.5], angle: std::f32::consts::FRAC_PI_2, sprite: "car_sport".into(), parked: true, driver: false };
        *car = Some((crate::vehicles::spawn_car(&mut commands, spawn), scenario.clock(&time)));
        return;
    };
    let t = scenario.clock(&time) - at;
    let Ok(mut c) = cars.get_mut(e) else { return };
    if driving.0.is_none() {
        driving.0 = Some(e);
        c.vel = crate::common::forward(c.heading) * c.handling.max_speed;
        keys.press(KeyCode::ArrowUp);
    } else if t > 0.5 && t < 1.3 {
        keys.release(KeyCode::ArrowUp);
        keys.press(KeyCode::ArrowRight);
        keys.press(crate::vehicles::HANDBRAKE_KEY);
    } else if t >= 1.3 {
        keys.release_all();
        if c.speed() > 0.3 {
            keys.press(KeyCode::ArrowDown);
        }
        let loaded = ["textures/car_sport.png", "tiles.png"].iter().all(|p| assets.is_loaded_with_dependencies(&assets.load::<Image>(*p)));
        if (loaded && c.speed().abs() < 0.3) || t > SETTLE {
            let n = marks.marks.len();
            scenario.finish(&time, n > 0, format!("{n} tyre marks after the handbrake turn"));
        }
    }
}

/// The arrows scenario's player and phones: Jake's and one of Lola's off
/// screen the same way (their arrows queue), Lola's other one near.
const ARROWS_AT: Vec3 = Vec3::new(12.5, 1.0, 12.5);
const ARROWS_PHONES: [(&str, Vec3); 3] = [("harbour", Vec3::new(17.5, 1.0, 11.5)), ("pond", Vec3::new(20.5, 1.0, 11.5)), ("west side", Vec3::new(13.5, 1.0, 13.0))];

fn arrows_phones(mut map: ResMut<MapRes>, mut missions: ResMut<crate::missions::Missions>) {
    let booth = |(_, p): (&str, Vec3)| crate::map::Object { pos: p.into(), angle: 0.0, sprite: "phone_booth".into(), size: [0.3, 0.3], lift: 0.05, radius: 0.12, trunk: 0.0 };
    map.map.objects.extend(ARROWS_PHONES.map(booth));
    map.map.objects_changed();
    map.generation += 1;
    let chain = |n: &str| missions.chains.iter().position(|c| c.name == n).unwrap();
    let (jake, lola) = (chain("jake"), chain("lola"));
    missions.done[jake] = 1; // jake_2_cars waits
    let script = missions.chains[lola].missions[0].clone();
    missions.rings_at.insert(script, vec!["pond".into(), "west side".into()]);
    missions.rings_after.clear(); // Lola waits for Jake's first three
}

/// Both callers' phones, then Jake's call answered, then the arrow to the car it asks for.
#[allow(clippy::too_many_arguments)]
fn arrows(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut player: Single<&mut Player>,
    mut phones: ResMut<crate::missions::Phones>,
    mut dialog: ResMut<crate::dialog::Dialog>,
    guidance: Res<crate::missions::Guidance>,
    shown: Query<&InheritedVisibility, With<crate::guidance::HudArrow>>,
    assets: Res<AssetServer>,
    cam: Single<&Transform, With<Camera3d>>,
    real: Res<Time<Real>>,
    mut step: Local<(u32, f32)>,
) {
    let clock = real.elapsed_secs();
    let (step, since) = &mut *step;
    let n = shown.iter().filter(|v| v.get()).count();
    let mut shot = |name: &str| {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("target/scenario-arrows-{name}.png")));
    };
    let loaded = |names: &[&'static str]| names.iter().all(|p| assets.is_loaded_with_dependencies(&assets.load::<Image>(*p)));
    match *step {
        0 => {
            // the names' spots are on the real map: here each phone is one of them
            phones.names = ARROWS_PHONES.iter().filter_map(|(n, p)| Some((n.to_string(), phones.at.iter().position(|a| a == p)?))).collect();
            player.pos = ARROWS_AT;
            (*step, *since) = (1, clock);
        }
        // the camera down to the player, the near arrow over to its phone
        1 if loaded(&["textures/phone_booth.png", "tiles.png"]) && cam.translation.y - player.pos.y < 6.2 && clock > *since + 1.5 => {
            if n != 3 {
                return scenario.finish(&time, false, format!("{n} arrows for {} ringing phones", guidance.calls.len()));
            }
            shot("phones");
            (*step, *since) = (2, clock);
        }
        2 if clock > *since + 0.3 => {
            player.pos = ARROWS_PHONES[0].1 + Vec3::Z * 0.3;
            (*step, *since) = (3, clock);
        }
        3 if dialog.is_open() && clock > *since + 0.5 => {
            shot("dialog");
            (*step, *since) = (4, clock);
        }
        4 if clock > *since + 0.3 => {
            dialog.close();
            let spawn = crate::map::CarSpawn { pos: [player.pos.x + 3.5, 1.0, player.pos.z - 1.5], angle: 0.0, sprite: "car_sport".into(), parked: true, driver: false };
            crate::vehicles::spawn_car(&mut commands, spawn);
            (*step, *since) = (5, clock);
        }
        5 if clock > *since + 0.7 && loaded(&["textures/car_sport.png"]) => scenario.finish(&time, n == 1 && guidance.target.is_some(), format!("3 arrows to ringing phones, then {n} to the target")),
        _ if scenario.clock(&time) > 30.0 || clock > *since + SETTLE => scenario.finish(&time, false, format!("stuck at step {step}")),
        _ => {}
    }
}

/// Noon, a screenshot, then 22:00 for the verdict's screenshot.
fn daynight(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    assets: Res<AssetServer>,
    mut tod: ResMut<crate::daynight::TimeOfDay>,
    lit: Res<crate::car_lights::LightsOn>,
    glows: Query<&Visibility, With<crate::daynight::StreetGlow>>,
    mut step: Local<(u32, f32)>,
) {
    let clock = scenario.clock(&time);
    let (step, since) = &mut *step;
    if clock > 30.0 {
        return scenario.finish(&time, false, format!("stuck at step {step}"));
    }
    match *step {
        0 => {
            tod.hours = 12.0;
            if clock > 3.0 && assets.is_loaded_with_dependencies(&assets.load::<Image>("tiles.png")) {
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-daynight-noon.png"));
                (*step, *since) = (1, clock);
            }
        }
        1 if clock > *since + 0.5 => {
            tod.hours = 22.0;
            (*step, *since) = (2, clock);
        }
        2 if clock > *since + 0.2 => {
            let shown = glows.iter().filter(|v| **v != Visibility::Hidden).count();
            scenario.finish(&time, lit.0 && shown > 0, format!("22:00: car lights {}, {shown} street lights glow", lit.0));
        }
        _ => {}
    }
}

/// Pairs of cars held in place at cruising speed, the left one coasting, the right one on the
/// brakes (the red one is the player's); noon, a screenshot, then 22:00 for the verdict's.
fn brake_lights(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut driving: ResMut<crate::common::Driving>,
    mut tod: ResMut<crate::daynight::TimeOfDay>,
    assets: Res<AssetServer>,
    cam: Single<&Transform, With<Camera3d>>,
    mut cars: Query<(&mut Car, &crate::car_lights::Lamps)>,
    mut row: Local<Vec<(Entity, Vec3)>>,
    mut noon: Local<Option<f32>>,
) {
    const SPRITES: [&str; 12] = ["car_red", "car_white", "car_sport", "car_old", "truck_cargo", "ambulance", "police_car", "motorbike", "ny_cab", "ny_police_car", "ny_truck", "ny_van"];
    if row.is_empty() {
        for (i, sprite) in SPRITES.iter().enumerate() {
            for (j, dx) in [0.0, 0.5].into_iter().enumerate() {
                let pos = Vec3::new(13.0 + (i % 4) as f32 * 1.6 + dx, 1.0, 16.5 + (i / 4) as f32 * 1.5);
                let spawn = crate::map::CarSpawn { pos: pos.into(), angle: 0.0, sprite: (*sprite).into(), parked: true, driver: true };
                let car = crate::vehicles::spawn_car(&mut commands, spawn);
                if (i, j) == (0, 1) {
                    driving.0 = Some(car);
                }
                row.push((car, pos));
            }
        }
        keys.press(KeyCode::ArrowDown);
        tod.hours = 12.0;
        return;
    }
    let mut right = 0;
    for (i, &(e, pos)) in row.iter().enumerate() {
        let Ok((mut c, lamps)) = cars.get_mut(e) else { continue };
        right += (lamps.brake == (i % 2 == 1)) as usize;
        (c.pos, c.heading, c.vel) = (pos, 0.0, Vec2::new(0.0, -1.5));
        c.input.throttle = if i % 2 == 1 { -1.0 } else { 0.0 };
    }
    let clock = scenario.clock(&time);
    let loaded = SPRITES.iter().all(|s| assets.is_loaded_with_dependencies(&assets.load::<Image>(format!("textures/{s}.png"))))
        && assets.is_loaded_with_dependencies(&assets.load::<Image>("tiles.png"));
    // the camera eases down from the editor's height to the driver's
    let close = (cam.translation.y - 11.0).abs() < 0.5;
    match *noon {
        None if (loaded && close && right == row.len()) || clock > SETTLE => {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-brake-lights-noon.png"));
            *noon = Some(clock);
        }
        Some(at) if clock > at + 0.2 => {
            tod.hours = 22.0;
            // the headlights' shader compiles when they first come on
            if clock > at + 1.5 {
                scenario.finish(&time, right == row.len(), format!("{right} of {} cars show the brake lights they should", row.len()));
            }
        }
        _ => {}
    }
}

/// The regular cars around the player's, turned different ways; the last three hurt.
fn cars_3d(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut driving: ResMut<crate::common::Driving>,
    assets: Res<AssetServer>,
    cam: Single<&Transform, With<Camera3d>>,
    mut cars: Query<(&mut Health, Has<crate::damage::Wreck>), With<Car>>,
    mut row: Local<Vec<Entity>>,
    mut ny: ResMut<NyCast>,
) {
    const SPRITES: [&str; 20] = [
        "car_blue", "car_yellow", "police_car", "car_sport", "car_old", "truck_cargo", "ambulance", "motorbike_red", "car_lowrider", // straight
        "car_sport_yellow", "police_car", "car_wagon", "car_old_cream", "truck_blue", "car_white", "car_yellow", // turned; the last two hurt
        "car_red", "truck_blue", "motorbike", "car_lowrider", // burnt out
    ];
    if row.is_empty() {
        for (i, sprite) in SPRITES.iter().enumerate() {
            // the burnt out ones off to the side: they blow up
            let pos = if i >= 16 { Vec3::new(12.8 + (i - 16) as f32 * 1.5, 1.0, 19.3) } else { Vec3::new(12.8 + (i % 9) as f32 * 0.72, 1.0, 16.5 + (i / 9) as f32 * 1.1) };
            let spawn = crate::map::CarSpawn { pos: pos.into(), angle: if i < 9 { 0.0 } else { (i - 1) as f32 * 0.7 }, sprite: (*sprite).into(), parked: true, driver: *sprite == "motorbike_red" };
            row.push(crate::vehicles::spawn_car(&mut commands, spawn));
        }
        driving.0 = Some(row[11]);
        return;
    }
    if ny.step > 0 {
        return;
    }
    let clock = scenario.clock(&time);
    for (i, hp) in [(14, 50.0), (15, 24.0), (16, 0.0), (17, 0.0), (18, 0.0), (19, 0.0)] {
        if let Ok((mut h, false)) = cars.get_mut(row[i]) {
            h.hp = hp;
        }
    }
    let loaded = SPRITES.iter().chain(&["wreck_car", "wreck_truck", "wreck_motorbike", "wreck_lowrider", "car_damage", "taxi_sign"]).all(|s| assets.is_loaded_with_dependencies(&assets.load::<Image>(format!("textures/{s}.png"))))
        && assets.is_loaded_with_dependencies(&assets.load::<Image>("tiles.png"));
    let wrecked = row[16..].iter().all(|&e| cars.get(e).is_ok_and(|(_, w)| w));
    // the camera is down and the explosion over
    if loaded && wrecked && clock > 2.0 && (cam.translation.y - 8.0).abs() < 0.1 {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-cars-3d-city.png"));
        (ny.step, ny.since) = (1, clock);
    } else if clock > SETTLE {
        scenario.finish(&time, false, format!("textures loaded {loaded}, wreck {wrecked}"));
    }
}

/// How far `cars_3d_ny` is, and what it placed.
#[derive(Resource, Default)]
struct NyCast {
    step: u32,
    since: f32,
    wrecks: Vec<Entity>,
    cars: Vec<Entity>,
    people: Vec<(Entity, Vec3, f32)>,
}

/// The second half of `cars-3d`: New York's vehicles and people, further down the same map.
#[allow(clippy::too_many_arguments)]
fn cars_3d_ny(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut ny: ResMut<NyCast>,
    mut driving: ResMut<crate::common::Driving>,
    mut tod: ResMut<crate::daynight::TimeOfDay>,
    (assets, level): (Res<AssetServer>, Res<crate::levels::Level>),
    images: Res<Assets<Image>>,
    mut health: Query<(&mut Health, Has<crate::damage::Wreck>), With<Car>>,
    mut people: Query<&mut crate::common::Pedestrian>,
) {
    // straight, some of the first city's next to them; turned, the last dented; burnt out
    const STRAIGHT: [&str; 15] =
        ["car_yellow", "ny_cab", "ny_sedan_brown", "ny_sedan_green", "ny_sedan_blue", "ny_wagon", "police_car", "ny_police_car", "ny_van", "ny_ambulance", "ny_limo", "ny_truck", "ny_muscle", "ny_motorbike", "ny_brougham"];
    const TURNED: [&str; 11] = ["ny_brougham", "ny_wagon", "ny_police_car", "ny_van", "ny_cab", "ny_limo", "ny_truck", "ny_muscle", "ny_motorbike", "ny_ambulance", "ny_sedan_green"];
    const WRECKS: [&str; 10] = ["ny_brougham", "ny_cab", "ny_police_car", "ny_wagon", "ny_van", "ny_ambulance", "ny_limo", "ny_truck", "ny_muscle", "ny_motorbike"];
    const PEOPLE: [&str; 16] = [
        "person_1", "ny_person_1", "ny_person_2", "ny_person_3", "ny_person_4", "ny_person_5", "ny_person_6", "ny_person_7", "ny_person_8", "ny_person_9", "ny_person_10",
        "ny_boss", "ny_fixer", "ny_dealer", "ny_detective", "ny_officer",
    ];
    let clock = scenario.clock(&time);
    let shot = |commands: &mut Commands, name: &str| {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("target/scenario-cars-3d-{name}.png")));
    };
    for &(e, pos, heading) in &ny.people {
        // they don't wander off
        if let Ok(mut p) = people.get_mut(e) {
            (p.pos, p.heading) = (pos, heading);
        }
    }
    let car = |commands: &mut Commands, sprite: &str, x: f32, z: f32, angle: f32, driver: bool| {
        crate::vehicles::spawn_car(commands, crate::map::CarSpawn { pos: [x, 1.0, z], angle, sprite: sprite.into(), parked: true, driver })
    };
    let waited = clock - ny.since;
    match ny.step {
        // the wrecks first: they blow up
        1 if waited > 0.2 => {
            ny.wrecks = WRECKS.iter().enumerate().map(|(i, s)| car(&mut commands, s, 12.0 + i as f32 * 0.8, 26.6, 0.0, false)).collect();
            (ny.step, ny.since) = (2, clock);
        }
        2 => {
            for &e in &ny.wrecks {
                if let Ok((mut h, false)) = health.get_mut(e) {
                    h.hp = 0.0;
                }
            }
            let gone = ny.wrecks.iter().all(|&e| health.get(e).is_ok_and(|h| h.1));
            if gone && waited > 1.0 {
                for (i, s) in STRAIGHT.iter().enumerate() {
                    let e = car(&mut commands, s, 11.7 + i as f32 * 0.58, 24.3, 0.0, true);
                    ny.cars.push(e);
                }
                for (i, s) in TURNED.iter().enumerate() {
                    let e = car(&mut commands, s, 12.0 + i as f32 * 0.77, 25.4, 0.5 + i as f32 * 0.7, true);
                    ny.cars.push(e);
                }
                driving.0 = Some(ny.cars[6]);
                for (i, s) in PEOPLE.iter().enumerate() {
                    for (row, z) in [22.5, 22.9, 23.4].into_iter().enumerate() {
                        let (pos, heading) = (Vec3::new(11.6 + i as f32 * 0.54, 1.0, z), [0.0, std::f32::consts::PI, 0.0][row]);
                        let e = crate::pedestrians::spawn_pedestrian(&mut commands, pos, heading);
                        let look = crate::pedestrians::look(&level, s);
                        if let Some(look) = look {
                            crate::pedestrians::set_look(&mut commands, e, look);
                        } else {
                            let image = assets.load(format!("textures/{s}_{}.png", if row == 2 { "down" } else { "walk" }));
                            commands.queue(move |world: &mut World| {
                                let m = world.resource_mut::<Assets<StandardMaterial>>().add(crate::sprite::material(image));
                                world.entity_mut(e).insert(MeshMaterial3d(m));
                                if row == 2 {
                                    let lying = world.resource_mut::<Assets<Mesh>>().add(crate::shapes::lying(crate::shapes::Lying::Down));
                                    world.entity_mut(e).remove::<crate::common::Walk>().insert(Mesh3d(lying));
                                }
                            });
                        }
                        if row == 2 && look.is_some() {
                            crate::pedestrians::lie_down(&mut commands, e);
                        } else {
                            ny.people.push((e, pos, heading));
                        }
                    }
                }
                (ny.step, ny.since) = (3, clock);
            }
        }
        3 if waited > 0.2 => {
            if let Ok((mut h, _)) = health.get_mut(ny.cars[STRAIGHT.len() + TURNED.len() - 1]) {
                h.hp = h.hp.min(50.0);
            }
            // all of New York's textures in use are in
            let loaded = images.ids().filter(|&id| assets.get_path(id).is_some_and(|p| p.to_string().starts_with("textures/ny_"))).count();
            if waited > 1.5 && loaded >= STRAIGHT.len() {
                shot(&mut commands, "ny-day");
                (ny.step, ny.since) = (4, clock);
            }
        }
        4 if waited > 0.2 => {
            tod.hours = 22.0;
            (ny.step, ny.since) = (5, clock);
        }
        // the headlights' shader compiles when they first come on
        5 if waited > 1.5 => {
            ny.step = 6;
            scenario.finish(&time, true, format!("{} vehicles, {} wrecks and {} looks of New York's shown", STRAIGHT.len() + TURNED.len(), WRECKS.len(), PEOPLE.len()));
        }
        1..6 if waited > SETTLE => {
            scenario.finish(&time, false, format!("stuck at step {}", ny.step));
        }
        _ => {}
    }
}

/// Seconds at most before the hud scenario checks, if the textures it waits for don't load.
const SETTLE: f32 = 10.0;

/// What the decorations scenario placed, and the textures it waits for.
#[derive(Default)]
struct DecorationTest {
    /// Preset names and their index in `Map::objects`.
    placed: Vec<(String, usize)>,
    textures: Vec<Handle<Image>>,
}

fn decorations(
    time: Res<Time>,
    mut map: ResMut<MapRes>,
    assets: Res<AssetServer>,
    mut scenario: ResMut<Scenario>,
    mut player: Single<&mut Player>,
    drawn: Query<&crate::editor::ObjectSprite>,
    images: Res<Assets<Image>>,
    mut test: Local<DecorationTest>,
    mut stretched: Local<bool>,
) {
    if test.placed.is_empty() {
        let mut defs = match crate::defs::Defs::load(crate::defs::DEFS_DIR) {
            Ok(d) => d,
            Err(e) => return scenario.finish(&time, false, e),
        };
        defs.objects.retain(|_, o| o.size <= 1.0); // no room for the crane
        let missing: Vec<_> = defs.objects.values().filter(|o| !std::path::Path::new(&format!("assets/textures/{}.png", o.sprite)).exists()).map(|o| o.sprite.clone()).collect();
        if !missing.is_empty() {
            return scenario.finish(&time, false, format!("no texture for {missing:?}"));
        }
        // the most open ground cell near the player; the player stands at its south edge
        let ground = |x: f32, y: f32, z: f32| map.map.surface_at(x, y, z, PERSON_HEIGHT, PERSON_STEP) == Some(Surface::Ground);
        let open = |c: Vec3| (-2..=2).flat_map(|dx| (-2..=2).map(move |dz| (dx, dz))).filter(|&(dx, dz)| ground(c.x + dx as f32, c.y, c.z + dz as f32)).count();
        let cells = (-15..=15).flat_map(|dx| (-15..=15).map(move |dz| (dx, dz)));
        let Some(at) = cells.map(|(dx, dz)| player.pos.floor() + Vec3::new(dx as f32 + 0.5, 0.0, dz as f32 + 0.5)).filter(|&c| ground(c.x, c.y, c.z)).max_by_key(|&c| open(c)) else {
            return scenario.finish(&time, false, "no open ground near the player".into());
        };
        player.pos = at + Vec3::Z * 0.2;
        for (i, (name, def)) in defs.objects.iter().enumerate() {
            let pos = at + Vec3::new((i % 9) as f32 * 0.65 - 2.6, 0.0, (i / 9) as f32 * 0.65 - 1.8);
            let image = assets.load(format!("textures/{}.png", def.sprite));
            test.textures.push(image);
            test.placed.push((name.clone(), map.map.objects.len()));
            // square until the image is loaded, then stretched to its aspect like the editor does
            map.map.objects.push(crate::map::Object { pos: pos.into(), angle: 0.0, sprite: def.sprite.clone(), size: [def.size, def.size], lift: def.lift, radius: def.radius, trunk: def.trunk });
        }
        map.generation += 1;
        scenario.log(&format!("placed {} decorations around {at}", test.placed.len()));
        return;
    }
    if !test.textures.iter().all(|h| assets.is_loaded(h)) {
        if scenario.clock(&time) > 10.0 {
            return scenario.finish(&time, false, "textures not loaded after 10 s".into());
        }
        return;
    }
    if !*stretched {
        *stretched = true;
        for ((_, i), h) in test.placed.iter().zip(&test.textures) {
            let Some(img) = images.get(h) else { continue };
            let o = &mut map.map.objects[*i];
            o.size[1] = o.size[0] * img.height() as f32 / img.width() as f32;
        }
        map.generation += 1;
    }
    let undrawn: Vec<_> = test.placed.iter().filter(|(_, i)| !drawn.iter().any(|d| d.0 == *i)).map(|(n, _)| n.as_str()).collect();
    // done once all are drawn; given up after 3 s
    if undrawn.is_empty() || scenario.clock(&time) > 3.0 {
        let ok = undrawn.is_empty();
        scenario.finish(&time, ok, format!("{}/{} decorations drawn, textures loaded; not drawn: {undrawn:?}", test.placed.len() - undrawn.len(), test.placed.len()));
    }
}

/// The roof with the most decorations, for a screenshot (their placement is checked in
/// `checks::map_data`): done once the map's tiles and the decorations' textures are loaded.
fn decorations_map(
    time: Res<Time>,
    map: Res<MapRes>,
    assets: Res<AssetServer>,
    mut scenario: ResMut<Scenario>,
    mut player: Single<&mut Player>,
    drawn: Query<&MeshMaterial3d<StandardMaterial>, With<crate::editor::ObjectSprite>>,
    materials: Res<Assets<StandardMaterial>>,
    mut placed: Local<bool>,
) {
    let map = &map.map;
    if !*placed {
        *placed = true;
        let text = std::fs::read_to_string("assets/defs/decorations.json").unwrap_or_default();
        let sprites: std::collections::BTreeSet<String> = match crate::defs::Defs::parse_all([("decorations.json", text.as_str())]) {
            Ok(d) => d.objects.values().map(|o| o.sprite.clone()).collect(),
            Err(e) => return scenario.finish(&time, false, format!("decorations.json: {e}")),
        };
        // stand on the corner of the roof with the most decorations
        let busiest = map.objects.iter().filter(|o| sprites.contains(&o.sprite) && o.pos[1] > 1.5).max_by_key(|o| {
            map.objects.iter().filter(|p| p.pos[1] == o.pos[1] && Vec2::new(p.pos[0] - o.pos[0], p.pos[2] - o.pos[2]).length() < 1.5).count()
        });
        let Some(o) = busiest else { return scenario.finish(&time, false, "no rooftop decorations".into()) };
        let (mut x, mut z, level) = (o.pos[0].floor() as i32, o.pos[2].floor() as i32, o.pos[1] as i32 - 1);
        while map.blocks.contains_key(&[x - 1, level, z]) {
            x -= 1;
        }
        while map.blocks.contains_key(&[x, level, z - 1]) {
            z -= 1;
        }
        player.pos = Vec3::new(x as f32 + 0.15, o.pos[1], z as f32 + 0.15);
        return;
    }
    let textures: Vec<_> = drawn.iter().filter_map(|m| materials.get(&m.0)?.base_color_texture.clone()).collect();
    let loaded = !textures.is_empty() && assets.is_loaded_with_dependencies(&assets.load::<Image>("tiles.png")) && textures.into_iter().all(|t| assets.is_loaded(&t));
    let t = scenario.clock(&time);
    if loaded && t > 0.5 || t > 10.0 {
        scenario.finish(&time, loaded, format!("on the busiest roof; textures loaded {loaded} after {t:.1} s"));
    }
}

/// perf: game seconds of editor idle (from 2 s), editor edits (to `PERF_EDITOR_END`), then play.
const PERF_EDITOR_EDITS: f32 = 4.0;
const PERF_EDITOR_END: f32 = 6.0;

/// The island tiled 2x2: four times the area, blocks, objects, cars and bays.
fn big_map() -> crate::map::Map {
    crate::map::Map::load(&crate::levels::Level::default().map).expect("assets/map.ron").tiled(2)
}

/// Wall-clock frame times per phase (fast mode runs uncapped, so these are real costs).
#[derive(Default)]
struct PerfTimes {
    last: Option<std::time::Instant>,
    idle: Vec<f32>,
    edits: Vec<f32>,
    play: Vec<f32>,
    frame: u32,
    /// Pairs checked per play frame (`grid::take_checks`).
    checks: Vec<usize>,
}

fn perf(
    time: Res<Time>,
    state: Res<State<AppState>>,
    mut scenario: ResMut<Scenario>,
    mut map: ResMut<MapRes>,
    ed: Option<Res<crate::editor::Editor>>,
    entities: Query<()>,
    mut t: Local<PerfTimes>,
) {
    let now = std::time::Instant::now();
    let dt = t.last.map_or(0.0, |l| (now - l).as_secs_f32() * 1000.0);
    t.last = Some(now);
    t.frame += 1;
    let clock = time.elapsed_secs();
    if *state.get() == AppState::Editor {
        if clock > PERF_EDITOR_EDITS && clock <= PERF_EDITOR_END {
            t.edits.push(dt);
            // a block on and off the top of the middle of the map, every 10 frames
            if t.frame % 10 == 0 && let Some(ed) = &ed {
                let k = [ed.focus.x.floor() as i32, 8, ed.focus.z.floor() as i32];
                if map.map.blocks.remove(&k).is_none() {
                    let b = map.map.blocks.values().next().copied().expect("a block");
                    map.map.blocks.insert(k, b);
                }
                map.generation += 1;
            }
        } else if clock > 2.0 {
            t.idle.push(dt);
        }
        return;
    }
    let play = scenario.clock(&time);
    let checks = crate::grid::take_checks();
    if play > 1.0 && play <= 11.0 {
        t.play.push(dt);
        t.checks.push(checks);
    }
    if play > 11.0 && scenario.result.is_none() {
        let stats = |v: &[f32]| (v.iter().sum::<f32>() / v.len().max(1) as f32, v.iter().copied().fold(0.0, f32::max));
        let ((im, iw), (em, ew), (pm, pw)) = (stats(&t.idle), stats(&t.edits), stats(&t.play));
        let m = &map.map;
        scenario.log(&format!("{} blocks, {} objects, {} cars, {} entities", m.blocks.len(), m.objects.len(), m.cars.len(), entities.iter().count()));
        scenario.log(&format!("editor idle: mean {im:.2} ms, worst {iw:.1} ms ({} frames)", t.idle.len()));
        scenario.log(&format!("editor edits: mean {em:.2} ms, worst {ew:.1} ms ({} frames)", t.edits.len()));
        let most = t.checks.iter().copied().max().unwrap_or(0);
        scenario.log(&format!("pairs checked per play frame (car-car, car-person): mean {}, most {most}", t.checks.iter().sum::<usize>() / t.checks.len().max(1)));
        scenario.log(&format!("play: mean {pm:.2} ms ({:.0} fps), worst {pw:.1} ms ({} frames)", 1000.0 / pm, t.play.len()));
        // ponytail: only a gross regression fails; the numbers are for reading
        let ok = pm < 100.0 && ew < 2000.0;
        scenario.finish(&time, ok, format!("play mean {pm:.2} ms, worst {pw:.1} ms; editor edit worst {ew:.1} ms"));
    }
}

/// A key typed on the keyboard: pressed and released.
fn type_key(keys: &mut MessageWriter<bevy::input::keyboard::KeyboardInput>, window: Entity, key_code: KeyCode, logical_key: bevy::input::keyboard::Key) {
    use bevy::input::{ButtonState, keyboard::{Key, KeyboardInput}};
    let text = if let Key::Character(c) = &logical_key { Some(c.clone()) } else { None };
    for state in [ButtonState::Pressed, ButtonState::Released] {
        keys.write(KeyboardInput { key_code, logical_key: logical_key.clone(), state, text: text.clone().filter(|_| state == ButtonState::Pressed), repeat: false, window });
    }
}

/// The character screen: pick a look and a name, Enter; open it again and Skip.
#[allow(clippy::too_many_arguments)]
fn character(
    mut commands: Commands,
    time: Res<Time>,
    virtual_time: Res<Time<bevy::time::Virtual>>,
    mut scenario: ResMut<Scenario>,
    mut select: ResMut<crate::character::CharacterSelect>,
    look: Res<crate::character::PlayerLook>,
    sprite: Res<crate::character::PlayerSprite>,
    images: Res<Assets<Image>>,
    materials: Res<Assets<StandardMaterial>>,
    screen: Query<(), With<crate::character::CharacterScreen>>,
    player: Single<&MeshMaterial3d<StandardMaterial>, With<Player>>,
    window: Single<Entity, With<bevy::window::PrimaryWindow>>,
    mut actions: MessageWriter<crate::character::Action>,
    mut keys: MessageWriter<bevy::input::keyboard::KeyboardInput>,
    mut test: Local<(u32, u32, u32)>,
) {
    use crate::character::{Action, CAPS, Field, PlayerLook, SHIRTS};
    use bevy::input::keyboard::Key;
    let (step, frames, total) = &mut *test;
    *frames += 1;
    *total += 1;
    let next = |s: &mut u32, f: &mut u32, to| (*s, *f) = (to, 0);
    if *total > 3000 {
        return scenario.finish(&time, false, format!("stuck at step {step}"));
    }
    let open = !screen.is_empty();
    let sheet = images.get(&sprite.sheet).and_then(|i| i.data.clone()).unwrap_or_default();
    // frame 0 of the sheet at (x, y) close to `rgb`
    let near = |x: usize, y: usize, rgb: [u8; 3]| {
        let p = &sheet[(y * 128 + x) * 4..][..4];
        p[3] >= 250 && (0..3).all(|c| p[c].abs_diff(rgb[c]) <= 12)
    };
    let worn = materials.get(&player.0).is_some_and(|m| m.base_color_texture.as_ref() == Some(&sprite.sheet));
    let picked = PlayerLook { body: 2, skin: 3, hair: 3, shirt: 1, cap: 2, name: "Alex".into() };
    match *step {
        // the screen is up, the game waits, the parts are loaded
        0 if open && virtual_time.is_paused() && *frames > 30 && sheet.chunks(4).any(|p| p[3] > 0) => {
            for (f, by) in [(Field::Body, 1), (Field::Skin, 3), (Field::Hair, 2), (Field::Shirt, 1), (Field::Cap, 1)] {
                actions.write(Action::Change(f, by));
            }
            for _ in 0..3 {
                type_key(&mut keys, *window, KeyCode::Backspace, Key::Backspace);
            }
            for (code, c) in [(KeyCode::KeyA, "A"), (KeyCode::KeyL, "l"), (KeyCode::KeyE, "e"), (KeyCode::KeyX, "x")] {
                type_key(&mut keys, *window, code, Key::Character(c.into()));
            }
            next(step, frames, 1);
        }
        1 if *frames > 10 => {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-character-screen.png"));
            next(step, frames, 2);
        }
        2 if *frames > 20 => {
            type_key(&mut keys, *window, KeyCode::Enter, Key::Enter);
            next(step, frames, 3);
        }
        3 if *frames > 5 => {
            let looks = near(10, 17, SHIRTS[1].1) && near(16, 16, CAPS[2].1.unwrap());
            scenario.log(&format!("after Enter: screen open {open}, paused {}, look {:?}, worn {worn}, sprite has the colours {looks}", virtual_time.is_paused(), *look));
            if open || virtual_time.is_paused() || *look != picked || !worn || !looks {
                next(step, frames, 6);
                return scenario.finish(&time, false, format!("picked look not applied: {:?}", *look));
            }
            select.pending = true;
            next(step, frames, 4);
        }
        4 if open => {
            actions.write(Action::Skip);
            next(step, frames, 5);
        }
        5 if *frames > 5 => {
            let looks = near(10, 17, SHIRTS[0].1) && near(16, 16, CAPS[1].1.unwrap());
            let ok = !open && !virtual_time.is_paused() && *look == PlayerLook::default() && look.name == "Sam" && worn && looks;
            scenario.finish(&time, ok, format!("picked {picked:?} and it was worn; Skip: look {:?}, sprite default {looks}, screen open {open}", *look));
            next(step, frames, 6);
        }
        _ => {}
    }
}

/// The title, the character screen over it, Play with the mouse, and the pause menu over the game.
#[allow(clippy::too_many_arguments)]
fn menu(
    mut commands: Commands,
    time: Res<Time<Real>>,
    game_time: Res<Time>,
    state: Res<State<AppState>>,
    mut scenario: ResMut<Scenario>,
    sprite: Res<crate::character::PlayerSprite>,
    images: Res<Assets<Image>>,
    menus: Query<&crate::menu::Menu>,
    lines: Query<(&crate::menu::Line, &UiGlobalTransform, &ComputedNode)>,
    screen: Query<(), With<crate::character::CharacterScreen>>,
    window: Single<Entity, With<bevy::window::PrimaryWindow>>,
    mut keys: MessageWriter<bevy::input::keyboard::KeyboardInput>,
    mut mouse: MessageWriter<bevy::window::WindowEvent>,
    mut test: Local<(u32, u32, f32)>,
) {
    use bevy::input::{ButtonState, keyboard::Key, mouse::MouseButtonInput};
    if scenario.started.is_none() || scenario.result.is_some() {
        return;
    }
    let (step, frames, total) = &mut *test;
    *frames += 1;
    *total += time.delta_secs();
    if *total > 20.0 {
        return scenario.finish(&game_time, false, format!("stuck at step {step}"));
    }
    let (title, play) = (*state.get() == AppState::Title, *state.get() == AppState::Play);
    let choosing = !screen.is_empty();
    let mut press = |code, key| type_key(&mut keys, *window, code, key);
    let mut shot = |name: &str| {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("target/scenario-menu-{name}.png")));
    };
    let done = match *step {
        // the map behind it drawn
        0 if title && !menus.is_empty() && *frames > 60 => {
            shot("title");
            true
        }
        // past "Load game" to "Choose player"
        1 if *frames == 6 || *frames == 12 => {
            press(KeyCode::ArrowDown, Key::ArrowDown);
            *frames == 12
        }
        2 if *frames > 5 => {
            press(KeyCode::Enter, Key::Enter);
            true
        }
        3 if title && choosing && *frames > 5 && images.get(&sprite.sheet).and_then(|i| i.data.as_ref()).is_some_and(|d| d.chunks(4).any(|p| p[3] > 0)) => {
            shot("player");
            true
        }
        4 if *frames > 5 => {
            press(KeyCode::Escape, Key::Escape);
            true
        }
        // the mouse onto the first line lights it, a click picks it
        5 if title && !choosing && *frames > 5 => {
            if let Some((_, at, node)) = lines.iter().find(|(l, ..)| l.0 == 0) {
                mouse.write(CursorMoved { window: *window, position: at.translation * node.inverse_scale_factor, delta: Some(Vec2::ONE) }.into());
            }
            true
        }
        6 if *frames > 5 && menus.iter().all(|m| m.selected == 0) => {
            for state in [ButtonState::Pressed, ButtonState::Released] {
                mouse.write(MouseButtonInput { button: MouseButton::Left, state, window: *window }.into());
            }
            true
        }
        7 if play && *frames > 60 => {
            press(KeyCode::Escape, Key::Escape);
            true
        }
        8 if play && !menus.is_empty() && *frames > 5 => {
            scenario.finish(&game_time, true, "title, choose player and pause with the keys, play with the mouse".into());
            true
        }
        _ => false,
    };
    if done {
        (*step, *frames) = (*step + 1, 0);
    }
}
