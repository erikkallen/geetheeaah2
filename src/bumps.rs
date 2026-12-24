//! Cars bumping into people on foot, by how fast the car comes at them: nudged, they are pushed out
//! of its way; harder (`KNOCK_SPEED`), they fall: pedestrians lie down for a few seconds and lose
//! what a punch takes (pedestrians.rs `Punched`), the player lies there for `FALL_SECS` (`Fallen`).
//! From `KILL_SPEED` a pedestrian dies. Someone already lying down only minds a car that fast.
//! For the police, knocking someone over is like punching them; a nudge is nothing.

use crate::common::{
    Car, Dead, Driving, Fallen, Ferried, Health, PERSON_HEIGHT, PERSON_RADIUS, PERSON_STEP, Pedestrian, Player, Sinking, forward, person_outline, right,
    settle, slide,
};
use crate::editor::MapRes;
use crate::events::{Crime, CrimeKind, Damage, Punched};
use crate::map::Map;
use crate::pedestrians::{Down, Tumble};
use crate::player::Jacking;
use crate::schedule::Stage;
use crate::shapes::PERSON_LIFT;
use crate::sim_area::Frozen;
use crate::sprite;
use bevy::prelude::*;

pub struct BumpsPlugin;

impl Plugin for BumpsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (fall, bump_player, bump_people).chain().in_set(Stage::Combat));
    }
}

/// Slower than this (cells/s; walking is 0.61) a car only pushes.
const KNOCK_SPEED: f32 = 0.5;
/// This fast it kills a pedestrian.
const KILL_SPEED: f32 = 1.2;
/// A car standing (almost) still pushes nobody.
const MOVING: f32 = 0.02;
const FALL_SECS: f32 = 1.0;
/// Seconds of the car's speed someone knocked over flies, and how far beside its path they land.
const FLY_SECS: f32 = 0.4;
const CLEAR: f32 = 0.2;
/// How fast the player's slide over the ground dies out (1/s).
const SLIDE_DECAY: f32 = 5.0;

/// `c` against someone at `p`, if they touch: the ways out of its footprint, nearest first
/// (which way, how far): never out through its other end. None above or below it.
fn ways_out(c: &Car, p: Vec3) -> Option<[(Vec2, f32); 3]> {
    if !c.covers(p.xz(), PERSON_RADIUS) || p.y + PERSON_STEP > c.roof() || c.pos.y > p.y + PERSON_HEIGHT {
        return None;
    }
    let (f, r) = (forward(c.heading), right(c.heading));
    let rel = p.xz() - c.pos.xz();
    let (along, side) = (rel.dot(f), rel.dot(r));
    let edge = c.half + PERSON_RADIUS + 1e-3;
    let mut ways = [(f * along.signum(), edge.x - along.abs()), (r, edge.y - side), (-r, edge.y + side)];
    ways.sort_by(|a, b| a.1.total_cmp(&b.1));
    Some(ways)
}

/// How fast `c` comes at someone on the side `n` of it: along its side is no speed at all.
fn closing(c: &Car, n: Vec2) -> f32 {
    c.vel.dot(n)
}

/// Where someone at `p` gets pushed to: out of the car the nearest way that isn't blocked.
fn pushed(map: &Map, c: &Car, p: Vec3, ways: &[(Vec2, f32)], dt: f32) -> Option<Vec3> {
    ways.iter().find_map(|&(n, d)| {
        let (to, floor) = slide(map, &[], p, n * d, &person_outline())?;
        (!c.covers(to.xz(), PERSON_RADIUS)).then(|| to.with_y(settle(to.y, floor, dt)))
    })
}

/// How far someone at `p` flies when `c` knocks them over: on with it, and out of its path.
fn fling(c: &Car, p: Vec3) -> Vec2 {
    let r = right(c.heading);
    let side = (p.xz() - c.pos.xz()).dot(r);
    c.vel * FLY_SECS + r * side.signum() * (c.half.y + CLEAR - side.abs()).max(0.0)
}

#[allow(clippy::type_complexity)]
fn bump_player(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    player: Option<Single<(Entity, &mut Player, &mut Transform, Has<Fallen>), (Without<Sinking>, Without<Jacking>, Without<Ferried>)>>,
    cars: Query<(Entity, &Car), (Without<Sinking>, Without<Frozen>)>,
    mut punched: MessageWriter<Punched>,
) {
    let Some(player) = player.filter(|_| driving.0.is_none()) else { return };
    let (e, mut p, mut t, fallen) = player.into_inner();
    for (car, c) in cars.iter().filter(|(_, c)| c.vel.length() > MOVING) {
        let Some(ways) = ways_out(c, p.pos) else { continue };
        if !fallen && closing(c, ways[0].0) > KNOCK_SPEED {
            commands.entity(e).insert(Fallen { left: FALL_SECS, vel: fling(c, p.pos) * SLIDE_DECAY });
            // the thud; nobody else reads a punch on the player
            punched.write(Punched { target: e, by: car });
        }
        if let Some(to) = pushed(&map.map, c, p.pos, &ways, time.delta_secs()) {
            t.translation += to - p.pos;
            p.pos = to;
        }
    }
}

/// The player on the ground: slides on a bit, lies there, gets up (player.rs has them again).
fn fall(mut commands: Commands, time: Res<Time>, map: Res<MapRes>, player: Option<Single<(Entity, &mut Player, &mut Transform, &mut Fallen)>>) {
    let Some(player) = player else { return };
    let (e, mut p, mut t, mut f) = player.into_inner();
    let dt = time.delta_secs();
    if let Some((to, floor)) = slide(&map.map, &[], p.pos, f.vel * dt, &person_outline()) {
        p.pos = to.with_y(settle(to.y, floor, dt));
    }
    p.vy = 0.0;
    f.vel *= (-SLIDE_DECAY * dt).exp();
    f.left -= dt;
    *t = sprite::transform(p.pos, p.heading, PERSON_LIFT);
    if f.left <= 0.0 {
        commands.entity(e).remove::<Fallen>();
    } else {
        // on their back: over in the first tenth of a second, up again in the last
        let over = ((FALL_SECS - f.left).min(f.left) / 0.1).min(1.0);
        t.rotation *= Quat::from_rotation_x(over * std::f32::consts::FRAC_PI_2);
    }
}

#[allow(clippy::type_complexity)]
fn bump_people(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    player: Single<Entity, With<Player>>,
    cars: Query<(Entity, &Car), (Without<Sinking>, Without<Frozen>)>,
    mut people: Query<(Entity, &mut Pedestrian, &mut Transform, &Health, Has<Down>), (Without<Dead>, Without<Frozen>, Without<Tumble>)>,
    mut damage: MessageWriter<Damage>,
    mut punched: MessageWriter<Punched>,
    mut crimes: MessageWriter<Crime>,
) {
    let cars: Vec<(Entity, &Car)> = cars.iter().filter(|(_, c)| c.vel.length() > MOVING).collect();
    for (e, mut p, mut t, h, down) in &mut people {
        let Some((car, c, ways)) = cars.iter().find_map(|&(car, c)| Some((car, c, ways_out(c, p.pos)?))) else { continue };
        let speed = if down { c.vel.length() } else { closing(c, ways[0].0) };
        let mut crime = |kind| {
            if driving.0 == Some(car) {
                crimes.write(Crime { by: *player, kind, at: p.pos });
            }
        };
        if speed > KILL_SPEED {
            damage.write(Damage { target: e, amount: h.max, source: Some(car) });
            crime(CrimeKind::RunOver);
        } else if down {
            // it rolls on over them
        } else if speed > KNOCK_SPEED {
            damage.write(Damage { target: e, amount: crate::melee::PUNCH_DAMAGE, source: Some(car) });
            punched.write(Punched { target: e, by: car });
            crime(CrimeKind::Assault);
            let to = slide(&map.map, &[], p.pos, fling(c, p.pos), &person_outline()).map_or(p.pos, |(to, floor)| to.with_y(floor));
            commands.entity(e).insert(Tumble::new(p.pos, to));
        } else if let Some(to) = pushed(&map.map, c, p.pos, &ways, time.delta_secs()) {
            t.translation += to - p.pos;
            p.pos = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::car_at;

    #[test]
    fn who_a_car_touches_and_how_hard() {
        let mut c = car_at(0.0, 0.0, 0.0); // facing north, -z
        c.vel = Vec2::new(0.0, -2.0);
        let front = ways_out(&c, Vec3::new(0.05, 1.0, -c.half.x - 0.05)).unwrap();
        assert_eq!(front[0].0, Vec2::new(0.0, -1.0));
        assert_eq!(closing(&c, front[0].0), 2.0, "in front of it: its whole speed");
        let beside = ways_out(&c, Vec3::new(c.half.y + 0.05, 1.0, 0.0)).unwrap();
        assert_eq!((beside[0].0, closing(&c, beside[0].0)), (Vec2::X, 0.0), "it only brushes past");
        assert!(ways_out(&c, Vec3::new(0.0, c.roof(), 0.0)).is_none(), "on its roof");
        assert!(ways_out(&c, Vec3::new(0.0, c.pos.y - 1.0, 0.0)).is_none(), "under the bridge it is on");
        let to = fling(&c, Vec3::new(0.1, 1.0, -c.half.x));
        assert!(to.y < -0.5 && 0.1 + to.x > c.half.y + PERSON_RADIUS, "on ahead and out of its path: {to}");
    }
}
