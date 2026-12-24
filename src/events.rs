//! How features tell each other what happened, without calling into each other's code.
//!
//! A gun sends `Damage`; damage.rs applies it to `Health`; whoever owns the victim reacts to its
//! health reaching 0 and sends `Died`; the police listen for `Crime`. Add new kinds here (only
//! add, AGENTS.md) and register them in schedule.rs.
// ponytail: some fields are only read by features that are still to come (police, HUD, sound)
#![allow(dead_code)]

use bevy::prelude::*;

/// Take `amount` health off `target` (anything with `Health`). Applied in `Stage::Damage`.
#[derive(Message, Clone, Copy, Debug)]
pub struct Damage {
    pub target: Entity,
    pub amount: f32,
    /// Who or what did it (a car, a shooter), if anyone.
    pub source: Option<Entity>,
}

/// Someone's health reached 0 (`Stage::Deaths`).
#[derive(Message, Clone, Copy, Debug)]
pub struct Died {
    pub entity: Entity,
    pub source: Option<Entity>,
    /// Where they died (for the player: before the respawn moved them).
    pub at: Vec3,
}

/// A vehicle blew up here.
#[derive(Message, Clone, Copy, Debug)]
pub struct Exploded {
    pub at: Vec3,
    pub radius: f32,
}

/// A shot was fired from `from` along `heading` (radians, 0 = north, clockwise).
#[derive(Message, Clone, Copy, Debug)]
pub struct ShotFired {
    pub shooter: Entity,
    pub from: Vec3,
    pub heading: f32,
}

/// Something the police care about, done by `by` (usually the player).
#[derive(Message, Clone, Copy, Debug)]
pub struct Crime {
    pub by: Entity,
    pub kind: CrimeKind,
    pub at: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrimeKind {
    /// Took a car that wasn't theirs.
    CarTheft,
    /// Ran someone over.
    RunOver,
    /// Shot at someone.
    Shooting,
    /// Killed someone.
    Murder,
    /// Punched someone.
    Assault,
    /// Drove into a police car: a star, but never more than you had.
    Ramming,
    /// Set off the alarm of a parked car by breaking into it (alarms.rs).
    CarAlarm,
}

/// `target` (a pedestrian) was punched by `by` (melee.rs), on top of the `Damage`: they fall
/// down, and if it kills them they lie there beaten, not run over.
#[derive(Message, Clone, Copy, Debug)]
pub struct Punched {
    pub target: Entity,
    pub by: Entity,
}

/// The police caught `player`: they wake up at the hospital (shops.rs), on foot, not wanted and
/// without a weapon (police.rs). For the HUD to show "BUSTED".
#[derive(Message, Clone, Copy, Debug)]
pub struct Busted {
    pub player: Entity,
}

/// A car knocked over map object `object` (an index into `Map::objects`; a trash can, a
/// hydrant) while moving at `vel`. vehicles.rs has already set its `radius` to 0 (was `radius`)
/// so nothing bumps into it any more; damage.rs shows it and puts the radius back after play.
#[derive(Message, Clone, Copy, Debug)]
pub struct Knocked {
    pub object: usize,
    pub radius: f32,
    pub vel: Vec2,
}

/// `by` got into parked car `car` (player.rs E): alarms.rs marks it stolen and may set off
/// its alarm.
#[derive(Message, Clone, Copy, Debug)]
pub struct BrokeIn {
    pub by: Entity,
    pub car: Entity,
}
