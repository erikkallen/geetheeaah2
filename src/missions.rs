//! Missions: chains of jobs read from assets/missions/*.json, one chain per file, played in order.
//! While a chain has a mission waiting, every phone booth and phone pole on the map rings (a
//! pulsing ring above it, and the HUD arrow points to the nearest); walk up to one to answer and
//! the mission starts. Completing it makes the phone ring for the next one; failing it (WASTED,
//! BUSTED, the car destroyed, time up) makes it ring for the same one again. Progress is kept
//! for the session (`Missions::done`).
//!
//! A mission is a list of steps (`StepKind`): a dialog, go to a place, steal a car (of a class,
//! or upgraded at a garage), deliver that car to a garage, kill someone (a cop, a pedestrian),
//! lose the wanted level. Every step may pay `reward` when done and have a `time` limit; the
//! mission pays `reward` and adds `unlocks` (for shops to read) when passed. Dialog lines may say
//! `{name}`: the player's name (`PlayerLook`). guidance.rs shows `Guidance`: the objective line,
//! the arrow and MISSION PASSED / FAILED; dialog.rs the dialog box.
//!
//! The rules (what ends a step, what fails a mission) are pure: `advance`, unit-tested below.
//! `run_missions` gathers what happened this frame into `Seen` for it.

use crate::AppState;
use crate::character::PlayerLook;
use crate::common::{Car, Dead, Driving, InPlay, Money, Pedestrian, Player, Rng, Wanted};
use crate::damage::Wreck;
use crate::defs::Defs;
use crate::dialog::Dialog;
use crate::editor::MapRes;
use crate::events::{Busted, Died};
use crate::garage::CarUpgrades;
use crate::map::Surface;
use crate::police::{Officer, Police};
use crate::schedule::Stage;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub const MISSIONS_DIR: &str = "assets/missions";
/// Sprites of the map objects that ring.
const PHONES: [&str; 2] = ["phone_booth", "phone_pole"];
/// Walk this close to a ringing phone (cells, centre to centre) to answer it...
const ANSWER_RANGE: f32 = 0.35;
/// ...and this far away from the one you answered before it can ring for you again.
const LEAVE_RANGE: f32 = 1.0;
/// A delivered car must stand on a garage cell this close to the garage picked.
const GARAGE_RANGE: f32 = 3.0;

/// One file of assets/missions: a chain, played in order.
#[derive(Deserialize, Clone, Debug)]
pub struct Chain {
    pub missions: Vec<Mission>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Mission {
    pub id: String,
    pub title: String,
    pub steps: Vec<Step>,
    /// Paid when passed, on top of the steps' rewards.
    #[serde(default)]
    pub reward: u32,
    /// Added to `Missions::unlocked` when passed, e.g. "gunshop:shotgun".
    #[serde(default)]
    pub unlocks: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Step {
    #[serde(flatten)]
    pub kind: StepKind,
    /// The HUD's objective line while this step is on.
    #[serde(default)]
    pub objective: String,
    /// Paid when the step is done.
    #[serde(default)]
    pub reward: u32,
    /// Seconds to do it in; then the mission fails.
    #[serde(default)]
    pub time: Option<f32>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StepKind {
    /// A phone call or talk: done when the dialog is closed.
    Dialog { speaker: String, lines: Vec<Line> },
    /// Be (on foot or driving) within `radius` of `at`.
    Goto {
        at: [f32; 3],
        #[serde(default = "one")]
        radius: f32,
    },
    /// Drive a car of one of `cars` (vehicle kinds in assets/defs, with what the car is worth),
    /// or any car with garage upgrades when `upgraded` (worth that); each upgrade level adds
    /// `per_upgrade`. The car is the mission's car from then on: destroyed = failed.
    Steal {
        #[serde(default)]
        cars: BTreeMap<String, u32>,
        #[serde(default)]
        upgraded: Option<u32>,
        #[serde(default)]
        per_upgrade: u32,
    },
    /// Drive the mission's car into a garage (`at`, or one picked at random); pays what the car
    /// is worth on top of `reward`.
    Deliver {
        #[serde(default)]
        at: Option<[f32; 3]>,
    },
    /// `count` deaths of `target`.
    Kill {
        target: Victim,
        #[serde(default = "one_kill")]
        count: u32,
    },
    /// Wanted level back to 0.
    LoseWanted,
    /// A taxi fare (taxis.rs makes these): stop the mission's car within `radius` of `at`, where
    /// the fare waits; they get in.
    PickUp {
        at: [f32; 3],
        #[serde(default = "one")]
        radius: f32,
    },
    /// Stop the mission's car, with the fare in it, within `radius` of `at`; pays `reward` plus
    /// `per_second` for every second of the time limit left.
    DropOff {
        at: [f32; 3],
        #[serde(default = "one")]
        radius: f32,
        #[serde(default)]
        per_second: f32,
    },
}

/// A taxi stopped next to the fare or the destination: slower than this (cells per second).
pub const TAXI_STOP_SPEED: f32 = 0.3;

fn one() -> f32 {
    1.0
}

fn one_kill() -> u32 {
    1
}

/// A dialog line: a plain string is said by the step's `speaker`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum Line {
    Said(String),
    By { by: String, text: String },
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Victim {
    /// A police officer on foot.
    Cop,
    /// Anyone on foot but the police.
    Pedestrian,
    /// Anyone on foot.
    Anyone,
}

impl Victim {
    fn matches(self, officer: bool) -> bool {
        match self {
            Victim::Cop => officer,
            Victim::Pedestrian => !officer,
            Victim::Anyone => true,
        }
    }
}

/// What a car is worth to a steal step, `None`: it doesn't count. `kind`: its vehicle kind,
/// `levels`: its garage upgrade levels added up.
pub fn car_value(step: &StepKind, kind: &str, levels: u32) -> Option<u32> {
    let StepKind::Steal { cars, upgraded, per_upgrade } = step else { return None };
    let base = cars.get(kind).copied().or(upgraded.filter(|_| levels > 0))?;
    Some(base + per_upgrade * levels)
}

/// The mission being played, and where in it.
#[derive(Clone, Debug)]
pub struct Run {
    pub chain: usize,
    pub mission: usize,
    pub step: usize,
    /// The step's start was done (dialog opened, garage picked).
    pub entered: bool,
    pub time_left: Option<f32>,
    /// The stolen car, and what it's worth.
    pub car: Option<(Entity, u32)>,
    /// Where the step wants you: a garage, a place.
    pub place: Option<Vec3>,
    pub kills: u32,
    /// Money paid so far.
    pub earned: u32,
}

impl Run {
    pub fn new(chain: usize, mission: usize, m: &Mission) -> Run {
        Run { chain, mission, step: 0, entered: false, time_left: m.steps.first().and_then(|s| s.time), car: None, place: None, kills: 0, earned: 0 }
    }
}

/// What happened this frame, as far as the step on cares.
#[derive(Default, Debug)]
pub struct Seen {
    pub dt: f32,
    /// WASTED or BUSTED.
    pub player_lost: Option<&'static str>,
    pub dialog_open: bool,
    /// The car the player drives, if it counts for the steal step, and what it's worth.
    pub stolen: Option<(Entity, u32)>,
    /// The mission's car is gone or a wreck.
    pub car_lost: bool,
    /// At the place (goto), or in the mission's car in the garage (deliver).
    pub arrived: bool,
    pub kills: u32,
    pub wanted: u32,
    /// Driving the mission's car.
    pub in_car: bool,
}

#[derive(Debug, PartialEq)]
pub enum Progress {
    Going,
    /// A step was done and paid this much.
    Paid(u32),
    /// The last step was done and paid this much: the mission's own reward is due too.
    Passed(u32),
    Failed(String),
}

/// One frame of the mission: what ends the step, what fails the mission.
pub fn advance(m: &Mission, run: &mut Run, seen: &Seen) -> Progress {
    if let Some(why) = seen.player_lost {
        return Progress::Failed(why.into());
    }
    if run.car.is_some() && seen.car_lost {
        return Progress::Failed("The car was destroyed".into());
    }
    if let Some(t) = &mut run.time_left {
        *t -= seen.dt;
        if *t <= 0.0 {
            return Progress::Failed("Out of time".into());
        }
    }
    let Some(step) = m.steps.get(run.step) else { return Progress::Passed(0) };
    if !run.entered {
        return Progress::Going;
    }
    if matches!(step.kind, StepKind::PickUp { .. } | StepKind::DropOff { .. }) && !seen.in_car {
        return Progress::Failed("You left the taxi".into());
    }
    run.kills += seen.kills;
    let mut pay = step.reward;
    let done = match &step.kind {
        StepKind::Dialog { .. } => !seen.dialog_open,
        StepKind::Goto { .. } => seen.arrived,
        StepKind::Steal { .. } => {
            run.car = seen.stolen;
            seen.stolen.is_some()
        }
        StepKind::Deliver { .. } => {
            let delivered = seen.arrived && run.car.is_some();
            if delivered {
                pay += run.car.take().map_or(0, |(_, value)| value);
            }
            delivered
        }
        StepKind::Kill { count, .. } => run.kills >= *count,
        StepKind::LoseWanted => seen.wanted == 0,
        StepKind::PickUp { .. } => seen.arrived,
        StepKind::DropOff { per_second, .. } => {
            if seen.arrived {
                pay += (per_second * run.time_left.unwrap_or(0.0)).round() as u32;
            }
            seen.arrived
        }
    };
    if !done {
        return Progress::Going;
    }
    run.step += 1;
    run.entered = false;
    run.kills = 0;
    run.place = None;
    run.time_left = m.steps.get(run.step).and_then(|s| s.time);
    run.earned += pay;
    if run.step == m.steps.len() { Progress::Passed(pay) } else { Progress::Paid(pay) }
}

/// The missions, the progress through them and the one being played.
#[derive(Resource, Default)]
pub struct Missions {
    pub chains: Vec<Chain>,
    /// Per chain: how many missions are done.
    pub done: Vec<usize>,
    /// From the passed missions' `unlocks`.
    pub unlocked: BTreeSet<String>,
    pub run: Option<Run>,
    /// A mission made in code (a taxi fare): while set, `run` plays it instead of a chain's.
    pub made: Option<Mission>,
    /// The phone last answered: it can't ring for you again until you've walked away from it.
    answered: Option<Vec3>,
}

impl Missions {
    /// Every `*.json` in `dir`, a chain each, in file name order.
    pub fn load(dir: &str) -> Result<Missions, String> {
        let mut files: Vec<_> = std::fs::read_dir(dir).map_err(|e| format!("{dir}: {e}"))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        files.sort();
        let chains = files
            .iter()
            .map(|p| {
                let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
                Chain::parse(&text).map_err(|e| format!("{}: {e}", p.display()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Missions { done: vec![0; chains.len()], chains, ..default() })
    }

    /// The first chain with a mission waiting, and that mission.
    pub fn waiting(&self) -> Option<(usize, usize)> {
        if self.run.is_some() {
            return None;
        }
        (0..self.chains.len()).find(|&c| self.done[c] < self.chains[c].missions.len()).map(|c| (c, self.done[c]))
    }

    fn mission(&self, run: &Run) -> &Mission {
        self.made.as_ref().unwrap_or_else(|| &self.chains[run.chain].missions[run.mission])
    }

    /// Plays `m` (made in code, not from a chain) with `car` as the mission's car.
    pub fn start_made(&mut self, m: Mission, car: Entity) {
        self.run = Some(Run { car: Some((car, 0)), ..Run::new(0, 0, &m) });
        self.made = Some(m);
    }
}

impl Chain {
    pub fn parse(text: &str) -> Result<Chain, String> {
        let chain: Chain = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for m in &chain.missions {
            if m.steps.is_empty() {
                return Err(format!("{}: no steps", m.id));
            }
            for (i, s) in m.steps.iter().enumerate() {
                match &s.kind {
                    StepKind::Dialog { lines, .. } if lines.is_empty() => return Err(format!("{} step {i}: a dialog without lines", m.id)),
                    StepKind::Steal { cars, upgraded: None, .. } if cars.is_empty() => return Err(format!("{} step {i}: steal what? give cars or upgraded", m.id)),
                    StepKind::Deliver { .. } if !m.steps[..i].iter().any(|s| matches!(s.kind, StepKind::Steal { .. })) => {
                        return Err(format!("{} step {i}: deliver without a steal before it", m.id));
                    }
                    _ => {}
                }
            }
        }
        Ok(chain)
    }
}

/// What guidance.rs shows: the objective line (with the time left), the arrow's target (and
/// whether it's a ringing phone), and the big message.
#[derive(Resource, Default)]
pub struct Guidance {
    pub objective: String,
    pub target: Option<Vec3>,
    pub phone: bool,
    /// MISSION PASSED / FAILED and its second line; guidance.rs shows it for a while.
    pub banner: Option<(bool, String)>,
}

/// The ringing sign above a phone.
#[derive(Component)]
pub struct Ring;

/// Where the map's phones are, at the height of their receiver.
#[derive(Resource, Default)]
pub struct Phones(pub Vec<Vec3>);

pub struct MissionsPlugin;

impl Plugin for MissionsPlugin {
    fn build(&self, app: &mut App) {
        let missions = Missions::load(MISSIONS_DIR).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(missions)
            .init_resource::<Guidance>()
            .init_resource::<Phones>()
            .add_systems(OnEnter(AppState::Play), spawn_rings)
            .add_systems(OnExit(AppState::Play), |mut m: ResMut<Missions>, mut g: ResMut<Guidance>| {
                (m.run, m.answered, m.made) = (None, None, None);
                *g = Guidance::default();
            })
            .add_systems(Update, (answer_phone, run_missions).chain().in_set(Stage::Effects))
            .add_systems(Update, ring.in_set(Stage::Presentation));
    }
}

fn spawn_rings(mut commands: Commands, map: Res<MapRes>, mut phones: ResMut<Phones>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    phones.0 = map.map.objects.iter().filter(|o| PHONES.contains(&o.sprite.as_str())).map(|o| Vec3::from(o.pos)).collect();
    let mesh = meshes.add(Annulus::new(0.1, 0.14));
    let material = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.9, 0.2), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    for p in &phones.0 {
        commands.spawn((
            InPlay,
            Ring,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            // flat on the ground plane, above the phone's top
            Transform::from_translation(*p + Vec3::Y * 0.8).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
}

/// Rings pulse above the phones while a mission waits.
fn ring(time: Res<Time<Real>>, missions: Res<Missions>, mut rings: Query<(&mut Transform, &mut Visibility), With<Ring>>) {
    let on = missions.waiting().is_some();
    let pulse = 0.8 + 0.6 * (time.elapsed_secs() * 3.0).fract();
    for (mut t, mut v) in &mut rings {
        *v = if on { Visibility::Inherited } else { Visibility::Hidden };
        t.scale = Vec3::splat(pulse);
    }
}

/// On foot next to a ringing phone: the waiting mission starts.
fn answer_phone(phones: Res<Phones>, driving: Res<Driving>, player: Single<&Player>, mut missions: ResMut<Missions>, time: Res<Time<Virtual>>) {
    let p = player.pos;
    if missions.answered.is_some_and(|a| a.xz().distance(p.xz()) > LEAVE_RANGE) {
        missions.answered = None;
    }
    let Some((chain, mission)) = missions.waiting() else { return };
    if driving.0.is_some() || missions.answered.is_some() || time.is_paused() {
        return;
    }
    let Some(&phone) = phones.0.iter().find(|ph| ph.xz().distance(p.xz()) < ANSWER_RANGE && (ph.y - p.y).abs() < 0.5) else { return };
    missions.answered = Some(phone);
    let run = Run::new(chain, mission, &missions.chains[chain].missions[mission]);
    missions.run = Some(run);
}

/// The vehicle kind of a car, from its texture.
fn kind_of<'a>(defs: &'a Defs, assets: &AssetServer, materials: &Assets<StandardMaterial>, m: &MeshMaterial3d<StandardMaterial>) -> Option<&'a str> {
    let texture = materials.get(&m.0)?.base_color_texture.as_ref()?;
    let path = assets.get_path(texture.id())?;
    let sprite = path.path().file_stem()?.to_str()?;
    defs.vehicles.iter().find(|(_, v)| v.sprites.iter().any(|s| s == sprite)).map(|(k, _)| k.as_str())
}

fn levels(up: Option<&CarUpgrades>) -> u32 {
    up.map_or(0, |u| (u.engine + u.brakes + u.grip + u.armour) as u32)
}

fn nearest(from: Vec3, points: impl Iterator<Item = Vec3>) -> Option<Vec3> {
    points.min_by(|a, b| a.distance_squared(from).total_cmp(&b.distance_squared(from)))
}

/// Starts the step on, gathers what happened, moves the mission on and pays.
#[allow(clippy::too_many_arguments)]
fn run_missions(
    mut commands: Commands,
    time: Res<Time>,
    (defs, map, assets, materials, look, phones): (Res<Defs>, Res<MapRes>, Res<AssetServer>, Res<Assets<StandardMaterial>>, Res<PlayerLook>, Res<Phones>),
    (mut missions, mut dialog, mut guidance, mut money, mut rng): (ResMut<Missions>, ResMut<Dialog>, ResMut<Guidance>, ResMut<Money>, ResMut<Rng>),
    (wanted, mut driving): (Res<Wanted>, ResMut<Driving>),
    player: Single<(Entity, &mut Player, Option<&mut Visibility>)>,
    cars: Query<(Entity, &Car, &MeshMaterial3d<StandardMaterial>, Option<&CarUpgrades>, Has<Police>), Without<Wreck>>,
    people: Query<(&Pedestrian, Has<Officer>), Without<Dead>>,
    victims: Query<Has<Officer>, With<Pedestrian>>,
    (mut died, mut busted): (MessageReader<Died>, MessageReader<Busted>),
) {
    let (pe, mut player, vis) = player.into_inner();
    let deaths: Vec<(Entity, Option<Entity>)> = died.read().map(|d| (d.entity, d.source)).collect();
    let was_busted = busted.read().count() > 0;
    let at = driving.0.and_then(|e| cars.get(e).ok()).map_or(player.pos, |c| c.1.pos);
    let Some(mut run) = missions.run.clone() else {
        guidance.objective.clear();
        guidance.phone = missions.waiting().is_some();
        guidance.target = if guidance.phone { nearest(at, phones.0.iter().copied()) } else { None };
        return;
    };
    let m = missions.mission(&run).clone();
    let Some(step) = m.steps.get(run.step) else { return };
    if !run.entered {
        run.entered = true;
        match &step.kind {
            StepKind::Dialog { speaker, lines } => {
                let name = |s: &str| s.replace("{name}", &look.name);
                dialog.open(lines.iter().map(|l| match l {
                    Line::Said(text) => (name(speaker), name(text)),
                    Line::By { by, text } => (name(by), name(text)),
                }));
            }
            StepKind::Goto { at, .. } => run.place = Some(Vec3::from(*at)),
            StepKind::Deliver { at: Some(at) } | StepKind::PickUp { at, .. } | StepKind::DropOff { at, .. } => run.place = Some(Vec3::from(*at)),
            StepKind::Deliver { at: None } => {
                let garages: Vec<Vec3> = map.map.blocks.iter().filter(|(_, b)| b.surface == Surface::Garage).map(|(k, _)| Vec3::new(k[0] as f32 + 0.5, k[1] as f32 + 1.0, k[2] as f32 + 0.5)).collect();
                run.place = (!garages.is_empty()).then(|| garages[rng.pick(garages.len())]);
            }
            _ => {}
        }
    }
    // what counts for a steal step, and what it's worth
    let value = |e: Entity| cars.get(e).ok().filter(|c| !c.4).and_then(|(_, _, mat, up, _)| car_value(&step.kind, kind_of(&defs, &assets, &materials, mat)?, levels(up)));
    let mission_car = run.car.and_then(|(e, _)| cars.get(e).ok());
    let arrived = match &step.kind {
        StepKind::Goto { radius, .. } => run.place.is_some_and(|p| p.distance(at) < *radius),
        StepKind::Deliver { .. } => mission_car.is_some_and(|(e, c, ..)| {
            let on_garage = map.map.surface_at(c.pos.x, c.pos.y, c.pos.z, c.handling.height, c.handling.step) == Some(Surface::Garage);
            driving.0 == Some(e) && on_garage && run.place.is_none_or(|p| p.xz().distance(c.pos.xz()) < GARAGE_RANGE)
        }),
        StepKind::PickUp { radius, .. } | StepKind::DropOff { radius, .. } => {
            mission_car.is_some_and(|(_, c, ..)| c.speed().abs() < TAXI_STOP_SPEED) && run.place.is_some_and(|p| p.xz().distance(at.xz()) < *radius)
        }
        _ => false,
    };
    let kills = match &step.kind {
        // only the player's kills count
        StepKind::Kill { target, .. } => deaths.iter().filter(|&&(e, by)| by == Some(pe) && victims.get(e).is_ok_and(|officer| target.matches(officer))).count() as u32,
        _ => 0,
    };
    let seen = Seen {
        dt: time.delta_secs(),
        player_lost: if deaths.iter().any(|d| d.0 == pe) {
            Some("WASTED")
        } else if was_busted {
            Some("BUSTED")
        } else {
            None
        },
        dialog_open: dialog.is_open(),
        stolen: driving.0.and_then(|e| value(e).map(|v| (e, v))),
        car_lost: run.car.is_some() && mission_car.is_none(),
        arrived,
        kills,
        wanted: wanted.level,
        in_car: driving.0.is_some() && driving.0 == run.car.map(|c| c.0),
    };
    let progress = advance(&m, &mut run, &seen);
    // delivered: the garage takes the car, the player steps out where it stood
    if matches!(step.kind, StepKind::Deliver { .. }) && matches!(progress, Progress::Paid(_) | Progress::Passed(_)) {
        if let Some((e, c, ..)) = mission_car {
            player.pos = c.pos;
            player.vy = 0.0;
            if let Some(mut vis) = vis {
                *vis = Visibility::Inherited;
            }
            driving.0 = None;
            commands.entity(e).despawn();
        }
    }
    // the arrow and the objective line, for the step on now
    let objective = m.steps.get(run.step).map(|s| s.objective.clone()).unwrap_or_default();
    guidance.objective = match run.time_left {
        Some(t) if !objective.is_empty() => format!("{objective}  {}:{:02}", t as u32 / 60, t as u32 % 60),
        _ => objective,
    };
    guidance.phone = false;
    guidance.target = match m.steps.get(run.step).map(|s| &s.kind) {
        Some(k @ StepKind::Steal { .. }) => {
            let worth = |(_, c, mat, up, police): (Entity, &Car, &MeshMaterial3d<StandardMaterial>, Option<&CarUpgrades>, bool)| {
                (!police && car_value(k, kind_of(&defs, &assets, &materials, mat).unwrap_or(""), levels(up)).is_some()).then_some(c.pos)
            };
            nearest(at, cars.iter().filter(|c| Some(c.0) != driving.0).filter_map(worth))
        }
        Some(StepKind::Kill { target, .. }) => {
            let person = nearest(at, people.iter().filter(|(_, officer)| target.matches(*officer)).map(|(p, _)| p.pos));
            // no cop on foot: their cars, to make them come out
            person.or_else(|| if *target == Victim::Cop { nearest(at, cars.iter().filter(|c| c.4).map(|c| c.1.pos)) } else { None })
        }
        Some(StepKind::Deliver { .. }) if driving.0 != run.car.map(|c| c.0) => run.car.and_then(|(e, _)| cars.get(e).ok()).map(|c| c.1.pos),
        Some(_) => run.place,
        None => None,
    };
    match progress {
        Progress::Going => missions.run = Some(run),
        Progress::Paid(pay) => {
            money.0 += pay;
            missions.run = Some(run);
        }
        Progress::Passed(pay) => {
            money.0 += pay + m.reward;
            let earned = run.earned + m.reward;
            if missions.made.take().is_none() {
                missions.done[run.chain] += 1;
                missions.unlocked.extend(m.unlocks.iter().cloned());
            }
            missions.run = None;
            let line = if earned > 0 { crate::hud::money_text(earned) } else { m.title.clone() };
            *guidance = Guidance { banner: Some((true, line)), ..default() };
        }
        Progress::Failed(why) => {
            missions.run = None;
            missions.made = None;
            dialog.close();
            *guidance = Guidance { banner: Some((false, why)), ..default() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mission(steps: &str) -> Mission {
        Chain::parse(&format!(r#"{{"missions": [{{"id": "t", "title": "T", "reward": 100, "steps": {steps}}}]}}"#)).unwrap().missions.remove(0)
    }

    fn entity() -> Entity {
        World::new().spawn_empty().id()
    }

    /// Runs frames of `seen` until the progress isn't `Going`, at most `frames`.
    fn play(m: &Mission, run: &mut Run, seen: &Seen, frames: u32) -> Progress {
        for _ in 0..frames {
            run.entered = true;
            let p = advance(m, run, seen);
            if p != Progress::Going {
                return p;
            }
        }
        Progress::Going
    }

    #[test]
    fn the_shipped_missions_load_and_name_real_cars() {
        let missions = Missions::load(MISSIONS_DIR).unwrap();
        let defs = Defs::load(crate::defs::DEFS_DIR).unwrap();
        assert!(!missions.chains.is_empty());
        assert_eq!(missions.done, vec![0; missions.chains.len()]);
        let jake = &missions.chains[0].missions;
        assert_eq!(jake.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["jake_intro", "jake_cars", "jake_cop"]);
        for m in missions.chains.iter().flat_map(|c| &c.missions) {
            for s in &m.steps {
                if let StepKind::Steal { cars, .. } = &s.kind {
                    assert!(cars.keys().all(|k| defs.vehicles.contains_key(k)), "{}: {cars:?}", m.id);
                }
            }
        }
    }

    #[test]
    fn every_step_kind_parses() {
        let m = mission(
            r#"[
            {"kind": "dialog", "speaker": "Jake", "lines": ["hi {name}", {"by": "{name}", "text": "hey"}]},
            {"kind": "goto", "at": [1, 1, 2], "time": 30, "objective": "Go"},
            {"kind": "steal", "cars": {"sports": 1500}, "upgraded": 1000, "per_upgrade": 40},
            {"kind": "deliver", "reward": 50},
            {"kind": "kill", "target": "cop", "count": 2},
            {"kind": "lose_wanted"}
        ]"#,
        );
        assert_eq!(m.steps.len(), 6);
        assert_eq!(m.steps[0].kind, StepKind::Dialog { speaker: "Jake".into(), lines: vec![Line::Said("hi {name}".into()), Line::By { by: "{name}".into(), text: "hey".into() }] });
        assert_eq!(m.steps[1].kind, StepKind::Goto { at: [1.0, 1.0, 2.0], radius: 1.0 });
        assert_eq!((m.steps[1].time, m.steps[1].objective.as_str()), (Some(30.0), "Go"));
        assert_eq!(m.steps[3].reward, 50);
        assert_eq!(m.steps[4].kind, StepKind::Kill { target: Victim::Cop, count: 2 });
        assert_eq!(m.steps[5].kind, StepKind::LoseWanted);
    }

    #[test]
    fn bad_missions_are_errors() {
        let bad = |steps: &str| Chain::parse(&format!(r#"{{"missions": [{{"id": "t", "title": "T", "steps": {steps}}}]}}"#)).unwrap_err();
        assert!(bad(r#"[{"kind": "fly"}]"#).contains("fly"));
        assert!(bad("[]").contains("no steps"));
        assert!(bad(r#"[{"kind": "dialog", "speaker": "J", "lines": []}]"#).contains("without lines"));
        assert!(bad(r#"[{"kind": "steal"}]"#).contains("steal what"));
        assert!(bad(r#"[{"kind": "deliver"}]"#).contains("without a steal"));
        assert!(bad(r#"[{"kind": "kill", "target": "dog"}]"#).contains("dog"));
    }

    #[test]
    fn what_a_car_is_worth() {
        let steal = StepKind::Steal { cars: [("sports".into(), 1500)].into(), upgraded: Some(1000), per_upgrade: 40 };
        assert_eq!(car_value(&steal, "sports", 0), Some(1500));
        assert_eq!(car_value(&steal, "sports", 2), Some(1580));
        assert_eq!(car_value(&steal, "car", 0), None, "an ordinary car doesn't count");
        assert_eq!(car_value(&steal, "car", 3), Some(1120), "unless upgraded");
        assert_eq!(car_value(&StepKind::Steal { cars: [("sports".into(), 1500)].into(), upgraded: None, per_upgrade: 0 }, "car", 3), None);
        assert_eq!(car_value(&StepKind::LoseWanted, "sports", 0), None);
    }

    #[test]
    fn steal_and_deliver_pays_the_car() {
        let m = mission(r#"[{"kind": "dialog", "speaker": "J", "lines": ["x"]}, {"kind": "steal", "cars": {"sports": 1500}}, {"kind": "deliver", "reward": 10}]"#);
        let mut run = Run::new(0, 0, &m);
        // not started yet: nothing moves on, even with the dialog closed
        assert_eq!(advance(&m, &mut run, &Seen::default()), Progress::Going);
        assert_eq!(run.step, 0);
        assert_eq!(play(&m, &mut run, &Seen { dialog_open: true, ..default() }, 10), Progress::Going);
        assert_eq!(play(&m, &mut run, &Seen::default(), 1), Progress::Paid(0));
        assert_eq!(play(&m, &mut run, &Seen { arrived: true, ..default() }, 10), Progress::Going, "no car yet");
        let car = entity();
        assert_eq!(play(&m, &mut run, &Seen { stolen: Some((car, 1500)), ..default() }, 1), Progress::Paid(0));
        assert_eq!(run.car, Some((car, 1500)));
        assert_eq!(play(&m, &mut run, &Seen::default(), 10), Progress::Going);
        assert_eq!(play(&m, &mut run, &Seen { arrived: true, ..default() }, 1), Progress::Passed(1510));
        assert_eq!((run.earned, run.car), (1510, None));
    }

    #[test]
    fn losing_the_car_fails() {
        let m = mission(r#"[{"kind": "steal", "cars": {"sports": 1500}}, {"kind": "deliver"}]"#);
        let mut run = Run::new(0, 0, &m);
        assert_eq!(play(&m, &mut run, &Seen { car_lost: true, ..default() }, 5), Progress::Going, "no mission car yet: nothing to lose");
        play(&m, &mut run, &Seen { stolen: Some((entity(), 1500)), ..default() }, 1);
        assert_eq!(play(&m, &mut run, &Seen { car_lost: true, ..default() }, 1), Progress::Failed("The car was destroyed".into()));
    }

    #[test]
    fn dying_or_getting_busted_fails() {
        let m = mission(r#"[{"kind": "kill", "target": "cop"}, {"kind": "lose_wanted"}]"#);
        for why in ["WASTED", "BUSTED"] {
            let mut run = Run::new(0, 0, &m);
            assert_eq!(play(&m, &mut run, &Seen { player_lost: Some(why), ..default() }, 1), Progress::Failed(why.into()));
        }
    }

    #[test]
    fn kill_a_cop_then_lose_the_police() {
        let m = mission(r#"[{"kind": "kill", "target": "cop", "count": 2}, {"kind": "lose_wanted", "reward": 5}]"#);
        let mut run = Run::new(0, 0, &m);
        assert_eq!(play(&m, &mut run, &Seen { kills: 1, wanted: 2, ..default() }, 1), Progress::Going);
        assert_eq!(play(&m, &mut run, &Seen { kills: 1, wanted: 2, ..default() }, 1), Progress::Paid(0));
        assert_eq!(play(&m, &mut run, &Seen { wanted: 2, ..default() }, 100), Progress::Going);
        assert_eq!(play(&m, &mut run, &Seen::default(), 1), Progress::Passed(5));
        assert_eq!(run.earned, 5);
        assert!(Victim::Cop.matches(true) && !Victim::Cop.matches(false) && Victim::Pedestrian.matches(false) && Victim::Anyone.matches(true));
    }

    #[test]
    fn time_runs_out() {
        let m = mission(r#"[{"kind": "goto", "at": [0, 0, 0], "time": 1}, {"kind": "goto", "at": [0, 0, 0]}]"#);
        let mut run = Run::new(0, 0, &m);
        assert_eq!(run.time_left, Some(1.0));
        let tick = Seen { dt: 0.25, ..default() };
        assert_eq!(play(&m, &mut run, &tick, 3), Progress::Going);
        assert_eq!(play(&m, &mut run, &tick, 1), Progress::Failed("Out of time".into()));
        // in time: the next step has no limit
        let mut run = Run::new(0, 0, &m);
        assert_eq!(play(&m, &mut run, &Seen { dt: 0.25, arrived: true, ..default() }, 1), Progress::Paid(0));
        assert_eq!(run.time_left, None);
    }

    #[test]
    fn a_chain_rings_for_the_next_mission() {
        let mut missions = Missions { chains: vec![Chain::parse(r#"{"missions": [{"id": "a", "title": "A", "steps": [{"kind": "lose_wanted"}]}, {"id": "b", "title": "B", "steps": [{"kind": "lose_wanted"}]}]}"#).unwrap()], done: vec![0], ..default() };
        assert_eq!(missions.waiting(), Some((0, 0)));
        missions.run = Some(Run::new(0, 0, &missions.chains[0].missions[0]));
        assert_eq!(missions.waiting(), None, "busy");
        missions.run = None;
        missions.done[0] = 1;
        assert_eq!(missions.waiting(), Some((0, 1)));
        missions.done[0] = 2;
        assert_eq!(missions.waiting(), None, "all done");
    }
}

/// Headless: the missions, dialog and core plugins in a `MinimalPlugins` app on a tiny map built
/// here, one frame = 1/60 s, playing Jake's missions through like the game would.
#[cfg(test)]
mod app_tests {
    use super::*;
    use crate::common::tests::car_at;
    use crate::map::{Block, FULL, Map, Object, Tile};
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    /// Where the player stands to answer the phone (at x 5.5, z 5.5).
    const PHONE: Vec3 = Vec3::new(5.5, 1.0, 5.75);
    const AWAY: Vec3 = Vec3::new(1.5, 1.0, 1.5);

    /// 12x12 cells of ground, the corner from (9, 9) a garage, a phone booth in the middle.
    fn map() -> Map {
        let mut map = Map::default();
        for x in 0..12 {
            for z in 0..12 {
                let surface = if x >= 9 && z >= 9 { Surface::Garage } else { Surface::Ground };
                map.blocks.insert([x, 0, z], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface, flow: 0 });
            }
        }
        map.objects.push(Object { pos: [5.5, 1.0, 5.5], angle: 0.0, sprite: "phone_booth".into(), size: [0.3, 0.3], lift: 0.4, radius: 0.0, trunk: 0.0 });
        map
    }

    struct Game {
        app: App,
        player: Entity,
    }

    impl Game {
        /// Play mode with `done` missions of Jake's chain done, the player away from the phone.
        fn new(done: usize) -> Game {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, StatesPlugin, bevy::asset::AssetPlugin::default()))
                .init_asset::<Image>()
                .init_asset::<StandardMaterial>()
                .init_asset::<Mesh>()
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_state::<AppState>()
                .insert_resource(Defs::load(crate::defs::DEFS_DIR).unwrap())
                .insert_resource(MapRes { map: map(), generation: 0 })
                .init_resource::<PlayerLook>()
                .add_plugins((crate::schedule::CorePlugin, MissionsPlugin, crate::dialog::DialogPlugin));
            app.world_mut().resource_mut::<Missions>().done[0] = done;
            app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Play);
            let player = app.world_mut().spawn(Player { pos: AWAY, heading: 0.0, vy: 0.0 }).id();
            let mut game = Game { app, player };
            game.frames(2);
            game
        }

        fn frames(&mut self, n: u32) {
            for _ in 0..n {
                self.app.update();
            }
        }

        fn world(&mut self) -> &mut World {
            self.app.world_mut()
        }

        fn missions(&self) -> &Missions {
            self.app.world().resource::<Missions>()
        }

        fn guidance(&self) -> &Guidance {
            self.app.world().resource::<Guidance>()
        }

        /// The step of the mission on, `None`: none on.
        fn step(&self) -> Option<usize> {
            self.missions().run.as_ref().map(|r| r.step)
        }

        fn walk_to(&mut self, p: Vec3) {
            let player = self.player;
            self.world().get_mut::<Player>(player).unwrap().pos = p;
        }

        fn paused(&self) -> bool {
            self.app.world().resource::<Time<Virtual>>().is_paused()
        }

        /// Walks to the phone and reads the dialog to the end, pressing `key` a frame for each
        /// line. Returns the first line.
        fn answer(&mut self, key: KeyCode) -> (String, String) {
            self.walk_to(PHONE);
            self.frames(3);
            let dialog = self.app.world().resource::<Dialog>();
            assert!(dialog.is_open(), "no dialog at the phone");
            let first = dialog.lines.front().cloned().unwrap();
            self.frames(1);
            assert!(self.paused(), "the dialog pauses play");
            for _ in 0..20 {
                if !self.app.world().resource::<Dialog>().is_open() {
                    break;
                }
                self.world().resource_mut::<ButtonInput<KeyCode>>().press(key);
                self.frames(1);
            }
            assert!(!self.app.world().resource::<Dialog>().is_open(), "the dialog doesn't close");
            self.frames(1);
            assert!(!self.paused(), "play goes on after the dialog");
            first
        }

        /// A parked car with `sprite`'s texture (its kind comes from it).
        fn car(&mut self, sprite: &str, x: f32, z: f32) -> Entity {
            let texture = self.world().resource::<AssetServer>().load::<Image>(format!("textures/{sprite}.png"));
            let material = self.world().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color_texture: Some(texture), ..default() });
            self.world().spawn((car_at(x, z, 0.0), MeshMaterial3d(material))).id()
        }

        fn drive(&mut self, car: Option<Entity>) {
            self.world().resource_mut::<Driving>().0 = car;
            self.frames(2);
        }

        fn money(&self) -> u32 {
            self.app.world().resource::<Money>().0
        }

        fn banner(&mut self) -> Option<(bool, String)> {
            self.world().resource_mut::<Guidance>().banner.take()
        }
    }

    #[test]
    fn the_intro_call() {
        let mut game = Game::new(0);
        assert!(game.guidance().phone && game.guidance().target.is_some_and(|t| t.distance(PHONE) < 0.5), "the arrow points to the ringing phone");
        let (who, said) = game.answer(KeyCode::KeyE);
        assert_eq!(who, "Jake");
        assert!(said.contains("Sam"), "{said}");
        // the E that closed it is gone before the game sees it
        let keys = game.app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.pressed(KeyCode::KeyE) && !keys.just_pressed(KeyCode::KeyE));
        assert_eq!(game.banner(), Some((true, "Jake calls".into())));
        assert_eq!((game.missions().done[0], game.step()), (1, None));
        // the phone rings for the next one, but not while you're still standing at it
        assert_eq!(game.missions().waiting(), Some((0, 1)));
        game.frames(30);
        assert_eq!(game.step(), None);
        game.walk_to(AWAY);
        game.frames(2);
        game.walk_to(PHONE);
        game.frames(2);
        assert_eq!(game.step(), Some(0), "back at the phone: the car mission");
    }

    #[test]
    fn steal_a_car_and_deliver_it() {
        let mut game = Game::new(1);
        let red = game.car("car_red", 3.5, 2.5);
        let sports = game.car("car_sport", 7.5, 2.5);
        game.answer(KeyCode::Enter);
        assert_eq!(game.step(), Some(1));
        assert_eq!(game.guidance().objective, "Steal an expensive car");
        assert!(game.guidance().target.is_some_and(|t| t.distance(Vec3::new(7.5, 1.0, 2.5)) < 0.01), "the arrow at the sports car: {:?}", game.guidance().target);
        game.drive(Some(red));
        game.frames(10);
        assert_eq!(game.step(), Some(1), "an ordinary car doesn't count");
        game.drive(Some(sports));
        assert_eq!(game.step(), Some(2));
        let garage = game.guidance().target.expect("an arrow to the garage");
        assert!(garage.x > 9.0 && garage.z > 9.0, "{garage}");
        // driven onto the garage, it's delivered
        let before = game.money();
        game.world().get_mut::<Car>(sports).unwrap().pos = garage;
        game.frames(2);
        assert_eq!(game.step(), None);
        assert_eq!(game.missions().done[0], 2);
        assert_eq!(game.money() - before, 1500);
        // the garage takes the car; the player stands where it was
        assert!(game.world().get_entity(sports).is_err(), "the delivered car is gone");
        assert_eq!(game.world().resource::<Driving>().0, None);
        let player = game.player;
        assert!(game.world().get::<Player>(player).unwrap().pos.distance(garage) < 0.01);
        assert_eq!(game.banner(), Some((true, "$ 1,500".into())));
    }

    #[test]
    fn an_upgraded_car_counts_too() {
        let mut game = Game::new(1);
        let red = game.car("car_red", 3.5, 2.5);
        game.world().entity_mut(red).insert(CarUpgrades { engine: 2, grip: 1, ..default() });
        game.answer(KeyCode::Enter);
        game.drive(Some(red));
        assert_eq!(game.missions().run.as_ref().and_then(|r| r.car), Some((red, 1000 + 3 * 40)));
    }

    #[test]
    fn kill_a_cop_and_lose_the_police() {
        let mut game = Game::new(2);
        game.answer(KeyCode::Enter);
        assert_eq!((game.step(), game.guidance().objective.as_str()), (Some(1), "Kill a cop"));
        let ped = game.world().spawn((Pedestrian { pos: Vec3::new(2.5, 1.0, 8.5), heading: 0.0, turn_in: 1.0, look: 0 }, crate::common::Health::new(10.0))).id();
        let car = game.world().spawn_empty().id();
        let cop_at = Vec3::new(8.5, 1.0, 3.5);
        let cop = game.world().spawn((Pedestrian { pos: cop_at, heading: 0.0, turn_in: 1.0, look: 0 }, crate::police::test_officer(car))).id();
        game.frames(1);
        assert!(game.guidance().target.is_some_and(|t| t.distance(cop_at) < 0.01), "the arrow at the officer");
        let player = game.player;
        game.world().write_message(Died { entity: ped, source: Some(player), at: Vec3::ZERO });
        game.frames(2);
        assert_eq!(game.step(), Some(1), "a pedestrian isn't a cop");
        game.world().write_message(Died { entity: cop, source: Some(car), at: Vec3::ZERO });
        game.frames(2);
        assert_eq!(game.step(), Some(1), "someone else killed the cop");
        let cop = game.world().spawn((Pedestrian { pos: cop_at, heading: 0.0, turn_in: 1.0, look: 0 }, crate::police::test_officer(car))).id();
        game.world().write_message(Died { entity: cop, source: Some(player), at: Vec3::ZERO });
        game.world().resource_mut::<Wanted>().level = 2;
        game.frames(2);
        assert_eq!((game.step(), game.guidance().objective.as_str()), (Some(2), "Lose the police"));
        game.frames(60);
        assert_eq!(game.step(), Some(2), "still wanted");
        let before = game.money();
        game.world().resource_mut::<Wanted>().level = 0;
        game.frames(2);
        assert_eq!(game.step(), None);
        assert_eq!((game.missions().done[0], game.money() - before), (3, 2500));
        assert!(game.missions().unlocked.contains("gunshop:shotgun"));
        assert_eq!(game.missions().waiting(), None, "the chain is done");
    }

    #[test]
    fn failing_rings_again_for_the_same_mission() {
        let mut game = Game::new(1);
        let sports = game.car("car_sport", 7.5, 2.5);
        game.answer(KeyCode::Enter);
        game.drive(Some(sports));
        assert_eq!(game.step(), Some(2));
        // the stolen car burns out
        game.drive(None);
        game.world().entity_mut(sports).insert(Wreck);
        game.frames(2);
        assert_eq!(game.step(), None);
        assert_eq!(game.banner(), Some((false, "The car was destroyed".into())));
        assert_eq!((game.missions().done[0], game.missions().waiting()), (1, Some((0, 1))));
        // again; WASTED
        game.walk_to(AWAY);
        game.frames(2);
        game.answer(KeyCode::Enter);
        assert_eq!(game.step(), Some(1));
        let player = game.player;
        game.world().write_message(Died { entity: player, source: None, at: Vec3::ZERO });
        game.frames(2);
        assert_eq!(game.banner(), Some((false, "WASTED".into())));
        // again; BUSTED
        game.walk_to(AWAY);
        game.frames(2);
        game.answer(KeyCode::Enter);
        game.world().write_message(Busted { player });
        game.frames(2);
        assert_eq!(game.banner(), Some((false, "BUSTED".into())));
        assert_eq!(game.missions().done[0], 1);
    }
}
