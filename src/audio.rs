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
//! There is more all around (`ambience`): rain, wind and thunder where the level has them, the
//! city far off, the sea, gulls and crickets, and a radio in the cars you drive. Those loops have
//! no place in the world, only a volume (`faint`), and don't count for the limits. Nor do the
//! radios you hear from outside (`LoudRadio`, `Sfx::RadioOut`), the nearest `MAX_RADIOS`: a dull
//! version of the song, from where the car is.
//!
//! Most sounds have several takes (`Sfx::file`): engines and horns by kind of car, one-shots
//! another one each time, a little higher or lower.
//!
//! Volume (master, effects, mute) is kept in `$XDG_DATA_HOME/geetheeaah2/sound.json`, next to
//! the hints' seen list. Off in scenarios and tests (no audio device on the headless screen):
//! the requests are still made, so tests check them, but nothing is loaded or played. (Without
//! an audio device bevy_audio plays nothing and warns once; `Voice` still clears the one-shots.)

use crate::ambulance::{Ambulance, Job};
use crate::character::Action;
use crate::common::{Car, Driver, Driving, InPlay, Pedestrian, Player, Rng, Sinking, Walk, Wanted};
use crate::events::{BrokeIn, Busted, Died, Exploded, Knocked, Punched, ShotFired};
use crate::menu::{Item, Menu};
use crate::schedule::Stage;
use crate::sim_area::Frozen;
use crate::damage::Wreck;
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
/// Cars with their radio on you hear at once, next to the limits.
const MAX_RADIOS: usize = 2;
/// Slower than this (cells/s) an AI car's engine isn't heard.
const TRAFFIC_SPEED: f32 = 0.2;
/// Cells to the left or right from where a sound comes from that side as much as it can.
const SIDE: f32 = 6.0;
/// A crash this hard (closing speed, as `Car::impact`) is heard: damage.rs's `min_crash_speed`.
const CRASH_SPEED: f32 = 1.0;
/// A footstep every two strides of the walk cycle (player.rs `STRIDE`).
const STEP: f32 = 0.24;
/// A one-shot's entity goes after this long even if it never played (no audio device).
const VOICE_SECS: f32 = 5.0;
/// A crash this hard folds the car up and breaks a window.
const SMASH_SPEED: f32 = 2.2;
/// The sea is heard from this many cells away.
const SEA: i32 = 8;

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
    /// A hard one.
    Smash,
    Explosion,
    /// A pistol, and the other guns.
    Gunshot,
    Smg,
    Shotgun,
    Launcher,
    Punch,
    /// On stone; on grass, sand or earth; on snow.
    Step,
    StepSoft,
    StepSnow,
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
    /// Music in the car, and that of a `LoudRadio` heard from outside it.
    Radio,
    RadioOut,
    /// A stroke, something falling into the water, the shark near, its bite.
    Swim,
    Splash,
    Shark,
    Bite,
    /// The first city's: the sea near you, crickets at night, a seagull.
    Surf,
    Crickets,
    Gull,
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
        matches!(self, Sfx::Rain | Sfx::Wind | Sfx::Street | Sfx::Radio | Sfx::Surf | Sfx::Crickets)
    }

    /// Seconds a one-shot's entity stays at most (it goes when the sound ends; this is for when
    /// there is no audio device): longer than the sound.
    fn secs(self) -> f32 {
        if matches!(self, Sfx::Subway | Sfx::FarSiren | Sfx::Thunder) { 12.0 } else { VOICE_SECS }
    }

    const ALL: [Sfx; 42] = [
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
        Sfx::RadioOut,
        Sfx::Swim,
        Sfx::Splash,
        Sfx::Shark,
        Sfx::Bite,
        Sfx::Smash,
        Sfx::Smg,
        Sfx::Shotgun,
        Sfx::Launcher,
        Sfx::StepSoft,
        Sfx::StepSnow,
        Sfx::Surf,
        Sfx::Crickets,
        Sfx::Gull,
    ];

    /// Its file in assets/sounds, and how many takes of it there are (`name_1`, `name_2`...:
    /// tools/gen_sounds.py). A loop has the take of whose it is, a one-shot another each time.
    fn file(self) -> (&'static str, usize) {
        match self {
            // car, sports car, truck, motorbike (`car_kind`)
            Sfx::Engine | Sfx::Traffic => ("engine", 4),
            Sfx::Horn => ("horn", 4),
            Sfx::Tyres => ("tyres", 2),
            Sfx::Alarm => ("alarm", 3),
            Sfx::PoliceSiren => ("siren_police", 2),
            Sfx::AmbulanceSiren => ("siren_ambulance", 2),
            Sfx::Phone => ("phone", 1),
            Sfx::Crash => ("crash", 4),
            Sfx::Smash => ("smash", 3),
            Sfx::Explosion => ("explosion", 3),
            Sfx::Gunshot => ("gunshot", 3),
            Sfx::Smg => ("smg", 3),
            Sfx::Shotgun => ("shotgun", 2),
            Sfx::Launcher => ("launcher", 1),
            Sfx::Punch => ("punch", 4),
            Sfx::Step => ("step", 5),
            Sfx::StepSoft => ("step_soft", 4),
            Sfx::StepSnow => ("step_snow", 5),
            Sfx::Knock => ("knock", 3),
            Sfx::Door => ("door", 3),
            Sfx::Click => ("click", 1),
            Sfx::Passed => ("passed", 1),
            Sfx::Failed => ("failed", 1),
            Sfx::Wasted => ("wasted", 1),
            Sfx::Busted => ("busted", 1),
            Sfx::Rain => ("rain", 1),
            Sfx::Wind => ("wind", 1),
            Sfx::Street => ("street", 1),
            Sfx::FarSiren => ("far_siren", 2),
            Sfx::FarHorn => ("far_horn", 3),
            Sfx::Subway => ("subway", 1),
            Sfx::Thunder => ("thunder", 3),
            // the first two are the first city's songs
            Sfx::Radio => ("radio", 4),
            Sfx::RadioOut => ("radio_out", 4),
            Sfx::Swim => ("swim", 3),
            Sfx::Splash => ("splash", 2),
            Sfx::Shark => ("shark", 1),
            Sfx::Bite => ("bite", 1),
            Sfx::Surf => ("surf", 1),
            Sfx::Crickets => ("crickets", 1),
            Sfx::Gull => ("gull", 3),
        }
    }

    /// The paths of its takes.
    fn files(self) -> Vec<String> {
        let (name, takes) = self.file();
        (1..=takes).map(|k| if takes == 1 { format!("sounds/{name}.ogg") } else { format!("sounds/{name}_{k}.ogg") }).collect()
    }
}

/// A car whose radio is heard from outside while somebody is in it; for its whole life, put on by
/// `vehicles::spawn_car` (`VehicleDef::loud_radio` is the chance).
#[derive(Component)]
pub struct LoudRadio;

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
    /// Which take of it (round again past the last).
    pub take: usize,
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
/// traffic's engines (the nearest `MAX_TRAFFIC`) after all others; the ambient ones on top, and the
/// nearest `MAX_RADIOS` radios. Each of those has its clear song playing along unheard (volume 0),
/// so the music goes on where it was when you get in.
pub fn choose_loops(loops: &[Loop], ear: Vec3) -> Vec<(Loop, f32)> {
    let mut out: Vec<(Loop, f32)> = loops.iter().map(|l| (*l, loudness(Some(ear + (l.at - ear) * l.sfx.spread()), ear))).filter(|(_, v)| *v > 0.0).collect();
    let around: Vec<(Loop, f32)> = out.extract_if(.., |(l, _)| l.sfx.ambient()).collect();
    let mut radios: Vec<(Loop, f32)> = out.extract_if(.., |(l, _)| l.sfx == Sfx::RadioOut).collect();
    radios.sort_by(|a, b| b.1.total_cmp(&a.1));
    radios.truncate(MAX_RADIOS);
    let traffic = |l: &Loop| l.sfx == Sfx::Traffic;
    out.sort_by(|a, b| traffic(&a.0).cmp(&traffic(&b.0)).then(b.1.total_cmp(&a.1)));
    let others = out.iter().filter(|(l, _)| !traffic(l)).count();
    out.truncate(MAX_LOOPS.min(others + MAX_TRAFFIC));
    out.extend(around);
    out.extend(radios.iter().map(|(l, _)| (Loop { sfx: Sfx::Radio, ..*l }, 0.0)));
    out.extend(radios);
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
            req.once.push((if c.impact < SMASH_SPEED { Sfx::Crash } else { Sfx::Smash }, Some(c.pos)));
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
    guns: Query<&crate::common::Weapon>,
) {
    let once = &mut req.once;
    let gun = |e| match guns.get(e).map_or("", |w| w.kind.as_str()) {
        "smg" => Sfx::Smg,
        "shotgun" => Sfx::Shotgun,
        "launcher" => Sfx::Launcher,
        _ => Sfx::Gunshot, // a pistol; officers and guards
    };
    once.extend(shots.read().map(|s| (gun(s.shooter), Some(s.from))));
    once.extend(booms.read().map(|b| (Sfx::Explosion, Some(b.at))));
    once.extend(punches.read().map(|p| (Sfx::Punch, people.get(p.target).ok().map(|t| t.pos))));
    once.extend(knocks.read().filter_map(|k| map.map.objects.get(k.object)).map(|o| (Sfx::Knock, Some(Vec3::from(o.pos)))));
    once.extend(break_ins.read().map(|b| (Sfx::Door, cars.get(b.car).ok().map(|c| c.pos))));
    once.extend(busted.read().map(|_| (Sfx::Busted, None)));
    once.extend(died.read().filter(|d| players.contains(d.entity)).map(|_| (Sfx::Wasted, None)));
}

/// The player's footsteps, on foot, by what is underfoot.
fn steps(
    mut req: ResMut<Requests>,
    driving: Res<Driving>,
    map: Res<crate::editor::MapRes>,
    ground: Option<Res<crate::tracks::TrackDefs>>,
    weather: Option<Res<Weather>>,
    player: Single<(&Player, &Walk)>,
    mut last: Local<f32>,
) {
    let (p, w) = *player;
    if driving.0.is_none() && w.moving && (w.walked / STEP).floor() != (*last / STEP).floor() {
        let hard = ground.is_none_or(|g| crate::tracks::hard(&map.map, p.pos.x, p.pos.y, p.pos.z, &g.soft_tiles));
        let road = map.map.surface_at(p.pos.x, p.pos.y, p.pos.z, crate::common::PERSON_HEIGHT, crate::common::PERSON_STEP).is_some_and(|s| s.drivable());
        // (the traffic wears the snow off the roads)
        let snow = weather.is_some_and(|w| w.white > 0.35) && !road;
        req.once.push((if snow { Sfx::StepSnow } else if hard { Sfx::Step } else { Sfx::StepSoft }, Some(p.pos)));
    }
    *last = w.walked;
}

/// An engine's playback speed: higher the faster the car goes.
fn pitch(c: &Car) -> f32 {
    0.7 + 1.1 * (c.vel.length() / c.handling.max_speed.max(0.1)).min(1.5)
}

/// Which engine and horn it has: 0 a car, 1 a fast one, 2 a truck, 3 a motorbike.
fn car_kind(c: &Car) -> usize {
    if c.rider {
        3
    } else if c.half.y > 0.14 {
        2
    } else {
        (c.handling.max_speed > 2.3) as usize
    }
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
    traffic: Query<(Entity, &Car, &crate::traffic::CarAi), Without<Frozen>>,
    alarms: Query<(Entity, &Car), (With<crate::alarms::Alarm>, Without<Frozen>)>,
    police: Query<(Entity, &Car, &crate::police::Police), Without<Frozen>>,
    ambulances: Query<(Entity, &Car, &Ambulance), Without<Frozen>>,
) {
    // alarms, sirens and tyres: each car its own
    let own = |e: Entity| e.to_bits() as u32 as usize;
    let mut add = |owner, sfx, at, speed, take| req.loops.push(Loop { owner, sfx, at, speed, take });
    if let Some((e, c)) = driving.0.and_then(|e| Some((e, cars.get(e).ok()?))) {
        add(e, Sfx::Engine, c.pos, pitch(c), car_kind(c));
        if marks.laying(e) {
            add(e, Sfx::Tyres, c.pos, 1.0, own(e));
        }
        if keys.pressed(HORN_KEY) {
            add(e, Sfx::Horn, c.pos, 1.0, car_kind(c));
        }
    }
    for (e, c, ai) in &traffic {
        if driving.0 != Some(e) && c.vel.length() > TRAFFIC_SPEED {
            add(e, Sfx::Traffic, c.pos, pitch(c), car_kind(c));
        }
        if ai.honks(e) {
            add(e, Sfx::Horn, c.pos, 1.0, car_kind(c));
        }
    }
    for (e, c) in &alarms {
        add(e, Sfx::Alarm, c.pos, 1.0, own(e));
    }
    if wanted.level > 0 {
        for (e, c, p) in &police {
            if !p.out {
                add(e, Sfx::PoliceSiren, c.pos, 1.0, own(e));
            }
        }
    }
    let on_duty = missions.as_ref().is_some_and(|m| m.side_job() == Some(crate::ambulance::SCRIPT));
    for (e, c, a) in &ambulances {
        if matches!(a.job, Job::Fetch(_)) || (on_duty && driving.0 == Some(e)) {
            add(e, Sfx::AmbulanceSiren, c.pos, 1.0, own(e));
        }
    }
    // the nearest one ringing
    if let Some(p) = guidance.and_then(|g| g.calls.iter().map(|c| c.at).min_by(|a, b| a.distance(req.ear).total_cmp(&b.distance(req.ear)))) {
        req.loops.push(Loop { owner: Entity::PLACEHOLDER, sfx: Sfx::Phone, at: p, speed: 1.0, take: 0 });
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
        req.loops.push(Loop { owner: e, sfx: Sfx::Shark, at, speed: 0.85 + 0.6 * near, take: 0 });
    }
}

/// How loud all that is around is, next to the world's own sounds.
const RAIN_VOLUME: f32 = 0.6;
const WIND_VOLUME: f32 = 0.45;
const STREET_VOLUME: f32 = 0.4;
const RADIO_VOLUME: f32 = 0.35;
const SURF_VOLUME: f32 = 0.4;
const CRICKETS_VOLUME: f32 = 0.25;
/// Seconds between far sirens, horns and subways (random in between).
const FAR_EVERY: (f32, f32) = (9.0, 30.0);

/// How many cells it is to the sea (or a river) from `at`, up to `SEA`.
fn sea_near(map: &crate::map::Map, at: Vec3) -> Option<i32> {
    let wet = |x: f32, z: f32| map.blocks.get(&[x.floor() as i32, 0, z.floor() as i32]).is_none_or(|b| b.surface == crate::map::Surface::Water);
    (0..=SEA).find(|&r| (0..12).any(|k| { let (s, c) = (k as f32 * std::f32::consts::TAU / 12.0).sin_cos(); wet(at.x + r as f32 * c, at.z + r as f32 * s) }))
}

/// What `ambience` keeps: its random numbers, seconds to the next far sound and to the next look
/// for the sea, how near that is (0..1) and how loud it is by now.
#[derive(Default)]
struct Around {
    rng: Rng,
    far: f32,
    look: f32,
    sea: f32,
    surf: f32,
}

/// All around you: rain (duller indoors), wind and thunder; far traffic, the sea near the shore,
/// now and then something in the distance. Where it never rains there are gulls by day and
/// crickets at night, else sirens and the subway. At the wheel, the radio (not on a motorbike):
/// each car is on one of the level's two stations, also those you hear from outside (`LoudRadio`).
#[allow(clippy::too_many_arguments)]
fn ambience(
    mut req: ResMut<Requests>,
    time: Res<Time>,
    level: Option<Res<crate::levels::Level>>,
    weather: Option<Res<Weather>>,
    effects: Option<Res<Effects>>,
    map: Res<crate::editor::MapRes>,
    view: Option<Res<crate::editor::MeshView>>,
    tod: Option<Res<crate::daynight::TimeOfDay>>,
    (driving, jacking): (Res<Driving>, Query<&crate::player::Jacking>),
    cars: Query<&Car, (Without<Wreck>, Without<Sinking>)>,
    loud: Query<(Entity, &Car, Has<Driver>), (With<LoudRadio>, Without<Wreck>, Without<Sinking>, Without<Frozen>)>,
    mut mine: Local<Around>,
) {
    let (Some(level), Some(w), Some(effects)) = (level, weather, effects) else { return };
    let ear = req.ear;
    let mine = &mut *mine;
    let song = |e: Entity| e.to_bits() as usize % 2 + if level.weather.is_empty() { 0 } else { 2 };
    let dt = time.delta_secs();
    let sunny = level.weather.is_empty();
    let night = tod.map_or(0.0, |t| crate::daynight::light_at(t.hours).night);
    let indoors = if view.is_some_and(|v| !v.see_through.is_empty()) { 0.35 } else { 1.0 };
    mine.look -= dt;
    if mine.look <= 0.0 {
        mine.look = 0.5;
        mine.sea = sea_near(&map.map, ear).map_or(0.0, |r| 1.0 - r as f32 / (SEA + 1) as f32);
    }
    mine.surf += (mine.sea - mine.surf).clamp(-dt, dt);
    let mut around = |sfx, volume: f32| {
        if volume > 0.0 {
            req.loops.push(Loop { owner: Entity::PLACEHOLDER, sfx, at: faint(ear, volume), speed: 1.0, take: 0 });
        }
    };
    around(Sfx::Rain, w.rain * RAIN_VOLUME * indoors);
    around(Sfx::Wind, w.rain.max(w.snow) * WIND_VOLUME * indoors);
    around(Sfx::Surf, mine.surf * SURF_VOLUME * indoors);
    around(Sfx::Street, STREET_VOLUME * if sunny { 0.6 } else { 1.0 } * indoors);
    if sunny {
        around(Sfx::Crickets, night * (1.0 - w.rain) * CRICKETS_VOLUME * indoors);
    }
    if effects.thunder {
        req.once.push((Sfx::Thunder, Some(faint(ear, 0.9 * indoors))));
    }
    if let Some(e) = driving.0.filter(|&e| cars.get(e).is_ok_and(|c| !c.rider)) {
        req.loops.push(Loop { owner: e, sfx: Sfx::Radio, at: faint(ear, RADIO_VOLUME), speed: 1.0, take: song(e) });
    }
    for (e, c, driver) in &loud {
        // (it plays on while you pull the driver out)
        if driving.0 != Some(e) && (driver || jacking.iter().any(|j| j.car == e)) {
            req.loops.push(Loop { owner: e, sfx: Sfx::RadioOut, at: c.pos, speed: 1.0, take: song(e) });
        }
    }
    mine.far -= dt;
    if mine.far <= 0.0 {
        let rng = &mut mine.rng;
        mine.far = rng.range(FAR_EVERY.0, FAR_EVERY.1);
        let sounds = match (sunny, night > 0.5) {
            (false, _) => [Sfx::FarSiren, Sfx::FarHorn, Sfx::FarHorn, Sfx::Subway],
            (true, false) if mine.sea > 0.0 => [Sfx::Gull; 4],
            (true, false) => [Sfx::Gull, Sfx::Gull, Sfx::FarHorn, Sfx::FarHorn],
            (true, true) => [Sfx::FarSiren, Sfx::FarHorn, Sfx::FarHorn, Sfx::FarHorn],
        };
        // from some side, never close
        let (sfx, volume) = (sounds[rng.pick(4)], rng.range(0.2, 0.45) * indoors);
        req.once.push((sfx, Some(faint(ear, volume) + Vec3::X * rng.range(-SIDE, SIDE))));
    }
}

/// A package found or a stunt jump (toast.rs), MISSION PASSED / FAILED (the banner, the frame it's set) and the dialog's lines going by.
fn mission_sounds(
    mut req: ResMut<Requests>,
    found: Query<&crate::toast::Toast, Changed<Text>>,
    guidance: Option<Res<crate::missions::Guidance>>,
    dialog: Option<Res<crate::dialog::Dialog>>,
    mut lines: Local<usize>,
) {
    if found.iter().any(|t| t.shown()) {
        req.once.push((Sfx::Passed, None));
    }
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
struct Clips(HashMap<Sfx, Vec<Handle<AudioSource>>>);

/// A one-shot is never the same twice running: random numbers, and the last take of each.
#[derive(Default)]
struct Takes(Rng, HashMap<Sfx, usize>);

impl Takes {
    fn next(&mut self, sfx: Sfx) -> usize {
        let n = sfx.file().1;
        let last = self.1.entry(sfx).or_default();
        *last = if n == 1 { 0 } else { (*last + 1 + self.0.pick(n - 1)) % n };
        *last
    }
}

/// A one-shot playing: which, seconds until it goes anyway.
#[derive(Component)]
struct Voice(Sfx, f32);

/// A loop playing: whose, which.
#[derive(Component)]
struct LoopVoice(Entity, Sfx);

fn load_clips(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Clips(Sfx::ALL.iter().map(|&s| (s, s.files().into_iter().map(|f| assets.load(f)).collect())).collect()));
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
    mut takes: Local<Takes>,
) {
    let hold = |sfx, sink: &SpatialAudioSink| if req.holds(sfx) { sink.pause() } else { sink.play() };
    let mut wanted: HashMap<(Entity, Sfx), (f32, f32, Transform, usize)> = choose_loops(&req.loops, req.ear)
        .into_iter()
        .map(|(l, v)| {
            let (at, boost) = place(pan(Some(l.at), req.ear));
            ((l.owner, l.sfx), (settings.gain(l.sfx, v) * boost, l.speed, at, l.take))
        })
        .collect();
    if settings.muted {
        wanted.clear();
    }
    // one-shots get no less room for traffic's engines
    let mut n = 0;
    for (e, l, mut t, sink) in &mut playing {
        n += (!matches!(l.1, Sfx::Traffic | Sfx::RadioOut) && !l.1.ambient()) as usize;
        match wanted.remove(&(l.0, l.1)) {
            Some((v, speed, at, _)) => {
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
    for ((owner, sfx), (v, speed, at, take)) in wanted {
        if !req.holds(sfx) {
            let settings = PlaybackSettings::LOOP.with_spatial(true).with_volume(Volume::Linear(v)).with_speed(speed);
            commands.spawn((InPlay, AudioPlayer(clips.0[&sfx][take % sfx.file().1].clone()), settings, at, LoopVoice(owner, sfx)));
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
        // the world's sounds a little higher or lower each time
        let speed = if sfx.screen() { 1.0 } else { takes.0.range(0.94, 1.06) };
        let settings = PlaybackSettings::DESPAWN.with_spatial(true).with_volume(Volume::Linear(settings.gain(sfx, v) * boost)).with_speed(speed);
        let mut voice = commands.spawn((AudioPlayer(clips.0[&sfx][takes.next(sfx)].clone()), settings, at, Voice(sfx, sfx.secs())));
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

        let loops: Vec<Loop> = (0..10).map(|i| Loop { owner: Entity::from_raw_u32(i + 1).unwrap(), sfx: Sfx::Alarm, at: Vec3::new(i as f32, 0.0, 0.0), speed: 1.0, take: 0 }).collect();
        let kept = choose_loops(&loops, ear);
        assert_eq!(kept.len(), MAX_LOOPS);
        assert!(kept.iter().all(|(l, _)| l.at.x < MAX_LOOPS as f32), "the nearest ones");

        // traffic's engines: the nearest few, and only where the others leave room
        let traffic: Vec<Loop> = loops.iter().map(|l| Loop { sfx: Sfx::Traffic, ..*l }).collect();
        let kept = choose_loops(&traffic, ear);
        assert!(kept.len() == MAX_TRAFFIC && kept.iter().all(|(l, _)| l.at.x < MAX_TRAFFIC as f32), "{kept:?}");
        let crowded = |n: usize| choose_loops(&[&traffic[..], &loops[10 - n..]].concat(), ear).iter().filter(|(l, _)| l.sfx == Sfx::Traffic).count();
        assert_eq!([crowded(MAX_LOOPS), crowded(MAX_LOOPS - 1)], [0, 1], "far alarms before near traffic");

        // every take there is, and nothing in the folder that isn't used
        let files: HashSet<String> = Sfx::ALL.iter().flat_map(|s| s.files()).collect();
        let there: HashSet<String> = std::fs::read_dir("assets/sounds").unwrap().map(|f| format!("sounds/{}", f.unwrap().file_name().to_string_lossy())).collect();
        assert_eq!(files, there);
        // another take each time, all of them in the end
        let mut takes = Takes::default();
        let heard: Vec<usize> = (0..60).map(|_| takes.next(Sfx::Step)).collect();
        assert!(heard.windows(2).all(|w| w[0] != w[1]) && (0..5).all(|k| heard.contains(&k)), "{heard:?}");

        // radios: next to all that, the nearest, each with its clear song unheard
        let radios: Vec<Loop> = loops.iter().map(|l| Loop { sfx: Sfx::RadioOut, ..*l }).collect();
        let kept = choose_loops(&[&loops[..], &traffic[..], &radios[..]].concat(), ear);
        let of = |s: Sfx| kept.iter().filter(|(l, _)| l.sfx == s).map(|(l, v)| (l.at.x as usize, *v)).collect::<Vec<_>>();
        assert_eq!((of(Sfx::Alarm).len(), of(Sfx::RadioOut)), (MAX_LOOPS, vec![(0, 1.0), (1, falloff(1.0))]));
        assert_eq!(of(Sfx::Radio), [(0, 0.0), (1, 0.0)]);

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
