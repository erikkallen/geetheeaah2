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
//! `SCENARIOS` and register it in `ScenarioPlugin::build`. To test one feature, run it on a
//! small test map with nothing random in it (add it to `TEST_MAPS`) and place the people and
//! cars it needs with `vehicles::spawn_car` and `pedestrians::spawn_pedestrian`: faster, and
//! no passing car or stray pedestrian spoils the test.

use crate::AppState;
use crate::common::{Car, Dead, Health, PERSON_HEIGHT, PERSON_STEP, Pedestrian, Player, SpawnSettings, Wanted, Weapon, forward, right};
use crate::editor::{MapFile, MapRes};
use crate::map::CarSpawn;
use crate::pedestrians::spawn_pedestrian;
use crate::vehicles::spawn_car;
use crate::events::{Busted, ShotFired};
use crate::hud::{HudHealthIcon, HudSlot, HudSlotAmmo, HudSlotIcon, SLOT_SELECTED, icon_path};
use crate::map::Surface;
use crate::pedestrians::Panic;
use crate::police::{Officer, Police};
use crate::schedule::Stage;
use crate::traffic::CarAi;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

const SCENARIOS: [&str; 18] = [
    // 4 s of play: the player starts outdoors and most AI traffic moves
    "smoke",
    // 60 s of traffic in 10 s windows: share of AI cars moving, share of time on the road
    "traffic",
    // 180 s of traffic in 30 s windows: every window 90% of AI cars move, over 95% on the road
    "traffic-long",
    // half health, wanted 3 and a pistol: its icon and the health icon show on the HUD
    // (screenshot; the values are checked in checks::hud)
    "hud",
    // a car in front can't be punched; a pedestrian punched once falls and gets up; punched on,
    // they die after 3-5 punches and lie on the beaten sprite
    "punching",
    // one of each preset in assets/defs/decorations.json on open ground around the player: each
    // has a texture file that loads and gets drawn
    "decorations",
    // the generated map's busiest roof, its decorations drawn (screenshot; where they stand is
    // checked in checks::map_data)
    "decorations-map",
    // one AI car made to want a bay: in 90 s it pulls into a free one, stands lined up in it for 10-40 s,
    // pulls out and drives on along the road
    "parking-ai",
    // wanted 2, standing in a park away from the roads: officers get out and bust the player on
    // foot within 30 s
    "police-foot",
    // the island in the normal look (screenshot target/scenario-8bit-normal.png), then 8-bit:
    // nearly every texture shows other pixels; back to normal: all exactly as before; then
    // 8-bit again for the screenshot
    "8bit",
    // frame times on the island: 2 s idle in the editor, 2 s of editor edits (a block added and
    // removed every 10 frames), then 10 s of play. Prints mean and worst; fails only on a gross
    // regression. PERF_AI=0: nothing random spawned, to see what the AI costs
    "perf",
    // the same on a 4x map: the island tiled 2x2 (target/perf-big.ron, made at startup)
    "perf-big",
    // the same on the "town" test map (96x96 cells, nothing random spawned)
    "perf-town",
    // wanted 1 on the long road, an officer on foot 1.5 cells behind: walking away the gap
    // doesn't grow; running it does, out of their sight before the stamina is gone
    "outrun-foot",
    // running in a small circle: the stamina (and its HUD bar) runs dry after max / drain s,
    // then only walking with Shift held, running again once some is back; standing, it fills up
    "stamina",
    // a pedestrian fleeing 1.5 cells ahead on the long road: running after them, the player
    // catches up and punches them
    "catch",
    // onto a pistol and an SMG pickup: both in the weapon bar, the pistol still in hand; X to
    // the SMG and fire it (only its ammo goes down), 1 to the fists and punch a pedestrian (no
    // shots), the wheel to the pistol, Z back to the fists, 3 to the SMG: the HUD bar shows
    // fists, pistol and SMG, the SMG highlighted with its ammo
    "weapon-bar",
    // the character screen (screenshot target/scenario-character-screen.png): a look picked
    // with its buttons' actions and a name typed, Enter: the player's sprite has the look and
    // the name is kept; opened again, Skip gives the default look and "Sam"
    "character",
];

/// Slow scenarios still to be turned into tests in `cargo test` (src/checks) once the branches
/// changing traffic and walking are in; `tools/scenario.sh all` leaves them out, like `perf*`.
#[allow(dead_code)]
const PENDING: [&str; 9] = ["traffic", "traffic-long", "parking-ai", "punching", "police-foot", "outrun-foot", "stamina", "catch", "weapon-bar"];

/// Scenarios that run on a test map, `assets/maps/test/<map>.ron` (made by
/// tools/gen_test_maps.py), with nothing random spawned (`SpawnSettings::none`). The others
/// run on the island with everything, like the game.
const TEST_MAPS: &[(&str, &str)] = &[
    ("hud", "plain"),
    ("punching", "plain"),
    ("decorations", "plain"),
    ("police-foot", "plain"),
    ("perf-town", "town"),
    ("outrun-foot", "strip"),
    ("stamina", "plain"),
    ("catch", "strip"),
    ("weapon-bar", "plain"),
    ("character", "plain"),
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
        if name == "character" {
            app.insert_resource(crate::character::CharacterSelect { pending: true });
        }
        app.insert_resource(Scenario { name, started: None, result: None })
            .add_systems(Update, start_play.run_if(in_state(AppState::Editor)))
            // presses keys before the weapon bar reads them
            .add_systems(Update, weapon_bar.run_if(is("weapon-bar")).run_if(in_state(AppState::Play)).before(Stage::Input))
            .add_systems(
                Update,
                (outrun_foot.run_if(is("outrun-foot")), stamina.run_if(is("stamina")), catch.run_if(is("catch")))
                    .after(Stage::Presentation)
                    .before(wrap_up)
                    .run_if(in_state(AppState::Play)),
            )
            .add_systems(Update, character.run_if(is("character")).run_if(in_state(AppState::Play)).after(Stage::Presentation).before(wrap_up))
            .add_systems(
                Update,
                (
                    smoke.run_if(is("smoke")),
                    traffic.run_if(|s: Res<Scenario>| s.name.starts_with("traffic")),
                    hud.run_if(is("hud")),
                    punching.run_if(is("punching")),
                    decorations.run_if(is("decorations")),
                    decorations_map.run_if(is("decorations-map")),
                    police_foot.run_if(is("police-foot")),
                    eight_bit.run_if(is("8bit")),
                    parking_ai.run_if(is("parking-ai")),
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
        next.set(AppState::Play);
    }
}

/// The verdict's screenshot: 0 none yet, 1 saved (`save_to_disk` writes it first), 2 black
/// or one colour (nothing drawn yet: shaders still compiling), take another.
static SHOT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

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
            // more than one colour: not just black or the clear colour
            let drawn = c.image.data.as_ref().is_some_and(|d| d.chunks(4).any(|p| p[..3] != d[..3]));
            SHOT.store(if drawn { 1 } else { 2 }, Relaxed);
        });
    }
    // ponytail: gives up on a drawn screenshot after 10 s
    if SHOT.load(Relaxed) == 1 || time.elapsed_secs() - at > 10.0 {
        exit.write(if *pass { AppExit::Success } else { AppExit::from_code(1) });
    }
}

/// AI cars that moved more than a cell since the last call (or are parking in a bay on
/// purpose); resets the starting points.
fn moved(cars: &Query<(Entity, &Car, Option<&CarAi>)>, last: &mut Vec<(Entity, Vec2)>) -> (usize, usize) {
    let moved = last.iter().filter(|(e, from)| cars.get(*e).is_ok_and(|(_, c, ai)| c.pos.xz().distance(*from) > 1.0 || ai.is_some_and(|a| a.parking()))).count();
    let total = last.len();
    *last = cars.iter().filter(|(_, _, ai)| ai.is_some()).map(|(e, c, _)| (e, c.pos.xz())).collect();
    (moved, total)
}

fn smoke(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    player: Query<&Player>,
    cars: Query<(Entity, &Car, Option<&CarAi>)>,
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

fn traffic(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    cars: Query<(Entity, &Car, Option<&CarAi>)>,
    mut last: Local<Vec<(Entity, Vec2)>>,
    mut window: Local<u32>,
    mut on_road: Local<(u32, u32)>,
    mut failed: Local<bool>,
) {
    let long = scenario.name == "traffic-long";
    let span = if long { 30 } else { 10 };
    if last.is_empty() {
        moved(&cars, &mut last);
        return;
    }
    for (_, c, ai) in &cars {
        if ai.is_some_and(|a| !a.parking()) {
            on_road.1 += 1;
            on_road.0 += map.map.surface_at(c.pos.x, c.pos.y, c.pos.z, 0.3, 0.2).is_some_and(|s| s.drivable()) as u32;
        }
    }
    if scenario.clock(&time) > ((*window + 1) * span) as f32 {
        *window += 1;
        let (m, n) = moved(&cars, &mut last);
        let road = 100.0 * on_road.0 as f32 / on_road.1.max(1) as f32;
        scenario.log(&format!("{}-{} s: {m}/{n} AI cars moving, {road:.1}% of the time on the road", (*window - 1) * span, *window * span));
        *on_road = (0, 0);
        *failed |= m * 10 < n * 9 || road <= 95.0;
        if *window == 6 && long {
            scenario.finish(&time, !*failed, "every window needs 90% of AI cars moving and over 95% on the road".into());
        } else if *window == 6 {
            scenario.finish(&time, m * 10 >= n * 7, format!("last window {m}/{n} moving (needs 70%)"));
        }
    }
}

/// The HUD with half health, wanted 3 and a pistol, for the screenshot: done once the pistol
/// and health icons and the map's tiles are loaded and shown (the values are checked in
/// `checks::hud`).
#[allow(clippy::too_many_arguments)]
fn hud(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut wanted: ResMut<Wanted>,
    mut player: Single<(Entity, &mut Health), With<Player>>,
    slots: Query<(&HudSlot, &BackgroundColor, &Children)>,
    slot_icons: Query<(&ImageNode, &InheritedVisibility), With<HudSlotIcon>>,
    health_icon: Single<(&ImageNode, &InheritedVisibility), With<HudHealthIcon>>,
    assets: Res<AssetServer>,
    images: Res<Assets<Image>>,
    mut started: Local<bool>,
) {
    // an icon is right when it is visible and shows that texture, loaded
    let icon_ok = |(image, vis): (&ImageNode, &InheritedVisibility), name: &str| {
        vis.get() && image.image == assets.load::<Image>(icon_path(name)) && images.contains(&image.image)
    };
    let held = slots.iter().find(|(_, bg, _)| bg.0 == SLOT_SELECTED).map(|(_, _, c)| c);
    let held_icon = held.and_then(|c| c.iter().find_map(|e| slot_icons.get(e).ok()));
    let (pistol_icon, health_icon) = (held_icon.is_some_and(|i| icon_ok(i, "icon_pistol")), icon_ok(*health_icon, "icon_health"));
    let loaded = pistol_icon && health_icon && assets.is_loaded_with_dependencies(&assets.load::<Image>("tiles.png"));
    if !*started {
        *started = true;
        let (e, h) = &mut *player;
        h.hp = h.max / 2.0;
        wanted.level = 3;
        commands.entity(*e).insert(Weapon { kind: "pistol".into(), ammo: 12 });
    } else if loaded || scenario.clock(&time) > SETTLE {
        let t = scenario.clock(&time);
        scenario.finish(&time, loaded, format!("pistol icon {pistol_icon}, health icon {health_icon} after {t:.1} s"));
    }
}

/// Seconds at most before the hud scenario checks, if the textures it waits for don't load.
const SETTLE: f32 = 10.0;

/// Fire (Left Ctrl) at a target in front of the player: `dist` ahead, along the first of the
/// four directions with no wall that close. The heading, or `None` if walls are everywhere.
fn clear_heading(map: &crate::map::Map, p: &Player, dist: f32) -> Option<f32> {
    let hand = p.pos + Vec3::Y * crate::weapons::HAND_HEIGHT;
    (0..4).map(|i| i as f32 * std::f32::consts::FRAC_PI_2).find(|&h| crate::weapons::wall_distance(map, hand, forward(h), dist + 0.5) > dist + 0.4)
}

/// Steps of the punching scenario.
#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Punch {
    #[default]
    Settle,
    AtCar,
    Once,
    GettingUp,
    ToDeath,
}

/// What the punching scenario tracks: the target, punches landed on it, when the step began.
#[derive(Default)]
struct PunchTest {
    step: Punch,
    heading: f32,
    car: Option<Entity>,
    ped: Option<Entity>,
    punches: u32,
    since: f32,
}

#[allow(clippy::too_many_arguments)]
fn punching(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    assets: Res<AssetServer>,
    materials: Res<Assets<StandardMaterial>>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut player: Single<&mut Player>,
    mut pedestrians: Query<(Entity, &mut Pedestrian, &Health, Has<Dead>, Has<crate::pedestrians::Down>, &MeshMaterial3d<StandardMaterial>)>,
    mut cars: Query<(Entity, &mut Car, &Health)>,
    mut punched: MessageReader<crate::events::Punched>,
    mut test: Local<PunchTest>,
) {
    let t = scenario.clock(&time);
    if t > 40.0 {
        return scenario.finish(&time, false, format!("stuck at {:?} after {} punches", test.step, test.punches));
    }
    let landed: Vec<Entity> = punched.read().map(|p| p.target).collect();
    test.punches += landed.iter().filter(|&&e| Some(e) == test.ped).count() as u32;
    // one press per punch: press, and let go the next frame
    let punch = |keys: &mut ButtonInput<KeyCode>| {
        if keys.pressed(crate::weapons::FIRE_KEY) {
            keys.release(crate::weapons::FIRE_KEY);
        } else {
            keys.press(crate::weapons::FIRE_KEY);
        }
    };
    let fwd = forward(test.heading);
    let ahead = |p: &Player, d: f32| p.pos + Vec3::new(fwd.x, 0.0, fwd.y) * d;
    let since = t - test.since;
    match test.step {
        Punch::Settle if test.car.is_none() => {
            // a parked car and a pedestrian a few cells away; the steps below move them into place
            let car = CarSpawn { pos: (player.pos + Vec3::X * 3.0).into(), angle: 0.0, sprite: "car_red".into(), parked: true, driver: false };
            test.car = Some(spawn_car(&mut commands, car));
            test.ped = Some(spawn_pedestrian(&mut commands, player.pos - Vec3::X * 3.0, 0.0));
        }
        Punch::Settle => {
            let Some(h) = clear_heading(&map.map, &player, 1.0) else {
                return scenario.finish(&time, false, "walls all around the player".into());
            };
            test.heading = h;
            player.heading = h;
            (test.step, test.since) = (Punch::AtCar, t);
        }
        Punch::AtCar => {
            let Some((_, mut car, h)) = test.car.and_then(|e| cars.get_mut(e).ok()) else {
                return scenario.finish(&time, false, "no car".into());
            };
            // side on, its near side just in front of the player
            (car.pos, car.heading, car.vel, car.input) = (ahead(&player, 0.12 + car.half.y), test.heading + std::f32::consts::FRAC_PI_2, Vec2::ZERO, default());
            if since < 1.5 {
                return punch(&mut keys);
            }
            keys.release(crate::weapons::FIRE_KEY);
            if !landed.is_empty() || h.hp < h.max {
                return scenario.finish(&time, false, format!("the car got punched (hp {}/{})", h.hp, h.max));
            }
            scenario.log("the car in front wasn't hurt");
            car.pos += Vec3::new(fwd.x, 0.0, fwd.y) * 3.0; // out of the way
            (test.step, test.since) = (Punch::Once, t);
        }
        Punch::Once | Punch::ToDeath => {
            let Some((_, mut ped, h, dead, down, mat)) = test.ped.and_then(|e| pedestrians.get_mut(e).ok()) else {
                return scenario.finish(&time, false, "no pedestrian".into());
            };
            if dead {
                keys.release(crate::weapons::FIRE_KEY);
                let path = materials.get(&mat.0).and_then(|m| m.base_color_texture.as_ref()).and_then(|t| assets.get_path(t)).map(|p| p.to_string()).unwrap_or_default();
                let ok = (3..=5).contains(&test.punches) && test.punches as f32 == h.max && path.ends_with("_beaten.png");
                return scenario.finish(&time, ok, format!("dead after {} punches (health {}), lying on {path}", test.punches, h.max));
            }
            if test.step == Punch::Once && down {
                keys.release(crate::weapons::FIRE_KEY);
                scenario.log(&format!("one punch: down (hp {}/{})", h.hp, h.max));
                (test.step, test.since) = (Punch::GettingUp, t);
                return;
            }
            if !down {
                ped.pos = ahead(&player, 0.25).with_y(player.pos.y);
            }
            punch(&mut keys);
        }
        Punch::GettingUp => {
            let Some((_, _, _, _, down, _)) = test.ped.and_then(|e| pedestrians.get(e).ok()) else { return };
            if !down {
                scenario.log(&format!("got up after {since:.1} s"));
                (test.step, test.since) = (Punch::ToDeath, t);
            } else if since > 6.0 {
                return scenario.finish(&time, false, "still down after 6 s".into());
            }
        }
    }
}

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
        let text = std::fs::read_to_string("assets/defs/decorations.json").unwrap_or_default();
        let defs = match crate::defs::Defs::parse_all([("decorations.json", text.as_str())]) {
            Ok(d) if !d.objects.is_empty() => d,
            other => return scenario.finish(&time, false, format!("decorations.json: {:?}", other.err())),
        };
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
            let pos = at + Vec3::new((i % 6) as f32 * 0.6 - 1.5, 0.0, (i / 6) as f32 * 0.6 - 1.0);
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

/// The open ground cell (sky above) on the player's level nearest to them with no road within
/// 3 cells: a park where police cars can't drive up.
fn park_near(map: &crate::map::Map, at: Vec3) -> Option<Vec3> {
    let y = at.y.round() as i32 - 1;
    let road = |x: i32, z: i32| map.blocks.get(&[x, y, z]).is_some_and(|b| b.surface.drivable());
    map.blocks
        .iter()
        .filter(|&(&[x, by, z], b)| {
            by == y
                && b.surface == Surface::Ground
                && (by + 1..by + 16).all(|l| !map.blocks.contains_key(&[x, l, z]))
                && (-3..=3).all(|dx| (-3..=3).all(|dz| !road(x + dx, z + dz)))
        })
        .filter_map(|(k, _)| {
            let p = Vec3::new(k[0] as f32 + 0.5, k[1] as f32 + 1.0, k[2] as f32 + 0.5);
            Some(p.with_y(map.ground_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP)?))
        })
        .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
}

#[allow(clippy::too_many_arguments)]
fn police_foot(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut wanted: ResMut<Wanted>,
    mut events: MessageReader<Busted>,
    mut player: Single<&mut Player>,
    officers: Query<&Pedestrian, (With<Officer>, Without<Dead>)>,
    mut last: Local<Option<Vec3>>,
) {
    let Some(was) = *last else {
        let Some(park) = park_near(&map.map, player.pos) else {
            return scenario.finish(&time, false, "no park near the player".into());
        };
        wanted.level = 2;
        player.pos = park;
        *last = Some(park);
        scenario.log(&format!("standing in a park at {park:.1}"));
        return;
    };
    let t = scenario.clock(&time);
    if events.read().count() > 0 {
        // where the player stood before being sent home
        let by_officer = officers.iter().any(|o| o.pos.xz().distance(was.xz()) < 0.5);
        return scenario.finish(&time, by_officer, format!("busted after {t:.1} s, by an officer on foot: {by_officer}"));
    }
    *last = Some(player.pos);
    if t > 30.0 {
        scenario.finish(&time, false, format!("not busted in 30 s ({} officers on foot)", officers.iter().count()));
    }
}

/// Hash of the pixels of each image with an 8-bit counterpart.
fn texture_hashes(assets: &AssetServer, images: &Assets<Image>) -> std::collections::HashMap<AssetId<Image>, u64> {
    use std::hash::{Hash, Hasher};
    images
        .iter()
        .filter(|(id, _)| assets.get_path(*id).is_some_and(|p| crate::graphics::eight_bit_path(&p.path().to_string_lossy()).is_some()))
        .map(|(id, image)| {
            let mut h = std::hash::DefaultHasher::new();
            image.data.hash(&mut h);
            (id, h.finish())
        })
        .collect()
}

fn eight_bit(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    assets: Res<AssetServer>,
    images: Res<Assets<Image>>,
    mut graphics: ResMut<crate::graphics::Graphics>,
    swap: Res<crate::graphics::Swap>,
    mut step: Local<(u32, f32, std::collections::HashMap<AssetId<Image>, u64>)>,
) {
    let (step, since, before) = &mut *step;
    let clock = scenario.clock(&time);
    if clock > 60.0 {
        return scenario.finish(&time, false, format!("stuck at step {step}, swapped/pending {:?}", swap.counts()));
    }
    let changed = |before: &std::collections::HashMap<AssetId<Image>, u64>| {
        let now = texture_hashes(&assets, &images);
        before.iter().filter(|(id, h)| now.get(*id).is_some_and(|n| n != *h)).count()
    };
    match *step {
        // the textures around the player loaded: hash them, normal screenshot
        0 if clock > 3.0 && assets.is_loaded_with_dependencies(&assets.load::<Image>("tiles.png")) => {
            *before = texture_hashes(&assets, &images);
            scenario.log(&format!("{} textures loaded", before.len()));
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-8bit-normal.png"));
            (*step, *since) = (1, clock);
        }
        1 if clock > *since + 0.5 => {
            graphics.eight_bit = true;
            *step = 2;
        }
        2 | 4 if swap.counts().1 == 0 && swap.counts().0 > 0 => {
            let (n, total) = (changed(before), before.len());
            scenario.log(&format!("8-bit: {n}/{total} textures changed, {} swapped", swap.counts().0));
            if total < 20 || n * 100 < total * 95 {
                return scenario.finish(&time, false, format!("8-bit: only {n}/{total} textures changed"));
            }
            if *step == 4 {
                *step = 5;
                return scenario.finish(&time, true, format!("8-bit: {n}/{total} textures changed; back to normal restored them all"));
            }
            graphics.eight_bit = false;
            *step = 3;
        }
        3 if swap.counts() == (0, 0) => {
            let n = changed(before);
            scenario.log(&format!("normal again: {n} textures differ from before"));
            if n > 0 {
                return scenario.finish(&time, false, format!("back to normal: {n} textures not restored"));
            }
            graphics.eight_bit = true;
            *step = 4;
        }
        _ => {}
    }
}

/// perf: game seconds of editor idle (from 2 s), editor edits (to `PERF_EDITOR_END`), then play.
const PERF_EDITOR_EDITS: f32 = 4.0;
const PERF_EDITOR_END: f32 = 6.0;

/// The island tiled 2x2: four times the area, blocks, objects, cars and bays.
fn big_map() -> crate::map::Map {
    crate::map::Map::load(crate::editor::MAP_FILE).expect("assets/map.ron").tiled(2)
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

/// The parking-ai scenario's car, and where and when it parked and left.
#[derive(Default)]
struct ParkingAiTest {
    car: Option<Entity>,
    parked: Option<(Vec2, f32)>,
    /// Checked it stands in a bay; took the screenshot.
    checked: bool,
    shot: bool,
    left: Option<(Vec2, f32)>,
}

fn parking_ai(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut player: Single<&mut Player>,
    mut cars: Query<(Entity, &Car, Option<&mut CarAi>)>,
    mut test: Local<ParkingAiTest>,
) {
    use crate::parking::bay_at;
    let map = &map.map;
    let now = scenario.clock(&time);
    // a car that fits a bay (not a truck), best one with a bay beside its lane a little ahead
    let bay_ahead = |c: &Car| {
        map.parking.iter().any(|b| {
            let rel = Vec2::new(b.pos[0], b.pos[2]) - c.pos.xz();
            (2.5..6.0).contains(&rel.dot(forward(c.heading))) && (0.3..0.8).contains(&rel.dot(right(c.heading)))
        })
    };
    let fits: Vec<(Entity, bool)> = cars.iter().filter(|(_, c, ai)| ai.is_some() && c.half.x < 0.3).map(|(e, c, _)| (e, bay_ahead(c))).collect();
    let Some(e) = test.car.or_else(|| fits.iter().find(|f| f.1).or(fits.first()).map(|f| f.0)) else {
        return scenario.finish(&time, false, "no AI car".into());
    };
    if test.car.is_none() {
        scenario.log(&format!("following car {e}"));
    }
    test.car = Some(e);
    let Ok((_, c, Some(mut ai))) = cars.get_mut(e) else {
        return scenario.finish(&time, false, "the car lost its driver".into());
    };
    let pos = c.pos.xz();
    match (test.parked, test.left) {
        (None, _) => {
            ai.want_bay();
            if ai.parked() {
                test.parked = Some((pos, now));
            } else if now > 90.0 {
                scenario.finish(&time, false, "not parked after 90 s".into());
            }
        }
        (Some((at, since)), None) => {
            // a second to come to a standstill; then lined up in a bay, and standing still
            if !test.checked && now - since > 1.0 {
                test.checked = true;
                let Some(b) = bay_at(map, pos) else {
                    return scenario.finish(&time, false, format!("parked at {pos}, not in a bay"));
                };
                let (centre, off) = (Vec2::new(b.pos[0], b.pos[2]), (c.heading - b.angle).sin().abs());
                scenario.log(&format!("parked after {since:.1} s, {:.3} from the bay's centre, {:.1} degrees off its line", pos.distance(centre), off.asin().to_degrees()));
                if off > 0.05 {
                    return scenario.finish(&time, false, "not lined up with the bay".into());
                }
                test.parked = Some((pos, since));
                // stand on the sidewalk beside the bay (away from the road) for the screenshots
                let side = right(b.angle) * 0.5;
                let spot = [centre + side, centre - side].into_iter().find(|p| !map.surface_at(p.x, b.pos[1], p.y, 0.3, 0.2).is_some_and(|s| s.drivable()));
                if let Some(p) = spot {
                    player.pos = Vec3::new(p.x, b.pos[1], p.y);
                }
                return;
            }
            if test.checked && !test.shot && now - since > 2.0 {
                test.shot = true;
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-parking-ai-parked.png"));
            }
            if ai.parked() {
                if test.checked && pos.distance(at) > 0.05 {
                    return scenario.finish(&time, false, format!("moved {:.2} while parked", pos.distance(at)));
                }
                if now - since > 45.0 {
                    return scenario.finish(&time, false, "still parked after 45 s".into());
                }
            } else {
                scenario.log(&format!("pulling out after {:.1} s", now - since));
                if now - since < 9.5 || !test.checked {
                    return scenario.finish(&time, false, "left the bay too soon".into());
                }
                test.left = Some((pos, now));
            }
        }
        (Some((at, _)), Some((_, out_at))) => {
            let on_road = map.surface_at(c.pos.x, c.pos.y, c.pos.z, 0.3, 0.2).is_some_and(|s| s.drivable());
            if !ai.parking() && on_road && pos.distance(at) > 3.0 {
                return scenario.finish(&time, true, format!("parked, left and {:.1} cells on along the road {:.1} s after pulling out", pos.distance(at), now - out_at));
            }
            if now - out_at > 20.0 {
                scenario.finish(&time, false, format!("20 s after pulling out: {:.1} cells from the bay, on the road: {on_road}", pos.distance(at)));
            }
        }
    }
}

/// Where the stamina scenarios start on the long road (strip): beside it, facing east.
const STRIP_START: Vec3 = Vec3::new(20.5, 1.0, 1.5);

#[derive(Default)]
struct Outrun {
    step: u32,
    since: f32,
    officer: Option<Entity>,
    /// Widest gap while walking.
    walk_gap: f32,
}

/// Walk away from an officer on foot (the gap stays), then run (it grows out of sight).
#[allow(clippy::too_many_arguments)]
fn outrun_foot(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut wanted: ResMut<Wanted>,
    mut busted: MessageReader<Busted>,
    player: Single<(&mut Player, &crate::player::Stamina)>,
    officers: Query<&Pedestrian, With<Officer>>,
    mut test: Local<Outrun>,
) {
    let t = scenario.clock(&time);
    let (mut p, stamina) = player.into_inner();
    if busted.read().count() > 0 {
        return scenario.finish(&time, false, format!("busted at step {} after {t:.1} s", test.step));
    }
    let east = std::f32::consts::FRAC_PI_2;
    if test.step == 0 {
        let cop = spawn_car(&mut commands, CarSpawn { pos: (STRIP_START - Vec3::X * 10.0 + Vec3::Z * 2.0).into(), angle: east, sprite: "police_car".into(), parked: true, driver: false });
        commands.entity(cop).insert(Police::default());
        test.officer = Some(crate::police::spawn_officer(&mut commands, STRIP_START - Vec3::X * 1.5, east, cop));
        (p.pos, p.heading, wanted.level) = (STRIP_START, east, 1);
        keys.press(KeyCode::KeyW);
        (test.step, test.since) = (1, t);
        scenario.log("wanted 1, an officer on foot 1.5 cells behind: walking east");
        return;
    }
    let Some(o) = test.officer.and_then(|e| officers.get(e).ok()) else { return };
    let gap = p.pos.x - o.pos.x;
    let since = t - test.since;
    match test.step {
        1 => {
            test.walk_gap = test.walk_gap.max(gap);
            if since > 8.0 {
                scenario.log(&format!("walked 8 s: gap {gap:.2}, at most {:.2}", test.walk_gap));
                if test.walk_gap > 1.8 {
                    return scenario.finish(&time, false, format!("got away walking: gap up to {:.2}", test.walk_gap));
                }
                keys.press(KeyCode::ShiftLeft);
                (test.step, test.since) = (2, t);
            }
        }
        _ => {
            if gap > crate::police::SIGHT + 0.5 {
                keys.release_all();
                let ok = stamina.left < stamina.max;
                return scenario.finish(&time, ok, format!("ran {since:.1} s: {gap:.1} cells ahead, out of sight (stamina {:.0}/{:.0})", stamina.left, stamina.max));
            }
            if since > 20.0 {
                scenario.finish(&time, false, format!("still only {gap:.1} cells ahead after 20 s of running (stamina {:.0})", stamina.left));
            }
        }
    }
}

#[derive(Default)]
struct StaminaTest {
    step: u32,
    since: f32,
    last: Option<Vec3>,
    /// Path walked and seconds since the speed was last measured.
    path: f32,
    window: f32,
}

/// Run in a small circle until the stamina is gone; walk; run again; stand until it is full.
#[allow(clippy::too_many_arguments)]
fn stamina(
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    defs: Res<crate::player::StaminaDefs>,
    player: Single<(&mut Player, &crate::player::Stamina)>,
    hud: Single<&Node, With<crate::hud::HudStamina>>,
    mut test: Local<StaminaTest>,
) {
    use crate::common::{RUN_SPEED, WALK_SPEED};
    let t = scenario.clock(&time);
    let (mut p, s) = player.into_inner();
    let n = defs.player;
    if t > 60.0 {
        return scenario.finish(&time, false, format!("stuck at step {} (stamina {:.0})", test.step, s.left));
    }
    // the speed over the last half second (the circle is wide enough for steps to be straight)
    let step = test.last.map_or(0.0, |l| l.xz().distance(p.pos.xz()));
    test.last = Some(p.pos);
    test.path += step;
    test.window += time.delta_secs();
    let speed = (test.window >= 0.5).then(|| {
        let v = test.path / test.window;
        (test.path, test.window) = (0.0, 0.0);
        v
    });
    let since = t - test.since;
    let bar = match hud.width {
        Val::Percent(w) => w,
        _ => -1.0,
    };
    match test.step {
        0 => {
            p.pos = Vec3::new(8.5, 1.0, 8.5);
            (test.last, test.path, test.window) = (Some(p.pos), 0.0, 0.0);
            keys.press(KeyCode::KeyW);
            keys.press(KeyCode::ShiftLeft);
            keys.press(KeyCode::KeyA);
            (test.step, test.since) = (1, t);
            scenario.log("running in a circle");
        }
        1 => {
            if let Some(v) = speed.filter(|_| since < 3.0 && !s.spent)
                && (v - RUN_SPEED).abs() > 0.1
            {
                return scenario.finish(&time, false, format!("running at {v:.2}, not {RUN_SPEED}"));
            }
            if s.spent {
                let expected = n.max / n.drain;
                scenario.log(&format!("stamina gone after {since:.1} s of running (expected {expected:.1}); bar {bar:.0}%"));
                if (since - expected).abs() > 0.5 || bar > 1.0 {
                    return scenario.finish(&time, false, format!("ran {since:.1} s, expected {expected:.1}; bar {bar:.0}%"));
                }
                (test.step, test.since) = (2, t);
                (test.path, test.window) = (0.0, 0.0);
            }
        }
        2 => {
            // Shift still held: walking only, until `run_again` is back
            if let Some(v) = speed.filter(|_| s.spent)
                && (v - WALK_SPEED).abs() > 0.1
            {
                return scenario.finish(&time, false, format!("out of stamina but going {v:.2}, not {WALK_SPEED}"));
            }
            if !s.spent {
                let expected = n.run_again / n.regen;
                scenario.log(&format!("running again after {since:.1} s (expected {expected:.1})"));
                if (since - expected).abs() > 0.5 {
                    return scenario.finish(&time, false, format!("ran again after {since:.1} s, expected {expected:.1}"));
                }
                keys.release_all();
                (test.step, test.since) = (3, t);
            }
        }
        _ => {
            if s.left >= s.max {
                let expected = (n.max - n.run_again) / n.regen;
                let ok = (since - expected).abs() < 1.0 && (bar - 100.0).abs() < 0.01;
                return scenario.finish(&time, ok, format!("standing: full again after {since:.1} s (expected about {expected:.1}), bar {bar:.0}%"));
            }
            if since > 30.0 {
                scenario.finish(&time, false, format!("standing 30 s: stamina only {:.0}", s.left));
            }
        }
    }
}

/// Run after a fleeing pedestrian (holding the punch key) until a punch lands on them.
#[allow(clippy::too_many_arguments)]
fn catch(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut punched: MessageReader<crate::events::Punched>,
    player: Single<(&mut Player, &crate::player::Stamina)>,
    pedestrians: Query<&Pedestrian>,
    mut test: Local<(Option<Entity>, f32)>,
) {
    let t = scenario.clock(&time);
    let (mut p, s) = player.into_inner();
    let Some(ped) = test.0 else {
        let east = std::f32::consts::FRAC_PI_2;
        (p.pos, p.heading) = (STRIP_START, east);
        let e = spawn_pedestrian(&mut commands, STRIP_START + Vec3::X * 1.5, east);
        commands.entity(e).insert(Panic { from: STRIP_START.xz(), left: 60.0 });
        *test = (Some(e), t);
        keys.press(KeyCode::KeyW);
        keys.press(KeyCode::ShiftLeft);
        keys.press(crate::weapons::FIRE_KEY);
        scenario.log("a pedestrian flees 1.5 cells ahead: running after them");
        return;
    };
    let since = t - test.1;
    let gap = pedestrians.get(ped).map_or(f32::NAN, |o| o.pos.xz().distance(p.pos.xz()));
    if punched.read().any(|h| h.target == ped) {
        keys.release_all();
        return scenario.finish(&time, true, format!("caught and punched after {since:.1} s of running (stamina {:.0}/{:.0})", s.left, s.max));
    }
    if since > 15.0 {
        scenario.finish(&time, false, format!("not caught in 15 s: {gap:.2} cells ahead (stamina {:.0})", s.left));
    }
}

#[derive(Default, Debug, PartialEq, Clone, Copy)]
enum BarStep {
    #[default]
    Settle,
    Pistol,
    Smg,
    Next,
    Fire,
    Fists,
    Punch,
    Wheel,
    Back,
    Hud,
}

#[derive(Default)]
struct BarTest {
    step: BarStep,
    since: f32,
    start: Vec3,
    heading: f32,
    ped: Option<Entity>,
    shots: u32,
    ammo: (u32, u32),
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn weapon_bar(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut scroll: ResMut<bevy::input::mouse::AccumulatedMouseScroll>,
    mut player: Single<(&mut Player, Option<&Weapon>, Option<&crate::weapons::WeaponBar>)>,
    mut pedestrians: Query<&mut Pedestrian>,
    slots: Query<(&HudSlot, &Node, &BackgroundColor, &Children)>,
    slot_icons: Query<&ImageNode, With<HudSlotIcon>>,
    slot_ammo: Query<&Text, With<HudSlotAmmo>>,
    assets: Res<AssetServer>,
    mut shots: MessageReader<ShotFired>,
    mut punched: MessageReader<crate::events::Punched>,
    mut test: Local<BarTest>,
) {
    use crate::weapons::{FIRE_KEY, NEXT_KEY, PREV_KEY, SLOT_KEYS};
    let t = scenario.clock(&time);
    if scenario.result.is_some() {
        return;
    }
    if t > 30.0 {
        keys.release_all();
        return scenario.finish(&time, false, format!("stuck at {:?}", test.step));
    }
    test.shots += shots.read().count() as u32;
    let hit = punched.read().any(|p| Some(p.target) == test.ped);
    let since = t - test.since;
    let (p, weapon, bar) = &mut *player;
    let kind = weapon.map(|w| w.kind.as_str());
    let carried = bar.map_or(0, |b| b.guns.len());
    let gun_ammo = |k: &str| bar.and_then(|b| b.guns.iter().find(|g| g.kind == k)).map_or(0, |g| g.ammo);
    let fwd = forward(test.heading);
    match test.step {
        BarStep::Settle if t > 0.5 => {
            test.start = p.pos;
            let Some(gun) = map.map.objects.iter().find(|o| o.sprite == "gun_pistol") else {
                return scenario.finish(&time, false, "no gun_pistol pickup on the map".into());
            };
            p.pos = Vec3::from(gun.pos);
            (test.step, test.since) = (BarStep::Pistol, t);
        }
        BarStep::Pistol if kind == Some("pistol") => {
            let Some(gun) = map.map.objects.iter().find(|o| o.sprite == "gun_smg") else {
                return scenario.finish(&time, false, "no gun_smg pickup on the map".into());
            };
            p.pos = Vec3::from(gun.pos);
            (test.step, test.since) = (BarStep::Smg, t);
        }
        BarStep::Smg if carried == 2 => {
            if kind != Some("pistol") {
                return scenario.finish(&time, false, format!("the SMG pickup put {kind:?} in hand instead of keeping the pistol"));
            }
            scenario.log("both guns in the bar, the pistol still in hand");
            p.pos = test.start;
            let Some(h) = clear_heading(&map.map, p, 1.0) else {
                return scenario.finish(&time, false, "walls all around the start".into());
            };
            (test.heading, p.heading) = (h, h);
            keys.press(NEXT_KEY);
            (test.step, test.since) = (BarStep::Next, t);
        }
        BarStep::Next => {
            keys.release(NEXT_KEY);
            if kind == Some("smg") {
                test.ammo = (gun_ammo("pistol"), gun_ammo("smg"));
                test.shots = 0;
                keys.press(FIRE_KEY);
                (test.step, test.since) = (BarStep::Fire, t);
            } else if since > 1.0 {
                return scenario.finish(&time, false, format!("{NEXT_KEY:?} left {kind:?} in hand"));
            }
        }
        BarStep::Fire if since > 0.5 => {
            keys.release(FIRE_KEY);
            let (pistol, smg) = (gun_ammo("pistol"), gun_ammo("smg"));
            scenario.log(&format!("{} SMG shots: ammo pistol {} -> {pistol}, SMG {} -> {smg}", test.shots, test.ammo.0, test.ammo.1));
            if test.shots == 0 || pistol != test.ammo.0 || smg + test.shots != test.ammo.1 {
                return scenario.finish(&time, false, "firing the SMG didn't take (only) its ammo".into());
            }
            keys.press(SLOT_KEYS[0]);
            (test.step, test.since) = (BarStep::Fists, t);
        }
        BarStep::Fists => {
            keys.release(SLOT_KEYS[0]);
            if weapon.is_none() {
                test.ped = Some(spawn_pedestrian(&mut commands, p.pos + Vec3::new(fwd.x, 0.0, fwd.y) * 0.25, 0.0));
                test.shots = 0;
                (test.step, test.since) = (BarStep::Punch, t);
            } else if since > 1.0 {
                return scenario.finish(&time, false, format!("1 left {kind:?} in hand"));
            }
        }
        BarStep::Punch => {
            if let Some(mut ped) = test.ped.and_then(|e| pedestrians.get_mut(e).ok()) {
                ped.pos = p.pos + Vec3::new(fwd.x, 0.0, fwd.y) * 0.25;
            }
            if !hit {
                // one press per punch: press, and let go the next frame
                if keys.pressed(FIRE_KEY) {
                    keys.release(FIRE_KEY);
                } else {
                    keys.press(FIRE_KEY);
                }
                return;
            }
            keys.release(FIRE_KEY);
            if test.shots > 0 || weapon.is_some() {
                return scenario.finish(&time, false, format!("punching with the fists fired {} shots", test.shots));
            }
            scenario.log("the fists punched the pedestrian");
            scroll.delta.y = -1.0;
            (test.step, test.since) = (BarStep::Wheel, t);
        }
        BarStep::Wheel => {
            if kind == Some("pistol") {
                keys.press(PREV_KEY);
                (test.step, test.since) = (BarStep::Back, t);
            } else if since > 1.0 {
                return scenario.finish(&time, false, format!("the wheel left {kind:?} in hand"));
            }
        }
        BarStep::Back => {
            keys.release(PREV_KEY);
            if weapon.is_none() && bar.is_some_and(|b| b.selected == 0) {
                keys.press(SLOT_KEYS[2]);
                (test.step, test.since) = (BarStep::Hud, t);
            } else if since > 1.0 {
                return scenario.finish(&time, false, format!("{PREV_KEY:?} left {kind:?} in hand"));
            }
        }
        BarStep::Hud => {
            keys.release(SLOT_KEYS[2]);
            if kind != Some("smg") || since < 0.3 {
                return;
            }
            let ammo = gun_ammo("smg").to_string();
            let mut shown = Vec::new();
            let mut list: Vec<_> = slots.iter().collect();
            list.sort_by_key(|(slot, ..)| slot.0);
            for (slot, node, bg, children) in list {
                if node.display == Display::None {
                    continue;
                }
                let icon = children.iter().find_map(|c| slot_icons.get(c).ok()).and_then(|i| assets.get_path(&i.image)).map(|p| p.to_string()).unwrap_or_default();
                let text = children.iter().find_map(|c| slot_ammo.get(c).ok()).map_or(String::new(), |t| t.0.clone());
                shown.push(format!("{}:{icon}{}{}", slot.0, if bg.0 == SLOT_SELECTED { "*" } else { "" }, if text.is_empty() { String::new() } else { format!("({text})") }));
            }
            let want = [format!("0:{}", icon_path("icon_fist")), format!("1:{}", icon_path("icon_pistol")), format!("2:{}*({ammo})", icon_path("icon_smg"))];
            scenario.finish(&time, shown == want, format!("HUD bar {shown:?}"));
        }
        _ => {}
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
