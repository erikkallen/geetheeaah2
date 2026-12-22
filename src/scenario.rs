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
use crate::common::{Car, Dead, Health, PERSON_HEIGHT, PERSON_STEP, Pedestrian, Player, RespawnPoint, SpawnSettings, Wanted, Weapon, forward, right};
use crate::damage::Wreck;
use crate::editor::{MapFile, MapRes};
use crate::map::CarSpawn;
use crate::pedestrians::spawn_pedestrian;
use crate::vehicles::spawn_car;
use crate::events::{Busted, ShotFired};
use crate::hud::{HudHealth, HudHealthIcon, HudMessage, HudSlot, HudSlotAmmo, HudSlotIcon, HudStars, SLOT_SELECTED, icon_path};
use crate::map::Surface;
use crate::pedestrians::Panic;
use crate::police::{Officer, Police};
use crate::schedule::Stage;
use crate::traffic::CarAi;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

const SCENARIOS: [&str; 42] = [
    // 10 s of play: the player exists and nearly all AI traffic moves
    "smoke",
    // 60 s of traffic in 10 s windows: share of AI cars moving, share of time on the road
    "traffic",
    // 180 s of traffic in 30 s windows: every window 90% of AI cars move, over 95% on the road
    "traffic-long",
    // one car of each kind, set on fire at the start: all are wrecks within 8 s, or at least
    // most after 8 s (fire, explosions, wrecks)
    "burning",
    // half health, wanted 3 and a pistol (with its icon, and the health icon) show on the HUD;
    // then a death shows "WASTED"
    "hud",
    // pedestrians around a shot: after 3 s most of those in earshot ran >1 cell further away,
    // and nobody far away panicked
    "panic",
    // wanted 2 at the start, standing still: police cars turn up and one gets within 2 cells in 25 s
    "police",
    // wanted 1 at the start, standing still: the police stop next to the player and bust them in 40 s
    "busted",
    // walk onto an SMG pickup, shoot a pedestrian dead, then shoot a car until it explodes
    "shooting",
    // a car in front can't be punched; a pedestrian punched once falls and gets up; punched on,
    // they die after 3-5 punches and lie on the beaten sprite
    "punching",
    // every parked car stands in a bay, bays are off the roads and don't overlap, and the AI
    // traffic still moves (like smoke)
    "parking",
    // one of each preset in assets/defs/decorations.json on open ground around the player: each
    // has a texture file that loads and gets drawn
    "decorations",
    // a health pickup heals, an armor pickup gives armor that takes damage first, a gun pickup
    // still works and comes back after its respawn time, a dead pedestrian drops money that
    // adds to Money and shows on the HUD
    "pickups",
    // the generated map has rooftop and street decorations; none stands on a road, crossing,
    // doorway or parking bay, overlaps another object or cuts off a bit of sidewalk; the camera
    // looks at a busy roof while the AI traffic still moves (like smoke)
    "decorations-map",
    // one AI car made to want a bay: in 90 s it pulls into a free one, stands lined up in it for 10-40 s,
    // pulls out and drives on along the road
    "parking-ai",
    // wanted 2, standing in a park away from the roads: officers get out and bust the player on
    // foot within 30 s
    "police-foot",
    // wanted 4, standing on a sidewalk: an officer shoots and the player loses health in 40 s
    "police-shoot",
    // a crime far from all police leaves wanted at 0; the same crime in front of a patrol car
    // raises it
    "witness",
    // wanted 3 and a pistol, then the player dies: wanted is 0 again and the pistol is gone
    "wasted",
    // a burning car on a garage cell: the menu opens, driving out closes it; back in, repair, an
    // engine upgrade and a respray bought with the keys: health full, fire out, money paid,
    // faster than stock, wanted level down
    "garage",
    // the island in the normal look (screenshot target/scenario-8bit-normal.png), then 8-bit:
    // nearly every texture shows other pixels; back to normal: all exactly as before; then
    // 8-bit again for the screenshot
    "8bit",
    // an AI car driving past; the player at its driver's door presses E: the driver tumbles out
    // and lies knocked down beside the car while the player drives off in it (no Driver, no
    // CarAi); later the driver gets up and runs. Then E at a patrol car's door: no getting in, the
    // player is wanted and the crew gets out
    "carjacking",
    // wanted 2, reported on the ring road, then hiding in a walled yard: the police search the
    // road, the stars blink after 20 s (on the HUD too) and one goes after 30 s
    "escape-hide",
    // wanted 5, hidden the same way: no blinking, no star goes in 40 s
    "escape-five",
    // wanted 1 in a sports car with a police car right behind on a long straight road: full
    // throttle gets away, out of sight; the stars blink and the last one goes
    "escape-drive",
    // the generated map has pickups of every kind; none stands on a road, crossing, garage,
    // doorway or parking bay or overlaps another object; they bob up and down over a glow
    // (screenshot: the player beside one)
    "pickups-map",
    // a car rammed into a wall again and again: a light touch counts for nothing; dents after
    // the 1st crash, a small flame by the 4th, a big one at the 6th and the boom about 3 s later
    "crash-damage",
    // a car drives along the road through a trash can and a hydrant: both knocked over (litter,
    // a puddle; walkable where they stood) without stopping it; a bollard further on stops it
    "knock-over",
    // frame times on the island: 2 s idle in the editor, 2 s of editor edits (a block added and
    // removed every 10 frames), then 10 s of play. Prints mean and worst; fails only on a gross
    // regression. PERF_AI=0: nothing random spawned, to see what the AI costs
    "perf",
    // the same on a 4x map: the island tiled 2x2 (target/perf-big.ron, made at startup)
    "perf-big",
    // the same on the "town" test map (96x96 cells, nothing random spawned)
    "perf-town",
    // the generated map's areas around the city (farms, suburbs, industry) can each be reached by
    // road from the start; the industry has ramps and a walkway on level 2 to stand on
    // (screenshot: the player on the walkway)
    "map-areas",
    // wanted 1 on the long road, an officer on foot 1.5 cells behind: walking away the gap
    // doesn't grow; running it does, out of their sight before the stamina is gone
    "outrun-foot",
    // running in a small circle: the stamina (and its HUD bar) runs dry after max / drain s,
    // then only walking with Shift held, running again once some is back; standing, it fills up
    "stamina",
    // run dry, then onto a pill: the stamina is back by the pill's amount and the pill is gone
    "pill",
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
    // the phone rings; at it, Jake's intro call (with the player's name) pauses play; Enter
    // through it and E for the last line (a car right there: not got into): MISSION PASSED, the
    // phone rings for the next one
    "mission-intro",
    // the car mission: the arrow points at the sports car, not the ordinary one (which doesn't
    // count), then at the garage; delivered: MISSION PASSED and $1,000-2,000
    "mission-cars",
    // the cop mission: the arrow at the officer, killed; still wanted the mission waits, at
    // wanted 0 MISSION PASSED, $2,500 and the shotgun unlocked
    "mission-cop",
    // the car mission failing: the stolen car blown up (MISSION FAILED, destroyed), the phone
    // rings for it again; answered, then dying: MISSION FAILED, WASTED
    "mission-fail",
];

/// Scenarios that run on a test map, `assets/maps/test/<map>.ron` (made by
/// tools/gen_test_maps.py), with nothing random spawned (`SpawnSettings::none`). The others
/// run on the island with everything, like the game.
const TEST_MAPS: &[(&str, &str)] = &[
    ("burning", "plain"),
    ("hud", "plain"),
    ("panic", "plain"),
    ("busted", "plain"),
    ("shooting", "plain"),
    ("punching", "plain"),
    ("pickups", "plain"),
    ("decorations", "plain"),
    ("carjacking", "plain"),
    ("police", "plain"),
    ("police-foot", "plain"),
    ("police-shoot", "plain"),
    ("wasted", "plain"),
    // patrols turned on by the scenario; the long road has ground far from all of them
    ("witness", "strip"),
    ("escape-hide", "escape"),
    ("escape-five", "escape"),
    ("escape-drive", "strip"),
    ("crash-damage", "plain"),
    ("knock-over", "plain"),
    ("perf-town", "town"),
    ("outrun-foot", "strip"),
    ("stamina", "plain"),
    ("pill", "plain"),
    ("catch", "strip"),
    ("weapon-bar", "plain"),
    ("character", "plain"),
    ("mission-intro", "missions"),
    ("mission-cars", "missions"),
    ("mission-cop", "missions"),
    ("mission-fail", "missions"),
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
            .add_systems(Update, carjacking.run_if(is("carjacking")).run_if(in_state(AppState::Play)).before(Stage::Input))
            // presses keys before the weapon bar reads them
            .add_systems(Update, weapon_bar.run_if(is("weapon-bar")).run_if(in_state(AppState::Play)).before(Stage::Input))
            .add_systems(
                Update,
                (escape_hidden.run_if(|s: Res<Scenario>| s.name.starts_with("escape-") && s.name != "escape-drive"), escape_drive.run_if(is("escape-drive")), crash_damage.run_if(is("crash-damage")), knock_over.run_if(is("knock-over")))
                    .after(Stage::Presentation)
                    .before(wrap_up)
                    .run_if(in_state(AppState::Play)),
            )
            .add_systems(
                Update,
                (outrun_foot.run_if(is("outrun-foot")), stamina.run_if(is("stamina")), pill.run_if(is("pill")), catch.run_if(is("catch")))
                    .after(Stage::Presentation)
                    .before(wrap_up)
                    .run_if(in_state(AppState::Play)),
            )
            .add_systems(Update, missions_play.run_if(|s: Res<Scenario>| s.name.starts_with("mission-")).run_if(in_state(AppState::Play)).after(Stage::Presentation).before(wrap_up))
            .add_systems(Update, character.run_if(is("character")).run_if(in_state(AppState::Play)).after(Stage::Presentation).before(wrap_up))
            // (the tuple below is full)
            .add_systems(Update, pickups_map.run_if(is("pickups-map")).run_if(in_state(AppState::Play)).after(Stage::Presentation).before(wrap_up))
            .add_systems(Update, map_areas.run_if(is("map-areas")).run_if(in_state(AppState::Play)).after(Stage::Presentation).before(wrap_up))
            .add_systems(
                Update,
                (
                    smoke.run_if(is("smoke")),
                    traffic.run_if(|s: Res<Scenario>| s.name.starts_with("traffic")),
                    burning.run_if(is("burning")),
                    hud.run_if(is("hud")),
                    panic.run_if(is("panic")),
                    police.run_if(is("police")),
                    busted.run_if(is("busted")),
                    shooting.run_if(is("shooting")),
                    punching.run_if(is("punching")),
                    parking.run_if(is("parking")),
                    decorations.run_if(is("decorations")),
                    pickups.run_if(is("pickups")),
                    decorations_map.run_if(is("decorations-map")),
                    police_foot.run_if(is("police-foot")),
                    police_shoot.run_if(is("police-shoot")),
                    witness.run_if(is("witness")),
                    wasted.run_if(is("wasted")),
                    garage.run_if(is("garage")),
                    // nested: a tuple of systems holds at most 20
                    (eight_bit.run_if(is("8bit")), parking_ai.run_if(is("parking-ai"))),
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

fn burning(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<crate::defs::Defs>,
    mut scenario: ResMut<Scenario>,
    player: Single<&Player>,
    mut cars: Query<(&mut Health, Has<Wreck>), With<Car>>,
    mut step: Local<u32>,
) {
    match *step {
        0 => {
            // one of each kind in a row north of the player, 2.5 cells apart
            for (i, def) in defs.vehicles.values().enumerate() {
                let pos = player.pos + Vec3::new(i as f32 * 2.5 - 5.0, 0.0, -3.0);
                spawn_car(&mut commands, CarSpawn { pos: pos.into(), angle: 0.0, sprite: def.sprites[0].clone(), parked: true, driver: false });
            }
        }
        1 => {
            // low enough for every kind to catch fire; the fire does the rest
            for (mut h, _) in &mut cars {
                h.hp = 1.0;
            }
        }
        _ => {
            let total = cars.iter().count();
            let wrecks = cars.iter().filter(|(_, w)| *w).count();
            if total > 0 && wrecks == total || scenario.clock(&time) > 8.0 {
                let t = scenario.clock(&time);
                scenario.finish(&time, total > 0 && wrecks * 2 >= total, format!("{wrecks}/{total} cars burnt out after {t:.1} s"));
            }
        }
    }
    *step += 1;
}

fn hud(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut wanted: ResMut<Wanted>,
    mut player: Single<(Entity, &mut Health), With<Player>>,
    bar: Single<&Node, With<HudHealth>>,
    stars: Single<(&Text, &Children), With<HudStars>>,
    spans: Query<&TextSpan>,
    slots: Query<(&HudSlot, &BackgroundColor, &Children)>,
    slot_icons: Query<(&ImageNode, &InheritedVisibility), With<HudSlotIcon>>,
    slot_ammo: Query<&Text, With<HudSlotAmmo>>,
    health_icon: Single<(&ImageNode, &InheritedVisibility), With<HudHealthIcon>>,
    assets: Res<AssetServer>,
    images: Res<Assets<Image>>,
    message: Single<(&Text, &Visibility), With<HudMessage>>,
    mut step: Local<(u32, f32)>,
) {
    let (step, died) = &mut *step;
    // an icon is right when it is visible and shows that texture, loaded
    let icon_ok = |(image, vis): (&ImageNode, &InheritedVisibility), name: &str| {
        vis.get() && image.image == assets.load::<Image>(icon_path(name)) && images.contains(&image.image)
    };
    // the slot in hand: its icon and ammo
    let held = slots.iter().find(|(_, bg, _)| bg.0 == SLOT_SELECTED).map(|(_, _, c)| c);
    let held_icon = held.and_then(|c| c.iter().find_map(|e| slot_icons.get(e).ok()));
    let held_ammo = held.and_then(|c| c.iter().find_map(|e| slot_ammo.get(e).ok())).map_or("", |t| t.0.as_str());
    let (pistol_icon, health_icon) = (held_icon.is_some_and(|i| icon_ok(i, "icon_pistol")), icon_ok(*health_icon, "icon_health"));
    let loaded = pistol_icon && health_icon && assets.is_loaded_with_dependencies(&assets.load::<Image>("tiles.png"));
    let (e, h) = &mut *player;
    match *step {
        0 => {
            h.hp = h.max / 2.0;
            wanted.level = 3;
            commands.entity(*e).insert(Weapon { kind: "pistol".into(), ammo: 12 });
            *step = 1;
        }
        // on as soon as the icons and the map's tiles are loaded (for the screenshot)
        1 if loaded || scenario.clock(&time) > SETTLE => {
            let unlit = stars.1.first().and_then(|&c| spans.get(c).ok()).map_or("", |s| s.0.as_str());
            let shown = format!(
                "health {:?}, stars '{}'+'{unlit}', ammo in hand '{held_ammo}', pistol icon {pistol_icon}, health icon {health_icon}",
                bar.width, stars.0.0
            );
            scenario.log(&shown);
            // the bar shows the health now: half, or less once officers (3 stars) have shot
            let ok = bar.width == percent(100.0 * h.hp / h.max)
                && h.hp <= h.max / 2.0
                && stars.0.0 == "***"
                && unlit == "**"
                && held_ammo == "12"
                && pistol_icon
                && health_icon;
            if !ok {
                scenario.finish(&time, false, shown);
            }
            h.hp = 0.0;
            *died = scenario.clock(&time);
            *step = 2;
        }
        2 if scenario.clock(&time) > *died + 0.5 => {
            let ok = message.0.0 == "WASTED" && *message.1 != Visibility::Hidden;
            scenario.finish(&time, ok, format!("HUD values right; after dying the message is '{}' {:?}", message.0.0, message.1));
        }
        _ => {}
    }
}

/// Seconds at most before the hud scenario checks, if the textures it waits for don't load.
const SETTLE: f32 = 20.0;

/// Where the panic scenario fires: an open ground cell with plenty of ground around it; where
/// everyone was when the shot was fired, and when that was.
#[derive(Default)]
struct PanicTest {
    at: Option<Vec3>,
    start: Vec<(Entity, Vec2)>,
    fired: f32,
}

/// Puts six pedestrians 1.5-3 cells around a spot near the player and a few far away, fires a
/// shot there (north) and checks after 3 s who ran.
fn panic(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    player: Single<(Entity, &Player)>,
    pedestrians: Query<(Entity, &Pedestrian, Has<Panic>), Without<Dead>>,
    mut shots: MessageWriter<ShotFired>,
    mut test: Local<PanicTest>,
) {
    let map = &map.map;
    let ground = |x: f32, y: f32, z: f32| map.surface_at(x, y, z, PERSON_HEIGHT, PERSON_STEP) == Some(Surface::Ground);
    let (shooter, p) = *player;
    let Some(at) = test.at else {
        // the open ground cell nearest the player with the most ground in a 3-cell square around it
        let open = |c: Vec3| (-3..=3).flat_map(|dx| (-3..=3).map(move |dz| (dx, dz))).filter(|&(dx, dz)| ground(c.x + dx as f32, c.y, c.z + dz as f32)).count();
        let cells = (-15..=15).flat_map(|dx| (-15..=15).map(move |dz| (dx, dz)));
        let near_first = |c: &Vec3| (open(*c), -(c.distance(p.pos) * 100.0) as i32);
        let Some(at) = cells.map(|(dx, dz)| p.pos.floor() + Vec3::new(dx as f32 + 0.5, 0.0, dz as f32 + 0.5)).filter(|&c| ground(c.x, c.y, c.z)).max_by_key(near_first) else {
            return scenario.finish(&time, false, "no open ground near the player".into());
        };
        // six around it, and some far away off the shot's line (east, west, south)
        let near = (0..6).map(|n| {
            let a = n as f32 * std::f32::consts::TAU / 6.0;
            at + Vec3::new(a.cos(), 0.0, a.sin()) * (1.5 + n as f32 * 0.3)
        });
        let far = [Vec3::X * 13.0, Vec3::NEG_X * 13.0, Vec3::Z * 13.0].map(|d| at + d);
        let mut n = 0;
        for spot in near.chain(far) {
            if let Some(y) = map.ground_at(spot.x, spot.y + 0.3, spot.z, PERSON_HEIGHT, PERSON_STEP) {
                spawn_pedestrian(&mut commands, spot.with_y(y), 0.0);
                n += 1;
            }
        }
        test.at = Some(at);
        scenario.log(&format!("{n} pedestrians put around {at}"));
        return;
    };
    if test.start.is_empty() {
        // they are there now
        test.start = pedestrians.iter().map(|(e, ped, _)| (e, ped.pos.xz())).collect();
        test.fired = scenario.clock(&time);
        scenario.log(&format!("shot fired at {at}"));
        shots.write(ShotFired { shooter, from: at, heading: 0.0 });
        return;
    }
    if scenario.clock(&time) < test.fired + 3.0 {
        return;
    }
    let (mut near, mut ran, mut far, mut calm) = (0, 0, 0, 0);
    for &(e, start) in &test.start {
        let Ok((_, ped, panicking)) = pedestrians.get(e) else { continue };
        let d0 = start.distance(at.xz());
        // the shot went north (-z): far away and well off its line
        let off_line = (start.x - at.x).abs() > 3.0 || start.y > at.z;
        if d0 < 4.5 {
            near += 1;
            ran += (ped.pos.xz().distance(at.xz()) > d0 + 1.0) as usize;
        } else if d0 > 12.0 && off_line {
            far += 1;
            calm += !panicking as usize;
        }
    }
    let ok = near >= 4 && ran * 10 >= near * 7 && far >= 2 && calm == far;
    scenario.finish(&time, ok, format!("{ran}/{near} near ran >1 cell further away, {calm}/{far} far away stayed calm"));
}

/// The middle of the sidewalk cell (ground next to a road on the same level) nearest to `at`,
/// where a person can stand: police scenarios start there, so the police can drive up. With
/// `against_wall`, only cells with a building wall beside them (the hard case for busting).
fn sidewalk_near(map: &crate::map::Map, at: Vec3, against_wall: bool) -> Option<Vec3> {
    let road = |k: [i32; 3]| map.blocks.get(&k).is_some_and(|b| b.surface.drivable());
    let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    map.blocks
        .iter()
        .filter(|(k, b)| b.surface == crate::map::Surface::Ground && sides.iter().any(|d| road([k[0] + d.0, k[1], k[2] + d.1])))
        .filter(|(k, _)| !against_wall || sides.iter().any(|d| map.blocks.contains_key(&[k[0] + d.0, k[1] + 1, k[2] + d.1])))
        .filter_map(|(k, _)| {
            let p = Vec3::new(k[0] as f32 + 0.5, k[1] as f32 + 1.0, k[2] as f32 + 0.5);
            Some(p.with_y(map.ground_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP)?))
        })
        .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
}

fn police(
    time: Res<Time>,
    map: Res<MapRes>,
    ed: Res<crate::editor::Editor>,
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
        player.pos = sidewalk_near(&map.map, ed.focus.with_y(1.0), false).unwrap_or(player.pos);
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
    ed: Res<crate::editor::Editor>,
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
        player.pos = sidewalk_near(&map.map, ed.focus.with_y(1.0), true).unwrap_or(player.pos);
        scenario.log(&format!("standing against a wall at {:.1}", player.pos));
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
            // a target of each kind, out of the way for now (moved into the line of fire later)
            let aside = p.pos + Vec3::new(0.0, 0.0, -6.0);
            spawn_pedestrian(&mut commands, aside, 0.0);
            spawn_car(&mut commands, CarSpawn { pos: (aside + Vec3::X * 3.0).into(), angle: 0.0, sprite: "car_red".into(), parked: true, driver: false });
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

/// The parking bays and parked cars as the map put them, checked on the first frame; then the
/// traffic check of smoke.
fn parking(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    player: Single<&Player>,
    cars: Query<(Entity, &Car, Option<&CarAi>)>,
    mut last: Local<Vec<(Entity, Vec2)>>,
) {
    use crate::parking::{bay_at, nearest_free_bay};
    let map = &map.map;
    if last.is_empty() {
        let bays = &map.parking;
        let parked: Vec<&Car> = cars.iter().filter(|(_, _, ai)| ai.is_none()).map(|(_, c, _)| c).collect();
        // in a bay, and lined up with it (either way round)
        let in_bay = parked.iter().filter(|c| bay_at(map, c.pos.xz()).is_some_and(|b| (c.heading - b.angle).sin().abs() < 0.05)).count();
        let on_road = bays.iter().filter(|b| {
            let mut spots = b.corners().to_vec();
            spots.push(Vec2::new(b.pos[0], b.pos[2]));
            spots.iter().any(|p| map.surface_at(p.x, b.pos[1], p.y, 0.3, 0.2).is_some_and(|s| s.drivable()))
        }).count();
        let overlapping = (0..bays.len()).filter(|&i| (0..bays.len()).any(|j| i != j && bays[i].overlaps(&bays[j]))).count();
        let taken: Vec<Vec2> = cars.iter().map(|(_, c, _)| c.pos.xz()).collect();
        let free = nearest_free_bay(map, &taken, player.pos.xz()).is_some();
        let shown = format!("{in_bay}/{} parked cars in a bay; {} bays, {on_road} touching a road, {overlapping} overlapping; a free bay: {free}", parked.len(), bays.len());
        scenario.log(&shown);
        if parked.is_empty() || in_bay < parked.len() || bays.len() <= parked.len() || on_road > 0 || overlapping > 0 || !free {
            return scenario.finish(&time, false, shown);
        }
        moved(&cars, &mut last);
        return;
    }
    if scenario.clock(&time) > 10.0 {
        let (m, n) = moved(&cars, &mut last);
        scenario.finish(&time, n > 0 && m * 10 >= n * 8, format!("bays fine; {m}/{n} AI cars moved more than a cell in 10 s"));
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

/// Steps of the pickups scenario.
#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Pick {
    #[default]
    Settle,
    HealthAndArmor,
    Hurt,
    Gun,
    GunBack,
    Kill,
    Money,
}

/// What the pickups scenario tracks.
#[derive(Default)]
struct PickTest {
    step: Pick,
    since: f32,
    start: Vec3,
    gun: usize,
    ped: Option<Entity>,
    dropped: u32,
    drop_at: Vec3,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn pickups(
    mut commands: Commands,
    time: Res<Time>,
    mut map: ResMut<MapRes>,
    mut defs: ResMut<crate::defs::Defs>,
    mut scenario: ResMut<Scenario>,
    money: Res<crate::common::Money>,
    mut player: Single<(Entity, &mut Player, &mut Health, Option<&crate::common::Armor>, Option<&Weapon>)>,
    mut pedestrians: Query<(Entity, &mut Pedestrian, Has<Dead>)>,
    drops: Query<&crate::pickups::MoneyDrop>,
    sprites: Query<(&crate::editor::ObjectSprite, &Visibility)>,
    hud_money: Single<&Text, With<crate::hud::HudMoney>>,
    hud_armor: Single<&Node, With<crate::hud::HudArmorRow>>,
    mut damage: MessageWriter<crate::events::Damage>,
    mut test: Local<PickTest>,
) {
    let t = scenario.clock(&time);
    if t > 30.0 {
        return scenario.finish(&time, false, format!("stuck at {:?}", test.step));
    }
    let since = t - test.since;
    let (pe, p, health, armor, weapon) = &mut *player;
    let points = armor.map_or(0.0, |a| a.points);
    match test.step {
        Pick::Settle => {
            // a health pack and a vest where the player stands, half health; a pedestrian to
            // kill later, a few cells away
            test.start = p.pos;
            test.ped = Some(spawn_pedestrian(&mut commands, p.pos + Vec3::X * 3.0, 0.0));
            for sprite in ["health_pack", "armor_vest"] {
                let size = defs.object(sprite).map_or(0.2, |o| o.size);
                map.map.objects.push(crate::map::Object { pos: p.pos.into(), angle: 0.0, sprite: sprite.into(), size: [size, size], lift: 0.0, radius: 0.0, trunk: 0.0 });
            }
            map.generation += 1;
            health.hp = 40.0;
            (test.step, test.since) = (Pick::HealthAndArmor, t);
        }
        Pick::HealthAndArmor if since > 0.5 => {
            let (heal, vest) = (defs.pickup("health_pack").unwrap().amount, defs.pickup("armor_vest").unwrap().amount);
            scenario.log(&format!("health {}/{}, armor {points}, armor row {:?}", health.hp, health.max, hud_armor.display));
            if health.hp != (40.0 + heal).min(health.max) || points != vest || hud_armor.display != Display::Flex {
                return scenario.finish(&time, false, format!("health {} armor {points} after the pickups", health.hp));
            }
            damage.write(crate::events::Damage { target: *pe, amount: vest + 10.0, source: None });
            (test.step, test.since) = (Pick::Hurt, t);
        }
        Pick::Hurt if since > 0.3 => {
            let before = (40.0 + defs.pickup("health_pack").unwrap().amount).min(health.max);
            scenario.log(&format!("after a hit of armor + 10: health {}, armor {points}", health.hp));
            if points != 0.0 || health.hp != before - 10.0 {
                return scenario.finish(&time, false, format!("armor didn't take the hit first: health {} armor {points}", health.hp));
            }
            // the gun: comes back after 2 s instead of its usual time
            let Some(gun) = map.map.objects.iter().position(|o| o.sprite == "gun_pistol") else {
                return scenario.finish(&time, false, "no gun_pistol pickup on the map".into());
            };
            if let Some(def) = defs.pickups.values_mut().find(|d| d.sprite == "gun_pistol") {
                def.respawn = 2.0;
            }
            test.gun = gun;
            p.pos = Vec3::from(map.map.objects[gun].pos);
            (test.step, test.since) = (Pick::Gun, t);
        }
        Pick::Gun if since > 0.3 => {
            let hidden = sprites.iter().any(|(o, v)| o.0 == test.gun && *v == Visibility::Hidden);
            scenario.log(&format!("weapon {:?}, gun sprite hidden {hidden}", weapon.map(|w| (&w.kind, w.ammo))));
            if weapon.is_none_or(|w| w.kind != "pistol") || !hidden {
                return scenario.finish(&time, false, "the gun pickup didn't work".into());
            }
            p.pos = test.start; // step off, or it is picked up again as soon as it is back
            (test.step, test.since) = (Pick::GunBack, t);
        }
        Pick::GunBack => {
            let shown = sprites.iter().any(|(o, v)| o.0 == test.gun && *v != Visibility::Hidden);
            if shown {
                scenario.log(&format!("gun back after {since:.1} s"));
                let Some(e) = test.ped else { return };
                damage.write(crate::events::Damage { target: e, amount: 1000.0, source: Some(*pe) });
                (test.step, test.since) = (Pick::Kill, t);
            } else if since > 4.0 {
                return scenario.finish(&time, false, "the gun didn't come back".into());
            }
        }
        Pick::Kill if since > 0.3 => {
            let Some((_, ped, dead)) = test.ped.and_then(|e| pedestrians.get_mut(e).ok()) else { return };
            let Some(drop) = drops.iter().find(|d| d.pos.xz().distance(ped.pos.xz()) < 0.01) else {
                return scenario.finish(&time, false, format!("no money by the body (dead {dead})"));
            };
            scenario.log(&format!("the body dropped $ {}", drop.amount));
            (test.dropped, test.drop_at) = (drop.amount, drop.pos);
            p.pos = drop.pos;
            (test.step, test.since) = (Pick::Money, t);
        }
        Pick::Money if since > 1.0 => {
            let shown = &hud_money.0;
            let ok = money.0 == test.dropped && drops.iter().all(|d| d.pos != test.drop_at) && *shown == crate::hud::money_text(test.dropped) && hud_armor.display == Display::None;
            scenario.finish(&time, ok, format!("money {} (dropped {}), HUD shows '{shown}', armor row {:?}", money.0, test.dropped, hud_armor.display));
        }
        _ => {}
    }
}

/// What's wrong with the map's decorations (objects drawn with a sprite in `decorations.json`):
/// counts by kind, rooftop and street, and a list of problems.
fn decoration_problems(map: &crate::map::Map, sprites: &std::collections::BTreeSet<String>) -> (std::collections::BTreeMap<String, usize>, usize, usize, Vec<String>) {
    use crate::common::{floor_for, person_outline};
    use crate::parking::bay_at;
    let deco = |o: &crate::map::Object| sprites.contains(&o.sprite);
    let block = |x: i32, y: i32, z: i32| map.blocks.get(&[x, y, z]);
    // the doorway into a ground-floor room, and the sidewalk cell in front of it
    let doorway = |x: i32, z: i32| {
        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
            let gap = |x: i32, z: i32| block(x, 1, z).is_none() && block(x + dz, 1, z + dx).is_some() && block(x - dz, 1, z - dx).is_some() && block(x + dx, 1, z + dz).is_none();
            gap(x, z) || gap(x + dx, z + dz)
        }) && block(x, 1, z).is_none()
    };
    let fp = |o: &crate::map::Object| if o.radius > 0.0 { o.radius } else { o.size[0].max(o.size[1]) / 2.0 };
    let (mut counts, mut roof, mut street, mut problems) = (std::collections::BTreeMap::new(), 0, 0, Vec::new());
    let mut local = map.clone();
    for (i, o) in map.objects.iter().enumerate().filter(|(_, o)| deco(o)) {
        *counts.entry(o.sprite.clone()).or_insert(0) += 1;
        let at = Vec3::from(o.pos);
        let level = o.pos[1].round() as i32 - 1;
        if level > 0 { roof += 1 } else { street += 1 }
        let (f, r) = (forward(o.angle) * o.size[1] / 2.0, right(o.angle) * o.size[0] / 2.0);
        let corners = [Vec2::ZERO, f + r, f - r, -f - r, -f + r].map(|c| at.xz() + c);
        for c in corners {
            let (x, z) = (c.x.floor() as i32, c.y.floor() as i32);
            let what = match block(x, level, z) {
                None => Some("off the ground or roof"),
                Some(b) if b.surface != Surface::Ground => Some("on a road, crossing or water"),
                _ if block(x, level + 1, z).is_some() => Some("inside a wall"),
                _ if level == 0 && doorway(x, z) => Some("in a doorway"),
                _ if bay_at(map, c).is_some() => Some("on a parking bay"),
                _ => None,
            };
            if let Some(what) = what {
                problems.push(format!("{} at {at}: {what}", o.sprite));
                break;
            }
        }
        if let Some(other) = map.objects.iter().enumerate().find(|&(j, p)| j != i && (p.pos[1] - o.pos[1]).abs() < 0.5 && Vec2::new(p.pos[0] - o.pos[0], p.pos[2] - o.pos[2]).length() < fp(o) + fp(p)) {
            problems.push(format!("{} at {at} overlaps {} at {:?}", o.sprite, other.1.sprite, other.1.pos));
        }
        // the walkable sidewalk around it, on a 0.05 grid over the 3x3 cells around it: no more
        // separate pieces with it than without it (bays count as taken: a parked car may be there).
        // Slivers left between it and the curb or a wall don't count: pieces under 1/4 cell.
        if level == 0 && o.radius > 0.0 {
            let pieces = |local: &crate::map::Map| {
                const N: usize = 60;
                let origin = at.floor().xz() - Vec2::ONE;
                let free: Vec<bool> = (0..N * N)
                    .map(|k| {
                        let p = origin + Vec2::new((k % N) as f32 + 0.5, (k / N) as f32 + 0.5) * 0.05;
                        let p3 = Vec3::new(p.x, at.y, p.y);
                        floor_for(local, p3, &person_outline(), PERSON_HEIGHT, PERSON_STEP).is_some_and(|y| (y - at.y).abs() < 0.1)
                            && local.surface_at(p.x, at.y, p.y, PERSON_HEIGHT, PERSON_STEP) == Some(Surface::Ground)
                            && bay_at(local, p).is_none()
                    })
                    .collect();
                let (mut seen, mut count) = (vec![false; N * N], 0);
                for start in 0..N * N {
                    if !free[start] || seen[start] {
                        continue;
                    }
                    let (mut todo, mut size) = (vec![start], 0);
                    seen[start] = true;
                    while let Some(k) = todo.pop() {
                        size += 1;
                        let (x, z) = (k % N, k / N);
                        for (nx, nz) in [(x.wrapping_sub(1), z), (x + 1, z), (x, z.wrapping_sub(1)), (x, z + 1)] {
                            if nx < N && nz < N && free[nz * N + nx] && !seen[nz * N + nx] {
                                seen[nz * N + nx] = true;
                                todo.push(nz * N + nx);
                            }
                        }
                    }
                    count += (size >= N * N / 36) as usize;
                }
                count
            };
            local.objects = map.objects.iter().filter(|p| Vec2::new(p.pos[0] - o.pos[0], p.pos[2] - o.pos[2]).length() < 3.0).cloned().collect();
            local.objects_changed();
            let with = pieces(&local);
            local.objects.retain(|p| !deco(p));
            local.objects_changed();
            let without = pieces(&local);
            if with > without {
                problems.push(format!("{} at {at} cuts the sidewalk into {with} pieces (was {without})", o.sprite));
            }
        }
    }
    (counts, roof, street, problems)
}

fn decorations_map(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut player: Single<&mut Player>,
    cars: Query<(Entity, &Car, Option<&CarAi>)>,
    mut last: Local<Vec<(Entity, Vec2)>>,
) {
    let map = &map.map;
    if last.is_empty() {
        let text = std::fs::read_to_string("assets/defs/decorations.json").unwrap_or_default();
        let sprites = match crate::defs::Defs::parse_all([("decorations.json", text.as_str())]) {
            Ok(d) => d.objects.values().map(|o| o.sprite.clone()).collect(),
            Err(e) => return scenario.finish(&time, false, format!("decorations.json: {e}")),
        };
        let (counts, roof, street, problems) = decoration_problems(map, &sprites);
        scenario.log(&format!("{roof} on roofs, {street} in the streets: {counts:?}"));
        for p in problems.iter().take(10) {
            scenario.log(p);
        }
        if roof < 50 || street < 100 || counts.len() < sprites.len() || !problems.is_empty() {
            return scenario.finish(&time, false, format!("{roof} roof and {street} street decorations, {}/{} kinds, {} problems", counts.len(), sprites.len(), problems.len()));
        }
        // stand on the corner of the roof with the most decorations, for the screenshot
        let busiest = map.objects.iter().filter(|o| sprites.contains(&o.sprite) && o.pos[1] > 1.5).max_by_key(|o| {
            map.objects.iter().filter(|p| p.pos[1] == o.pos[1] && Vec2::new(p.pos[0] - o.pos[0], p.pos[2] - o.pos[2]).length() < 1.5).count()
        });
        if let Some(o) = busiest {
            let (mut x, mut z, level) = (o.pos[0].floor() as i32, o.pos[2].floor() as i32, o.pos[1] as i32 - 1);
            while map.blocks.contains_key(&[x - 1, level, z]) {
                x -= 1;
            }
            while map.blocks.contains_key(&[x, level, z - 1]) {
                z -= 1;
            }
            player.pos = Vec3::new(x as f32 + 0.15, o.pos[1], z as f32 + 0.15);
        }
        moved(&cars, &mut last);
        return;
    }
    if scenario.clock(&time) > 10.0 {
        let (m, n) = moved(&cars, &mut last);
        scenario.finish(&time, n > 0 && m * 10 >= n * 8, format!("decorations fine; {m}/{n} AI cars moved more than a cell in 10 s"));
    }
}

#[cfg(test)]
mod tests {
    use super::decoration_problems;
    use crate::map::{Block, FULL, Map, Object, Surface};

    #[test]
    fn a_decoration_across_a_corridor_cuts_it() {
        // a corridor 2 cells wide (z = 1..3) between walls
        let mut map = Map::default();
        let block = Block { corners: [FULL; 4], faces: [None; 5], collides: true, surface: Surface::Ground, flow: 0 };
        for x in -1..4 {
            for z in 0..4 {
                map.blocks.insert([x, 0, z], block);
            }
            map.blocks.insert([x, 1, 0], block);
            map.blocks.insert([x, 1, 3], block);
        }
        let bin = |radius| Object { pos: [1.5, 1.0, 2.0], angle: 0.0, sprite: "bin".into(), size: [0.1, 0.1], lift: 0.1, radius, trunk: 0.0 };
        let sprites = ["bin".to_string()].into();
        map.objects.push(bin(0.05));
        let problems = decoration_problems(&map, &sprites).3;
        assert!(problems.is_empty(), "a small bin leaves room: {problems:?}");
        map.objects[0] = bin(0.95);
        map.objects_changed();
        let problems = decoration_problems(&map, &sprites).3;
        assert!(problems.iter().any(|p| p.contains("cuts")), "{problems:?}");
    }
}

/// What `pickups_map` saw: the pickup sprites' heights at the first look, and when.
#[derive(Default)]
struct BobTest {
    first: Vec<(Entity, f32)>,
    at: f32,
}

#[allow(clippy::type_complexity)]
fn pickups_map(
    time: Res<Time>,
    map: Res<MapRes>,
    defs: Res<crate::defs::Defs>,
    mut scenario: ResMut<Scenario>,
    mut player: Single<&mut Player>,
    items: Query<(Entity, &crate::editor::ObjectSprite, &Transform), With<crate::pickups::Bob>>,
    glows: Query<(), With<crate::pickups::Glow>>,
    mut test: Local<BobTest>,
) {
    let t = scenario.clock(&time);
    let map = &map.map;
    if scenario.result.is_some() {
        return;
    }
    if test.first.is_empty() {
        if t < 1.0 || items.is_empty() {
            return; // the sprites are drawn a frame or two into play
        }
        let sprites: std::collections::BTreeSet<String> = defs.pickups.values().map(|p| p.sprite.clone()).collect();
        let (counts, _, _, problems) = decoration_problems(map, &sprites);
        let kinds: std::collections::BTreeSet<_> = map.objects.iter().filter_map(|o| defs.pickup(&o.sprite)).map(|p| format!("{:?}", p.kind)).collect();
        scenario.log(&format!("pickups {counts:?}, kinds {kinds:?}"));
        for p in problems.iter().take(10) {
            scenario.log(p);
        }
        let n: usize = counts.values().sum();
        if counts.len() < sprites.len() || kinds.len() < 5 || n < 30 || !problems.is_empty() {
            return scenario.finish(&time, false, format!("{n} pickups, {}/{} sprites, {} kinds, {} problems", counts.len(), sprites.len(), kinds.len(), problems.len()));
        }
        // stand beside a health pack (full health: it stays there) for the screenshot
        if let Some(o) = map.objects.iter().find(|o| o.sprite == "health_pack") {
            player.pos = Vec3::from(o.pos) + Vec3::new(0.45, 0.0, 0.2);
        }
        test.first = items.iter().map(|(e, _, tr)| (e, tr.translation.y)).collect();
        test.at = t;
        return;
    }
    if t - test.at < 3.0 {
        return;
    }
    let moved = test.first.iter().filter(|(e, y)| items.get(*e).is_ok_and(|(_, _, tr)| (tr.translation.y - y).abs() > 0.005)).count();
    let glowing = glows.iter().count();
    let n = test.first.len();
    scenario.finish(&time, moved * 10 >= n * 8 && glowing >= n, format!("{moved}/{n} pickup sprites moved up or down, {glowing} glows"));
}

/// Which area of the generated map a cell is in (tools/gen_map.py: the city's island is 0..55,
/// the mainland's ring road runs at -10 and 64).
fn map_area(x: i32, z: i32) -> &'static str {
    if (0..55).contains(&x) && (0..55).contains(&z) {
        "city"
    } else if z < -10 {
        "farms"
    } else if x > 64 {
        "industry"
    } else {
        "suburbs"
    }
}

fn map_areas(time: Res<Time>, map: Res<MapRes>, mut scenario: ResMut<Scenario>, mut player: Single<&mut Player>, mut checked: Local<bool>) {
    let map = &map.map;
    if !*checked {
        *checked = true;
        // every road cell reachable from the one nearest the start
        let at = player.pos;
        let Some(start) = map.blocks.keys().filter(|k| k[1] == 0 && map.is_road(IVec3::from(**k))).min_by(|a, b| {
            let d = |k: &[i32; 3]| Vec2::new(k[0] as f32 + 0.5 - at.x, k[2] as f32 + 0.5 - at.z).length();
            d(a).total_cmp(&d(b))
        }) else {
            return scenario.finish(&time, false, "no road".into());
        };
        let (mut seen, mut todo) = (std::collections::HashSet::from([IVec3::from(*start)]), vec![IVec3::from(*start)]);
        while let Some(c) = todo.pop() {
            for d in crate::map::Dir::ALL {
                let n = c + d.step();
                if map.is_road(n) && seen.insert(n) {
                    todo.push(n);
                }
            }
        }
        let mut reached = std::collections::BTreeMap::new();
        for c in &seen {
            *reached.entry(map_area(c.x, c.z)).or_insert(0) += 1;
        }
        let ramps = map.blocks.values().filter(|b| b.corners != [crate::map::FULL; 4]).count();
        // a walkway: a block on level 2 with nothing under it on level 1
        let walkway = map.blocks.keys().find(|k| k[1] == 2 && !map.blocks.contains_key(&[k[0], 1, k[2]]) && map_area(k[0], k[2]) == "industry");
        scenario.log(&format!("road cells reached by area: {reached:?}; {ramps} ramps, walkway at {walkway:?}"));
        let Some(&[x, _, z]) = walkway else {
            return scenario.finish(&time, false, "no walkway".into());
        };
        let on = map.ground_at(x as f32 + 0.5, 3.0, z as f32 + 0.5, PERSON_HEIGHT, PERSON_STEP);
        if ["farms", "suburbs", "industry"].iter().any(|a| reached.get(a).is_none_or(|&n| n < 50)) || ramps < 2 || on != Some(3.0) {
            return scenario.finish(&time, false, format!("areas reached {reached:?}, {ramps} ramps, walkway floor {on:?}"));
        }
        player.pos = Vec3::new(x as f32 + 0.5, 3.0, z as f32 + 0.5);
        return;
    }
    // a few seconds on the walkway (textures load, the camera follows): still up there
    if scenario.clock(&time) > 4.0 {
        let y = player.pos.y;
        scenario.finish(&time, (y - 3.0).abs() < 0.05, format!("every area reached by road; the player stands on the walkway at height {y:.2}"));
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

#[allow(clippy::too_many_arguments)]
fn police_shoot(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut wanted: ResMut<Wanted>,
    mut shots: MessageReader<ShotFired>,
    mut player: Single<(&mut Player, &Health)>,
    officers: Query<(), With<Officer>>,
    mut started: Local<bool>,
    mut fired: Local<usize>,
) {
    let (p, h) = &mut *player;
    if !*started {
        *started = true;
        wanted.level = 4;
        p.pos = sidewalk_near(&map.map, p.pos, false).unwrap_or(p.pos);
        return;
    }
    *fired += shots.read().filter(|s| officers.get(s.shooter).is_ok()).count();
    let t = scenario.clock(&time);
    if h.hp < h.max && *fired > 0 {
        scenario.finish(&time, true, format!("{} officer shots, health {:.0}/{:.0} after {t:.1} s", *fired, h.hp, h.max));
    } else if t > 40.0 {
        scenario.finish(&time, false, format!("{} officer shots, health {:.0}/{:.0} after 40 s", *fired, h.hp, h.max));
    }
}

#[allow(clippy::too_many_arguments)]
fn witness(
    time: Res<Time>,
    map: Res<MapRes>,
    mut scenario: ResMut<Scenario>,
    wanted: Res<Wanted>,
    player: Single<(Entity, &Player)>,
    police: Query<(&Car, &Police), With<CarAi>>,
    mut crimes: MessageWriter<crate::events::Crime>,
    mut settings: ResMut<SpawnSettings>,
    mut step: Local<(u32, f32)>,
) {
    use crate::events::{Crime, CrimeKind};
    let (pe, _) = *player;
    let t = scenario.clock(&time);
    settings.police_patrols = true;
    match step.0 {
        // patrols out: a shooting at open ground far from all of them
        0 if police.iter().count() >= 2 => {
            let far = map.map.blocks.iter().filter(|(k, b)| b.surface == Surface::Ground && !map.map.blocks.contains_key(&[k[0], k[1] + 1, k[2]])).map(|(k, _)| Vec3::new(k[0] as f32 + 0.5, k[1] as f32 + 1.0, k[2] as f32 + 0.5)).find(|at| police.iter().all(|(c, _)| c.pos.distance(*at) > 20.0));
            let Some(at) = far else { return scenario.finish(&time, false, "no ground far from the police".into()) };
            crimes.write(Crime { by: pe, kind: CrimeKind::Shooting, at });
            scenario.log(&format!("unseen shooting at {at:.1}"));
            *step = (1, t);
        }
        1 if t - step.1 > 1.0 => {
            if wanted.level != 0 {
                return scenario.finish(&time, false, format!("an unseen crime made wanted {}", wanted.level));
            }
            // right in front of a patrol car
            let Some((c, _)) = police.iter().find(|(_, p)| !p.out) else { return };
            let at = c.pos + Vec3::new(forward(c.heading).x, 0.0, forward(c.heading).y);
            crimes.write(Crime { by: pe, kind: CrimeKind::Shooting, at });
            scenario.log(&format!("shooting in front of a patrol car at {at:.1}"));
            *step = (2, t);
        }
        2 if t - step.1 > 1.0 => {
            scenario.finish(&time, wanted.level > 0, format!("unseen: wanted stayed 0; seen by a patrol: wanted {}", wanted.level));
        }
        _ if t > 30.0 => scenario.finish(&time, false, format!("stuck at step {} ({} patrol cars)", step.0, police.iter().count())),
        _ => {}
    }
}

fn wasted(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut wanted: ResMut<Wanted>,
    player: Single<(Entity, Has<Weapon>), With<Player>>,
    mut deaths: MessageReader<crate::events::Died>,
    mut damage: MessageWriter<crate::events::Damage>,
    mut step: Local<(u32, f32)>,
) {
    let t = scenario.clock(&time);
    let (pe, armed) = *player;
    let died = deaths.read().any(|d| d.entity == pe);
    match step.0 {
        0 => {
            wanted.level = 3;
            commands.entity(pe).insert(Weapon { kind: "pistol".into(), ammo: 12 });
            *step = (1, t);
        }
        1 if t > 3.0 => {
            if wanted.level == 0 || !armed {
                return scenario.finish(&time, false, format!("before dying: wanted {}, armed {armed}", wanted.level));
            }
            damage.write(crate::events::Damage { target: pe, amount: 10_000.0, source: None });
            *step = (2, t);
        }
        2 if died => *step = (3, t),
        3 if t - step.1 > 1.0 => scenario.finish(&time, wanted.level == 0 && !armed, format!("died at wanted 3 with a pistol; a second later wanted {}, armed {armed}", wanted.level)),
        _ if t > 20.0 => scenario.finish(&time, false, format!("stuck at step {}", step.0)),
        _ => {}
    }
}

#[derive(Default, Debug, PartialEq, Clone, Copy)]
enum GarageStep {
    #[default]
    Settle,
    Open,
    DriveOut,
    Back,
    Fire,
    Keys,
    Check,
}

#[derive(Default)]
struct GarageTest {
    step: GarageStep,
    since: f32,
    car: Option<Entity>,
    door: Vec3,
    stock: Option<crate::defs::Handling>,
    keys: Vec<KeyCode>,
    /// Health, maximum and burning just after the repair.
    repaired: Option<(f32, f32, bool)>,
}

const GARAGE_MONEY: u32 = 5000;

#[allow(clippy::too_many_arguments)]
fn garage(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    defs: Res<crate::defs::Defs>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut driving: ResMut<crate::common::Driving>,
    mut money: ResMut<crate::common::Money>,
    mut wanted: ResMut<Wanted>,
    menu: Res<crate::garage::GarageMenu>,
    mut player: Single<&mut Visibility, With<Player>>,
    mut cars: Query<(Entity, &mut Car, &mut Health, Has<crate::damage::Burning>, Option<&crate::garage::CarUpgrades>), Without<Wreck>>,
    mut test: Local<GarageTest>,
) {
    let t = scenario.clock(&time);
    if t > 40.0 {
        return scenario.finish(&time, false, format!("stuck at {:?}", test.step));
    }
    let since = t - test.since;
    let garage_at = |p: Vec3| map.map.surface_at(p.x, p.y, p.z, 0.3, 0.2) == Some(Surface::Garage);
    let car = test.car.and_then(|e| cars.get_mut(e).ok());
    let next = |test: &mut GarageTest, step| (test.step, test.since) = (step, t);
    match (test.step, car) {
        (GarageStep::Settle, _) if t > 3.0 => {
            // a doorway: a garage cell with open ground beside it (no wall); face out of it
            let doorway = map.map.blocks.iter().filter(|(k, b)| k[1] == 0 && b.surface == Surface::Garage).find_map(|(k, _)| {
                crate::map::Dir::ALL.into_iter().find_map(|d| {
                    let o = IVec3::from(*k) + d.step();
                    let outside = map.map.blocks.get(&o.to_array()).is_some_and(|b| b.surface == Surface::Ground) && !map.map.blocks.contains_key(&(o + IVec3::Y).to_array());
                    outside.then_some((*k, d))
                })
            });
            let Some((cell, dir)) = doorway else { return scenario.finish(&time, false, "no garage doorway on the map".into()) };
            let Some((e, mut c, _, _, _)) = cars.iter_mut().find(|(_, c, ..)| defs.vehicle("car_red").handling.max_speed == c.handling.max_speed) else {
                return scenario.finish(&time, false, "no ordinary car".into());
            };
            test.door = Vec3::new(cell[0] as f32 + 0.5, 1.0, cell[2] as f32 + 0.5);
            (c.pos, c.vel, c.heading) = (test.door, Vec2::ZERO, dir as usize as f32 * std::f32::consts::FRAC_PI_2);
            commands.entity(e).remove::<CarAi>();
            driving.0 = Some(e);
            **player = Visibility::Hidden;
            money.0 = GARAGE_MONEY;
            wanted.level = 3;
            test.car = Some(e);
            scenario.log(&format!("car in the garage doorway at {:?}, facing {dir:?}", test.door));
            next(&mut test, GarageStep::Open);
        }
        (GarageStep::Open, Some(_)) if menu.car == test.car => {
            scenario.log("menu open; driving out");
            keys.press(KeyCode::KeyW);
            next(&mut test, GarageStep::DriveOut);
        }
        // out of the garage, the menu closes (else: stuck here)
        (GarageStep::DriveOut, Some((_, mut c, ..))) if !garage_at(c.pos) && menu.car.is_none() => {
            keys.release(KeyCode::KeyW);
            scenario.log("out of the garage, menu closed; back in");
            (c.pos, c.vel) = (test.door, Vec2::ZERO);
            next(&mut test, GarageStep::Back);
        }
        (GarageStep::Back, Some((_, c, mut h, ..))) if menu.car == test.car => {
            test.stock = Some(c.handling);
            h.hp = 22.0; // dents and fire
            next(&mut test, GarageStep::Fire);
        }
        (GarageStep::Fire, Some((_, _, h, burning, _))) if since > 0.3 => {
            scenario.log(&format!("health {:.1}, burning {burning}; buying repair, engine, respray", h.hp));
            if !burning {
                return scenario.finish(&time, false, "the car didn't catch fire".into());
            }
            use KeyCode::{ArrowDown as D, Enter as E};
            test.keys = vec![E, D, E, D, D, D, D, E];
            test.keys.reverse();
            next(&mut test, GarageStep::Keys);
        }
        // one key a frame: press it, let go the next frame
        (GarageStep::Keys, Some((_, _, h, burning, _))) => {
            // right after the repair (first key), before the police can ram it again
            if test.keys.len() == 7 && test.repaired.is_none() {
                test.repaired = Some((h.hp, h.max, burning));
            }
            let held = [KeyCode::ArrowDown, KeyCode::Enter].into_iter().find(|&k| keys.pressed(k));
            if let Some(k) = held {
                keys.release(k);
            } else if let Some(k) = test.keys.pop() {
                keys.press(k);
            } else {
                next(&mut test, GarageStep::Check);
            }
        }
        (GarageStep::Check, Some((_, c, _, _, up))) if since > 0.3 => {
            let (hp, max, burning) = test.repaired.unwrap_or_default();
            let g = &defs.garage;
            let cost = g["repair"].prices[0] + g["engine"].prices[0] + g["respray"].prices[0];
            let stock = test.stock.unwrap();
            let shown = format!(
                "after the repair: health {hp:.0}/{max:.0}, burning {burning}; money {} (paid {}), max speed {} -> {}, accel {} -> {}, wanted {}, upgrades {up:?}",
                money.0,
                GARAGE_MONEY - money.0,
                stock.max_speed,
                c.handling.max_speed,
                stock.accel,
                c.handling.accel,
                wanted.level
            );
            let ok = hp == max
                && !burning
                && money.0 == GARAGE_MONEY - cost
                && c.handling.max_speed > stock.max_speed
                && c.handling.accel > stock.accel
                && wanted.level < 3
                && up.is_some_and(|u| u.engine == 1 && u.paint == 1)
                && menu.car == test.car;
            scenario.finish(&time, ok, shown);
        }
        (_, None) if test.car.is_some() => scenario.finish(&time, false, format!("the car is gone at {:?}", test.step)),
        _ => {}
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

#[derive(Default)]
struct JackTest {
    step: u32,
    since: f32,
    car: Option<Entity>,
    /// Where the car was when the player took it.
    taken_at: Vec3,
}

#[allow(clippy::too_many_arguments)]
fn carjacking(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    driving: Res<crate::common::Driving>,
    mut player: Single<&mut Player>,
    cars: Query<(&Car, Has<crate::common::Driver>, Has<CarAi>)>,
    people: Query<(&Pedestrian, Has<crate::pedestrians::Down>, Has<Panic>), Without<Officer>>,
    police: Query<&Car, (With<Police>, With<crate::common::Driver>)>,
    officers: Query<(), With<Officer>>,
    wanted: Res<Wanted>,
    mut settings: ResMut<SpawnSettings>,
    mut test: Local<JackTest>,
) {
    let t = scenario.clock(&time);
    if t > 40.0 {
        return scenario.finish(&time, false, format!("stuck at step {}", test.step));
    }
    let since = t - test.since;
    let next = |test: &mut JackTest| (test.step, test.since) = (test.step + 1, t);
    match test.step {
        0 => {
            // on the road beside the player, heading east, with its AI driver
            let pos = Vec3::new(player.pos.x.floor() + 0.5, 1.0, 16.5);
            let spawn = CarSpawn { pos: pos.into(), angle: std::f32::consts::FRAC_PI_2, sprite: "car_red".into(), parked: false, driver: false };
            test.car = Some(spawn_car(&mut commands, spawn));
            next(&mut test);
        }
        1 if since > 1.0 => {
            let Some((c, driver, ai)) = test.car.and_then(|e| cars.get(e).ok()) else { return scenario.finish(&time, false, "no car".into()) };
            if !driver || !ai {
                return scenario.finish(&time, false, format!("the AI car has Driver {driver}, CarAi {ai}"));
            }
            scenario.log(&format!("AI car going {:.1}; E at its driver's door", c.speed()));
            let side = right(c.heading) * (c.half.y + 0.1);
            player.pos = c.pos - Vec3::new(side.x, 0.0, side.y);
            keys.press(KeyCode::KeyE);
            next(&mut test);
        }
        2 => {
            keys.release(KeyCode::KeyE);
            let Some(car) = test.car else { return };
            if driving.0 != Some(car) {
                return;
            }
            let (c, driver, ai) = cars.get(car).unwrap();
            let thrown: Vec<_> = people.iter().collect();
            let near = thrown.iter().filter(|(p, down, _)| *down && p.pos.xz().distance(c.pos.xz()) < 1.0).count();
            scenario.log(&format!("driving after {since:.2} s; {} pedestrians, {near} knocked down beside the car", thrown.len()));
            if driver || ai || thrown.len() != 1 || near != 1 || !(0.4..1.2).contains(&since) {
                return scenario.finish(&time, false, format!("in after {since:.2} s: Driver {driver}, CarAi {ai}, {} pedestrians, {near} down beside the car", thrown.len()));
            }
            test.taken_at = c.pos;
            keys.press(KeyCode::KeyW);
            next(&mut test);
        }
        3 if since > 1.0 => {
            keys.release(KeyCode::KeyW);
            let (c, _, _) = cars.get(test.car.unwrap()).unwrap();
            let moved = c.pos.distance(test.taken_at);
            scenario.log(&format!("drove {moved:.1} cells"));
            if moved < 0.5 {
                return scenario.finish(&time, false, format!("the car only moved {moved:.2} cells"));
            }
            next(&mut test);
        }
        4 => {
            let Some((_, down, panic)) = people.iter().next() else { return scenario.finish(&time, false, "the driver is gone".into()) };
            if !down && panic {
                scenario.log(&format!("the driver got up and runs, {since:.1} s after the drive; out, waiting for a patrol"));
                keys.press(KeyCode::KeyE);
                settings.police_patrols = true;
                next(&mut test);
            }
        }
        5 => {
            keys.release(KeyCode::KeyE);
            let Some(c) = police.iter().next().filter(|_| driving.0.is_none()) else { return };
            let side = right(c.heading) * (c.half.y + 0.1);
            player.pos = c.pos - Vec3::new(side.x, 0.0, side.y);
            keys.press(KeyCode::KeyE);
            next(&mut test);
        }
        6 => {
            keys.release(KeyCode::KeyE);
            if !officers.is_empty() {
                let ok = driving.0.is_none() && wanted.level >= 1;
                scenario.finish(&time, ok, format!("E at a patrol car: in a car {}, wanted {}, the crew got out after {since:.2} s", driving.0.is_some(), wanted.level));
            }
        }
        _ => {}
    }
}

/// The escape map: reported on the ring road's sidewalk, then hidden in the walled yard.
const REPORTED_AT: Vec3 = Vec3::new(8.5, 1.0, 8.5);
const HIDEOUT: Vec3 = Vec3::new(24.5, 1.0, 24.5);

#[derive(Default)]
struct Hide {
    step: u32,
    hidden_at: f32,
    blink_at: Option<f32>,
    /// Star colours seen on the HUD while blinking.
    colours: Vec<Color>,
}

#[allow(clippy::too_many_arguments)]
fn escape_hidden(
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut wanted: ResMut<Wanted>,
    mut player: Single<&mut Player>,
    stars: Query<&TextColor, With<HudStars>>,
    police: Query<Has<Wreck>, With<Police>>,
    mut test: Local<Hide>,
) {
    let five = scenario.name == "escape-five";
    let t = scenario.clock(&time);
    match test.step {
        0 => {
            wanted.level = if five { 5 } else { 2 };
            player.pos = REPORTED_AT;
            test.step = 1;
            return;
        }
        1 => {
            // the police heard where you were; now you're in the yard
            player.pos = HIDEOUT;
            (test.step, test.hidden_at) = (2, t);
            scenario.log(&format!("wanted {}, reported at {REPORTED_AT}, hiding at {HIDEOUT}", wanted.level));
            return;
        }
        _ => {}
    }
    let since = t - test.hidden_at;
    let cars = police.iter().filter(|w| !w).count();
    if five {
        if wanted.level != 5 || wanted.blinking {
            scenario.finish(&time, false, format!("at 5 stars after {since:.1} s: wanted {}, blinking {}", wanted.level, wanted.blinking));
        } else if since > 40.0 {
            scenario.finish(&time, cars > 0, format!("40 s hidden at 5 stars: still 5, no blinking, {cars} police cars searching ({} wrecked)", police.iter().count() - cars));
        }
        return;
    }
    if wanted.blinking {
        if test.blink_at.is_none() {
            scenario.log(&format!("stars blinking after {since:.1} s ({cars} police cars searching)"));
            test.blink_at = Some(since);
        }
        if let Ok(c) = stars.single()
            && !test.colours.contains(&c.0)
        {
            test.colours.push(c.0);
        }
    }
    if wanted.level < 2 {
        let blink = test.blink_at.unwrap_or(0.0);
        let ok = wanted.level == 1 && (19.0..21.5).contains(&blink) && (29.0..32.0).contains(&since) && test.colours.len() >= 2 && cars > 0;
        scenario.finish(
            &time,
            ok,
            format!("blinking after {blink:.1} s ({} HUD colours), a star gone after {since:.1} s: wanted {}, {cars} police cars searching", test.colours.len(), wanted.level),
        );
    } else if since > 40.0 {
        scenario.finish(&time, false, format!("still wanted {} after 40 s hidden (blinking from {:?})", wanted.level, test.blink_at));
    }
}

#[derive(Default)]
struct Drive {
    step: u32,
    car: Option<Entity>,
    cop: Option<Entity>,
    blink_at: Option<f32>,
    /// Biggest gap to the police car while it chased (cells).
    gap: f32,
    log_at: f32,
}

#[allow(clippy::too_many_arguments)]
fn escape_drive(
    mut commands: Commands,
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut driving: ResMut<crate::common::Driving>,
    mut wanted: ResMut<Wanted>,
    mut busted: MessageReader<Busted>,
    player: Single<(&mut Player, &mut Visibility)>,
    cars: Query<&Car>,
    mut test: Local<Drive>,
) {
    let t = scenario.clock(&time);
    if busted.read().count() > 0 {
        return scenario.finish(&time, false, format!("busted after {t:.1} s"));
    }
    if t > 80.0 {
        return scenario.finish(&time, false, format!("still wanted {} after 80 s (blinking from {:?}, gap up to {:.1})", wanted.level, test.blink_at, test.gap));
    }
    let east = std::f32::consts::FRAC_PI_2;
    if test.step == 0 {
        let (mut p, mut vis) = player.into_inner();
        let at = Vec3::new(14.5, 1.0, 2.5);
        let car = spawn_car(&mut commands, CarSpawn { pos: at.into(), angle: east, sprite: "car_sport".into(), parked: true, driver: false });
        let cop = spawn_car(&mut commands, CarSpawn { pos: (at - Vec3::X * 4.5).into(), angle: east, sprite: "police_car".into(), parked: true, driver: false });
        commands.entity(cop).insert(Police::default());
        (driving.0, *vis, p.pos, wanted.level) = (Some(car), Visibility::Hidden, at, 1);
        (test.step, test.car, test.cop) = (1, Some(car), Some(cop));
        scenario.log("wanted 1 in a sports car, a police car 4.5 cells behind; full throttle east");
        keys.press(KeyCode::KeyW);
        return;
    }
    let (Some(c), cop) = (test.car.and_then(|e| cars.get(e).ok()), test.cop.and_then(|e| cars.get(e).ok())) else { return };
    if let Some(cop) = cop {
        test.gap = test.gap.max(c.pos.x - cop.pos.x);
        if t - test.log_at > 5.0 {
            test.log_at = t;
            scenario.log(&format!("{t:.0} s: at x {:.0} going {:.1}, police car {:.1} cells behind going {:.1}", c.pos.x, c.speed(), c.pos.x - cop.pos.x, cop.speed()));
        }
    }
    // near the end of the road: brake to a stop
    if c.pos.x > 200.0 && test.step == 1 {
        keys.release(KeyCode::KeyW);
        keys.press(KeyCode::KeyS);
        test.step = 2;
    } else if test.step == 2 && c.speed() < 0.3 {
        keys.release(KeyCode::KeyS);
        test.step = 3;
    }
    if wanted.blinking && test.blink_at.is_none() {
        scenario.log(&format!("lost them: stars blinking after {t:.1} s"));
        test.blink_at = Some(t);
    }
    if wanted.level == 0 {
        let ok = test.blink_at.is_some();
        scenario.finish(&time, ok, format!("got away: blinking from {:?} s, no stars after {t:.1} s, gap up to {:.1} cells", test.blink_at, test.gap));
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

/// What the crash-damage scenario tracks.
#[derive(Default)]
struct CrashTest {
    step: u32,
    since: f32,
    car: Option<Entity>,
    /// When the big flame showed.
    big_at: Option<f32>,
}

fn crash_damage(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<crate::defs::Defs>,
    mut scenario: ResMut<Scenario>,
    mut player: Single<&mut Player>,
    mut cars: Query<(&mut Car, &crate::damage::VehicleDamage, Has<Wreck>)>,
    mut test: Local<CrashTest>,
) {
    let t = scenario.clock(&time);
    if t > 30.0 {
        return scenario.finish(&time, false, format!("stuck at step {}", test.step));
    }
    let since = t - test.since;
    let def = defs.vehicle("car_red");
    // facing east, its bumper just short of the building's west wall (x = 24)
    let start = |back: f32| Vec3::new(24.0 - def.hitbox[1] / 2.0 - back, 1.0, 14.5);
    let hard = (def.damage.min_crash_speed * 2.0).min(def.handling.max_speed);
    if test.step == 0 {
        // the player well away from the blast, looking on
        player.pos = Vec3::new(21.5, 1.0, 15.5);
        let spawn = CarSpawn { pos: start(1.0).into(), angle: std::f32::consts::FRAC_PI_2, sprite: "car_red".into(), parked: true, driver: false };
        test.car = Some(spawn_car(&mut commands, spawn));
        (test.step, test.since) = (1, t);
        return;
    }
    let Some(Ok((mut c, h, wreck))) = test.car.map(|e| cars.get_mut(e)) else { return };
    let (hits, flame, dented) = (h.hits(), h.flame(), h.dented());
    let push = |c: &mut Car, speed: f32, back: f32| (c.pos, c.heading, c.vel) = (start(back), std::f32::consts::FRAC_PI_2, Vec2::new(speed, 0.0));
    match test.step {
        1 if since > 0.5 => {
            scenario.log(&format!("a light touch at {:.1} (crashes count from {})", def.damage.min_crash_speed * 0.4, def.damage.min_crash_speed));
            push(&mut c, def.damage.min_crash_speed * 0.4, 0.1);
            (test.step, test.since) = (2, t);
        }
        // then rams 1 to 6, 1 s apart
        n @ 2..=7 if since > 1.0 => {
            let rams = n - 2;
            scenario.log(&format!("after {rams} rams: {hits} hits, dented {dented}, flame {flame:?}"));
            let ok = match rams {
                0 => hits == 0 && !dented,
                1 | 2 => hits == rams && dented && flame.is_none() || rams == 2 && flame == Some(false),
                3..=5 => hits == rams && (flame == Some(false) || rams == 3 && flame.is_none()),
                _ => true,
            };
            if !ok || hard <= def.damage.min_crash_speed {
                return scenario.finish(&time, false, format!("after {rams} rams at {hard:.1}: {hits} hits, dented {dented}, flame {flame:?}"));
            }
            if rams == 5 {
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-crash-damage-small.png"));
            }
            push(&mut c, hard, 0.3);
            (test.step, test.since) = (n + 1, t);
        }
        8 if since > 0.5 => {
            scenario.log(&format!("after 6 rams: {hits} hits, flame {flame:?}"));
            if hits != 6 || flame != Some(true) {
                return scenario.finish(&time, false, format!("after 6 rams: {hits} hits, flame {flame:?}"));
            }
            test.big_at = Some(t - since);
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-crash-damage-big.png"));
            (test.step, test.since) = (9, t);
        }
        9 if wreck => {
            let after = t - test.big_at.unwrap_or(t);
            let boom = def.damage.boom_after;
            scenario.finish(&time, (boom - 0.3..boom + 0.8).contains(&after), format!("exploded {after:.1} s after the 6th crash (expected about {boom} s)"));
        }
        _ => {}
    }
}

/// What the knock-over scenario tracks.
#[derive(Default)]
struct KnockTest {
    step: u32,
    since: f32,
    car: Option<Entity>,
    /// Indexes into the map's objects: trash can, hydrant, bollard.
    placed: Vec<usize>,
}

#[allow(clippy::too_many_arguments)]
fn knock_over(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<crate::defs::Defs>,
    mut map: ResMut<MapRes>,
    mut scenario: ResMut<Scenario>,
    mut player: Single<&mut Player>,
    mut cars: Query<&mut Car>,
    sprites: Query<(&crate::editor::ObjectSprite, &Transform)>,
    knocked: Res<crate::damage::KnockedOver>,
    mut test: Local<KnockTest>,
) {
    let t = scenario.clock(&time);
    if t > 20.0 {
        return scenario.finish(&time, false, format!("stuck at step {}", test.step));
    }
    let since = t - test.since;
    // along the road (z = 16), a car driving east from x = 4.5
    let road = |x: f32| Vec3::new(x, 1.0, 16.5);
    match test.step {
        0 => {
            player.pos = Vec3::new(10.5, 1.0, 18.0);
            for (name, x) in [("trash_can_full", 7.5), ("hydrant", 9.5), ("bollard", 12.5)] {
                let Some(d) = defs.object(name) else { return scenario.finish(&time, false, format!("no {name} preset")) };
                test.placed.push(map.map.objects.len());
                map.map.objects.push(crate::map::Object { pos: road(x).into(), angle: 0.0, sprite: d.sprite.clone(), size: [d.size, d.size], lift: d.lift, radius: d.radius, trunk: d.trunk });
            }
            map.generation += 1;
            let spawn = CarSpawn { pos: road(4.5).into(), angle: std::f32::consts::FRAC_PI_2, sprite: "car_red".into(), parked: true, driver: false };
            test.car = Some(spawn_car(&mut commands, spawn));
            (test.step, test.since) = (1, t);
        }
        1 if since > 0.5 => {
            scenario.log("full throttle east, through a trash can and a hydrant, at a bollard");
            if let Some(mut c) = test.car.and_then(|e| cars.get_mut(e).ok()) {
                c.input.throttle = 1.0;
            }
            (test.step, test.since) = (2, t);
        }
        // stopped: by the bollard, we hope
        2 if since > 1.0 => {
            let Some(mut c) = test.car.and_then(|e| cars.get_mut(e).ok()) else { return scenario.finish(&time, false, "the car is gone".into()) };
            if c.speed().abs() > 0.05 && since < 8.0 {
                return;
            }
            c.input.throttle = 0.0;
            let x = c.pos.x;
            let [can, hydrant, bollard] = test.placed[..] else { return };
            let objects = &map.map.objects;
            let down = |i: usize| knocked.0.iter().any(|&(j, _)| j == i) && objects[i].radius == 0.0;
            let hidden = |i: usize| sprites.iter().filter(|(o, _)| o.0 == i).all(|(_, tr)| tr.scale == Vec3::ZERO);
            let walk = |i: usize| map.map.ground_at(objects[i].pos[0], 1.0, objects[i].pos[2], crate::common::PERSON_HEIGHT, crate::common::PERSON_STEP).is_some();
            let shown = format!(
                "car stopped at x {x:.2} (bollard at {:.1}); can down {} hidden {} walkable {}; hydrant down {} hidden {} walkable {}; bollard down {} walkable {}",
                objects[bollard].pos[0],
                down(can), hidden(can), walk(can),
                down(hydrant), hidden(hydrant), walk(hydrant),
                down(bollard), walk(bollard),
            );
            let ok = x > objects[hydrant].pos[0] + 0.5
                && x < objects[bollard].pos[0]
                && down(can) && hidden(can) && walk(can)
                && down(hydrant) && hidden(hydrant) && walk(hydrant)
                && !down(bollard) && !walk(bollard);
            if !ok {
                return scenario.finish(&time, false, shown);
            }
            scenario.log(&shown);
            (test.step, test.since) = (3, t);
        }
        // a moment for the litter, puddle and spray to load and show
        3 if since > 1.0 => scenario.finish(&time, true, "the can and the hydrant went down, the bollard held".into()),
        _ => {}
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

/// Out of stamina, step onto a pill: it gives its amount back and is gone. A second pill
/// stays in view for the screenshot.
#[allow(clippy::too_many_arguments)]
fn pill(
    time: Res<Time>,
    mut scenario: ResMut<Scenario>,
    mut map: ResMut<MapRes>,
    defs: Res<crate::player::StaminaDefs>,
    player: Single<(&mut Player, &mut crate::player::Stamina)>,
    sprites: Query<(&crate::editor::ObjectSprite, &Visibility)>,
    mut test: Local<(u32, f32, f32, usize)>,
) {
    let t = scenario.clock(&time);
    let (mut p, mut s) = player.into_inner();
    let (step, since) = (test.0, t - test.1);
    if t > 20.0 {
        return scenario.finish(&time, false, format!("stuck at step {step}"));
    }
    let size = 0.2;
    let object = |at: Vec3| crate::map::Object { pos: at.into(), angle: 0.0, sprite: defs.pill.sprite.clone(), size: [size, size], lift: 0.0, radius: 0.0, trunk: 0.0 };
    match step {
        0 => {
            p.pos = Vec3::new(8.5, 1.0, 8.5);
            p.heading = std::f32::consts::FRAC_PI_2;
            test.3 = map.map.objects.len();
            map.map.objects.push(object(p.pos + Vec3::X));
            map.map.objects.push(object(p.pos + Vec3::new(0.6, 0.0, -0.4)));
            map.generation += 1;
            *test = (1, t, 0.0, test.3);
        }
        // give the textures a moment, run dry, then step onto the first pill
        1 if since > 1.5 => {
            (s.left, s.spent) = (0.0, true);
            p.pos += Vec3::X;
            *test = (2, t, s.left, test.3);
        }
        2 if since > 0.3 => {
            let before = test.2;
            let hidden = sprites.iter().any(|(o, v)| o.0 == test.3 && *v == Visibility::Hidden);
            // a bit refills by itself meanwhile
            let regen = defs.player.regen * (since + 0.1);
            let got = s.left - before;
            scenario.log(&format!("stamina {before:.0} -> {:.0} (pill {}), pill sprite hidden {hidden}", s.left, defs.pill.amount));
            p.pos -= Vec3::X; // back beside the other pill for the screenshot
            let ok = got >= defs.pill.amount && got <= defs.pill.amount + regen && hidden && !s.spent;
            test.0 = 3;
            scenario.finish(&time, ok, format!("the pill gave {got:.0} stamina (amount {}), sprite gone {hidden}", defs.pill.amount));
        }
        _ => {}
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

#[derive(Default)]
struct MissionTest {
    step: u32,
    all_frames: u32,
    since: f32,
    frames: u32,
    money: u32,
    car: Option<Entity>,
    other: Option<Entity>,
    officer: Option<Entity>,
}

/// The phone booth on the "missions" test map, where the player stands to answer it.
const MISSION_PHONE: Vec3 = Vec3::new(16.5, 1.0, 12.75);

/// The mission scenarios: answer the phone, read the dialog with Enter (E for the last line),
/// then per scenario play the mission through.
#[allow(clippy::too_many_arguments)]
fn missions_play(
    mut commands: Commands,
    time: Res<Time>,
    virtual_time: Res<Time<bevy::time::Virtual>>,
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    (mut missions, dialog, guidance): (ResMut<crate::missions::Missions>, Res<crate::dialog::Dialog>, Res<crate::missions::Guidance>),
    (mut driving, money, mut wanted): (ResMut<crate::common::Driving>, Res<crate::common::Money>, ResMut<Wanted>),
    player: Single<(Entity, &mut Player, &mut Visibility)>,
    mut cars: Query<&mut Car>,
    pedestrians: Query<&Pedestrian>,
    banner: Query<(&crate::guidance::HudBanner, &Text, &Children)>,
    spans: Query<&TextSpan>,
    mut damage: MessageWriter<crate::events::Damage>,
    mut test: Local<MissionTest>,
) {
    use crate::missions::StepKind;
    if scenario.result.is_some() {
        return;
    }
    let name = scenario.name.clone();
    let t = scenario.clock(&time);
    test.frames += 1;
    test.all_frames += 1;
    // the dialog pauses the clock: count frames too
    if t > 40.0 || test.all_frames > 6000 {
        return scenario.finish(&time, false, format!("stuck at step {}", test.step));
    }
    let since = t - test.since;
    let (pe, mut p, mut vis) = player.into_inner();
    let run = missions.run.clone();
    let on = run.as_ref().map(|r| r.step);
    // the banner showing, with its second line
    let shown = banner.iter().find(|(b, ..)| b.left > 0.0).map(|(_, text, children)| {
        let second = children.iter().filter_map(|c| spans.get(c).ok()).map(|s| s.0.clone()).collect::<String>();
        format!("{}{second}", text.0)
    });
    let next = |test: &mut MissionTest, step| (test.step, test.since) = (step, t);
    match test.step {
        0 if t > 1.0 => {
            missions.done[0] = match name.as_str() {
                "mission-intro" => 0,
                "mission-cop" => 2,
                _ => 1,
            };
            if name == "mission-intro" {
                // a car right by the phone: the E that closes the dialog must not get you in
                let at = MISSION_PHONE + Vec3::X * 0.3;
                test.car = Some(spawn_car(&mut commands, CarSpawn { pos: at.into(), angle: 0.0, sprite: "car_red".into(), parked: true, driver: false }));
            }
            test.money = money.0;
            p.pos = MISSION_PHONE;
            scenario.log(&format!("waiting for mission {}; to the phone", missions.done[0]));
            next(&mut test, 1);
        }
        1 if dialog.is_open() => {
            test.frames = 0;
            let (who, line) = dialog.lines.front().cloned().unwrap_or_default();
            scenario.log(&format!("dialog: {who}: {line}"));
            if who != "Jake" || !dialog.lines.iter().any(|(w, l)| w == "Sam" || l.contains("Sam")) || on != Some(0) {
                return scenario.finish(&time, false, format!("dialog by {who:?} without the player's name, or the mission not at step 0 ({on:?})"));
            }
            next(&mut test, 2);
        }
        1 if since > 3.0 => scenario.finish(&time, false, "standing at the phone, no dialog".into()),
        2 if dialog.is_open() => {
            if !virtual_time.is_paused() && test.frames % 2 == 0 {
                return scenario.finish(&time, false, "the dialog doesn't pause play".into());
            }
            // the first line stays a moment, for the screenshot
            if test.frames == 20 && name == "mission-intro" {
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk("target/scenario-mission-dialog.png"));
            }
            if test.frames < 30 {
                return;
            }
            let last = dialog.lines.len() == 1;
            keys.press(if last { KeyCode::KeyE } else { KeyCode::Enter });
        }
        2 => {
            scenario.log("dialog closed");
            next(&mut test, 3);
        }
        // ---- the intro: passed, the next mission rings; the E didn't get into the car
        3 if name == "mission-intro" && since > 1.0 => {
            let ok = run.is_none() && missions.done[0] == 1 && missions.waiting() == Some((0, 1)) && guidance.phone && driving.0.is_none() && !virtual_time.is_paused();
            scenario.finish(
                &time,
                ok && shown.as_ref().is_some_and(|s| s.starts_with("MISSION PASSED")),
                format!("after the call: running {}, done {}, phone rings {}, driving {:?}, banner {shown:?}", run.is_some(), missions.done[0], guidance.phone, driving.0),
            );
        }
        // ---- steal a car and deliver it
        3 if name == "mission-cars" || name == "mission-fail" => {
            let sports = Vec3::new(20.5, 1.0, 10.5);
            test.car = Some(spawn_car(&mut commands, CarSpawn { pos: sports.into(), angle: 0.0, sprite: "car_sport".into(), parked: true, driver: false }));
            test.other = Some(spawn_car(&mut commands, CarSpawn { pos: (sports - Vec3::X * 6.0).into(), angle: 0.0, sprite: "car_red".into(), parked: true, driver: false }));
            next(&mut test, 4);
        }
        4 if name != "mission-cop" && since > 0.3 => {
            let sports = test.car.and_then(|e| cars.get(e).ok()).map(|c| c.pos);
            let objective = &guidance.objective;
            let pointed = guidance.target.zip(sports).is_some_and(|(a, b)| a.distance(b) < 0.1);
            scenario.log(&format!("objective {objective:?}, the arrow at the sports car {pointed}"));
            if on != Some(1) || objective != "Steal an expensive car" || !pointed {
                return scenario.finish(&time, false, format!("steal step {on:?}: objective {objective:?}, target {:?}, sports car at {sports:?}", guidance.target));
            }
            // an ordinary car doesn't count
            driving.0 = test.other;
            *vis = Visibility::Hidden;
            next(&mut test, 5);
        }
        5 if name != "mission-cop" && since > 0.5 => {
            if on != Some(1) {
                return scenario.finish(&time, false, format!("an ordinary car counted as stolen (step {on:?})"));
            }
            driving.0 = test.car;
            next(&mut test, 6);
        }
        6 if on == Some(2) && name == "mission-cars" && since > 0.3 => {
            let Some(garage) = guidance.target else { return scenario.finish(&time, false, "deliver: no arrow".into()) };
            scenario.log(&format!("stolen; deliver to the garage at {garage:.1} ({:?})", guidance.objective));
            if !(4.0..7.0).contains(&garage.x) || !(4.0..7.0).contains(&garage.z) {
                return scenario.finish(&time, false, format!("the arrow doesn't point at the garage: {garage}"));
            }
            if let Some(mut c) = test.car.and_then(|e| cars.get_mut(e).ok()) {
                (c.pos, c.vel) = (garage, Vec2::ZERO);
            }
            next(&mut test, 7);
        }
        7 if name == "mission-cars" && run.is_none() && shown.is_some() => {
            let paid = money.0 - test.money;
            let ok = missions.done[0] == 2 && (1000..=2000).contains(&paid) && shown.as_ref().is_some_and(|s| s.starts_with("MISSION PASSED"));
            scenario.finish(&time, ok, format!("delivered: paid {paid}, done {}, banner {shown:?}", missions.done[0]));
        }
        // ---- failing: the car destroyed, then WASTED
        6 if on == Some(2) && name == "mission-fail" => {
            driving.0 = None;
            *vis = Visibility::Inherited;
            p.pos = Vec3::new(28.5, 1.0, 28.5);
            if let Some(car) = test.car {
                damage.write(crate::events::Damage { target: car, amount: 10_000.0, source: None });
            }
            scenario.log("out of the car, far away; blowing it up");
            next(&mut test, 7);
        }
        7 if name == "mission-fail" && run.is_none() && shown.is_some() => {
            scenario.log(&format!("banner {shown:?}"));
            if !shown.as_ref().is_some_and(|s| s.starts_with("MISSION FAILED") && s.contains("destroyed")) || missions.done[0] != 1 || missions.waiting() != Some((0, 1)) {
                return scenario.finish(&time, false, format!("car destroyed: banner {shown:?}, done {}, waiting {:?}", missions.done[0], missions.waiting()));
            }
            // the phone rings for it again
            p.pos = MISSION_PHONE;
            next(&mut test, 8);
        }
        8 if dialog.is_open() => keys.press(KeyCode::Enter),
        8 if on == Some(1) => {
            scenario.log("answered again; dying");
            damage.write(crate::events::Damage { target: pe, amount: 10_000.0, source: None });
            next(&mut test, 9);
        }
        9 if run.is_none() && shown.as_ref().is_some_and(|s| s.contains("WASTED")) => {
            let ok = shown.as_ref().is_some_and(|s| s.starts_with("MISSION FAILED") && s.contains("WASTED")) && missions.done[0] == 1;
            scenario.finish(&time, ok, format!("died: banner {shown:?}, done {}", missions.done[0]));
        }
        // ---- kill a cop, lose the wanted level
        3 if name == "mission-cop" => {
            let at = Vec3::new(20.5, 1.0, 12.5);
            let cop = spawn_car(&mut commands, CarSpawn { pos: (at + Vec3::X * 2.0).into(), angle: 0.0, sprite: "police_car".into(), parked: true, driver: false });
            commands.entity(cop).insert(Police::default());
            test.officer = Some(crate::police::spawn_officer(&mut commands, at, 0.0, cop));
            next(&mut test, 4);
        }
        4 if name == "mission-cop" && since > 0.3 => {
            let officer = test.officer.and_then(|e| pedestrians.get(e).ok()).map(|o| o.pos);
            let pointed = guidance.target.zip(officer).is_some_and(|(a, b)| a.distance(b) < 0.3);
            if on != Some(1) || !pointed {
                return scenario.finish(&time, false, format!("kill step {on:?}: target {:?}, officer at {officer:?}", guidance.target));
            }
            scenario.log(&format!("{:?}; the arrow at the officer; killing them", guidance.objective));
            damage.write(crate::events::Damage { target: test.officer.unwrap(), amount: 1000.0, source: Some(pe) });
            wanted.level = 2;
            next(&mut test, 5);
        }
        5 if name == "mission-cop" && on == Some(2) => {
            scenario.log(&format!("cop dead; {:?}", guidance.objective));
            next(&mut test, 6);
        }
        6 if name == "mission-cop" && since > 1.0 => {
            let lose = run.as_ref().map(|r| matches!(missions.chains[0].missions[r.mission].steps[r.step].kind, StepKind::LoseWanted));
            if lose != Some(true) {
                return scenario.finish(&time, false, format!("still wanted, the mission isn't waiting for that: {lose:?}"));
            }
            // ponytail: the police losing you is tested by the escape scenarios; here it just drops
            wanted.level = 0;
            next(&mut test, 7);
        }
        7 if name == "mission-cop" && run.is_none() && shown.is_some() => {
            let paid = money.0 - test.money;
            let ok = missions.done[0] == 3 && paid == 2500 && missions.unlocked.contains("gunshop:shotgun") && shown.as_ref().is_some_and(|s| s.starts_with("MISSION PASSED"));
            scenario.finish(&time, ok, format!("lost the police: paid {paid}, done {}, unlocked {:?}, banner {shown:?}", missions.done[0], missions.unlocked));
        }
        _ => {}
    }
}
