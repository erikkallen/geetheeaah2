//! Street races and rampages: jobs you find on the street. Each has its spot, a glowing sign on
//! the ground, also on the map screen; stop there and press `START_KEY` to do it (a race in a car,
//! a rampage on foot), `GIVE_UP_KEY` to give up. Not during a mission or another job, nor while the
//! police want you. Both are side jobs: assets/missions/race.luau and rampage.luau, which get the
//! spot's numbers from assets/defs/street_jobs.json (`street_job()`). What races need besides: races.rs.
//! Neither is there before the mission that shows you what it is (`UNLOCKS`): zeke_1_race.luau and
//! zeke_2_rampage.luau, which play the same two scripts with an entry of their own (`story_jobs`).
//! A rampage's gun is lent (`lend_gun`): your own are back once it's over, however it ended.

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Player, Wanted, Weapon, focus};
use crate::hints::{HintSettings, Hints, key_name};
use crate::hud::money_text;
use crate::levels::Level;
use crate::missions::{Guidance, Missions};
use crate::schedule::Stage;
use crate::sprite;
use crate::taxis::Duty;
use crate::weapons::WeaponBar;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const START_KEY: KeyCode = KeyCode::Enter;
pub const GIVE_UP_KEY: KeyCode = KeyCode::Backspace;

const RACE: &str = "race";
const RAMPAGE: &str = "rampage";
/// In `Missions::unlocked` once there are races, and rampages, in both cities.
pub const UNLOCKS: [&str; 2] = ["street:race", "street:rampage"];
/// This close to a spot (cells) you can start: in a car, on foot.
const REACH: [f32; 2] = [1.2, 0.6];
/// How wide its sign is (cells).
const SIGN: [f32; 2] = [0.8, 0.6];

/// Against AI cars past the places of `course`, the last one the finish.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Race {
    pub name: String,
    /// The middle of the road (x, z) at the front of the grid, and the way it faces (degrees, 0 is north).
    pub at: [f32; 2],
    pub heading: f32,
    pub rivals: Vec<RivalDef>,
    /// For the first, the second...
    pub prizes: Vec<u32>,
    pub course: Vec<[f32; 2]>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RivalDef {
    pub sprite: String,
    /// Its speed on a straight road (cells/s), when it's level with you.
    pub pace: f32,
}

/// So many kills or wrecks with one weapon in time.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Rampage {
    /// What to do, for the sign and the objective.
    pub goal: String,
    pub at: [f32; 2],
    pub gun: String,
    pub ammo: u32,
    /// As for `wait_kill`: "anyone", "car"...
    pub target: String,
    pub count: u32,
    pub seconds: f32,
    pub prize: u32,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Spots {
    pub races: Vec<Race>,
    pub rampages: Vec<Rampage>,
}

/// The spots per level.
#[derive(Resource)]
pub struct StreetJobs {
    pub levels: BTreeMap<String, Spots>,
    /// The job on (or last on): its entry in the file, for the script.
    pub on: serde_json::Value,
}

/// A spot to start at.
#[derive(Clone, Copy)]
enum Job<'a> {
    Race(&'a Race),
    Rampage(&'a Rampage),
}

impl StreetJobs {
    pub fn load() -> Result<StreetJobs, String> {
        let levels = crate::defs::settings(crate::defs::DEFS_DIR, "street_jobs.json", "street_jobs")?;
        Ok(StreetJobs { levels, on: default() })
    }

    /// Every spot of a level, and where it is.
    fn spots(&self, level: &str) -> impl Iterator<Item = (Job<'_>, Vec3)> {
        let at = |[x, z]: [f32; 2]| Vec3::new(x, 1.0, z);
        self.levels.get(level).into_iter().flat_map(move |s| {
            let races = s.races.iter().map(move |r| (Job::Race(r), at(r.at)));
            races.chain(s.rampages.iter().map(move |r| (Job::Rampage(r), at(r.at))))
        })
    }

    /// The signs of a level that are there with these unlocks: texture, name and place.
    pub fn signs(&self, level: &str, unlocked: &BTreeSet<String>) -> Vec<(&'static str, &'static str, Vec3)> {
        self.spots(level).filter(|s| unlocked.contains(s.0.unlock())).map(|(job, at)| (job.sprite(), job.name(), at)).collect()
    }
}

impl Job<'_> {
    fn name(self) -> &'static str {
        if let Job::Race(_) = self { "Street race" } else { "Rampage" }
    }

    fn sprite(self) -> &'static str {
        if let Job::Race(_) = self { "race_start" } else { "rampage_start" }
    }

    fn unlock(self) -> &'static str {
        UNLOCKS[matches!(self, Job::Rampage(_)) as usize]
    }

    /// Why it can't start now.
    fn in_the_way(self, wanted: bool, busy: bool, driving: bool) -> Option<&'static str> {
        match self {
            _ if wanted => Some("not while the police want you"),
            _ if busy => Some("not during another job"),
            Job::Race(_) if !driving => Some("come back in a car"),
            Job::Rampage(_) if driving => Some("on foot only"),
            _ => None,
        }
    }
}

pub struct StreetJobsPlugin;

impl Plugin for StreetJobsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(StreetJobs::load().unwrap_or_else(|e| panic!("{e}")))
            .add_systems(OnEnter(AppState::Play), spawn_signs)
            // after the missions (Effects), which end there and clear the objective line
            .add_systems(Update, (visit, give_back, pulse).in_set(Stage::Presentation));
    }
}

/// One on the ground, and what must be unlocked for it to show.
#[derive(Component)]
pub struct Sign(&'static str);

fn spawn_signs(mut commands: Commands, jobs: Res<StreetJobs>, level: Res<Level>, assets: Res<AssetServer>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (job, at) in jobs.spots(&level.name) {
        let size = SIGN[matches!(job, Job::Rampage(_)) as usize];
        // it glows: as bright at night
        let material = StandardMaterial { unlit: true, ..sprite::material(assets.load(format!("textures/{}.png", job.sprite()))) };
        commands.spawn((InPlay, Sign(job.unlock()), Visibility::Hidden, Mesh3d(meshes.add(sprite::quad(size, size, 0.0, 1.0))), MeshMaterial3d(materials.add(material)), sprite::transform(at, 0.0, 0.015)));
    }
}

fn pulse(time: Res<Time>, missions: Res<Missions>, mut signs: Query<(&Sign, &mut Transform, &mut Visibility)>) {
    let scale = Vec3::splat(1.0 + 0.1 * (time.elapsed_secs() * 4.0).sin());
    for (sign, mut t, mut vis) in &mut signs {
        t.scale = scale;
        vis.set_if_neq(if missions.unlocked.contains(sign.0) { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// At a spot: what it is on the objective line, and the key that starts it. During such a job: the
/// key to give up.
#[allow(clippy::too_many_arguments)]
fn visit(
    time: Res<Time<Virtual>>,
    keys: Res<ButtonInput<KeyCode>>,
    level: Res<Level>,
    (mut jobs, mut missions, mut guidance): (ResMut<StreetJobs>, ResMut<Missions>, ResMut<Guidance>),
    (wanted, duty): (Res<Wanted>, Option<Res<Duty>>),
    (driving, player, cars): (Res<Driving>, Single<&Player>, Query<&Car>),
    (settings, mut hints): (Res<HintSettings>, ResMut<Hints>),
) {
    if time.is_paused() {
        return;
    }
    if missions.run.is_some() {
        if keys.just_pressed(GIVE_UP_KEY)
            && matches!(missions.side_job(), Some(RACE | RAMPAGE))
            && let Some(run) = &mut missions.run
        {
            run.stop = true;
        }
        return;
    }
    let me = focus(&player, &driving, &cars);
    let reach = REACH[driving.0.is_none() as usize];
    let near = |at: Vec3| at.xz().distance(me.xz()) < reach && (at.y - me.y).abs() < 0.6;
    let Some((job, _)) = jobs.spots(&level.name).find(|s| near(s.1) && missions.unlocked.contains(s.0.unlock())) else { return };
    let script = if let Job::Race(_) = job { RACE } else { RAMPAGE };
    if settings.enabled {
        hints.first(script);
    }
    if let Some(why) = job.in_the_way(wanted.level > 0, duty.is_some_and(|d| d.on), driving.0.is_some()) {
        guidance.objective = format!("{}: {why}", job.name());
        return;
    }
    let (what, on) = match job {
        Job::Race(r) => (format!("{}, {} for the winner", r.name, money_text(r.prizes[0])), serde_json::to_value(r)),
        Job::Rampage(r) => (format!("{} in {} s, {}", r.goal, r.seconds, money_text(r.prize)), serde_json::to_value(r)),
    };
    guidance.objective = format!("{}: {what}   [{}] start", job.name(), key_name(START_KEY));
    if keys.just_pressed(START_KEY) {
        jobs.on = on.expect("plain data");
        jobs.on["give_up"] = key_name(GIVE_UP_KEY).into();
        missions.start_side(script, driving.0);
    }
}

/// The player's own guns, put aside while a job lends one of this kind.
#[derive(Component)]
struct Own(WeaponBar, String);

/// Puts the player's guns aside and gives them just this one.
pub fn lend_gun(mut player: EntityWorldMut, kind: &str, ammo: u32) {
    let own = player.take::<WeaponBar>().unwrap_or_default();
    let mut lent = WeaponBar::default();
    lent.add(kind, ammo);
    // what's in hand follows from the bar (weapons.rs)
    player.remove::<Weapon>().insert(lent);
    if !player.contains::<Own>() {
        player.insert(Own(own, kind.into()));
    }
}

/// The job over, also WASTED or BUSTED: the player's own guns back, as they were, and what they
/// found or bought meanwhile.
fn give_back(mut commands: Commands, missions: Res<Missions>, own: Query<(Entity, &Own, Option<&WeaponBar>)>) {
    if missions.run.is_some() {
        return;
    }
    for (e, Own(own, lent), now) in &own {
        let mut bar = WeaponBar::default();
        for g in own.guns.iter().chain(now.iter().flat_map(|b| &b.guns).filter(|g| g.kind != *lent)) {
            bar.add(&g.kind, g.ammo);
        }
        bar.selected = own.selected;
        commands.entity(e).remove::<(Weapon, Own)>().insert(bar);
    }
}
