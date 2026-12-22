//! Sound. Nothing else plays audio: this file listens to what the game already does (messages
//! like `ShotFired` and `Busted`, the player's car, alarms, police, missions, menus) and turns it
//! into `Requests`, which `play` sends to `bevy_audio`. Sounds are made by `tools/gen_sounds.py`
//! (`assets/sounds/*.ogg`).
//!
//! World sounds get quieter with distance from the player (`falloff`, silent past `RANGE`, well
//! inside the simulated area, so nothing `Frozen` is heard); at most `MAX_LOOPS` loops and
//! `MAX_VOICES` sounds in all play at once, the loudest first.
//!
//! Volume (master, effects, mute) is kept in `$XDG_DATA_HOME/geetheeaah2/sound.json`, next to
//! the hints' seen list. Off in scenarios and tests (no audio device on the headless screen):
//! the requests are still made, so tests check them, but nothing is loaded or played. (Without
//! an audio device bevy_audio plays nothing and warns once; `Voice` still clears the one-shots.)

use crate::AppState;
use crate::ambulance::{Ambulance, Job};
use crate::common::{Car, Driving, InPlay, Pedestrian, Player, Walk, Wanted, right};
use crate::events::{BrokeIn, Busted, Died, Exploded, Knocked, Punched, ShotFired};
use crate::schedule::Stage;
use crate::sim_area::Frozen;
use bevy::audio::{AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, Volume};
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
/// A crash this hard (closing speed, as `Car::impact`) is heard: damage.rs's `min_crash_speed`.
const CRASH_SPEED: f32 = 1.0;
/// Sideways speed (cells/s) at which the tyres squeal.
const DRIFT_SPEED: f32 = 1.2;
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
            .add_systems(Update, (clear, keys).chain().in_set(Stage::Input))
            .add_systems(Update, crashes.in_set(Stage::Combat))
            .add_systems(Update, (events, steps, loops, mission_sounds, menu_clicks).in_set(Stage::Presentation));
        if out.on {
            app.add_systems(Startup, load_clips).add_systems(Update, play.after(Stage::Presentation).run_if(in_state(AppState::Play)));
        }
        app.insert_resource(out);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Engine,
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
}

impl Sfx {
    /// How much further away a loop sounds than it is: the phone only carries a few cells
    /// (silent from `RANGE / 3` on), everything else the full `RANGE`.
    fn spread(self) -> f32 {
        if self == Sfx::Phone { 3.0 } else { 1.0 }
    }

    const ALL: [Sfx; 19] = [
        Sfx::Engine,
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
    ];

    fn file(self) -> &'static str {
        match self {
            Sfx::Engine => "engine",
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

fn loudness(at: Option<Vec3>, ear: Vec3) -> f32 {
    at.map_or(1.0, |p| falloff(p.xz().distance(ear.xz())))
}

/// The one-shots to start, with their volume: audible ones, one per kind (the loudest), the
/// loudest first, as many as fit next to the `playing` ones.
pub fn choose_once(once: &[(Sfx, Option<Vec3>)], ear: Vec3, playing: usize) -> Vec<(Sfx, f32)> {
    let mut best: HashMap<Sfx, f32> = HashMap::new();
    for &(s, at) in once {
        let v = loudness(at, ear);
        if v > 0.0 && best.get(&s).is_none_or(|&b| v > b) {
            best.insert(s, v);
        }
    }
    let mut out: Vec<(Sfx, f32)> = best.into_iter().collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then((a.0 as u8).cmp(&(b.0 as u8))));
    out.truncate(MAX_VOICES.saturating_sub(playing));
    out
}

/// The loops to keep going, with their volume: the `MAX_LOOPS` loudest audible ones.
pub fn choose_loops(loops: &[Loop], ear: Vec3) -> Vec<(Loop, f32)> {
    let mut out: Vec<(Loop, f32)> = loops.iter().map(|l| (*l, loudness(Some(ear + (l.at - ear) * l.sfx.spread()), ear))).filter(|(_, v)| *v > 0.0).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out.truncate(MAX_LOOPS);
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
        let screen = matches!(sfx, Sfx::Click | Sfx::Passed | Sfx::Failed | Sfx::Wasted | Sfx::Busted);
        if self.muted { 0.0 } else { self.master * if screen { 1.0 } else { self.effects } * loudness }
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

fn clear(mut req: ResMut<Requests>, driving: Res<Driving>, cars: Query<&Car>, player: Single<&Player>) {
    let ear = driving.0.and_then(|c| cars.get(c).ok()).map_or(player.pos, |c| c.pos);
    *req = Requests { ear, ..default() };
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

/// What goes on while it lasts: the player's engine, tyres and horn, alarms, sirens, the phone.
#[allow(clippy::too_many_arguments)]
fn loops(
    mut req: ResMut<Requests>,
    keys: Res<ButtonInput<KeyCode>>,
    driving: Res<Driving>,
    wanted: Res<Wanted>,
    missions: Option<Res<crate::missions::Missions>>,
    phones: Option<Res<crate::missions::Phones>>,
    cars: Query<&Car>,
    alarms: Query<(Entity, &Car), (With<crate::alarms::Alarm>, Without<Frozen>)>,
    police: Query<(Entity, &Car, &crate::police::Police), Without<Frozen>>,
    ambulances: Query<(Entity, &Car, &Ambulance), Without<Frozen>>,
) {
    let mut add = |owner, sfx, at, speed| req.loops.push(Loop { owner, sfx, at, speed });
    if let Some((e, c)) = driving.0.and_then(|e| Some((e, cars.get(e).ok()?))) {
        let pace = (c.vel.length() / c.handling.max_speed.max(0.1)).min(1.5);
        add(e, Sfx::Engine, c.pos, 0.7 + 1.1 * pace);
        if c.vel.dot(right(c.heading)).abs() > DRIFT_SPEED {
            add(e, Sfx::Tyres, c.pos, 1.0);
        }
        if keys.pressed(HORN_KEY) {
            add(e, Sfx::Horn, c.pos, 1.0);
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
    if missions.is_some_and(|m| m.waiting().is_some())
        && let Some(p) = phones.and_then(|ph| ph.0.iter().copied().min_by(|a, b| a.distance(req.ear).total_cmp(&b.distance(req.ear))))
    {
        req.loops.push(Loop { owner: Entity::PLACEHOLDER, sfx: Sfx::Phone, at: p, speed: 1.0 });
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

#[derive(Resource)]
struct Clips(HashMap<Sfx, Handle<AudioSource>>);

/// A one-shot playing: seconds until it goes anyway.
#[derive(Component)]
struct Voice(f32);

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
    mut voices: Query<(Entity, &mut Voice)>,
    mut playing: Query<(Entity, &LoopVoice, Option<&mut AudioSink>)>,
) {
    let mut wanted: HashMap<(Entity, Sfx), (f32, f32)> =
        choose_loops(&req.loops, req.ear).into_iter().map(|(l, v)| ((l.owner, l.sfx), (settings.gain(l.sfx, v), l.speed))).collect();
    if settings.muted {
        wanted.clear();
    }
    for (e, l, sink) in &mut playing {
        match wanted.remove(&(l.0, l.1)) {
            Some((v, speed)) => {
                if let Some(mut s) = sink {
                    s.set_volume(Volume::Linear(v));
                    s.set_speed(speed);
                }
            }
            None => commands.entity(e).despawn(),
        }
    }
    for ((owner, sfx), (v, speed)) in wanted {
        let settings = PlaybackSettings::LOOP.with_volume(Volume::Linear(v)).with_speed(speed);
        commands.spawn((InPlay, AudioPlayer(clips.0[&sfx].clone()), settings, LoopVoice(owner, sfx)));
    }
    let mut n = playing.iter().count();
    for (e, mut v) in &mut voices {
        v.0 -= time.delta_secs();
        if v.0 <= 0.0 {
            commands.entity(e).despawn();
        } else {
            n += 1;
        }
    }
    if settings.muted {
        return;
    }
    for (sfx, v) in choose_once(&req.once, req.ear, n) {
        let settings = PlaybackSettings::DESPAWN.with_volume(Volume::Linear(settings.gain(sfx, v)));
        commands.spawn((InPlay, AudioPlayer(clips.0[&sfx].clone()), settings, Voice(VOICE_SECS)));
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
