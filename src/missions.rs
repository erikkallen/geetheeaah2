//! Missions: Luau scripts in assets/missions (script.rs runs them). `<chain>_<n>_<name>.luau` is
//! mission n of a chain (`jake_1_intro`, `jake_2_cars`...), played in order; any other script is
//! a side job that a feature starts itself (`Missions::start_side`, e.g. taxis.rs "taxi").
//!
//! Every chain with a mission waiting rings at the same time, each at its own phone: the script
//! names it with `rings_at("harbour")`, a name from assets/defs/missions.json (`Phones::find`).
//! Walk up to a ringing phone (a pulsing ring around it) and that mission starts; only one runs at
//! a time, and no phone rings meanwhile. Completing it makes a phone ring for the chain's next
//! one; failing it rings for the same one again. Progress is kept for the session
//! (`Missions::done`).
//!
//! The game functions a script calls are done in `Ctx::call`; the waits among them become a
//! `Wait`, checked each frame by the pure `advance` (unit-tested below) on what `Ctx::seen`
//! gathered. `advance` also fails the mission: WASTED, BUSTED, the mission's car destroyed, time
//! up (`timer`), out of the car (`stay_in_car`). A script error fails it too, and goes to the log.
//! guidance.rs shows `Guidance`: the objective line, the arrow and MISSION PASSED / FAILED;
//! dialog.rs the dialog box.

use crate::AppState;
use crate::character::PlayerLook;
use crate::kerbs;
use crate::common::{Car, Dead, Driving, InPlay, Money, Pedestrian, Player, Rng, Walk, Wanted, right};
use crate::damage::{HurtBy, Wreck};
use crate::defs::Defs;
use crate::dialog::Dialog;
use crate::editor::MapRes;
use crate::events::{Busted, Died};
use crate::garage::CarUpgrades;
use crate::guards::{self, Aboard, Guard, Role};
use crate::levels::Level;
use crate::map::{CarSpawn, Surface};
use crate::police::{Officer, Police};
use crate::schedule::Stage;
use crate::script::{Resumed, Scripts};
use crate::sprite::{self, PX};
use crate::traffic::{CarAi, Destination};
use crate::weapons::WeaponBar;
use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use mlua::{FromLua, IntoLua, IntoLuaMulti, Lua, MultiValue, Table, Thread, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const MISSIONS_DIR: &str = "assets/missions";
/// Sprites of the map objects that ring.
const PHONES: [&str; 2] = ["phone_booth", "phone_pole"];
/// Walk this close to a ringing phone (cells, centre to centre) to answer it...
const ANSWER_RANGE: f32 = 0.35;
/// ...and this far away from the one you answered before it can ring for you again.
const LEAVE_RANGE: f32 = 1.0;
/// A delivered car must stand on a garage cell this close to the garage picked.
pub const GARAGE_RANGE: f32 = 3.0;
/// A car stopped next to a person or a place (`wait_stop`, `wait_pick_up`): slower than this
/// (cells per second).
pub const STOP_SPEED: f32 = 0.3;
/// A target on the run gets away this far from the player (cells), at most: `wait_kill`.
const ESCAPE: f32 = 15.0;
/// How fast someone picked up walks to the car (cells per second).
const GET_IN_SPEED: f32 = 0.8;
/// ...and who is told to run (`walk_to`).
const HURRY_SPEED: f32 = 1.2;
/// Where someone has what they `carry`, from their middle (they face -z).
const ON_BACK: Vec3 = Vec3::new(0.0, 0.03, 0.09);
/// Seconds a crash's cost shows by the timer.
const CRASH_SHOWN: f32 = 2.0;

/// Whether `c` has stopped within `radius` of `at`.
fn stopped_by(c: &Car, at: Vec3, radius: f32) -> bool {
    c.speed().abs() < STOP_SPEED && c.pos.xz().distance(at.xz()) < radius
}

/// A chain's scripts, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub name: String,
    pub missions: Vec<String>,
}

/// The chains among script names: `<chain>_<n>_...`, by chain name, then n.
pub fn chains<'a>(names: impl Iterator<Item = &'a str>) -> Vec<Chain> {
    let mut by: BTreeMap<&str, Vec<(u32, &str)>> = BTreeMap::new();
    for name in names {
        let mut parts = name.splitn(3, '_');
        if let (Some(chain), Some(Ok(n))) = (parts.next(), parts.next().map(str::parse::<u32>)) {
            by.entry(chain).or_default().push((n, name));
        }
    }
    by.into_iter()
        .map(|(chain, mut m)| {
            m.sort();
            Chain { name: chain.into(), missions: m.into_iter().map(|(_, s)| s.into()).collect() }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Victim {
    /// A police officer on foot.
    Cop,
    /// Anyone on foot but the police.
    Pedestrian,
    /// Anyone on foot.
    Anyone,
    /// No one: a car, wrecked.
    Car,
}

impl Victim {
    pub fn parse(s: &str) -> Option<Victim> {
        Some(match s {
            "cop" => Victim::Cop,
            "pedestrian" => Victim::Pedestrian,
            "anyone" => Victim::Anyone,
            "car" => Victim::Car,
            _ => return None,
        })
    }

    fn matches(self, officer: bool) -> bool {
        match self {
            Victim::Cop => officer,
            Victim::Pedestrian => !officer,
            Victim::Anyone => true,
            Victim::Car => false,
        }
    }
}

/// What a script waits for.
#[derive(Clone, Debug, PartialEq)]
pub enum Wait {
    /// `dialog`: the dialog box closed.
    Dialog,
    /// `wait_frame`: the next frame.
    Frame,
    /// Be (on foot or driving) within `radius` of `at`.
    Goto { at: Vec3, radius: f32 },
    /// Drive a car of one of `cars` (vehicle kinds in assets/defs, with what the car is worth),
    /// or any car with garage upgrades when `upgraded` (worth that); each upgrade level adds
    /// `per_upgrade`. The car is the mission's car from then on: destroyed = failed.
    Steal { cars: BTreeMap<String, u32>, upgraded: Option<u32>, per_upgrade: u32 },
    /// Drive the mission's car into the garage at `at` (no garage on the map: `None`); it takes it.
    Deliver { at: Option<Vec3> },
    /// `count` deaths (or wrecks) of `target` by the player's hand.
    Kill { target: Victim, count: u32 },
    /// `who` dead, whoever did it. On the run (guards.rs) and further than `escape` cells from the
    /// player, they got away.
    KillOne { who: Entity, escape: f32 },
    /// The wanted level at most this.
    Wanted(u32),
    /// Stop the mission's car within `radius` of `at`.
    Stop { at: Vec3, radius: f32 },
    /// Stop the mission's car within `radius` of one of `people`; they walk to it and get in.
    PickUp { people: Vec<Entity>, radius: f32 },
    /// `wait_enter`: drive the mission's car, that one car and no other.
    Enter,
    /// Hand something to one of `people`: on foot within `radius` of them, or stopped beside
    /// them in any car. They stop waiting.
    HandOver { people: Vec<Entity>, radius: f32 },
    /// `wait_arrive`: the ferry nears this level (levels.json).
    Arrive(String),
}

/// What a car is worth to a steal wait, `None`: it doesn't count. `kind`: its vehicle kind,
/// `levels`: its garage upgrade levels added up.
pub fn car_value(wait: &Wait, kind: &str, levels: u32) -> Option<u32> {
    let Wait::Steal { cars, upgraded, per_upgrade } = wait else { return None };
    let base = cars.get(kind).copied().or(upgraded.filter(|_| levels > 0))?;
    Some(base + per_upgrade * levels)
}

/// Where the arrow points when the wait has no place of its own (`target`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    At(Vec3),
    /// A car or a person, wherever they go.
    Follow(Entity),
}

/// The mission being played.
#[derive(Default, Debug)]
pub struct Run {
    /// The script's name.
    pub script: String,
    /// The chain it's from; `None`: a side job.
    pub chain: Option<usize>,
    /// The script's coroutine, once started.
    pub thread: Option<Thread>,
    pub wait: Option<Wait>,
    pub objective: String,
    pub target: Option<Target>,
    /// `timer`: seconds left, then the mission fails.
    pub time_left: Option<f32>,
    /// The mission's car (stolen, or the taxi), and what it's worth.
    pub car: Option<(Entity, u32)>,
    /// `stay_in_car`: getting out of the mission's car fails the mission with this.
    pub stay_in_car: Option<String>,
    /// People in the mission's car (`wait_pick_up`); they get out when it ends or at `let_out`.
    pub passengers: u32,
    /// Their looks, so the same people get out.
    pub looks: Vec<usize>,
    /// Kills counted for the kill wait on.
    pub kills: u32,
    /// `crash_costs`: seconds off the timer per crash of the mission's car...
    pub crash_cost: f32,
    /// ...counted from its crashes so far.
    pub crashes: u32,
    /// The last crash's cost shows by the timer for so many more seconds.
    pub crash_shown: f32,
    /// Money paid since the last MISSION PASSED.
    pub earned: u32,
    /// `line_up`: the mission's car stands still for so many more seconds (races.rs counts down).
    pub hold: Option<f32>,
    /// `lend_gun`: only what the player does on foot counts for the kill wait, not the car they drive.
    pub lent: bool,
    /// Ends it at the next frame, without a banner (taxi duty off).
    pub stop: bool,
}

impl Run {
    pub fn new(script: &str, chain: Option<usize>) -> Run {
        Run { script: script.into(), chain, ..default() }
    }
}

/// What happened this frame, as far as the wait on cares.
#[derive(Default, Debug)]
pub struct Seen {
    pub dt: f32,
    /// WASTED or BUSTED.
    pub player_lost: Option<&'static str>,
    pub dialog_open: bool,
    /// The car the player drives, if it counts for the steal wait, and what it's worth.
    pub stolen: Option<(Entity, u32)>,
    /// The mission's car is gone or a wreck.
    pub car_lost: bool,
    /// At the place (goto, stop, pick up), or in the mission's car in the garage (deliver).
    pub arrived: bool,
    /// One of the people to pick up is dead or gone.
    pub person_lost: bool,
    /// The one of them the mission's car stopped by (pick up), or the player reached (hand over).
    pub picked: Option<usize>,
    /// The mission's car's crashes so far (damage.rs).
    pub crashes: u32,
    pub kills: u32,
    /// The one to kill: `Some(true)` dead, `Some(false)` got away.
    pub killed: Option<bool>,
    pub wanted: u32,
    /// Driving the mission's car.
    pub in_car: bool,
}

/// What a finished wait hands back to the script.
#[derive(Debug, PartialEq)]
pub enum Reply {
    Nothing,
    /// The stolen car, and what it's worth.
    Car(Entity, u32),
    /// What the delivered car was worth.
    Value(u32),
    /// Which one was picked up or handed to (`None`: one of them died first).
    Aboard(Option<usize>),
    /// Killed (or got away).
    Killed(bool),
    /// How many were killed.
    Kills(u32),
    /// The frame's seconds.
    Seconds(f32),
}

#[derive(Debug, PartialEq)]
pub enum Progress {
    Going,
    Done(Reply),
    Failed(String),
}

/// One frame of a wait: what ends it, what fails the mission.
pub fn advance(wait: &Wait, run: &mut Run, seen: &Seen) -> Progress {
    if let Some(why) = seen.player_lost {
        return Progress::Failed(why.into());
    }
    if run.car.is_some() && seen.car_lost {
        return Progress::Failed("The car was destroyed".into());
    }
    let crashes = seen.crashes.saturating_sub(std::mem::replace(&mut run.crashes, seen.crashes));
    if let Some(t) = &mut run.time_left {
        *t -= seen.dt + run.crash_cost * crashes as f32;
        run.crash_shown = if crashes > 0 && run.crash_cost > 0.0 { CRASH_SHOWN } else { run.crash_shown - seen.dt };
        if *t <= 0.0 {
            return Progress::Failed("Out of time".into());
        }
    }
    if let Some(why) = &run.stay_in_car
        && !seen.in_car
    {
        return Progress::Failed(why.clone());
    }
    run.kills += seen.kills;
    let reply = match wait {
        Wait::Dialog => (!seen.dialog_open).then_some(Reply::Nothing),
        Wait::Frame => Some(Reply::Seconds(seen.dt)),
        Wait::Goto { .. } | Wait::Stop { .. } | Wait::Arrive(_) => seen.arrived.then_some(Reply::Nothing),
        Wait::Steal { .. } => seen.stolen.map(|(e, value)| {
            run.car = Some((e, value));
            Reply::Car(e, value)
        }),
        Wait::Deliver { .. } => seen.arrived.then(|| run.car.take()).flatten().map(|(_, value)| {
            run.stay_in_car = None; // the garage has the car now
            Reply::Value(value)
        }),
        Wait::Kill { count, .. } => (run.kills >= *count).then_some(Reply::Kills(run.kills)),
        Wait::KillOne { .. } => seen.killed.map(Reply::Killed),
        Wait::Wanted(level) => (seen.wanted <= *level).then_some(Reply::Nothing),
        Wait::Enter => seen.in_car.then_some(Reply::Nothing),
        Wait::PickUp { .. } | Wait::HandOver { .. } if seen.person_lost => Some(Reply::Aboard(None)),
        Wait::HandOver { .. } => seen.picked.map(|i| Reply::Aboard(Some(i))),
        Wait::PickUp { .. } => seen.picked.map(|i| {
            run.passengers += 1;
            Reply::Aboard(Some(i))
        }),
    };
    match reply {
        Some(r) => {
            run.kills = 0;
            Progress::Done(r)
        }
        None => Progress::Going,
    }
}

/// The missions, the progress through them and the one being played.
#[derive(Resource, Default)]
pub struct Missions {
    pub chains: Vec<Chain>,
    /// Per chain: how many missions are done.
    pub done: Vec<usize>,
    /// From the scripts' `unlock`, for shops to read (e.g. "gunshop:shotgun").
    pub unlocked: BTreeSet<String>,
    pub run: Option<Run>,
    /// The phone last answered: it can't ring for you again until you've walked away from it.
    answered: Option<Vec3>,
    /// Per story script: the names of the phones it rings at (`rings_at`).
    pub rings_at: BTreeMap<String, Vec<String>>,
    /// Per story script: the missions that must be passed before it rings (`rings_after`).
    pub rings_after: BTreeMap<String, Vec<String>>,
}

/// A phone ringing for a chain's next mission.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub chain: usize,
    /// Index into `Phones::at`.
    pub phone: usize,
    pub at: Vec3,
}

impl Missions {
    pub fn new(chains: Vec<Chain>) -> Missions {
        Missions { done: vec![0; chains.len()], chains, ..default() }
    }

    /// Per chain, by name: how many missions are passed.
    pub fn passed(&self) -> BTreeMap<String, usize> {
        self.chains.iter().zip(&self.done).map(|(c, &n)| (c.name.clone(), n)).collect()
    }

    /// Chains the game no longer has are left out.
    pub fn set_passed(&mut self, passed: &BTreeMap<String, usize>) {
        for (chain, done) in self.chains.iter().zip(&mut self.done) {
            *done = passed.get(&chain.name).copied().unwrap_or(0).min(chain.missions.len());
        }
    }

    /// The chains with a mission waiting, and that mission; none while one is being played.
    pub fn waiting(&self) -> Vec<(usize, usize)> {
        if self.run.is_some() {
            return Vec::new();
        }
        let ready = |script: &String| self.rings_after.get(script).into_iter().flatten().all(|s| self.is_passed(s));
        (0..self.chains.len()).map(|c| (c, self.done[c])).filter(|&(c, n)| self.chains[c].missions.get(n).is_some_and(ready)).collect()
    }

    fn is_passed(&self, script: &str) -> bool {
        self.chains.iter().zip(&self.done).any(|(c, &done)| c.missions.iter().take(done).any(|m| m == script))
    }

    /// Which phones ring now, for a player at `at`: each waiting mission's own. A mission that
    /// names none (or only names nobody knows) rings at the free phone nearest the player. A phone
    /// rings for one mission at a time: named ones first, then by chain; the other waits.
    pub fn calls(&self, phones: &Phones, at: Vec3) -> Vec<Call> {
        let named = |&(c, n): &(usize, usize)| -> Vec<usize> { self.rings_at.get(&self.chains[c].missions[n]).into_iter().flatten().filter_map(|p| phones.names.get(p).copied()).collect() };
        let (own, any): (Vec<_>, Vec<_>) = self.waiting().into_iter().map(|w| (w.0, named(&w))).partition(|(_, p)| !p.is_empty());
        let mut calls: Vec<Call> = Vec::new();
        for (chain, own) in own.into_iter().chain(any) {
            let free = |p: &usize| !calls.iter().any(|c| c.phone == *p);
            let rings: Vec<usize> = if own.is_empty() {
                (0..phones.at.len()).filter(free).min_by(|&a, &b| phones.at[a].distance_squared(at).total_cmp(&phones.at[b].distance_squared(at))).into_iter().collect()
            } else {
                own.into_iter().filter(free).collect::<BTreeSet<_>>().into_iter().collect()
            };
            calls.extend(rings.into_iter().map(|phone| Call { chain, phone, at: phones.at[phone] }));
        }
        calls
    }

    /// Plays the side job `script` (no chain's), with `car` as the mission's car.
    pub fn start_side(&mut self, script: &str, car: Option<Entity>) {
        self.run = Some(Run { car: car.map(|e| (e, 0)), ..Run::new(script, None) });
    }

    /// The side job on, if any.
    pub fn side_job(&self) -> Option<&str> {
        self.run.as_ref().filter(|r| r.chain.is_none()).map(|r| r.script.as_str())
    }
}

/// What guidance.rs shows: the objective line (with the time left), the mission's target or the
/// ringing phones (an arrow to each), and the big message.
#[derive(Resource, Default)]
pub struct Guidance {
    pub objective: String,
    pub target: Option<Vec3>,
    /// The phones ringing now (none while a mission is on).
    pub calls: Vec<Call>,
    /// MISSION PASSED / FAILED and its second line; guidance.rs shows it for a while.
    pub banner: Option<(bool, String)>,
}

/// The ringing sign around a phone: its index in `Phones::at`, and how high its middle is. On the
/// HUD, like the arrows: in the world the camera's tone mapping would dull its colour.
#[derive(Component)]
pub struct Ring(pub usize, f32);

/// A ring's outside radius and thickness, in cells.
const RING: [f32; 2] = [0.22, 0.05];

/// The people who give missions and their colours (sRGB 0-255), from assets/defs/missions.json: on
/// their ringing phone, the arrows of their missions and their name in the dialog.
#[derive(Resource)]
pub struct Callers(pub BTreeMap<String, [u8; 3]>);

impl Callers {
    pub fn load(level: &Level) -> Callers {
        Callers(listed(level, "callers"))
    }

    /// The name and colour of `who`, upper or lower case: a dialog's speaker, or a chain (its
    /// name is its caller's). Someone not listed keeps the name given, in yellow.
    pub fn get<'a>(&'a self, who: &'a str) -> (&'a str, Color) {
        let known = self.0.iter().find(|(n, _)| n.eq_ignore_ascii_case(who));
        known.map_or((who, Color::srgb(1.0, 0.85, 0.3)), |(n, &[r, g, b])| (n, Color::srgb_u8(r, g, b)))
    }
}

/// The map's phones.
#[derive(Resource, Default)]
pub struct Phones {
    /// Where they are, on the ground.
    pub at: Vec<Vec3>,
    /// By the names scripts use (`rings_at`): the index of the phone nearest the named spot.
    pub names: BTreeMap<String, usize>,
}

impl Phones {
    /// The phones on `map`. `spots`: where each name's phone is, roughly (x, z). The nearest phone
    /// gets the name, so names keep working when a new map has moved the phones a bit.
    pub fn find(map: &crate::map::Map, spots: &BTreeMap<String, [f32; 2]>) -> Phones {
        let at: Vec<Vec3> = map.objects.iter().filter(|o| PHONES.contains(&o.sprite.as_str())).map(|o| Vec3::from(o.pos)).collect();
        let nearest = |s: [f32; 2]| (0..at.len()).min_by(|&a, &b| at[a].xz().distance_squared(s.into()).total_cmp(&at[b].xz().distance_squared(s.into())));
        let names = spots.iter().filter_map(|(n, &s)| Some((n.clone(), nearest(s)?))).collect();
        Phones { at, names }
    }

    /// The level's named spots.
    pub fn spots(level: &Level) -> BTreeMap<String, [f32; 2]> {
        listed(level, "phones")
    }
}

/// A person a script spawned waving (`spawn_person(at, heading, true)`): they stand at `at`
/// facing `heading` while a mission is on, the hand `wave` over their head. When the car that
/// picks them up stops, they walk to its door (`now`: where they are). Also the passengers let out
/// for something (`let_out(place)`), without a wave: they go where `walk_to` sends them.
#[derive(Component)]
pub struct Waiting {
    at: Vec3,
    now: Vec3,
    heading: f32,
    wave: Option<Entity>,
    /// `walk_to`: the places still to pass on the way to `at`, that one last; before anything else.
    path: Vec<Vec3>,
    run: bool,
}

impl Waiting {
    fn new(at: Vec3, heading: f32, wave: Option<Entity>) -> Waiting {
        Waiting { at, now: at, heading, wave, path: Vec::new(), run: false }
    }
}

/// Something a script put down (`spawn_object`): gone once no mission is on.
#[derive(Component)]
pub struct Prop;

/// A car a script sent somewhere (`drive_to`): ordinary traffic once no mission is on.
#[derive(Component)]
struct Sent;

/// Where someone at `from` gets into `c`: beside it, on their side.
fn door(c: &Car, from: Vec3) -> Vec3 {
    let side = right(c.heading);
    let side = side * (c.half.y + 0.08) * (from.xz() - c.pos.xz()).dot(side).signum();
    c.pos + Vec3::new(side.x, 0.0, side.y)
}

/// `mark(handle)`: a pulsing ring on the ground round this car or person, while a mission is on.
#[derive(Component)]
pub struct Mark(pub Entity);

/// The marks' mesh and material, made once.
#[derive(Resource, Default)]
pub struct MarkLook {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

/// A person a script spawned lying hurt (`spawn_patient`): down until no mission is on.
#[derive(Component)]
pub struct Patient;

/// A car or person, as scripts see them.
#[derive(Clone, Copy, Debug)]
pub struct Ent(pub Entity);

impl mlua::UserData for Ent {}

impl mlua::FromLua for Ent {
    fn from_lua(v: Value, _: &Lua) -> mlua::Result<Ent> {
        match v {
            Value::UserData(u) => Ok(*u.borrow::<Ent>()?),
            v => Err(mlua::Error::runtime(format!("a car or person expected, got {}", v.type_name()))),
        }
    }
}

fn v3(v: mlua::Vector) -> Vec3 {
    Vec3::new(v.x(), v.y(), v.z())
}

fn vector(v: Vec3) -> mlua::Vector {
    mlua::Vector::new(v.x, v.y, v.z)
}

/// The `section` ("phones", "callers") of the level's file in assets/defs.
fn listed<T: serde::de::DeserializeOwned + Default>(level: &Level, section: &str) -> T {
    if level.phones.is_empty() {
        return T::default();
    }
    crate::defs::settings(crate::defs::DEFS_DIR, &level.phones, section).unwrap_or_else(|e| panic!("{e}"))
}

/// The level's missions (none passed), their scripts and who calls. The side jobs are the city's
/// everywhere, unless the level has one of that name.
pub fn load(level: &Level) -> (Missions, Scripts, Callers) {
    let read = |dir: &str| Scripts::load(dir).unwrap_or_else(|e| panic!("{e}"));
    let mut scripts = if level.missions.is_empty() { Scripts::new(Vec::new()) } else { read(&level.missions) };
    if level.missions != MISSIONS_DIR {
        let has = |name: &str| scripts.names().any(|n| n == name);
        let side = read(MISSIONS_DIR).sources.into_iter().filter(|(n, _)| chains([n.as_str()].into_iter()).is_empty() && !has(n)).collect::<Vec<_>>();
        scripts.sources.extend(side);
    }
    let mut missions = Missions::new(chains(scripts.names()));
    let spots = Phones::spots(level);
    let mut calls = Vec::new();
    for script in missions.chains.iter().flat_map(|c| &c.missions) {
        let (names, after) = scripts.rings(script);
        for s in after.iter().filter(|s| !missions.chains.iter().any(|c| c.missions.contains(s))) {
            error!("{script}.luau: rings_after(\"{s}\"): no such mission, so it never rings");
        }
        for n in names.iter().filter(|n| !spots.contains_key(*n)) {
            error!("{script}.luau: rings_at(\"{n}\"): no such phone in assets/defs/{}", level.phones);
        }
        if names.is_empty() && scripts.sources.iter().any(|(n, s)| n == script && s.contains("\nrings_at(")) {
            error!("{script}.luau: rings_at must come before every other game function");
        }
        calls.push((script.clone(), names, after));
    }
    for (script, names, after) in calls {
        missions.rings_at.insert(script.clone(), names);
        missions.rings_after.insert(script, after);
    }
    (missions, scripts, Callers::load(level))
}

pub struct MissionsPlugin;

impl Plugin for MissionsPlugin {
    fn build(&self, app: &mut App) {
        let (missions, scripts, callers) = load(app.world().resource::<Level>());
        app.insert_resource(missions)
            .insert_resource(scripts)
            .insert_resource(callers)
            .init_resource::<Guidance>()
            .init_resource::<Phones>()
            .init_resource::<MarkLook>()
            .add_systems(OnEnter(AppState::Play), spawn_rings)
            .add_systems(OnExit(AppState::Play), |mut m: ResMut<Missions>, mut g: ResMut<Guidance>| {
                (m.run, m.answered) = (None, None);
                *g = Guidance::default();
            })
            .add_systems(Update, (hold_waiting, release_patients, clear_props, release_cars).in_set(Stage::Combat))
            .add_systems(Update, (answer_phone, run_missions).chain().in_set(Stage::Effects))
            .add_systems(Update, follow_marks.in_set(Stage::Presentation))
            // after the camera has moved this frame
            .add_systems(Update, ring.after(Stage::Presentation).run_if(in_state(AppState::Play)));
    }
}

pub fn spawn_rings(
    mut commands: Commands,
    level: Res<Level>,
    map: Res<MapRes>,
    mut phones: ResMut<Phones>,
    mut mark: ResMut<MarkLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    mark.mesh = meshes.add(Annulus::new(0.36, 0.42));
    mark.material = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.3, 0.7), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    *phones = Phones::find(&map.map, &Phones::spots(&level));
    // the same objects, in the same order, as `phones.at`
    for (i, o) in map.map.objects.iter().filter(|o| PHONES.contains(&o.sprite.as_str())).enumerate() {
        // a phone on a pole hangs up there; a booth is a box of 0.28 on the ground
        let up = if o.trunk > 0.0 { o.lift } else { 0.14 };
        let node = Node { position_type: PositionType::Absolute, border_radius: BorderRadius::MAX, ..default() };
        // under the arrows and the rest of the HUD
        commands.spawn((InPlay, Ring(i, up), node, BorderColor::all(Color::NONE), GlobalZIndex(-1), Visibility::Hidden));
    }
}

/// Rings pulse around the phones that ring, in the caller's colour.
fn ring(
    time: Res<Time<Real>>,
    guidance: Res<Guidance>,
    missions: Res<Missions>,
    callers: Res<Callers>,
    // none in the headless tests
    camera: Option<Single<(&Camera, &Transform), With<Camera3d>>>,
    mut rings: Query<(&Ring, &mut Node, &mut BorderColor, &mut Visibility)>,
) {
    let pulse = 0.8 + 0.6 * (time.elapsed_secs() * 3.0).fract();
    for (r, mut node, mut look, mut v) in &mut rings {
        let Some(c) = guidance.calls.iter().find(|c| c.phone == r.0) else {
            v.set_if_neq(Visibility::Hidden);
            continue;
        };
        v.set_if_neq(Visibility::Inherited);
        look.set_if_neq(BorderColor::all(callers.get(&missions.chains[c.chain].name).1));
        let Some((cam, eye)) = camera.as_deref() else { continue };
        // the camera's place this frame (its GlobalTransform is still the last one's)
        let eye = GlobalTransform::from(**eye);
        let on_screen = |at: Vec3| cam.world_to_viewport(&eye, at + Vec3::Y * r.1);
        let (Ok(at), Ok(side)) = (on_screen(c.at), on_screen(c.at + Vec3::X)) else { continue };
        let [radius, thick] = RING.map(|r| r * pulse * at.distance(side));
        (node.left, node.top) = (px(at.x - radius), px(at.y - radius));
        (node.width, node.height, node.border) = (px(2.0 * radius), px(2.0 * radius), UiRect::all(px(thick)));
    }
}

/// Marks sit on the ground under what they mark, pulsing; they go with it, or once no mission
/// is on.
fn follow_marks(
    mut commands: Commands,
    time: Res<Time<Real>>,
    missions: Res<Missions>,
    mut marks: Query<(Entity, &Mark, &mut Transform)>,
    cars: Query<&Car, Without<Wreck>>,
    people: Query<&Pedestrian, Without<Dead>>,
    aboard: Query<&Aboard>,
) {
    let pulse = 1.0 + 0.15 * (time.elapsed_secs() * 4.0).sin();
    for (e, m, mut t) in &mut marks {
        // in a getaway car: the car
        let on = aboard.get(m.0).map_or(m.0, |a| a.0);
        let at = cars.get(on).map(|c| c.pos).or_else(|_| people.get(on).map(|p| p.pos));
        match at {
            Ok(at) if missions.run.is_some() => {
                *t = Transform::from_translation(at + Vec3::Y * 0.02).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)).with_scale(Vec3::splat(pulse));
            }
            _ => commands.entity(e).despawn(),
        }
    }
}

/// On foot next to a ringing phone: the mission it rings for starts.
fn answer_phone(guidance: Res<Guidance>, driving: Res<Driving>, player: Single<&Player>, mut missions: ResMut<Missions>, time: Res<Time<Virtual>>) {
    let p = player.pos;
    if missions.answered.is_some_and(|a| a.xz().distance(p.xz()) > LEAVE_RANGE) {
        missions.answered = None;
    }
    if driving.0.is_some() || missions.run.is_some() || missions.answered.is_some() || time.is_paused() {
        return;
    }
    let Some(call) = guidance.calls.iter().find(|c| c.at.xz().distance(p.xz()) < ANSWER_RANGE && (c.at.y - p.y).abs() < 0.5) else { return };
    let script = &missions.chains[call.chain].missions[missions.done[call.chain]];
    missions.run = Some(Run::new(script, Some(call.chain)));
    missions.answered = Some(call.at);
}

/// People waiting for a lift stand still facing the road, the hand over them waving; the car
/// picking them up stopped nearby, they walk to its door (and back if it drives off without
/// them). Once no mission is on, or they die, they're on their own again.
// ponytail: puts them back every frame after pedestrians.rs walked them a step; a "hold" marker
// that `wander` skips if that ever shows. Straight to the door, through a lamp post if need be
fn hold_waiting(
    mut commands: Commands,
    time: Res<Time>,
    missions: Res<Missions>,
    cars: Query<&Car, Without<Wreck>>,
    mut people: Query<(Entity, &mut Waiting, &mut Pedestrian, &mut Walk, &mut Transform, Has<Dead>)>,
    mut waves: Query<(&mut Transform, &mut Visibility), Without<Pedestrian>>,
) {
    let pick_up = missions.run.as_ref().and_then(|r| match &r.wait {
        Some(Wait::PickUp { people, radius }) => Some((people, *radius, cars.get(r.car?.0).ok()?)),
        _ => None,
    });
    for (e, mut w, mut p, mut walk, mut t, dead) in &mut people {
        if dead || missions.run.is_none() {
            if let Some(wave) = w.wave {
                commands.entity(wave).try_despawn();
            }
            commands.entity(e).remove::<Waiting>();
            continue;
        }
        let car = pick_up.filter(|(people, radius, c)| people.contains(&e) && stopped_by(c, w.now, *radius)).map(|p| p.2);
        let to = w.path.first().copied().unwrap_or_else(|| car.map_or(w.at, |c| door(c, w.now)));
        let next = w.now.move_towards(to, if w.run { HURRY_SPEED } else { GET_IN_SPEED } * time.delta_secs());
        let way = next.xz() - w.now.xz();
        (p.pos, walk.moving) = (next, way != Vec2::ZERO);
        if next == to && !w.path.is_empty() {
            w.path.remove(0);
            w.heading = p.heading; // they stay the way they came
        }
        p.heading = if walk.moving { way.x.atan2(-way.y) } else { w.heading };
        walk.walked += way.length();
        w.now = next;
        *t = sprite::transform(p.pos, p.heading, crate::shapes::PERSON_LIFT);
        if let Some(Ok((mut t, mut vis))) = w.wave.map(|w| waves.get_mut(w)) {
            vis.set_if_neq(if walk.moving { Visibility::Hidden } else { Visibility::Inherited });
            let s = time.elapsed_secs();
            *t = sprite::transform(w.now + Vec3::new(0.0, 0.0, -0.3 - 0.04 * (s * 6.0).sin().abs()), 0.35 * (s * 8.0).sin(), 0.5);
        }
    }
}

/// Patients nobody picked up get up once no mission is on.
fn release_patients(mut commands: Commands, missions: Res<Missions>, mut people: Query<(Entity, &mut crate::pedestrians::Down), With<Patient>>) {
    if missions.run.is_some() {
        return;
    }
    for (e, mut down) in &mut people {
        down.left = 0.0;
        commands.entity(e).remove::<Patient>();
    }
}

fn clear_props(mut commands: Commands, missions: Res<Missions>, props: Query<Entity, With<Prop>>) {
    if missions.run.is_none() {
        props.iter().for_each(|e| commands.entity(e).despawn());
    }
}

fn release_cars(mut commands: Commands, missions: Res<Missions>, mut cars: Query<(Entity, &Car, &mut CarAi), With<Sent>>) {
    if missions.run.is_none() {
        for (e, c, mut ai) in &mut cars {
            *ai = CarAi::new(c.pos, c.heading);
            commands.entity(e).remove::<(Sent, crate::races::Rival)>();
        }
    }
}

/// The road cell centre nearest `at` within `cells`, on its level: where a car stops for it.
pub fn road_near(map: &crate::map::Map, at: Vec3, cells: i32) -> Option<Vec3> {
    let (x, y, z) = (at.x.floor() as i32, (at.y - 0.5).floor() as i32, at.z.floor() as i32);
    let near = (-cells..=cells).flat_map(|dx| (-cells..=cells).map(move |dz| IVec3::new(x + dx, y, z + dz)));
    near.filter(|&c| map.is_road(c)).map(|c| c.as_vec3() + Vec3::new(0.5, 1.0, 0.5)).min_by(|a, b| a.distance_squared(at).total_cmp(&b.distance_squared(at)))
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

/// One person, or a list of them (a wait on any of them returns the index of the one).
fn people(lua: &Lua, what: Value) -> mlua::Result<Vec<Entity>> {
    let people: Vec<Entity> = match what {
        Value::Table(t) => t.sequence_values::<Ent>().map(|e| e.map(|e| e.0)).collect::<mlua::Result<_>>()?,
        v => vec![Ent::from_lua(v, lua)?.0],
    };
    if people.is_empty() {
        return Err(mlua::Error::runtime("whom? an empty list"));
    }
    Ok(people)
}

/// The look a script names.
fn look(level: &Level, name: &str) -> mlua::Result<usize> {
    crate::pedestrians::look(level, name).ok_or_else(|| mlua::Error::runtime(format!("no look {name:?}")))
}

/// What a game function did.
enum Called {
    Return(MultiValue),
    Wait(Wait),
    Fail(String),
}

/// How a run ended.
enum End {
    /// The script ended; the MISSION PASSED line it returned.
    Passed(Option<String>),
    Failed(String),
    Error(String),
    Stopped,
}

/// Everything the missions reach in the world.
#[derive(SystemParam)]
struct Ctx<'w, 's> {
    commands: Commands<'w, 's>,
    time: Res<'w, Time>,
    defs: Res<'w, Defs>,
    map: Res<'w, MapRes>,
    assets: Res<'w, AssetServer>,
    materials: Res<'w, Assets<StandardMaterial>>,
    look: Res<'w, PlayerLook>,
    phones: Res<'w, Phones>,
    level: Res<'w, Level>,
    ferry: Option<Res<'w, crate::ferry::Ferry>>,
    mark_look: Res<'w, MarkLook>,
    marks: Query<'w, 's, (Entity, &'static Mark)>,
    wanted: ResMut<'w, Wanted>,
    dialog: ResMut<'w, Dialog>,
    guidance: ResMut<'w, Guidance>,
    money: ResMut<'w, Money>,
    rng: ResMut<'w, Rng>,
    driving: ResMut<'w, Driving>,
    player: Single<'w, 's, (Entity, &'static mut Player, Option<&'static mut Visibility>)>,
    cars: Query<'w, 's, (Entity, &'static Car, &'static MeshMaterial3d<StandardMaterial>, Option<&'static CarUpgrades>, Has<Police>), Without<Wreck>>,
    people: Query<'w, 's, (&'static Pedestrian, Has<Officer>, Has<Dead>, Option<&'static Waiting>)>,
    guards: Query<'w, 's, (&'static mut Guard, Option<&'static Aboard>)>,
    damage: Query<'w, 's, &'static crate::damage::VehicleDamage>,
    shops: Option<Res<'w, crate::shops::ShopDefs>>,
    road_blocks: Option<ResMut<'w, crate::roadblocks::RoadBlocks>>,
    died: MessageReader<'w, 's, Died>,
    busted: MessageReader<'w, 's, Busted>,
    /// Who wrecked the cars that blew up this frame.
    wrecks: Query<'w, 's, &'static HurtBy, Added<Wreck>>,
    drivers: Query<'w, 's, (&'static Car, &'static mut CarAi), Without<Wreck>>,
    street_jobs: Option<Res<'w, crate::street_jobs::StreetJobs>>,
}

/// Starts the mission answered, checks its wait, runs its script on, and ends it.
fn run_missions(scripts: Res<Scripts>, mut missions: ResMut<Missions>, mut cx: Ctx) {
    let deaths: Vec<(Entity, Option<Entity>)> = cx.died.read().map(|d| (d.entity, d.source)).collect();
    let busted = cx.busted.read().count() > 0;
    let Some(mut run) = missions.run.take() else {
        let at = cx.at();
        cx.guidance.objective.clear();
        cx.guidance.target = None;
        cx.guidance.calls = missions.calls(&cx.phones, at);
        return;
    };
    scripts.new_frame();
    let end = if run.stop {
        Some(End::Stopped)
    } else if let Some(thread) = run.thread.clone() {
        let checked = run.wait.take().map(|w| {
            let seen = cx.seen(&w, &run, &deaths, busted);
            (advance(&w, &mut run, &seen), w)
        });
        match checked {
            Some((Progress::Going, w)) => {
                run.wait = Some(w);
                None
            }
            Some((Progress::Failed(why), _)) => Some(End::Failed(why)),
            Some((Progress::Done(reply), w)) => {
                if let (Wait::PickUp { people, .. }, Reply::Aboard(Some(i))) = (&w, &reply) {
                    run.looks.extend(cx.people.get(people[*i]).map(|p| p.0.look));
                }
                let args = std::iter::once(Value::Boolean(true)).chain(cx.reply(scripts.lua(), &w, reply)).collect();
                cx.resume(&scripts, &mut missions.unlocked, &mut run, &thread, args)
            }
            // nothing to wait for: a script that did nothing but end or fail
            None => None,
        }
    } else {
        match scripts.start(&run.script) {
            Ok(thread) => {
                run.thread = Some(thread.clone());
                cx.resume(&scripts, &mut missions.unlocked, &mut run, &thread, MultiValue::new())
            }
            Err(e) => Some(End::Error(e)),
        }
    };
    match end {
        None => {
            cx.guide(&run);
            missions.run = Some(run);
        }
        Some(end) => {
            cx.let_out(&mut run, None);
            let banner = match end {
                End::Passed(line) => {
                    if let Some(c) = run.chain {
                        missions.done[c] += 1;
                    }
                    Some((true, line.unwrap_or_else(|| cx.earned(&mut run))))
                }
                End::Failed(why) => Some((false, why)),
                End::Error(e) => {
                    error!("script error: {e}");
                    Some((false, "Script error".into()))
                }
                End::Stopped => None,
            };
            if banner.as_ref().is_some_and(|b| !b.0) {
                cx.dialog.close();
            }
            *cx.guidance = Guidance { banner, ..default() };
        }
    }
}

impl Ctx<'_, '_> {
    /// Where the player is, or the car they drive.
    fn at(&self) -> Vec3 {
        self.driving.0.and_then(|e| self.cars.get(e).ok()).map_or(self.player.1.pos, |c| c.1.pos)
    }

    fn mission_car(&self, run: &Run) -> Option<&Car> {
        run.car.and_then(|(e, _)| self.cars.get(e).ok()).map(|c| c.1)
    }

    fn stopped_near(&self, run: &Run, at: Vec3, radius: f32) -> bool {
        self.mission_car(run).is_some_and(|c| stopped_by(c, at, radius))
    }

    /// Where a car or a living person is; for someone in a getaway car, that car.
    fn place(&self, e: Entity) -> Option<Vec3> {
        let e = self.guards.get(e).ok().and_then(|g| g.1).map_or(e, |a| a.0);
        self.cars.get(e).map(|c| c.1.pos).ok().or_else(|| self.people.get(e).ok().filter(|p| !p.2).map(|p| p.0.pos))
    }

    /// On foot within `radius` of `at`, or stopped there in any car.
    fn beside(&self, at: Vec3, radius: f32) -> bool {
        match self.driving.0.and_then(|e| self.cars.get(e).ok()) {
            Some((_, c, ..)) => stopped_by(c, at, radius),
            None => self.player.1.pos.xz().distance(at.xz()) < radius,
        }
    }

    /// Takes the marks off `of` (every mark: `None`).
    fn unmark(&mut self, of: Option<Entity>) {
        for (e, m) in &self.marks {
            if of.is_none_or(|o| o == m.0) {
                self.commands.entity(e).despawn();
            }
        }
    }

    /// What `wait` cares about this frame.
    fn seen(&self, wait: &Wait, run: &Run, deaths: &[(Entity, Option<Entity>)], busted: bool) -> Seen {
        let (pe, at) = (self.player.0, self.at());
        let value = |e: Entity| self.cars.get(e).ok().filter(|c| !c.4).and_then(|(_, _, mat, up, _)| car_value(wait, kind_of(&self.defs, &self.assets, &self.materials, mat)?, levels(up)));
        let (arrived, person_lost) = match *wait {
            Wait::Arrive(ref level) => (self.ferry.as_ref().is_some_and(|f| f.nears.as_ref() == Some(level)), false),
            Wait::Goto { at: p, radius } => (p.distance(at) < radius, false),
            Wait::Stop { at, radius } => (self.stopped_near(run, at, radius), false),
            Wait::PickUp { ref people, .. } | Wait::HandOver { ref people, .. } => (false, people.iter().any(|&p| !matches!(self.people.get(p), Ok((_, _, false, _))))),
            Wait::Deliver { at: place } => (
                run.car.and_then(|(e, _)| self.cars.get(e).ok()).is_some_and(|(e, c, ..)| {
                    let on_garage = self.map.map.surface_at(c.pos.x, c.pos.y, c.pos.z, c.handling.height, c.handling.step) == Some(Surface::Garage);
                    self.driving.0 == Some(e) && on_garage && place.is_none_or(|p| p.xz().distance(c.pos.xz()) < GARAGE_RANGE)
                }),
                false,
            ),
            _ => (false, false),
        };
        let picked = match wait {
            Wait::PickUp { people, radius } => people.iter().position(|&p| self.people.get(p).is_ok_and(|(p, _, dead, waiting)| {
                // the hurt are loaded where they lie, who waits first walks to the car
                let there = |w: &Waiting| w.path.is_empty() && self.mission_car(run).is_some_and(|c| w.now.xz().distance(door(c, w.now).xz()) < 0.05);
                !dead && self.stopped_near(run, p.pos, *radius) && waiting.is_none_or(there)
            })),
            Wait::HandOver { people, radius } => people.iter().position(|&p| self.people.get(p).is_ok_and(|(p, _, dead, _)| !dead && self.beside(p.pos, *radius))),
            _ => None,
        };
        let kills = match wait {
            // only the player's kills count
            Wait::Kill { .. } if run.lent && self.driving.0.is_some() => 0,
            Wait::Kill { target: Victim::Car, .. } => self.wrecks.iter().filter(|by| by.0 == pe).count() as u32,
            Wait::Kill { target, .. } => deaths.iter().filter(|&&(e, by)| by == Some(pe) && self.people.get(e).is_ok_and(|p| target.matches(p.1))).count() as u32,
            _ => 0,
        };
        let killed = match *wait {
            Wait::KillOne { who, escape } => match self.place(who) {
                None => Some(true),
                Some(p) => (self.guards.get(who).is_ok_and(|g| g.0.fleeing()) && p.xz().distance(at.xz()) > escape).then_some(false),
            },
            _ => None,
        };
        Seen {
            dt: self.time.delta_secs(),
            player_lost: if deaths.iter().any(|d| d.0 == pe) {
                Some("WASTED")
            } else if busted {
                Some("BUSTED")
            } else {
                None
            },
            dialog_open: self.dialog.is_open(),
            stolen: self.driving.0.and_then(|e| value(e).map(|v| (e, v))),
            car_lost: run.car.is_some() && self.mission_car(run).is_none(),
            arrived,
            person_lost,
            picked,
            crashes: self.crashes(run),
            kills,
            killed,
            wanted: self.wanted.level,
            in_car: self.driving.0.is_some() && self.driving.0 == run.car.map(|c| c.0),
        }
    }

    /// What a finished wait does to the world, and what it hands the script.
    fn reply(&mut self, lua: &Lua, wait: &Wait, reply: Reply) -> MultiValue {
        match (wait, reply) {
            (_, Reply::Car(e, value)) => (Ent(e), value).into_lua_multi(lua),
            (Wait::Deliver { .. }, Reply::Value(value)) => {
                let mut crashes = 0;
                // the garage takes the car, the player steps out where it stood
                if let Some(e) = self.driving.0.take()
                    && let Ok((_, c, ..)) = self.cars.get(e)
                {
                    let (_, player, vis) = &mut *self.player;
                    (player.pos, player.vy) = (c.pos, 0.0);
                    if let Some(vis) = vis {
                        **vis = Visibility::Inherited;
                    }
                    crashes = self.damage.get(e).map_or(0, |d| d.hits());
                    self.commands.entity(e).despawn();
                }
                (value, crashes).into_lua_multi(lua)
            }
            (Wait::PickUp { people, .. }, Reply::Aboard(picked)) => {
                if let Some(person) = picked.map(|i| people[i]) {
                    if let Ok((.., Some(w))) = self.people.get(person) {
                        w.wave.map(|w| self.commands.entity(w).try_despawn());
                    }
                    self.commands.entity(person).try_despawn();
                }
                // 1-based, for the script's list
                picked.map(|i| i + 1).into_lua_multi(lua)
            }
            (Wait::HandOver { people, .. }, Reply::Aboard(picked)) => {
                // handed over: they're done waiting, and on their way
                if let Some(person) = picked.map(|i| people[i]) {
                    if let Ok((.., Some(w))) = self.people.get(person) {
                        w.wave.map(|w| self.commands.entity(w).try_despawn());
                    }
                    self.commands.entity(person).try_remove::<Waiting>();
                    self.unmark(Some(person));
                }
                picked.map(|i| i + 1).into_lua_multi(lua)
            }
            (_, Reply::Killed(dead)) => dead.into_lua_multi(lua),
            (_, Reply::Kills(n)) => n.into_lua_multi(lua),
            (_, Reply::Seconds(dt)) => dt.into_lua_multi(lua),
            _ => Ok(MultiValue::new()),
        }
        .unwrap_or_default()
    }

    /// Runs the script on until it waits or ends, doing the game functions it calls.
    fn resume(&mut self, scripts: &Scripts, unlocked: &mut BTreeSet<String>, run: &mut Run, thread: &Thread, mut args: MultiValue) -> Option<End> {
        let lua = scripts.lua();
        loop {
            match scripts.resume(thread, args) {
                Resumed::Call(name, a) => {
                    args = match self.call(lua, unlocked, run, &name, a) {
                        Ok(Called::Return(values)) => std::iter::once(Value::Boolean(true)).chain(values).collect(),
                        Ok(Called::Wait(w)) => {
                            run.wait = Some(w);
                            run.kills = 0;
                            return None;
                        }
                        Ok(Called::Fail(why)) => return Some(End::Failed(why)),
                        Err(e) => (false, format!("{name}: {}", crate::script::message(&e))).into_lua_multi(lua).unwrap_or_default(),
                    };
                }
                Resumed::Ended(line) => return Some(End::Passed(line)),
                Resumed::Error(e) => return Some(End::Error(e)),
            }
        }
    }

    /// One game function (the list is `script::CALLS`).
    fn call(&mut self, lua: &Lua, unlocked: &mut BTreeSet<String>, run: &mut Run, name: &str, args: MultiValue) -> mlua::Result<Called> {
        let none = || Ok(Called::Return(MultiValue::new()));
        let ret = |v: Value| Ok(Called::Return(MultiValue::from_iter([v])));
        let wait = |w| Ok(Called::Wait(w));
        match name {
            "dialog" => {
                let (speaker, lines): (String, Vec<Value>) = lua.unpack_multi(args)?;
                let name = |s: &str| s.replace("{name}", &self.look.name);
                let lines = lines
                    .into_iter()
                    .map(|l| match l {
                        Value::Table(t) => Ok((name(&t.get::<String>("by")?), name(&t.get::<String>("text")?))),
                        l => Ok((name(&speaker), name(&String::from_lua(l, lua)?))),
                    })
                    .collect::<mlua::Result<Vec<_>>>()?;
                if lines.is_empty() {
                    return Err(mlua::Error::runtime("a dialog without lines"));
                }
                self.dialog.open(lines);
                wait(Wait::Dialog)
            }
            "wait_frame" => wait(Wait::Frame),
            "wait_arrive" => wait(Wait::Arrive(lua.unpack_multi(args)?)),
            "wait_goto" => {
                let (at, radius): (mlua::Vector, Option<f32>) = lua.unpack_multi(args)?;
                wait(Wait::Goto { at: v3(at), radius: radius.unwrap_or(1.0) })
            }
            "wait_steal" => {
                let spec: Table = lua.unpack_multi(args)?;
                let cars: BTreeMap<String, u32> = spec.get::<Option<_>>("cars")?.unwrap_or_default();
                let upgraded: Option<u32> = spec.get("upgraded")?;
                if cars.is_empty() && upgraded.is_none() {
                    return Err(mlua::Error::runtime("steal what? give cars or upgraded"));
                }
                wait(Wait::Steal { cars, upgraded, per_upgrade: spec.get::<Option<u32>>("per_upgrade")?.unwrap_or(0) })
            }
            "wait_deliver" => {
                let at: Option<mlua::Vector> = lua.unpack_multi(args)?;
                if run.car.is_none() {
                    return Err(mlua::Error::runtime("deliver what? no mission car"));
                }
                let at = match at {
                    Some(at) => Some(v3(at)),
                    None => kerbs::far_garage(&self.map.map, self.at(), &self.garages(), &mut self.rng),
                };
                wait(Wait::Deliver { at })
            }
            "wait_kill" if matches!(args.front(), Some(Value::UserData(_))) => {
                let (Ent(who), escape): (Ent, Option<f32>) = lua.unpack_multi(args)?;
                // further off they may stand still, out of the simulated area (sim_area.rs)
                wait(Wait::KillOne { who, escape: escape.unwrap_or(ESCAPE).min(ESCAPE) })
            }
            "wait_kill" => {
                let (kind, count): (String, Option<u32>) = lua.unpack_multi(args)?;
                let target = Victim::parse(&kind).ok_or_else(|| mlua::Error::runtime(format!("kill whom? {kind:?} (cop, pedestrian, anyone, car)")))?;
                wait(Wait::Kill { target, count: count.unwrap_or(1) })
            }
            "wanted" => {
                let level: u32 = lua.unpack_multi(args)?;
                self.wanted.level = self.wanted.level.max(level.min(crate::police::MAX_WANTED));
                none()
            }
            "wait_wanted" => wait(Wait::Wanted(lua.unpack_multi(args)?)),
            "wait_enter" => {
                // that car is the mission's car from now on: wrecked = failed, kept simulated
                let car: Ent = lua.unpack_multi(args)?;
                run.car = Some((car.0, 0));
                wait(Wait::Enter)
            }
            "wait_hand_over" => {
                let (what, radius): (Value, Option<f32>) = lua.unpack_multi(args)?;
                wait(Wait::HandOver { people: people(lua, what)?, radius: radius.unwrap_or(1.0) })
            }
            "mark" => {
                let Ent(on) = lua.unpack_multi(args)?;
                let flat = Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
                self.commands.spawn((InPlay, Mark(on), Mesh3d(self.mark_look.mesh.clone()), MeshMaterial3d(self.mark_look.material.clone()), flat, NotShadowCaster));
                none()
            }
            // read before the mission started (`Scripts::rings`)
            "rings_at" | "rings_after" => none(),
            "unmark" => {
                let of: Option<Ent> = lua.unpack_multi(args)?;
                self.unmark(of.map(|e| e.0));
                none()
            }
            "wait_stop" | "wait_pick_up" => {
                if run.car.is_none() {
                    return Err(mlua::Error::runtime("no mission car to stop"));
                }
                let (what, radius): (Value, Option<f32>) = lua.unpack_multi(args)?;
                let radius = radius.unwrap_or(1.0);
                if name == "wait_stop" {
                    wait(Wait::Stop { at: v3(lua.unpack(what)?), radius })
                } else {
                    wait(Wait::PickUp { people: people(lua, what)?, radius })
                }
            }
            "objective" => {
                run.objective = lua.unpack_multi(args)?;
                none()
            }
            "target" => {
                let v: Value = lua.unpack_multi(args)?;
                run.target = match v {
                    Value::Nil => None,
                    Value::Vector(v) => Some(Target::At(v3(v))),
                    v => Some(Target::Follow(Ent::from_lua(v, lua)?.0)),
                };
                none()
            }
            "timer" => {
                run.time_left = lua.unpack_multi(args)?;
                none()
            }
            "time_left" => ret(run.time_left.into_lua(lua)?),
            "reward" => {
                let money: u32 = lua.unpack_multi(args)?;
                self.money.0 += money;
                run.earned += money;
                none()
            }
            "unlock" => {
                unlocked.insert(lua.unpack_multi(args)?);
                none()
            }
            "fail" => Ok(Called::Fail(lua.unpack_multi(args)?)),
            "passed" => {
                let line: Option<String> = lua.unpack_multi(args)?;
                let line = line.unwrap_or_else(|| self.earned(run));
                self.guidance.banner = Some((true, line));
                none()
            }
            "stay_in_car" => {
                if run.car.is_none() {
                    return Err(mlua::Error::runtime("no mission car to stay in"));
                }
                run.stay_in_car = lua.unpack_multi(args)?;
                none()
            }
            "let_out" => {
                let towards: Option<mlua::Vector> = lua.unpack_multi(args)?;
                let out: Vec<Ent> = self.let_out(run, towards.map(v3)).into_iter().map(Ent).collect();
                ret(out.into_lua(lua)?)
            }
            "walk_to" => {
                let (Ent(who), way, hurry): (Ent, Value, Option<bool>) = lua.unpack_multi(args)?;
                let path: Vec<Vec3> = match way {
                    Value::Table(t) => t.sequence_values::<mlua::Vector>().map(|p| p.map(v3)).collect::<mlua::Result<_>>()?,
                    v => vec![v3(lua.unpack(v)?)],
                };
                let Some(&at) = path.last() else { return Err(mlua::Error::runtime("where to? an empty list")) };
                // queued: they may have been spawned just now
                self.commands.entity(who).queue_silenced(move |mut who: EntityWorldMut| {
                    let Some((pos, heading)) = who.get::<Pedestrian>().map(|p| (p.pos, p.heading)) else { return };
                    let mut w = who.entry::<Waiting>().or_insert_with(|| Waiting::new(pos, heading, None)).into_mut();
                    (w.at, w.path, w.run) = (at, path, hurry == Some(true));
                });
                none()
            }
            "position" => {
                let Ent(e) = lua.unpack_multi(args)?;
                ret(self.place(e).map(vector).into_lua(lua)?)
            }
            "set_look" => {
                let (Ent(who), name): (Ent, String) = lua.unpack_multi(args)?;
                crate::pedestrians::set_look(&mut self.commands, who, look(&self.level, &name)?);
                none()
            }
            "crashes" => ret(self.crashes(run).into_lua(lua)?),
            "road_block" => {
                if let Some(blocks) = &mut self.road_blocks {
                    blocks.wait = 0.0;
                }
                none()
            }
            "spawn_object" => {
                let (name, at, angle): (String, mlua::Vector, Option<f32>) = lua.unpack_multi(args)?;
                let (e, lift) = self.object(&name)?;
                self.commands.entity(e).insert((InPlay, Prop, sprite::transform(v3(at), angle.unwrap_or(0.0), lift)));
                ret(Ent(e).into_lua(lua)?)
            }
            "remove" => {
                let Ent(e) = lua.unpack_multi(args)?;
                // an object of `spawn_object`, nothing else: cars and people have others counting on them
                self.commands.entity(e).queue_silenced(|e: EntityWorldMut| {
                    if e.contains::<Prop>() {
                        e.despawn();
                    }
                });
                none()
            }
            "carry" => {
                let (Ent(who), name): (Ent, String) = lua.unpack_multi(args)?;
                let (e, _) = self.object(&name)?;
                self.commands.entity(e).insert((ChildOf(who), Transform::from_translation(ON_BACK)));
                none()
            }
            "drop_off" => {
                run.looks.clear();
                ret(std::mem::take(&mut run.passengers).into_lua(lua)?)
            }
            "crash_costs" => {
                if run.car.is_none() {
                    return Err(mlua::Error::runtime("no mission car to crash"));
                }
                run.crash_cost = lua.unpack_multi::<Option<f32>>(args)?.unwrap_or(0.0);
                run.crashes = self.crashes(run);
                none()
            }
            "hospital" => {
                let here = self.at();
                let map = &self.map.map;
                let at = self.shops.as_ref().and_then(|s| s.hospital(map, here)).map(|(at, _)| road_near(map, at, 4).unwrap_or(at));
                ret(at.map(vector).into_lua(lua)?)
            }
            "spawn_patient" => {
                let (at, heading): (mlua::Vector, Option<f32>) = lua.unpack_multi(args)?;
                let e = crate::pedestrians::spawn_pedestrian(&mut self.commands, v3(at), heading.unwrap_or(0.0));
                crate::pedestrians::lie_down(&mut self.commands, e);
                self.commands.entity(e).insert(Patient);
                ret(Ent(e).into_lua(lua)?)
            }
            "player_name" => ret(self.look.name.as_str().into_lua(lua)?),
            "player_pos" => ret(Value::Vector(vector(self.at()))),
            "nearest_garage" => ret(nearest(self.at(), self.garages().into_iter()).map(vector).into_lua(lua)?),
            "nearest_phone" => ret(nearest(self.at(), self.phones.at.iter().copied()).map(vector).into_lua(lua)?),
            "kerb_near" => {
                let (from, min, max): (mlua::Vector, u32, u32) = lua.unpack_multi(args)?;
                let map = &self.map.map;
                // from the road nearest `from` (the player may be on a sidewalk, at a phone)
                let start = road_near(map, v3(from), 4).unwrap_or(v3(from));
                let dist = kerbs::road_distances(map, kerbs::road_cell(start));
                let Some((k, cells)) = kerbs::pick_kerb(&kerbs::kerbs(map), &dist, [min, max], &mut self.rng) else { return ret(Value::Nil) };
                let road = k.road.as_vec3() + Vec3::new(0.5, 1.0, 0.5);
                ret(Value::Table(lua.create_table_from([("at", Value::Vector(vector(k.at))), ("road", Value::Vector(vector(road))), ("heading", k.heading.into_lua(lua)?), ("cells", cells.into_lua(lua)?)])?))
            }
            "road_cells" => {
                let (from, to): (mlua::Vector, Value) = lua.unpack_multi(args)?;
                let map = &self.map.map;
                if let Value::Table(stops) = &to {
                    let stops = stops.sequence_values::<mlua::Vector>().map(|s| s.map(v3)).collect::<mlua::Result<Vec<_>>>()?;
                    return ret(kerbs::route_cells(map, v3(from), &stops).into_lua(lua)?);
                }
                let to: mlua::Vector = lua.unpack(to)?;
                let road = |at| road_near(map, v3(at), 4).map(kerbs::road_cell);
                let cells = road(from).zip(road(to)).and_then(|(from, to)| kerbs::road_distances(map, from).get(&to).copied());
                ret(cells.into_lua(lua)?)
            }
            "spawn_car" => {
                let (sprite, at, angle): (String, mlua::Vector, Option<f32>) = lua.unpack_multi(args)?;
                if !self.defs.vehicles.values().any(|v| v.sprites.contains(&sprite)) {
                    return Err(mlua::Error::runtime(format!("no car sprite {sprite:?}")));
                }
                let e = crate::vehicles::spawn_car(&mut self.commands, CarSpawn { pos: v3(at).into(), angle: angle.unwrap_or(0.0), sprite, parked: true, driver: false });
                // put there for the player: no alarm, no crime
                self.commands.entity(e).insert(crate::alarms::Stolen);
                ret(Ent(e).into_lua(lua)?)
            }
            "spawn_guard" => {
                let (at, heading, boss): (mlua::Vector, Option<f32>, Option<Ent>) = lua.unpack_multi(args)?;
                let e = guards::spawn(&mut self.commands, &self.map.map, v3(at), heading.unwrap_or(0.0), Role::Guard, boss.map(|b| b.0));
                ret(Ent(e).into_lua(lua)?)
            }
            "spawn_target" => {
                let (at, heading, armed): (mlua::Vector, Option<f32>, Option<bool>) = lua.unpack_multi(args)?;
                let role = if armed == Some(true) { Role::ArmedTarget } else { Role::Target };
                let e = guards::spawn(&mut self.commands, &self.map.map, v3(at), heading.unwrap_or(0.0), role, None);
                ret(Ent(e).into_lua(lua)?)
            }
            "alarm" => {
                let Ent(who) = lua.unpack_multi(args)?;
                self.commands.entity(who).queue_silenced(|mut who: EntityWorldMut| {
                    if let Some(mut g) = who.get_mut::<Guard>() {
                        g.alarm();
                    }
                });
                none()
            }
            "flee_in" => {
                let (Ent(who), Ent(car)): (Ent, Ent) = lua.unpack_multi(args)?;
                // queued: they may have been spawned just now
                self.commands.entity(car).insert(crate::common::Driver);
                self.commands.entity(who).queue_silenced(move |mut who: EntityWorldMut| {
                    if let Some(mut g) = who.get_mut::<Guard>() {
                        g.flee_in(car);
                    }
                });
                none()
            }
            "drive_to" => {
                let (Ent(car), to, pace): (Ent, Value, Option<f32>) = lua.unpack_multi(args)?;
                let places = match to {
                    Value::Table(t) => t.sequence_values::<mlua::Vector>().collect::<mlua::Result<Vec<_>>>()?,
                    v => vec![lua.unpack(v)?],
                };
                let mut course = VecDeque::new();
                for to in places {
                    let to = road_near(&self.map.map, v3(to), 4).ok_or_else(|| mlua::Error::runtime("where to? no road there"))?;
                    course.push_back(Destination::new(&self.map.map, kerbs::road_cell(to), |_| true));
                }
                // queued: it may have been spawned just now
                self.commands.entity(car).queue_silenced(move |mut car: EntityWorldMut| {
                    let Some(mut ai) = car.get::<Car>().map(|c| CarAi::new(c.pos, c.heading)) else { return };
                    (ai.dest, ai.course, ai.leave_area) = (course.pop_front(), course, true);
                    (ai.pace, ai.rush) = (pace, pace.is_some());
                    car.insert((ai, crate::common::Driver, Sent));
                    if pace.is_some() {
                        car.insert(crate::races::Rival::default());
                    }
                });
                none()
            }
            "pace" => {
                let (Ent(car), pace): (Ent, f32) = lua.unpack_multi(args)?;
                if let Ok((_, mut ai)) = self.drivers.get_mut(car) {
                    ai.pace = Some(pace);
                }
                none()
            }
            "to_go" => {
                let Ent(car) = lua.unpack_multi(args)?;
                ret(self.drivers.get(car).ok().and_then(|(c, ai)| ai.to_go(c.pos)).into_lua(lua)?)
            }
            "line_up" => {
                let (at, heading, seconds): (mlua::Vector, f32, f32) = lua.unpack_multi(args)?;
                let Some((car, _)) = run.car else { return Err(mlua::Error::runtime("no mission car to line up")) };
                run.hold = Some(seconds);
                self.commands.queue(move |world: &mut World| crate::races::line_up(world, car, v3(at), heading));
                none()
            }
            "street_job" => ret(match &self.street_jobs {
                Some(jobs) => mlua::LuaSerdeExt::to_value(lua, &jobs.on)?,
                None => Value::Nil,
            }),
            "lend_gun" => {
                let (kind, ammo): (String, u32) = lua.unpack_multi(args)?;
                if !self.defs.weapons.contains_key(&kind) {
                    return Err(mlua::Error::runtime(format!("no gun {kind:?}")));
                }
                run.lent = true;
                self.commands.entity(self.player.0).queue(move |player: EntityWorldMut| crate::street_jobs::lend_gun(player, &kind, ammo));
                none()
            }
            "give_gun" => {
                let (kind, ammo): (String, Option<u32>) = lua.unpack_multi(args)?;
                let Some(def) = self.defs.weapons.get(&kind) else { return Err(mlua::Error::runtime(format!("no gun {kind:?}"))) };
                let ammo = ammo.unwrap_or(def.ammo);
                self.commands.entity(self.player.0).queue(move |mut player: EntityWorldMut| {
                    player.entry::<WeaponBar>().or_default().get_mut().add(&kind, ammo);
                });
                none()
            }
            "spawn_person" => {
                let (at, heading, waving, look): (mlua::Vector, Option<f32>, Option<bool>, Option<String>) = lua.unpack_multi(args)?;
                let look = look.map(|n| self::look(&self.level, &n)).transpose()?;
                let (at, heading) = (v3(at), heading.unwrap_or(0.0));
                let e = crate::pedestrians::spawn_pedestrian(&mut self.commands, at, heading);
                if let Some(look) = look {
                    crate::pedestrians::set_look(&mut self.commands, e, look);
                }
                if waving == Some(true) {
                    let wave = self.commands.spawn((InPlay, sprite::transform(at, 0.0, 0.5))).id();
                    self.commands.queue(move |world: &mut World| {
                        let mesh = world.resource_mut::<Assets<Mesh>>().add(sprite::quad(32.0 * PX * 1.5, 32.0 * PX * 1.5, 0.0, 1.0));
                        let texture = world.resource::<AssetServer>().load("textures/taxi_wave.png");
                        let material = world.resource_mut::<Assets<StandardMaterial>>().add(sprite::material(texture));
                        world.entity_mut(wave).insert((Mesh3d(mesh), MeshMaterial3d(material)));
                    });
                    self.commands.entity(e).insert(Waiting::new(at, heading, Some(wave)));
                }
                ret(Ent(e).into_lua(lua)?)
            }
            "defs" => {
                let name: String = lua.unpack_multi(args)?;
                let file = format!("{}/{name}.json", crate::defs::DEFS_DIR);
                let text = crate::files::read(&file).map_err(|e| mlua::Error::runtime(format!("{file}: {e}")))?;
                let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| mlua::Error::runtime(format!("{file}: {e}")))?;
                ret(mlua::LuaSerdeExt::to_value(lua, &json)?)
            }
            _ => Err(mlua::Error::runtime("not a game function")),
        }
    }

    /// Map object `name` of assets/defs, drawn, for the caller to place; and how high its origin goes.
    fn object(&mut self, name: &str) -> mlua::Result<(Entity, f32)> {
        let def = self.defs.objects.get(name).ok_or_else(|| mlua::Error::runtime(format!("no object {name:?}")))?;
        let (sprite, size, lift) = (def.sprite.clone(), def.size, def.lift + crate::shapes::OBJECT_LIFT);
        let texture = self.assets.load(format!("textures/{sprite}.png"));
        let e = self.commands.spawn_empty().id();
        self.commands.queue(move |world: &mut World| {
            let mesh = world.resource_mut::<Assets<Mesh>>().add(crate::shapes::object(&sprite, [size, size], lift));
            let material = world.resource_mut::<Assets<StandardMaterial>>().add(sprite::material(texture));
            if let Ok(mut e) = world.get_entity_mut(e) {
                e.insert((Mesh3d(mesh), MeshMaterial3d(material)));
            }
        });
        Ok((e, lift))
    }

    /// The map's garage cells, at the height a car stands on them.
    fn garages(&self) -> Vec<Vec3> {
        let garages = self.map.map.blocks.iter().filter(|(_, b)| b.surface == Surface::Garage);
        garages.map(|(k, _)| Vec3::new(k[0] as f32 + 0.5, k[1] as f32 + 1.0, k[2] as f32 + 0.5)).collect()
    }

    /// The mission's car's crashes so far.
    fn crashes(&self, run: &Run) -> u32 {
        run.car.and_then(|(e, _)| self.damage.get(e).ok()).map_or(0, |d| d.hits())
    }

    /// The MISSION PASSED line: the money earned since the last one.
    fn earned(&self, run: &mut Run) -> String {
        let earned = std::mem::take(&mut run.earned);
        if earned > 0 { crate::hud::money_text(earned) } else { String::new() }
    }

    /// The passengers get out, beside the mission's car, and go their way; with `towards` on that
    /// side, and they stand there for the script to send somewhere (`walk_to`).
    fn let_out(&mut self, run: &mut Run, towards: Option<Vec3>) -> Vec<Entity> {
        let mut out = Vec::new();
        let Some((pos, heading, side)) = self.mission_car(run).map(|c| (c.pos, c.heading, towards.map_or(right(c.heading) * (c.half.y + 0.15), |to| (door(c, to) - c.pos).xz()))) else { return out };
        let ahead = Vec2::new(heading.sin(), -heading.cos());
        for i in 0..std::mem::take(&mut run.passengers) {
            // one after another along the car
            let at = side - ahead * 0.3 * i as f32;
            let e = crate::pedestrians::spawn_pedestrian(&mut self.commands, pos + Vec3::new(at.x, 0.0, at.y), heading);
            if let Some(&look) = run.looks.get(i as usize) {
                crate::pedestrians::set_look(&mut self.commands, e, look);
            }
            if towards.is_some() {
                self.commands.entity(e).insert(Waiting::new(pos + Vec3::new(at.x, 0.0, at.y), heading, None));
            }
            out.push(e);
        }
        run.looks.clear();
        out
    }

    /// The objective line and the arrow, for the wait on.
    fn guide(&mut self, run: &Run) {
        let at = self.at();
        self.guidance.objective = match run.time_left {
            Some(t) if !run.objective.is_empty() => {
                let crash = if run.crash_shown > 0.0 { format!("  crash: -{} s", run.crash_cost) } else { String::new() };
                format!("{}  {}:{:02}{crash}", run.objective, t as u32 / 60, t as u32 % 60)
            }
            _ => run.objective.clone(),
        };
        self.guidance.calls.clear();
        let follow = |e: Entity| self.place(e);
        self.guidance.target = match &run.wait {
            Some(w @ Wait::Steal { .. }) => {
                let worth = |(_, c, mat, up, police): (Entity, &Car, &MeshMaterial3d<StandardMaterial>, Option<&CarUpgrades>, bool)| {
                    (!police && car_value(w, kind_of(&self.defs, &self.assets, &self.materials, mat).unwrap_or(""), levels(up)).is_some()).then_some(c.pos)
                };
                nearest(at, self.cars.iter().filter(|c| Some(c.0) != self.driving.0).filter_map(worth))
            }
            Some(Wait::Kill { target: Victim::Car, .. }) => nearest(at, self.cars.iter().filter(|c| Some(c.0) != self.driving.0).map(|c| c.1.pos)),
            Some(Wait::Kill { target, .. }) => {
                let person = nearest(at, self.people.iter().filter(|(_, officer, dead, _)| !dead && target.matches(*officer)).map(|p| p.0.pos));
                // no cop on foot: their cars, to make them come out
                person.or_else(|| if *target == Victim::Cop { nearest(at, self.cars.iter().filter(|c| c.4).map(|c| c.1.pos)) } else { None })
            }
            Some(Wait::KillOne { who, .. }) => follow(*who),
            Some(Wait::Deliver { .. }) if self.driving.0 != run.car.map(|c| c.0) => run.car.and_then(|(e, _)| follow(e)),
            Some(Wait::Deliver { at }) => *at,
            Some(Wait::Goto { at, .. } | Wait::Stop { at, .. }) => Some(*at),
            Some(Wait::PickUp { people, .. } | Wait::HandOver { people, .. }) => nearest(at, people.iter().filter_map(|&p| follow(p))),
            Some(Wait::Enter) => run.car.and_then(|(e, _)| follow(e)),
            _ => match run.target {
                Some(Target::At(p)) => Some(p),
                Some(Target::Follow(e)) => follow(e),
                None => None,
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity() -> Entity {
        World::new().spawn_empty().id()
    }

    /// Runs frames of `seen` until the progress isn't `Going`, at most `frames`.
    fn play(w: &Wait, run: &mut Run, seen: &Seen, frames: u32) -> Progress {
        for _ in 0..frames {
            let p = advance(w, run, seen);
            if p != Progress::Going {
                return p;
            }
        }
        Progress::Going
    }

    fn chains_come_from_script_names() {
        let names = ["jake_2_cars", "taxi", "jake_10_last", "amy_1_hi", "jake_1_intro", "side_job"];
        let c = chains(names.into_iter());
        assert_eq!(c, [Chain { name: "amy".into(), missions: vec!["amy_1_hi".into()] }, Chain { name: "jake".into(), missions: vec!["jake_1_intro".into(), "jake_2_cars".into(), "jake_10_last".into()] }]);
    }

    fn what_a_car_is_worth() {
        let steal = Wait::Steal { cars: [("sports".into(), 1500)].into(), upgraded: Some(1000), per_upgrade: 40 };
        assert_eq!(car_value(&steal, "sports", 0), Some(1500));
        assert_eq!(car_value(&steal, "sports", 2), Some(1580));
        assert_eq!(car_value(&steal, "car", 0), None, "an ordinary car doesn't count");
        assert_eq!(car_value(&steal, "car", 3), Some(1120), "unless upgraded");
        assert_eq!(car_value(&Wait::Steal { cars: [("sports".into(), 1500)].into(), upgraded: None, per_upgrade: 0 }, "car", 3), None);
        assert_eq!(car_value(&Wait::Wanted(0), "sports", 0), None);
    }

    fn steal_and_deliver_hand_back_the_car() {
        let mut run = Run::default();
        assert_eq!(play(&Wait::Dialog, &mut run, &Seen { dialog_open: true, ..default() }, 10), Progress::Going);
        assert_eq!(play(&Wait::Dialog, &mut run, &Seen::default(), 1), Progress::Done(Reply::Nothing));
        let steal = Wait::Steal { cars: [("sports".into(), 1500)].into(), upgraded: None, per_upgrade: 0 };
        assert_eq!(play(&steal, &mut run, &Seen { arrived: true, ..default() }, 10), Progress::Going, "no car yet");
        let car = entity();
        assert_eq!(play(&steal, &mut run, &Seen { stolen: Some((car, 1500)), ..default() }, 1), Progress::Done(Reply::Car(car, 1500)));
        assert_eq!(run.car, Some((car, 1500)));
        let deliver = Wait::Deliver { at: None };
        assert_eq!(play(&deliver, &mut run, &Seen::default(), 10), Progress::Going);
        run.stay_in_car = Some("You left the car".into());
        assert_eq!(play(&deliver, &mut run, &Seen { arrived: true, in_car: true, ..default() }, 1), Progress::Done(Reply::Value(1500)));
        assert_eq!((run.car, run.stay_in_car.as_ref()), (None, None), "the garage has it: no car to stay in");
    }

    fn losing_the_car_fails() {
        let steal = Wait::Steal { cars: [("sports".into(), 1500)].into(), upgraded: None, per_upgrade: 0 };
        let mut run = Run::default();
        assert_eq!(play(&steal, &mut run, &Seen { car_lost: true, ..default() }, 5), Progress::Going, "no mission car yet: nothing to lose");
        play(&steal, &mut run, &Seen { stolen: Some((entity(), 1500)), ..default() }, 1);
        assert_eq!(play(&Wait::Deliver { at: None }, &mut run, &Seen { car_lost: true, ..default() }, 1), Progress::Failed("The car was destroyed".into()));
    }

    fn dying_or_getting_busted_fails() {
        for why in ["WASTED", "BUSTED"] {
            let mut run = Run::default();
            assert_eq!(play(&Wait::Wanted(0), &mut run, &Seen { player_lost: Some(why), ..default() }, 1), Progress::Failed(why.into()));
        }
    }

    fn kill_a_cop_then_lose_the_police() {
        let kill = Wait::Kill { target: Victim::Cop, count: 2 };
        let mut run = Run::default();
        assert_eq!(play(&kill, &mut run, &Seen { kills: 1, wanted: 2, ..default() }, 1), Progress::Going);
        assert_eq!(play(&kill, &mut run, &Seen { kills: 1, wanted: 2, ..default() }, 1), Progress::Done(Reply::Kills(2)));
        assert_eq!(play(&Wait::Wanted(0), &mut run, &Seen { wanted: 2, ..default() }, 100), Progress::Going);
        assert_eq!(play(&Wait::Wanted(0), &mut run, &Seen::default(), 1), Progress::Done(Reply::Nothing));
        assert!(Victim::Cop.matches(true) && !Victim::Cop.matches(false) && Victim::Pedestrian.matches(false) && Victim::Anyone.matches(true));
        assert_eq!(Victim::parse("dog"), None);
    }

    fn time_runs_out() {
        let mut run = Run { time_left: Some(1.0), ..default() };
        let goto = Wait::Goto { at: Vec3::ZERO, radius: 1.0 };
        let tick = Seen { dt: 0.25, ..default() };
        assert_eq!(play(&goto, &mut run, &tick, 3), Progress::Going);
        assert_eq!(play(&goto, &mut run, &tick, 1), Progress::Failed("Out of time".into()));
        assert_eq!(play(&Wait::Frame, &mut Run::default(), &tick, 1), Progress::Done(Reply::Seconds(0.25)));
    }

    fn stops_and_pick_ups() {
        let taxi = entity();
        let mut run = Run { car: Some((taxi, 0)), stay_in_car: Some("You left the taxi".into()), ..default() };
        let driving = || Seen { in_car: true, ..default() };
        let pick = Wait::PickUp { people: vec![entity(), entity()], radius: 1.0 };
        assert_eq!(play(&pick, &mut run, &Seen { arrived: true, ..driving() }, 600), Progress::Going);
        assert_eq!(play(&pick, &mut run, &Seen { picked: Some(1), ..driving() }, 1), Progress::Done(Reply::Aboard(Some(1))));
        assert_eq!(run.passengers, 1);
        assert_eq!(play(&pick, &mut run, &Seen { person_lost: true, ..driving() }, 1), Progress::Done(Reply::Aboard(None)));
        let stop = Wait::Stop { at: Vec3::ZERO, radius: 1.0 };
        assert_eq!(play(&stop, &mut run, &Seen { arrived: true, ..driving() }, 1), Progress::Done(Reply::Nothing));
        assert_eq!(play(&stop, &mut run, &Seen { car_lost: true, ..driving() }, 1), Progress::Failed("The car was destroyed".into()));
        assert_eq!(play(&stop, &mut run, &Seen::default(), 1), Progress::Failed("You left the taxi".into()));
    }

    fn crashes_cost_time() {
        let mut run = Run { time_left: Some(10.0), crash_cost: 3.0, crashes: 2, ..default() };
        let stop = Wait::Stop { at: Vec3::ZERO, radius: 1.0 };
        assert_eq!(play(&stop, &mut run, &Seen { crashes: 2, ..default() }, 5), Progress::Going);
        assert_eq!(run.time_left, Some(10.0), "no new crash");
        play(&stop, &mut run, &Seen { crashes: 3, ..default() }, 5);
        assert_eq!(run.time_left, Some(7.0), "one crash, counted once");
        // repaired (the count starts again), then two more
        play(&stop, &mut run, &Seen { crashes: 0, ..default() }, 1);
        assert_eq!(play(&stop, &mut run, &Seen { crashes: 3, ..default() }, 1), Progress::Failed("Out of time".into()));
    }

    fn every_chain_rings_at_its_own_phone() {
        let phones = Phones { at: (0..4).map(|i| Vec3::new(i as f32 * 10.0, 1.0, 0.0)).collect(), names: [("pond".into(), 1), ("beach".into(), 3)].into() };
        let mut missions = Missions::new(chains(["a_1_x", "a_2_y", "b_1_z"].into_iter()));
        for (script, at) in [("a_1_x", vec!["pond"]), ("a_2_y", vec!["beach", "pond"]), ("b_1_z", vec!["beach"])] {
            missions.rings_at.insert(script.into(), at.into_iter().map(String::from).collect());
        }
        let rings = |m: &Missions, x: f32| m.calls(&phones, Vec3::new(x, 1.0, 0.0)).iter().map(|c| (c.chain, c.phone)).collect::<Vec<_>>();
        assert_eq!(rings(&missions, 0.0), [(0, 1), (1, 3)], "both at once, only at their own phones");
        assert_eq!(missions.calls(&phones, Vec3::ZERO)[1].at, phones.at[3]);
        missions.run = Some(Run::new("a_1_x", Some(0)));
        assert_eq!(rings(&missions, 0.0), [], "one mission at a time");
        missions.run = None;
        missions.done[0] = 1;
        assert_eq!(rings(&missions, 0.0), [(0, 1), (0, 3)], "at both phones it names; b's is taken, so b waits");
        missions.done[0] = 2;
        assert_eq!(rings(&missions, 0.0), [(1, 3)], "a is done");
        // b waits for another chain's mission (`rings_after`); for one nobody knows it waits forever
        missions.rings_after.insert("b_1_z".into(), vec!["a_2_y".into()]);
        assert_eq!(rings(&missions, 0.0), [(1, 3)]);
        missions.done[0] = 1;
        assert_eq!(rings(&missions, 0.0), [(0, 1), (0, 3)], "a's second isn't passed yet");
        missions.done[0] = 2;
        missions.rings_after.insert("b_1_z".into(), vec!["moon".into()]);
        assert_eq!(rings(&missions, 0.0), []);
        missions.rings_after.clear();
        // naming none, or none that exists: the free phone nearest the player
        missions.done[0] = 0;
        missions.rings_at.insert("a_1_x".into(), vec!["moon".into()]);
        assert_eq!(rings(&missions, 9.0), [(1, 3), (0, 1)]);
        assert_eq!(rings(&missions, 30.0), [(1, 3), (0, 2)], "the nearest one is b's");
        missions.done = vec![2, 1];
        assert_eq!(rings(&missions, 0.0), [], "all done");
    }

    fn enter_one_car_and_hand_over() {
        let car = entity();
        // `wait_enter` makes it the mission's car at once: in it = done, wrecked first = failed
        let mut run = Run { car: Some((car, 0)), ..default() };
        assert_eq!(play(&Wait::Enter, &mut run, &Seen::default(), 10), Progress::Going);
        assert_eq!(play(&Wait::Enter, &mut run, &Seen { in_car: true, ..default() }, 1), Progress::Done(Reply::Nothing));
        assert_eq!(play(&Wait::Enter, &mut run, &Seen { car_lost: true, ..default() }, 1), Progress::Failed("The car was destroyed".into()));
        let give = Wait::HandOver { people: vec![entity(), entity()], radius: 1.0 };
        let mut run = Run::default();
        assert_eq!(play(&give, &mut run, &Seen::default(), 10), Progress::Going);
        assert_eq!(play(&give, &mut run, &Seen { picked: Some(0), ..default() }, 1), Progress::Done(Reply::Aboard(Some(0))));
        assert_eq!(run.passengers, 0, "handed over, not aboard");
        assert_eq!(play(&give, &mut run, &Seen { person_lost: true, ..default() }, 1), Progress::Done(Reply::Aboard(None)));
    }

    /// The callers' colours come from the game's palette, and can be
    /// told apart: from each other and from the green arrow of side jobs.
    fn callers_have_colours_of_their_own() {
        let palette = std::fs::read_to_string("tools/textures/_palette.py").unwrap();
        let new_york = Level { missions: format!("{MISSIONS_DIR}/newyork"), phones: "newyork_missions.json".into(), ..default() };
        for level in [Level::default(), new_york] {
            colours_differ(&Callers::load(&level), &level, &palette);
        }
        let callers = Callers::load(&Level::default());
        assert_eq!(callers.get("lola").0, "Lola");
        assert_eq!(callers.get("Candy").0, "Candy");
    }

    fn colours_differ(callers: &Callers, level: &Level, palette: &str) {
        for chain in chains(Scripts::load(&level.missions).unwrap().names()) {
            assert!(callers.0.keys().any(|n| n.eq_ignore_ascii_case(&chain.name)), "no colour for {} in assets/defs/{}", chain.name, level.phones);
        }
        let mut seen = vec![("side jobs", crate::guidance::TARGET_COLOR.to_srgba().to_u8_array_no_alpha())];
        for (name, c) in &callers.0 {
            assert!(palette.contains(&format!("({}, {}, {})", c[0], c[1], c[2])), "{name}: {c:?} isn't in the palette");
            for (other, o) in &seen {
                let apart = Vec3::from(c.map(f32::from)).distance(Vec3::from(o.map(f32::from)));
                assert!(apart > 120.0, "{name} and {other} look alike ({apart:.0} apart)");
            }
            seen.push((name, *c));
        }
    }

    /// The rules above, in one test: each test costs start-up instructions (tools/test-times.sh).
    #[test]
    fn mission_rules() {
        chains_come_from_script_names();
        what_a_car_is_worth();
        steal_and_deliver_hand_back_the_car();
        losing_the_car_fails();
        dying_or_getting_busted_fails();
        kill_a_cop_then_lose_the_police();
        time_runs_out();
        stops_and_pick_ups();
        crashes_cost_time();
        every_chain_rings_at_its_own_phone();
        enter_one_car_and_hand_over();
        callers_have_colours_of_their_own();
    }
}

/// Headless: the missions, dialog and core plugins in a `MinimalPlugins` app on a tiny map built
/// here, one frame = 1/60 s, playing the mission scripts through like the game would.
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
        /// Play mode with `done` missions of Jake's chain done, the player away from the phone;
        /// `extra`: more scripts, (name, source).
        fn new(done: usize, extra: &[(&str, &str)]) -> Game {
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
            if !extra.is_empty() {
                let mut sources = Scripts::load(MISSIONS_DIR).unwrap().sources;
                sources.extend(extra.iter().map(|(n, s)| (n.to_string(), s.to_string())));
                app.insert_resource(Scripts::new(sources));
            }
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

        /// The script on and what it waits for; `None`: no mission on.
        fn on(&self) -> Option<(&str, Option<&Wait>)> {
            self.missions().run.as_ref().map(|r| (r.script.as_str(), r.wait.as_ref()))
        }

        fn objective(&self) -> &str {
            &self.guidance().objective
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
        let mut game = Game::new(0, &[]);
        assert_eq!(game.missions().chains[0], Chain { name: "jake".into(), missions: vec!["jake_1_intro".into(), "jake_2_cars".into(), "jake_3_cop".into(), "jake_4_ferry".into()] });
        assert_eq!(game.missions().chains[1].name, "lola");
        // the one phone on this map is everyone's; a phone rings for one mission at a time
        assert_eq!(game.guidance().calls, [Call { chain: 0, phone: 0, at: Vec3::new(5.5, 1.0, 5.5) }]);
        let shown = |g: &mut Game| g.world().query::<(&Ring, &Visibility)>().iter(g.app.world()).filter(|r| *r.1 != Visibility::Hidden).count();
        assert_eq!(shown(&mut game), 1, "the ring around it");
        let jake = game.app.world().resource::<Callers>().get("jake").1;
        let ring = *game.world().query_filtered::<&BorderColor, With<Ring>>().single(game.app.world()).unwrap();
        assert_eq!(ring, BorderColor::all(jake), "in Jake's colour");
        let (who, said) = game.answer(KeyCode::KeyE);
        let name = *game.world().query_filtered::<&TextColor, With<crate::dialog::DialogSpeaker>>().single(game.app.world()).unwrap();
        assert_eq!(name.0, jake, "and so is Jake's name (the last line is Jake's)");
        assert_eq!(who, "Jake");
        assert!(said.contains("Sam"), "{said}");
        // the E that closed it is gone before the game sees it
        let keys = game.app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.pressed(KeyCode::KeyE) && !keys.just_pressed(KeyCode::KeyE));
        assert_eq!(game.banner(), Some((true, "Jake calls".into())));
        assert_eq!((game.missions().done[0], game.on()), (1, None));
        // the phone rings for the next one, but not while you're still standing at it
        assert_eq!(game.missions().waiting(), [(0, 1)], "nobody else rings before Jake's first three");
        // a save from before that rule, halfway Lola's story: it goes on
        game.world().resource_mut::<Missions>().done[1] = 1;
        assert_eq!(game.missions().waiting(), [(0, 1), (1, 1)]);
        game.world().resource_mut::<Missions>().done[1] = 0;
        game.frames(30);
        assert_eq!(game.on(), None);
        game.walk_to(AWAY);
        game.frames(2);
        game.walk_to(PHONE);
        game.frames(2);
        assert_eq!(game.on(), Some(("jake_2_cars", Some(&Wait::Dialog))), "back at the phone: Jake again");
        assert!(game.guidance().calls.is_empty() && shown(&mut game) == 0, "nobody rings during a mission");
    }

    #[test]
    fn steal_a_car_and_deliver_it() {
        let mut game = Game::new(1, &[]);
        let red = game.car("car_red", 3.5, 2.5);
        let sports = game.car("car_sport", 7.5, 2.5);
        game.answer(KeyCode::Enter);
        assert!(matches!(game.on(), Some((_, Some(Wait::Steal { .. })))));
        assert_eq!(game.objective(), "Steal an expensive car");
        assert!(game.guidance().target.is_some_and(|t| t.distance(Vec3::new(7.5, 1.0, 2.5)) < 0.01), "the arrow at the sports car: {:?}", game.guidance().target);
        game.drive(Some(red));
        game.frames(10);
        assert!(matches!(game.on(), Some((_, Some(Wait::Steal { .. })))), "an ordinary car doesn't count");
        game.drive(Some(sports));
        assert!(matches!(game.on(), Some((_, Some(Wait::Deliver { .. })))));
        assert_eq!(game.objective(), "Deliver the car to the garage: every crash costs you 10%");
        let garage = game.guidance().target.expect("an arrow to the garage");
        assert!(garage.x > 9.0 && garage.z > 9.0, "{garage}");
        // driven onto the garage, it's delivered
        let before = game.money();
        game.world().get_mut::<Car>(sports).unwrap().pos = garage;
        game.frames(2);
        assert_eq!(game.on(), None);
        assert_eq!(game.missions().done[0], 2);
        assert_eq!(game.money() - before, 2000);
        // the garage takes the car; the player stands where it was
        assert!(game.world().get_entity(sports).is_err(), "the delivered car is gone");
        assert_eq!(game.world().resource::<Driving>().0, None);
        let player = game.player;
        assert!(game.world().get::<Player>(player).unwrap().pos.distance(garage) < 0.01);
        assert_eq!(game.banner(), Some((true, "$ 2,000".into())));
    }

    #[test]
    fn an_upgraded_car_counts_too() {
        let mut game = Game::new(1, &[]);
        let red = game.car("car_red", 3.5, 2.5);
        game.world().entity_mut(red).insert(CarUpgrades { engine: 2, grip: 1, ..default() });
        game.answer(KeyCode::Enter);
        game.drive(Some(red));
        assert_eq!(game.missions().run.as_ref().and_then(|r| r.car), Some((red, 1300 + 3 * 40)));
    }

    #[test]
    fn kill_a_cop_and_lose_the_police() {
        let mut game = Game::new(2, &[]);
        game.answer(KeyCode::Enter);
        assert_eq!(game.objective(), "Kill a cop");
        let ped = game.world().spawn((Pedestrian { pos: Vec3::new(2.5, 1.0, 8.5), heading: 0.0, turn_in: 1.0, look: 0 }, crate::common::Health::new(10.0))).id();
        let car = game.world().spawn_empty().id();
        let cop_at = Vec3::new(8.5, 1.0, 3.5);
        let cop = game.world().spawn((Pedestrian { pos: cop_at, heading: 0.0, turn_in: 1.0, look: 0 }, crate::police::test_officer(car))).id();
        game.frames(1);
        assert!(game.guidance().target.is_some_and(|t| t.distance(cop_at) < 0.01), "the arrow at the officer");
        let player = game.player;
        game.world().write_message(Died { entity: ped, source: Some(player), at: Vec3::ZERO });
        game.frames(2);
        assert_eq!(game.objective(), "Kill a cop", "a pedestrian isn't a cop");
        game.world().write_message(Died { entity: cop, source: Some(car), at: Vec3::ZERO });
        game.frames(2);
        assert_eq!(game.objective(), "Kill a cop", "someone else killed the cop");
        let cop = game.world().spawn((Pedestrian { pos: cop_at, heading: 0.0, turn_in: 1.0, look: 0 }, crate::police::test_officer(car))).id();
        game.world().write_message(Died { entity: cop, source: Some(player), at: Vec3::ZERO });
        game.world().resource_mut::<Wanted>().level = 2;
        game.frames(2);
        assert_eq!(game.objective(), "Lose the police");
        assert_eq!(game.world().resource::<Wanted>().level, 3, "they look after their own");
        game.frames(60);
        assert_eq!(game.on(), Some(("jake_3_cop", Some(&Wait::Wanted(0)))), "still wanted");
        let before = game.money();
        game.world().resource_mut::<Wanted>().level = 0;
        game.frames(2);
        assert_eq!(game.on(), None);
        assert_eq!((game.missions().done[0], game.money() - before), (3, 4000));
        assert!(game.missions().unlocked.contains("gunshop:shotgun"));
        assert_eq!(game.missions().waiting(), [(0, 3), (1, 0), (2, 0), (3, 0), (4, 0)], "Jake's next one waits, and the others'");
    }

    #[test]
    fn failing_rings_again_for_the_same_mission() {
        let mut game = Game::new(1, &[]);
        let sports = game.car("car_sport", 7.5, 2.5);
        game.answer(KeyCode::Enter);
        game.drive(Some(sports));
        assert!(matches!(game.on(), Some((_, Some(Wait::Deliver { .. })))));
        // the stolen car burns out
        game.drive(None);
        game.world().entity_mut(sports).insert(Wreck);
        game.frames(2);
        assert_eq!(game.on(), None);
        assert_eq!(game.banner(), Some((false, "The car was destroyed".into())));
        assert_eq!((game.missions().done[0], game.missions().waiting()[0]), (1, (0, 1)));
        // again; WASTED
        game.walk_to(AWAY);
        game.frames(2);
        game.answer(KeyCode::Enter);
        assert!(game.on().is_some());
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

    /// Plays side job `script` until it ends (at most `frames`); the banner.
    fn side(game: &mut Game, script: &str, frames: u32) -> Option<(bool, String)> {
        game.world().resource_mut::<Missions>().start_side(script, None);
        for _ in 0..frames {
            game.frames(1);
            if game.on().is_none() {
                break;
            }
        }
        game.banner()
    }

    /// One game for every side-job script (each test costs start-up instructions).
    #[test]
    fn side_jobs_timers_errors_and_spawns() {
        let in_time = "timer(2)\nwait_seconds(0.5)\nlocal left = time_left()\ntimer(nil)\n\
                       assert(left < 1.6 and left > 1.4, left)\nassert(player_name() == 'Sam')\n\
                       assert(nearest_phone() == vec(5.5, 1, 5.5))\nassert(nearest_garage().x > 9)\n\
                       wait_until(function() return player_pos().x > 3 end)\nreward(7)";
        let errors = [("syntax", "objective('a'\n"), ("runtime", "wait_frame()\nlocal x = nil + 1"), ("argument", "wait_kill('dog')"), ("io", "io.write('x')"), ("os", "os.exit(1)")];
        let mut scripts = vec![
            ("late", "timer(0.5)\nobjective('Hurry')\nwait_seconds(10)"),
            ("in_time", in_time),
            ("hung_up", "fail('Jake hung up')"),
            ("car", "local c = spawn_car('car_red', vec(6.5, 1, 6.5))\ntarget(c)\nwait_frame()\nwait_frame()"),
        ];
        scripts.extend(errors);
        let mut game = Game::new(3, &scripts);

        assert_eq!(side(&mut game, "late", 60), Some((false, "Out of time".into())));
        assert_eq!(game.missions().done[0], 3, "a side job is no story mission");
        // in time: waits, timers and the game functions that answer at once
        let banner = side(&mut game, "in_time", 40);
        assert_eq!(game.on().map(|o| o.0), Some("in_time"), "{banner:?}");
        game.walk_to(Vec3::new(4.0, 1.0, 1.5));
        game.frames(3);
        assert_eq!(game.banner(), Some((true, "$ 7".into())));
        assert_eq!(game.on(), None);
        // fail() is the script's own: its reason on the banner
        assert_eq!(side(&mut game, "hung_up", 5), Some((false, "Jake hung up".into())));
        // a broken script fails the mission, not the game
        for (name, _) in errors {
            assert_eq!(side(&mut game, name, 5), Some((false, "Script error".into())), "{name}");
            assert_eq!(game.on(), None);
        }
        // spawned cars: the arrow follows them
        game.world().resource_mut::<Missions>().start_side("car", None);
        game.frames(2);
        let cars: Vec<Vec3> = game.world().query::<&Car>().iter(game.app.world()).map(|c| c.pos).collect();
        assert_eq!(cars.len(), 1);
        assert_eq!(game.world().query::<&crate::alarms::Stolen>().iter(game.app.world()).count(), 1, "it has no alarm");
        assert!(cars[0].distance(Vec3::new(6.5, 1.0, 6.5)) < 0.01 && game.guidance().target == Some(cars[0]), "{cars:?} {:?}", game.guidance().target);
    }
}
