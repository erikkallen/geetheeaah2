//! What a street race needs besides its script (assets/missions/race.luau, started by
//! street_jobs.rs): lining up on a cleared grid (`line_up`), the countdown that holds your car
//! (`Run::hold`), and a way on for a rival that is stuck. The rivals are traffic.rs drivers with a
//! `course` and a `pace`; missions.rs `drive_to` puts them at the wheel.

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Player, forward, right};
use crate::editor::MapRes;
use crate::missions::Missions;
use crate::police::Police;
use crate::schedule::Stage;
use crate::style::Look;
use crate::traffic::{CarAi, LANE, TrafficDefs};
use bevy::prelude::*;

/// A rival that got no further for this long (seconds) is put down past what's in its way: where
/// you don't see it, and at last also where you do.
const STUCK: [f32; 2] = [5.0, 15.0];
/// The grid: this far in front of and behind the first car, and to both sides of the middle of the
/// road, which leaves the cars parked beside it (cells).
const GRID: [f32; 3] = [1.0, 3.0, 0.45];

pub struct RacesPlugin;

impl Plugin for RacesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn_count)
            .add_systems(Update, unstick.in_set(Stage::Ai))
            .add_systems(Update, hold.in_set(Stage::Combat));
    }
}

/// Someone you race against. Always simulated (sim_area.rs).
#[derive(Component, Default)]
pub struct Rival {
    /// The fewest cells it had to go so far, and seconds since.
    left: Option<u32>,
    still: f32,
}

/// Puts `car` on the grid at `pos`, in the left lane, standing still, and takes away what else is on it.
pub fn line_up(world: &mut World, car: Entity, pos: Vec3, heading: f32) {
    let on_grid = |c: &Car| {
        let to = c.pos - pos;
        let along = to.xz().dot(forward(heading));
        along < GRID[0] && along > -GRID[1] && (to.xz().dot(right(heading)) - LANE).abs() < GRID[2] && to.y.abs() < 1.0
    };
    // ponytail: a police car stays, police.rs counts on its own; the rivals push it aside
    let mut others = world.query_filtered::<(Entity, &Car), Without<Police>>();
    let away: Vec<Entity> = others.iter(world).filter(|(e, c)| *e != car && on_grid(c)).map(|c| c.0).collect();
    for e in away {
        world.despawn(e);
    }
    if let Some(mut c) = world.get_mut::<Car>(car) {
        (c.pos, c.heading, c.vel, c.steer) = (pos, heading, Vec2::ZERO, 0.0);
    }
}

/// The seconds left before the start, big in the middle of the screen.
#[derive(Component)]
struct Count;

fn spawn_count(mut commands: Commands, look: Look) {
    commands.spawn((
        InPlay,
        Node { position_type: PositionType::Absolute, top: percent(18.0), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(Count, Text::new(""), look.kit().title(130.0), Visibility::Hidden)],
    ));
}

/// Counts down, your car standing still until then.
fn hold(time: Res<Time>, missions: Option<ResMut<Missions>>, driving: Res<Driving>, mut cars: Query<&mut Car>, count: Single<(&mut Text, &mut Visibility), With<Count>>) {
    let (mut text, mut vis) = count.into_inner();
    let left = missions.as_ref().and_then(|m| m.run.as_ref()?.hold);
    vis.set_if_neq(if left.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let (Some(left), Some(mut missions)) = (left, missions) else { return };
    let line = left.ceil().to_string();
    if text.0 != line {
        text.0 = line;
    }
    if let Some(mut c) = driving.0.and_then(|e| cars.get_mut(e).ok()) {
        c.vel = Vec2::ZERO;
    }
    let left = left - time.delta_secs();
    if let Some(run) = &mut missions.run {
        run.hold = (left > 0.0).then_some(left);
    }
}

/// Traffic gets itself out of most jams; what's left is helped along.
fn unstick(time: Res<Time>, map: Res<MapRes>, defs: Res<TrafficDefs>, driving: Res<Driving>, player: Single<&Player>, mut cars: Query<(Entity, &mut Car, Option<(&mut Rival, &mut CarAi)>)>) {
    let all: Vec<(Entity, Vec2)> = cars.iter().filter(|c| c.2.is_some() || driving.0 == Some(c.0)).map(|c| (c.0, c.1.pos.xz())).collect();
    if all.iter().all(|a| driving.0 == Some(a.0)) {
        return; // no race on
    }
    let me = driving.0.and_then(|e| all.iter().find(|a| a.0 == e)).map_or(player.pos.xz(), |a| a.1);
    let mut taken: Vec<Vec2> = cars.iter().map(|c| c.1.pos.xz()).collect();
    for (_, mut c, rival) in &mut cars {
        let Some((mut r, mut ai)) = rival else { continue };
        r.still += time.delta_secs();
        let Some(left @ 1..) = ai.to_go(c.pos) else { continue };
        if r.left.is_none_or(|l| left < l) {
            (r.left, r.still) = (Some(left), 0.0);
        }
        let hidden = |p: Vec2| p.distance(me) > defs.unseen;
        let seen = r.still > STUCK[1];
        if r.still < STUCK[0] || !(seen || hidden(c.pos.xz())) {
            continue;
        }
        let free = |p: Vec2| (seen || hidden(p)) && taken.iter().all(|t| t.distance(p) > 1.0);
        let Some((pos, heading)) = ai.straight_ahead(&map.map).find(|(p, _)| free(p.xz())) else { continue };
        (c.pos, c.heading, c.vel, c.steer) = (pos, heading, Vec2::ZERO, 0.0);
        ai.restart(pos, heading);
        taken.push(pos.xz());
        r.still = 0.0;
    }
}
