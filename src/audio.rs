//! Sound. Nothing else plays audio: this file listens to what the game already does (messages
//! like `ShotFired` and `Busted`, the player's car, alarms, police, missions, menus) and turns it
//! into `Requests`, which `play` sends to `bevy_audio`. Sounds are made by `tools/gen_sounds.py`
//! (`assets/sounds/*.ogg`).
//!
//! World sounds get quieter with distance from the player (`falloff`, silent past `RANGE`, well
//! inside the simulated area, so nothing `Frozen` is heard); at most `MAX_LOOPS` loops and
//! `MAX_VOICES` sounds in all play at once, the loudest first; traffic's engines only get what the
//! other loops leave. They come from the side they are on (`pan`, `place`). While the game is
//! paused (a dialog, the pause menu) they hold (`Requests::holds`); clicks are still heard.
//!
//! Where the level has weather (`Level::weather`: New York) there is more all around: rain,
//! wind, the city far off, thunder, and a radio in the cars you drive (`ambience`). Those loops
//! have no place in the world, only a volume (`faint`), and don't count for the limits.
//!
//! Volume (master, effects, mute) is kept in `$XDG_DATA_HOME/geetheeaah2/sound.json`, next to
//! the hints' seen list. Off in scenarios and tests (no audio device on the headless screen):
//! the requests are still made, so tests check them, but nothing is loaded or played. (Without
//! an audio device bevy_audio plays nothing and warns once; `Voice` still clears the one-shots.)

use crate::ambulance::{Ambulance, Job};
use crate::character::Action;
use crate::common::{Car, Driving, InPlay, Pedestrian, Player, Rng, Sinking, Walk, Wanted};
use crate::events::{BrokeIn, Busted, Died, Exploded, Knocked, Punched, ShotFired};
use crate::menu::{Item, Menu};
use crate::schedule::Stage;
use crate::sim_area::Frozen;
use crate::water::{Jaws, RIPPLE_EVERY, Shark, Swimming};
use crate::weather::{Effects, Weather};
use bevy::audio::{AudioPlayer, AudioSinkPlayback, AudioSource, PlaybackSettings, SpatialAudioSink, Volume};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Sounds the car's horn while held, at the wheel.
pub const HORN_KEY: KeyCode = KeyCode::KeyQ;
/// Sound off and on.
pub const MUTE_KEY: KeyCode = KeyCode::KeyM;
/// Master volume down, up.
pub const VOLUME_KEYS: [KeyCode; 2] = [KeyCode::Minus, KeyCode::Equal];
/// Cells: silent from here on.
const RANGE: f32 = 14.0;
pub const MAX_VOICES: usize = 12;
pub const MAX_LOOPS: usize = 6;
/// Of those, at most this many are traffic's engines, this loud next to the player's own.
const MAX_TRAFFIC: usize = 3;
const TRAFFIC_VOLUME: f32 = 0.35;
/// Slower than this (cells/s) an AI car's engine isn't heard.
const TRAFFIC_SPEED: f32 = 0.2;
/// Cells to the left or right from where a sound comes from that side as much as it can.
const SIDE: f32 = 6.0;
/// A crash this hard (closing speed, as `Car::impact`) is heard: damage.rs's `min_crash_speed`.
const CRASH_SPEED: f32 = 1.0;
/// A footstep every two strides of the walk cycle (player.rs `STRIDE`).
const STEP: f32 = 0.24;
/// A one-shot's entity goes after this long even if it never played (no audio device).
const VOICE_SECS: f32 = 3.0;

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        let out = SoundOutput::default();
        let settings = out.file.as_ref().map(|f| SoundSettings::load(f)).unwrap_or_default();
        app.insert_resource(settings)
            .init_resource::<Requests>()
            // (menu.rs and character.rs add them too; not every test has those)
            .add_message::<Item>()
            .add_message::<Action>()
            // the title screen clicks too, so these two (and `play`) run outside play as well
            .add_systems(Update, (clear.before(Stage::Input), ui_clicks.after(clear)))
            .add_systems(Update, keys.in_set(Stage::Input))
            .add_systems(Update, crashes.in_set(Stage::Combat))
            .add_systems(Update, (events, steps, water, ambience, loops, mission_sounds, menu_clicks).in_set(Stage::Presentation));
        if out.on {
            app.add_systems(Startup, load_clips).add_systems(Update, play.after(Stage::Presentation).after(ui_clicks));
        }
        app.insert_resource(out);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Engine,
    /// An AI car's engine: the same sound, quieter.
    Traffic,
    Tyres,
    Horn,
    Alarm,
    PoliceSiren,
    AmbulanceSiren,
    Phone,
    Crash,
    Explosion,
    Gunshot,
    Punch,
    Step,
    Knock,
    Door,
    Click,
    Passed,
    Failed,
    Wasted,
    Busted,
    Rain,
    Wind,
    /// The city's far traffic.
    Street,
    FarSiren,
    FarHorn,
    Subway,
    Thunder,
    /// Music in the car.
    Radio,
    /// A stroke, something falling into the water, the shark near, its bite.
    Swim,
    Splash,
    Shark,
    Bite,
}

impl Sfx {
    /// How much further away a loop sounds than it is: the phone only carries a few cells
    /// (silent from `RANGE / 3` on), everything else the full `RANGE`.
    fn spread(self) -> f32 {
        if self == Sfx::Phone { 3.0 } else { 1.0 }
    }

    /// The screen's own sounds, not the world's.
    fn screen(self) -> bool {
        matches!(self, Sfx::Click | Sfx::Passed | Sfx::Failed | Sfx::Wasted | Sfx::Busted)
    }

    /// All around, not from a place: always kept, next to the limits.
    fn ambient(self) -> bool {
        matches!(self, Sfx::Rain | Sfx::Wind | Sfx::Street | Sfx::Radio)
    }

    /// Seconds a one-shot's entity stays at most (it goes when the sound ends; this is for when
    /// there is no audio device): longer than the sound.
    fn secs(self) -> f32 {
        if matches!(self, Sfx::Subway | Sfx::FarSiren | Sfx::Thunder) { 8.0 } else { VOICE_SECS }
    }

    const ALL: [Sfx; 32] = [
        Sfx::Engine,
        Sfx::Traffic,
        Sfx::Tyres,
        Sfx::Horn,
        Sfx::Alarm,
        Sfx::PoliceSiren,
        Sfx::AmbulanceSiren,
        Sfx::Phone,
        Sfx::Crash,
        Sfx::Explosion,
        Sfx::Gunshot,
        Sfx::Punch,
        Sfx::Step,
        Sfx::Knock,
        Sfx::Door,
        Sfx::Click,
        Sfx::Passed,
        Sfx::Failed,
        Sfx::Wasted,
        Sfx::Busted,
        Sfx::Rain,
        Sfx::Wind,
        Sfx::Street,
        Sfx::FarSiren,
        Sfx::FarHorn,
        Sfx::Subway,
        Sfx::Thunder,
        Sfx::Radio,
        Sfx::Swim,
        Sfx::Splash,
        Sfx::Shark,
        Sfx::Bite,
    ];

    fn file(self) -> &'static str {
        match self {
            Sfx::Engine | Sfx::Traffic => "engine",
            Sfx::Tyres => "tyres",
            Sfx::Horn => "horn",
            Sfx::Alarm => "alarm",
            Sfx::PoliceSiren => "siren_police",
            Sfx::AmbulanceSiren => "siren_ambulance",
            Sfx::Phone => "phone",
            Sfx::Crash => "crash",
            Sfx::Explosion => "explosion",
            Sfx::Gunshot => "gunshot",
            Sfx::Punch => "punch",
            Sfx::Step => "step",
            Sfx::Knock => "knock",
            Sfx::Door => "door",
            Sfx::Click => "click",
            Sfx::Passed => "passed",
            Sfx::Failed => "failed",
            Sfx::Wasted => "wasted",
            Sfx::Busted => "busted",
            Sfx::Rain => "rain",
            Sfx::Wind => "wind",
            Sfx::Street => "street",
            Sfx::FarSiren => "far_siren",
            Sfx::FarHorn => "far_horn",
            Sfx::Subway => "subway",
            Sfx::Thunder => "thunder",
            Sfx::Radio => "radio",
            Sfx::Swim => "swim",
            Sfx::Splash => "splash",
            Sfx::Shark => "shark",
            Sfx::Bite => "bite",
        }
    }
}

/// What should sound this frame, made fresh each frame.
#[derive(Resource, Default, Debug)]
pub struct Requests {
    /// Where the player hears from (their car's position at the wheel).
    pub ear: Vec3,
    /// One-shots: where (`None`: the screen's own sounds, never quieter: menus, banners).
    pub once: Vec<(Sfx, Option<Vec3>)>,
    /// Loops going on now: whose, which, where, playback speed (the engine's pitch).
    pub loops: Vec<Loop>,
    /// The game is paused; with a menu (the pause menu, the title) up.
    paused: bool,
    menu: bool,
}

impl Requests {
    /// Whether `sfx` waits for the game to go on: the world's sounds in any pause, a banner's
    /// only in a menu (MISSION PASSED plays on under a dialog), clicks never.
    pub fn holds(&self, sfx: Sfx) -> bool {
        self.paused && sfx != Sfx::Click && (self.menu || !sfx.screen())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Loop {
    pub owner: Entity,
    pub sfx: Sfx,
    pub at: Vec3,
    pub speed: f32,
}

/// 1 at the player, 0 from `RANGE` on, falling faster near the edge.
pub fn falloff(dist: f32) -> f32 {
    (1.0 - dist / RANGE).clamp(0.0, 1.0).powi(2)
}

/// Where something heard at `volume` (0..1) would be, straight ahead: for what is all around.
fn faint(ear: Vec3, volume: f32) -> Vec3 {
    ear - Vec3::Z * RANGE * (1.0 - volume.clamp(0.0, 1.0).sqrt())
}

fn loudness(at: Option<Vec3>, ear: Vec3) -> f32 {
    at.map_or(1.0, |p| falloff(p.xz().distance(ear.xz())))
}

/// How far to the side `at` is heard: -1 left .. 1 right (the camera always looks north).
fn pan(at: Option<Vec3>, ear: Vec3) -> f32 {
    at.map_or(0.0, |p| ((p.x - ear.x) / SIDE).clamp(-1.0, 1.0))
}

/// Where to put a sound for bevy's spatial audio, and what to multiply its volume by. Bevy
/// (rodio) only pans by its own falloff: a sound `x` right of the middle, between the default
/// ears at -2 and 2, is (3/4 - x/8) / (2 - x)² loud in the right ear. Dividing by that keeps the
/// nearer ear at our own `falloff`; the other one gets down to about a quarter.
fn place(pan: f32) -> (Transform, f32) {
    let x = pan * 0.8;
    (Transform::from_xyz(x, 0.0, 0.0), (2.0 - x.abs()).powi(2) / (0.75 - x.abs() / 8.0))
}

/// The one-shots to start, with their volume and `pan`: audible ones, one per kind (the loudest), the
/// loudest first, as many as fit next to the `playing` ones.
pub fn choose_once(once: &[(Sfx, Option<Vec3>)], ear: Vec3, playing: usize) -> Vec<(Sfx, f32, f32)> {
    let mut best: HashMap<Sfx, (f32, f32)> = HashMap::new();
    for &(s, at) in once {
        let v = loudness(at, ear);
        if v > 0.0 && best.get(&s).is_none_or(|b| v > b.0) {
            best.insert(s, (v, pan(at, ear)));
        }
    }
    let mut out: Vec<(Sfx, f32, f32)> = best.into_iter().map(|(s, (v, p))| (s, v, p)).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then((a.0 as u8).cmp(&(b.0 as u8))));
    out.truncate(MAX_VOICES.saturating_sub(playing));
    out
}

/// The loops to keep going, with their volume: the `MAX_LOOPS` loudest audible ones,
/// traffic's engines (the nearest `MAX_TRAFFIC`) after all others; the ambient ones on top.
pub fn choose_loops(loops: &[Loop], ear: Vec3) -> Vec<(Loop, f32)> {
    let mut out: Vec<(Loop, f32)> = loops.iter().map(|l| (*l, loudness(Some(ear + (l.at - ear) * l.sfx.spread()), ear))).filter(|(_, v)| *v > 0.0).collect();
    let around: Vec<(Loop, f32)> = out.extract_if(.., |(l, _)| l.sfx.ambient()).collect();
    let traffic = |l: &Loop| l.sfx == Sfx::Traffic;
    out.sort_by(|a, b| traffic(&a.0).cmp(&traffic(&b.0)).then(b.1.total_cmp(&a.1)));
    let others = out.iter().filter(|(l, _)| !traffic(l)).count();
    out.truncate(MAX_LOOPS.min(others + MAX_TRAFFIC));
    out.extend(around);
    out
}

/// The player's volume settings, kept in `SoundOutput::file`.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SoundSettings {
    /// Everything, 0..1.
    pub master: f32,
    /// The world's sounds (not menus and banners), 0..1.
    pub effects: f32,
    pub muted: bool,
}

impl Default for SoundSettings {
    fn default() -> Self {
        SoundSettings { master: 0.8, effects: 1.0, muted: false }
    }
}

impl SoundSettings {
    /// The file's settings, or the defaults if there is none (or it can't be read).
    pub fn load(file: &std::path::Path) -> SoundSettings {
        std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, file: &std::path::Path) {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(file, serde_json::to_string_pretty(self).unwrap()) {
            warn!("{}: {e}", file.display());
        }
    }

    /// The volume of a sound of `loudness` (from `falloff`; screen sounds 1).
    fn gain(&self, sfx: Sfx, loudness: f32) -> f32 {
        let kind = if sfx.screen() { 1.0 } else { self.effects } * if sfx == Sfx::Traffic { TRAFFIC_VOLUME } else { 1.0 };
        if self.muted { 0.0 } else { self.master * kind * loudness }
    }
}

/// Whether sound plays and where the settings live (`None`: nowhere, nothing kept).
#[derive(Resource, Clone, Debug)]
pub struct SoundOutput {
    pub on: bool,
    pub file: Option<PathBuf>,
}

impl Default for SoundOutput {
    /// The game: on, settings in the user's data folder; scenarios and tests: off, no file.
    /// `SOUND=1` turns it on in a scenario too (to check playing on a machine with sound).
    fn default() -> Self {
        let forced = std::env::var("SOUND").is_ok_and(|v| v == "1");
        if cfg!(test) || (std::env::var("SCENARIO").is_ok() && !forced) {
            return SoundOutput { on: false, file: None };
        }
        let file = crate::hints::data_file(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"), "sound.json");
        SoundOutput { on: true, file }
    }
}

fn clear(mut req: ResMut<Requests>, driving: Res<Driving>, cars: Query<&Car>, player: Option<Single<&Player>>, time: Res<Time<Virtual>>, menus: Query<(), With<Menu>>) {
    let ear = driving.0.and_then(|c| cars.get(c).ok()).map(|c| c.pos).or(player.map(|p| p.pos)).unwrap_or_default();
    *req = Requests { ear, paused: time.is_paused(), menu: !menus.is_empty(), ..default() };
}

/// Mute and the master volume, saved at once.
fn keys(keys: Res<ButtonInput<KeyCode>>, mut settings: ResMut<SoundSettings>, out: Res<SoundOutput>) {
    let step = if keys.just_pressed(VOLUME_KEYS[0]) {
        -0.1
    } else if keys.just_pressed(VOLUME_KEYS[1]) {
        0.1
    } else {
        0.0
    };
    let mute = keys.just_pressed(MUTE_KEY);
    if step == 0.0 && !mute {
        return;
    }
    settings.master = ((settings.master + step) * 10.0).round().clamp(0.0, 10.0) / 10.0;
    settings.muted ^= mute;
    if let Some(f) = &out.file {
        settings.save(f);
    }
}

/// Crashes, read before damage.rs takes `Car::impact` (Stage::Damage): once per bump.
fn crashes(mut req: ResMut<Requests>, cars: Query<(Entity, &Car), Without<Frozen>>, mut touching: Local<HashSet<Entity>>) {
    let now: HashSet<Entity> = cars.iter().filter(|(_, c)| c.impact >= CRASH_SPEED).map(|(e, _)| e).collect();
    for (e, c) in &cars {
        if now.contains(&e) && !touching.contains(&e) {
            req.once.push((Sfx::Crash, Some(c.pos)));
        }
    }
    *touching = now;
}

#[allow(clippy::too_many_arguments)]
fn events(
    mut req: ResMut<Requests>,
    mut shots: MessageReader<ShotFired>,
    mut booms: MessageReader<Exploded>,
    mut punches: MessageReader<Punched>,
    mut knocks: MessageReader<Knocked>,
    mut break_ins: MessageReader<BrokeIn>,
    mut busted: MessageReader<Busted>,
    mut died: MessageReader<Died>,
    map: Res<crate::editor::MapRes>,
    people: Query<&Pedestrian>,
    cars: Query<&Car>,
    players: Query<(), With<Player>>,
) {
    let once = &mut req.once;
    once.extend(shots.read().map(|s| (Sfx::Gunshot, Some(s.from))));
    once.extend(booms.read().map(|b| (Sfx::Explosion, Some(b.at))));
    once.extend(punches.read().map(|p| (Sfx::Punch, people.get(p.target).ok().map(|t| t.pos))));
    once.extend(knocks.read().filter_map(|k| map.map.objects.get(k.object)).map(|o| (Sfx::Knock, Some(Vec3::from(o.pos)))));
    once.extend(break_ins.read().map(|b| (Sfx::Door, cars.get(b.car).ok().map(|c| c.pos))));
    once.extend(busted.read().map(|_| (Sfx::Busted, None)));
    once.extend(died.read().filter(|d| players.contains(d.entity)).map(|_| (Sfx::Wasted, None)));
}

/// The player's footsteps, on foot.
fn steps(mut req: ResMut<Requests>, driving: Res<Driving>, player: Single<(&Player, &Walk)>, mut last: Local<f32>) {
    let (p, w) = *player;
    if driving.0.is_none() && w.moving && (w.walked / STEP).floor() != (*last / STEP).floor() {
        req.once.push((Sfx::Step, Some(p.pos)));
    }
    *last = w.walked;
}

/// An engine's playback speed: higher the faster the car goes.
fn pitch(c: &Car) -> f32 {
    0.7 + 1.1 * (c.vel.length() / c.handling.max_speed.max(0.1)).min(1.5)
}

/// What goes on while it lasts: the player's engine, tyres and horn, traffic's engines,
/// alarms, sirens, the phone.
#[allow(clippy::too_many_arguments)]
fn loops(
    mut req: ResMut<Requests>,
    keys: Res<ButtonInput<KeyCode>>,
    driving: Res<Driving>,
    wanted: Res<Wanted>,
    missions: Option<Res<crate::missions::Missions>>,
    guidance: Option<Res<crate::missions::Guidance>>,
    marks: Res<crate::tracks::Marks>,
    cars: Query<&Car>,
    traffic: Query<(Entity, &Car), (With<crate::traffic::CarAi>, Without<Frozen>)>,
    alarms: Query<(Entity, &Car), (With<crate::alarms::Alarm>, Without<Frozen>)>,
    police: Query<(Entity, &Car, &crate::police::Police), Without<Frozen>>,
    ambulances: Query<(Entity, &Car, &Ambulance), Without<Frozen>>,
) {
    let mut add = |owner, sfx, at, speed| req.loops.push(Loop { owner, sfx, at, speed });
    if let Some((e, c)) = driving.0.and_then(|e| Some((e, cars.get(e).ok()?))) {
        add(e, Sfx::Engine, c.pos, pitch(c));
        if marks.laying(e) {
            add(e, Sfx::Tyres, c.pos, 1.0);
        }
        if keys.pressed(HORN_KEY) {
            add(e, Sfx::Horn, c.pos, 1.0);
        }
    }
    for (e, c) in &traffic {
        if driving.0 != Some(e) && c.vel.length() > TRAFFIC_SPEED {
            add(e, Sfx::Traffic, c.pos, pitch(c));
        }
    }
    for (e, c) in &alarms {
        add(e, Sfx::Alarm, c.pos, 1.0);
    }
    if wanted.level > 0 {
        for (e, c, p) in &police {
            if !p.out {
                add(e, Sfx::PoliceSiren, c.pos, 1.0);
            }
        }
    }
    let on_duty = missions.as_ref().is_some_and(|m| m.side_job() == Some(crate::ambulance::SCRIPT));
    for (e, c, a) in &ambulances {
        if matches!(a.job, Job::Fetch(_)) || (on_duty && driving.0 == Some(e)) {
            add(e, Sfx::AmbulanceSiren, c.pos, 1.0);
        }
    }
    // the nearest one ringing
    if let Some(p) = guidance.and_then(|g| g.calls.iter().map(|c| c.at).min_by(|a, b| a.distance(req.ear).total_cmp(&b.distance(req.ear)))) {
        req.loops.push(Loop { owner: Entity::PLACEHOLDER, sfx: Sfx::Phone, at: p, speed: 1.0 });
    }
}

/// Swimming strokes (one per ripple), whoever or whatever falls into the water, the shark: it
/// sounds from where it is, faster the nearer it gets, and its bite.
fn water(
    mut req: ResMut<Requests>,
    player: Single<(&Player, Option<&Swimming>)>,
    fell: Query<(), Added<Swimming>>,
    sinking: Query<&Car, Added<Sinking>>,
    sharks: Query<(Entity, &Shark)>,
    jaws: Query<(), Added<Jaws>>,
    mut last: Local<f32>,
) {
    let (p, swimming) = *player;
    let swum = swimming.map_or(0.0, |s| (s.swum / RIPPLE_EVERY).floor());
    if swum > *last {
        req.once.push((Sfx::Swim, Some(p.pos)));
    }
    *last = swum;
    if !fell.is_empty() {
        req.once.push((Sfx::Splash, Some(p.pos)));
    }
    req.once.extend(sinking.iter().map(|c| (Sfx::Splash, Some(c.pos))));
    if !jaws.is_empty() {
        req.once.push((Sfx::Bite, Some(p.pos)));
    }
    for (e, s) in &sharks {
        let at = Vec3::new(s.at.x, p.pos.y, s.at.y);
        let near = 1.0 - (at.distance(p.pos) / 1.5).min(1.0);
        req.loops.push(Loop { owner: e, sfx: Sfx::Shark, at, speed: 0.85 + 0.6 * near });
    }
}

/// How loud all that is around is, next to the world's own sounds.
const RAIN_VOLUME: f32 = 0.5;
const WIND_VOLUME: f32 = 0.45;
const STREET_VOLUME: f32 = 0.4;
const RADIO_VOLUME: f32 = 0.35;
/// Seconds between far sirens, horns and subways (random in between).
const FAR_EVERY: (f32, f32) = (9.0, 30.0);

/// The level's weather and the city around: rain (duller indoors), wind, far traffic, now and
/// then something in the distance, thunder; at the wheel, the radio (not on a motorbike).
#[allow(clippy::too_many_arguments)]
fn ambience(
    mut req: ResMut<Requests>,
    time: Res<Time>,
    level: Option<Res<crate::levels::Level>>,
    weather: Option<Res<Weather>>,
    effects: Option<Res<Effects>>,
    view: Option<Res<crate::editor::MeshView>>,
    driving: Res<Driving>,
    cars: Query<&Car>,
    mut far: Local<(Rng, f32)>,
) {
    let (Some(level), Some(w), Some(effects)) = (level, weather, effects) else { return };
    let ear = req.ear;
    let indoors = if view.is_some_and(|v| !v.see_through.is_empty()) { 0.35 } else { 1.0 };
    let mut around = |sfx, volume: f32| {
        if volume > 0.0 {
            req.loops.push(Loop { owner: Entity::PLACEHOLDER, sfx, at: faint(ear, volume), speed: 1.0 });
        }
    };
    around(Sfx::Rain, w.rain * RAIN_VOLUME * indoors);
    around(Sfx::Wind, w.rain.max(w.snow) * WIND_VOLUME * indoors);
    if effects.thunder {
        req.once.push((Sfx::Thunder, Some(faint(ear, 0.9 * indoors))));
    }
    if level.weather.is_empty() {
        return;
    }
    let mut around = |sfx, volume: f32| req.loops.push(Loop { owner: Entity::PLACEHOLDER, sfx, at: faint(ear, volume), speed: 1.0 });
    around(Sfx::Street, STREET_VOLUME * indoors);
    if driving.0.and_then(|e| cars.get(e).ok()).is_some_and(|c| !c.rider) {
        around(Sfx::Radio, RADIO_VOLUME);
    }
    let (rng, left) = &mut *far;
    *left -= time.delta_secs();
    if *left <= 0.0 {
        *left = rng.range(FAR_EVERY.0, FAR_EVERY.1);
        let sfx = [Sfx::FarSiren, Sfx::FarHorn, Sfx::FarHorn, Sfx::Subway][rng.pick(4)];
        // from some side, never close
        let side = Vec3::X * rng.range(-SIDE, SIDE);
        req.once.push((sfx, Some(faint(ear, rng.range(0.2, 0.45)) + side)));
    }
}

/// MISSION PASSED / FAILED (the banner, the frame it's set) and the dialog's lines going by.
fn mission_sounds(mut req: ResMut<Requests>, guidance: Option<Res<crate::missions::Guidance>>, dialog: Option<Res<crate::dialog::Dialog>>, mut lines: Local<usize>) {
    if let Some(g) = guidance.filter(|g| g.is_changed())
        && let Some((passed, _)) = &g.banner
    {
        req.once.push((if *passed { Sfx::Passed } else { Sfx::Failed }, None));
    }
    let n = dialog.map_or(0, |d| d.lines.len());
    if n != *lines {
        req.once.push((Sfx::Click, None));
        *lines = n;
    }
}

/// A click when a shop or garage menu opens, closes or moves.
fn menu_clicks(
    mut req: ResMut<Requests>,
    shop: Option<Res<crate::shops::ShopMenu>>,
    garage: Option<Res<crate::garage::GarageMenu>>,
    mut last: Local<(Option<usize>, usize, Option<usize>, Option<Entity>, usize, String)>,
) {
    let (s, g) = (shop.as_deref(), garage.as_deref());
    let now = (
        s.and_then(|m| m.sign),
        s.map_or(0, |m| m.selected),
        s.and_then(|m| m.picking),
        g.and_then(|m| m.car),
        g.map_or(0, |m| m.selected),
        s.map_or(String::new(), |m| m.message.clone()),
    );
    if now != *last {
        req.once.push((Sfx::Click, None));
        *last = now;
    }
}

/// A click when the title's or pause menu's selection moves, and when anything on them or on
/// the character screen is picked.
fn ui_clicks(mut req: ResMut<Requests>, menus: Query<(Entity, &Menu)>, mut items: MessageReader<Item>, mut actions: MessageReader<Action>, mut last: Local<Option<(Entity, usize)>>) {
    let now = menus.iter().next().map(|(e, m)| (e, m.selected));
    // (a menu opening isn't a move)
    let moved = now.zip(*last).is_some_and(|(n, l)| n.0 == l.0 && n.1 != l.1);
    *last = now;
    if items.read().count() + actions.read().count() > 0 || moved {
        req.once.push((Sfx::Click, None));
    }
}

#[derive(Resource)]
struct Clips(HashMap<Sfx, Handle<AudioSource>>);

/// A one-shot playing: which, seconds until it goes anyway.
#[derive(Component)]
struct Voice(Sfx, f32);

/// A loop playing: whose, which.
#[derive(Component)]
struct LoopVoice(Entity, Sfx);

fn load_clips(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Clips(Sfx::ALL.iter().map(|&s| (s, assets.load(format!("sounds/{}.ogg", s.file())))).collect()));
}

/// Starts, tunes and stops the sounds `Requests` asks for. (No audio device: bevy plays
/// nothing; one-shots still go after `VOICE_SECS`.)
#[allow(clippy::type_complexity)]
fn play(
    mut commands: Commands,
    req: Res<Requests>,
    settings: Res<SoundSettings>,
    clips: Res<Clips>,
    time: Res<Time<Real>>,
    mut voices: Query<(Entity, &mut Voice, Option<&SpatialAudioSink>), Without<LoopVoice>>,
    mut playing: Query<(Entity, &LoopVoice, &mut Transform, Option<&mut SpatialAudioSink>)>,
) {
    let hold = |sfx, sink: &SpatialAudioSink| if req.holds(sfx) { sink.pause() } else { sink.play() };
    let mut wanted: HashMap<(Entity, Sfx), (f32, f32, Transform)> = choose_loops(&req.loops, req.ear)
        .into_iter()
        .map(|(l, v)| {
            let (at, boost) = place(pan(Some(l.at), req.ear));
            ((l.owner, l.sfx), (settings.gain(l.sfx, v) * boost, l.speed, at))
        })
        .collect();
    if settings.muted {
        wanted.clear();
    }
    // one-shots get no less room for traffic's engines
    let mut n = 0;
    for (e, l, mut t, sink) in &mut playing {
        n += (l.1 != Sfx::Traffic && !l.1.ambient()) as usize;
        match wanted.remove(&(l.0, l.1)) {
            Some((v, speed, at)) => {
                t.set_if_neq(at);
                if let Some(mut s) = sink {
                    s.set_volume(Volume::Linear(v));
                    s.set_speed(speed);
                    hold(l.1, &s);
                }
            }
            None => commands.entity(e).despawn(),
        }
    }
    for ((owner, sfx), (v, speed, at)) in wanted {
        if !req.holds(sfx) {
            let settings = PlaybackSettings::LOOP.with_spatial(true).with_volume(Volume::Linear(v)).with_speed(speed);
            commands.spawn((InPlay, AudioPlayer(clips.0[&sfx].clone()), settings, at, LoopVoice(owner, sfx)));
        }
    }
    for (e, mut v, sink) in &mut voices {
        if let Some(s) = sink {
            hold(v.0, s);
        }
        if req.holds(v.0) {
            continue; // its time stands still too, and it leaves the clicks their room
        }
        v.1 -= time.delta_secs();
        if v.1 <= 0.0 {
            commands.entity(e).despawn();
        } else {
            n += 1;
        }
    }
    if settings.muted {
        return;
    }
    for (sfx, v, pan) in choose_once(&req.once, req.ear, n) {
        if req.holds(sfx) {
            continue;
        }
        let (at, boost) = place(pan);
        let settings = PlaybackSettings::DESPAWN.with_spatial(true).with_volume(Volume::Linear(settings.gain(sfx, v) * boost));
        let mut voice = commands.spawn((AudioPlayer(clips.0[&sfx].clone()), settings, at, Voice(sfx, sfx.secs())));
        // the click that leaves the game is still heard
        if sfx != Sfx::Click {
            voice.insert(InPlay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quieter_with_distance_and_silent_past_the_range() {
        assert_eq!(falloff(0.0), 1.0);
        assert!(falloff(3.0) > falloff(6.0) && falloff(6.0) > 0.0);
        assert_eq!(falloff(RANGE), 0.0);
        assert_eq!(falloff(RANGE * 3.0), 0.0);
        let ear = Vec3::ZERO;
        assert_eq!(loudness(None, ear), 1.0, "screen sounds are never quieter");
        assert_eq!(loudness(Some(Vec3::new(3.0, 5.0, 4.0)), ear), falloff(5.0), "height doesn't count");
        assert!(RANGE / Sfx::Phone.spread() < 5.0, "the phone only carries a few cells");

        // left and right, as rodio's `Spatial` works it out for ears at -2 and 2
        let ears = |x: f32| {
            let (t, boost) = place(pan(Some(Vec3::new(x, 0.0, -3.0)), ear));
            let (l, r) = (t.translation.x + 2.0, 2.0 - t.translation.x);
            [(l, r), (r, l)].map(|(near, far)| (((near - far) / 4.0 + 1.0) / 4.0 + 0.5) * (1.0 / near.powi(2)).min(1.0) * boost)
        };
        let close = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-4;
        assert!(close(ears(0.0), [1.0, 1.0]), "in the middle: as loud as without panning");
        let [left, right] = ears(SIDE);
        assert!((right - 1.0).abs() < 1e-4 && left > 0.15 && left < 0.35, "on the right: {left} {right}");
        assert!(close(ears(-SIDE * 2.0), [right, left]), "on the left: mirrored");
        assert!(ears(1.0)[0] > ears(3.0)[0] && ears(3.0)[0] > left, "bit by bit");
        assert_eq!(pan(None, ear), 0.0, "screen sounds: in the middle");
    }

    #[test]
    fn at_most_so_many_at_once_the_loudest_first() {
        let ear = Vec3::ZERO;
        let at = |d: f32| Some(Vec3::new(d, 0.0, 0.0));
        let once = [(Sfx::Step, at(1.0)), (Sfx::Step, at(0.5)), (Sfx::Gunshot, at(8.0)), (Sfx::Crash, at(2.0)), (Sfx::Explosion, at(RANGE + 1.0)), (Sfx::Click, None)];
        let all = choose_once(&once, ear, 0);
        assert_eq!(all.iter().map(|c| c.0).collect::<Vec<_>>(), [Sfx::Click, Sfx::Step, Sfx::Crash, Sfx::Gunshot], "one step, the far explosion silent");
        assert_eq!(all[1].1, falloff(0.5), "the nearer step");
        let room = choose_once(&once, ear, MAX_VOICES - 2);
        assert_eq!(room.iter().map(|c| c.0).collect::<Vec<_>>(), [Sfx::Click, Sfx::Step]);
        assert!(choose_once(&once, ear, MAX_VOICES + 3).is_empty());

        let loops: Vec<Loop> = (0..10).map(|i| Loop { owner: Entity::from_raw_u32(i + 1).unwrap(), sfx: Sfx::Alarm, at: Vec3::new(i as f32, 0.0, 0.0), speed: 1.0 }).collect();
        let kept = choose_loops(&loops, ear);
        assert_eq!(kept.len(), MAX_LOOPS);
        assert!(kept.iter().all(|(l, _)| l.at.x < MAX_LOOPS as f32), "the nearest ones");

        // traffic's engines: the nearest few, and only where the others leave room
        let traffic: Vec<Loop> = loops.iter().map(|l| Loop { sfx: Sfx::Traffic, ..*l }).collect();
        let kept = choose_loops(&traffic, ear);
        assert!(kept.len() == MAX_TRAFFIC && kept.iter().all(|(l, _)| l.at.x < MAX_TRAFFIC as f32), "{kept:?}");
        let crowded = |n: usize| choose_loops(&[&traffic[..], &loops[10 - n..]].concat(), ear).iter().filter(|(l, _)| l.sfx == Sfx::Traffic).count();
        assert_eq!([crowded(MAX_LOOPS), crowded(MAX_LOOPS - 1)], [0, 1], "far alarms before near traffic");

        // what is all around: at its volume, whatever else goes on
        let rain = Loop { sfx: Sfx::Rain, at: faint(ear, 0.3), ..loops[0] };
        let kept = choose_loops(&[&loops[..], &[rain]].concat(), ear);
        assert!(kept.len() == MAX_LOOPS + 1 && kept.iter().any(|(l, v)| l.sfx == Sfx::Rain && (v - 0.3).abs() < 1e-4), "{kept:?}");
    }

    #[test]
    fn settings_saved_and_loaded() {
        let dir = std::env::temp_dir().join(format!("geetheeaah2-sound-{}", std::process::id()));
        let file = dir.join("geetheeaah2/sound.json");
        assert_eq!(SoundSettings::load(&file), SoundSettings::default(), "no file: the defaults");
        let s = SoundSettings { master: 0.3, effects: 0.5, muted: true };
        s.save(&file);
        assert_eq!(SoundSettings::load(&file), s);
        std::fs::write(&file, r#"{"master": 0.6}"#).unwrap();
        assert_eq!(SoundSettings::load(&file), SoundSettings { master: 0.6, ..default() }, "missing fields: their defaults");
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!(s.gain(Sfx::Gunshot, 1.0), 0.0, "muted");
        let s = SoundSettings { muted: false, ..s };
        assert_eq!(s.gain(Sfx::Gunshot, 0.5), 0.3 * 0.5 * 0.5);
        assert_eq!(s.gain(Sfx::Passed, 1.0), 0.3, "screen sounds: master only");
    }
}
