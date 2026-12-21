//! AI drivers: follow the roads (and their traffic directions) in the right-hand lane, slow
//! for corners and junctions, brake for whatever is in the lane, and get unstuck.

use crate::common::{Car, Dead, Driving, Pedals, Pedestrian, Player, Rng, Sinking, forward, right};
use crate::editor::MapRes;
use crate::map::{Dir, Map};
use crate::schedule::Stage;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub struct TrafficPlugin;

impl Plugin for TrafficPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, traffic.in_set(Stage::Ai));
    }
}

/// Drive on the right: lane centre this far from the road's middle.
const LANE: f32 = 0.19;
const CRUISE_SPEED: f32 = 2.2;
/// Slow down to this for corners and junctions: slow enough to turn inside the road.
const CORNER_SPEED: f32 = 0.8;
/// Start slowing for a junction this far before reaching it.
const JUNCTION_AHEAD: f32 = 1.3;
/// A waypoint counts as reached this close.
const WAYPOINT_REACHED: f32 = 0.45;
/// Brake for anything this far ahead in the lane.
const LOOK_AHEAD: f32 = 1.0;
/// At a junction, keep going straight this often (when possible).
const STRAIGHT_ON: f32 = 0.6;
/// Waypoint further round than this (behind the car, e.g. after a bump): pick a new route.
const BEHIND: f32 = 1.9;
/// Throttle on but not moving (against a curb, a parked car) for this long: back up...
const STUCK_TIME: f32 = 1.2;
/// ...for this long, wheels turned the other way.
const BACK_UP_TIME: f32 = 0.8;

/// An AI driver: drives from road cell to road cell in the right-hand lane.
#[derive(Component)]
pub struct CarAi {
    /// The road cell it's heading for, and the direction it's travelling in.
    cell: IVec3,
    dir: Dir,
    /// Seconds pressing the throttle without getting anywhere.
    stuck: f32,
    /// Seconds of backing up left (getting unstuck).
    backing_up: f32,
}

fn heading_of(d: Dir) -> f32 {
    d as usize as f32 * FRAC_PI_2
}

/// Angle difference wrapped to -PI..PI.
fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

impl CarAi {
    /// For a car standing at `pos` (on top of a road block) facing `heading`.
    pub fn new(pos: Vec3, heading: f32) -> CarAi {
        let cell = IVec3::new(pos.x.floor() as i32, (pos.y - 0.5).floor() as i32, pos.z.floor() as i32);
        let dir = Dir::ALL[((heading / FRAC_PI_2).round() as i32).rem_euclid(4) as usize];
        CarAi { cell, dir, stuck: 0.0, backing_up: 0.0 }
    }

    /// Knocked off the route (the waypoint ended up behind): start again from where the car
    /// is and the way it points, if the road goes on that way. At a dead end the waypoint is
    /// behind on purpose (turning round), so the route stays.
    fn replan(&mut self, map: &Map, pos: Vec3, heading: f32) {
        let fresh = CarAi::new(pos, heading);
        if map.exits(fresh.cell).contains(&fresh.dir) {
            (self.cell, self.dir) = (fresh.cell + fresh.dir.step(), fresh.dir);
        }
    }

    /// The point to steer for: the target cell's centre, shifted into the right-hand lane.
    fn waypoint(&self) -> Vec2 {
        Vec2::new(self.cell.x as f32 + 0.5, self.cell.z as f32 + 0.5) + right(heading_of(self.dir)) * LANE
    }

    /// Reached the cell: pick the next one among the cell's traffic exits (its `flow`).
    /// Mostly straight on, otherwise a random turn, never back the way it came unless it's
    /// the only way.
    // ponytail: roads on one level only; ramps between road levels need neighbours at +-1
    fn advance(&mut self, map: &Map, rng: &mut Rng) {
        let back = self.dir.rotated(2);
        let exits = map.exits(self.cell);
        let options: Vec<Dir> = exits.iter().copied().filter(|&d| d != back).collect();
        let next = if options.contains(&self.dir) && rng.next() < STRAIGHT_ON {
            self.dir
        } else if !options.is_empty() {
            options[rng.pick(options.len())]
        } else if exits.contains(&back) {
            back
        } else {
            return; // nowhere to go: stay put
        };
        self.dir = next;
        self.cell += next.step();
    }
}

/// AI drivers press the pedals: steer for the next waypoint, slow for corners, brake for
/// whatever is in the lane ahead (cars, people, you).
// ponytail: checks every car against everything, fine for a few dozen
fn traffic(
    time: Res<Time>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    driving: Res<Driving>,
    player: Single<(Entity, &Player)>,
    pedestrians: Query<(Entity, &Pedestrian), Without<Dead>>,
    mut cars: Query<(Entity, &mut Car, Option<&mut CarAi>), Without<Sinking>>,
) {
    // what to brake for; cars carry their heading, so oncoming ones can be told apart
    let mut obstacles: Vec<(Entity, Vec2, Option<f32>)> = cars.iter().map(|(e, c, _)| (e, c.pos.xz(), Some(c.heading))).collect();
    obstacles.extend(pedestrians.iter().map(|(e, p)| (e, p.pos.xz(), None)));
    if driving.0.is_none() {
        obstacles.push((player.0, player.1.pos.xz(), None));
    }
    for (e, mut c, ai) in &mut cars {
        let Some(mut ai) = ai else { continue };
        let pos = c.pos.xz();
        if pos.distance(ai.waypoint()) < WAYPOINT_REACHED {
            ai.advance(&map.map, &mut rng);
        }
        let bearing = |ai: &CarAi| {
            let to = ai.waypoint() - pos;
            wrap(to.x.atan2(-to.y) - c.heading)
        };
        if bearing(&ai).abs() > BEHIND {
            ai.replan(&map.map, c.pos, c.heading);
        }
        let turn = bearing(&ai);
        let (fwd, side) = (forward(c.heading), right(c.heading));
        let speed = c.vel.dot(fwd);
        let in_lane = |at: Vec2| {
            let rel = at - pos;
            let (ahead, beside) = (rel.dot(fwd), rel.dot(side).abs());
            ahead > 0.05 && ahead < LOOK_AHEAD && beside < 0.3
        };
        // a car coming at us in our lane: don't wait for each other forever, both keep right
        let facing = |h: Option<f32>| h.is_some_and(|h| wrap(h - c.heading).abs() > 2.0);
        let oncoming = obstacles.iter().any(|&(o, at, h)| o != e && facing(h) && in_lane(at));
        let blocked = obstacles.iter().any(|&(o, at, h)| o != e && !facing(h) && in_lane(at));
        // slow down before turning, and before junctions (where it may turn), so the turn fits
        // inside the road instead of running wide onto the sidewalk
        let cornering = wrap(heading_of(ai.dir) - c.heading).abs() > 0.3;
        let exits = map.map.exits(ai.cell);
        let junction = (exits.len() >= 3 || !exits.contains(&ai.dir)) && pos.distance(ai.waypoint()) < JUNCTION_AHEAD;
        let cruise = CRUISE_SPEED.min(c.handling.max_speed);
        let slow = CORNER_SPEED.min(cruise);
        let target = if blocked { 0.0 } else if cornering || junction || oncoming { slow } else { cruise };
        let throttle = if target == 0.0 && speed < 0.05 { 0.0 } else { ((target - speed) * 1.5).clamp(-1.0, 1.0) };
        let keep_right = if oncoming { 0.6 } else { 0.0 };
        let steer = (turn * 2.5 + keep_right).clamp(-1.0, 1.0);
        // wedged against something that isn't traffic: back up with the wheels the other way
        let dt = time.delta_secs();
        ai.stuck = if throttle > 0.3 && speed.abs() < 0.1 { ai.stuck + dt } else { 0.0 };
        if ai.stuck > STUCK_TIME {
            (ai.stuck, ai.backing_up) = (0.0, BACK_UP_TIME);
        }
        c.input = if ai.backing_up > 0.0 {
            ai.backing_up -= dt;
            // full lock the other way: backing up swings the nose towards the route
            Pedals { throttle: -0.8, steer: if turn >= 0.0 { -1.0 } else { 1.0 } }
        } else {
            Pedals { throttle, steer }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Block, FULL, Surface, Tile};

    fn road_map(cells: &[(i32, i32)]) -> Map {
        let mut map = Map::default();
        for &(x, z) in cells {
            let b = Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 };
            map.blocks.insert([x, 0, z], b);
        }
        map
    }

    #[test]
    fn drivers_follow_the_road() {
        // a loop: around a 3x3 square, so every cell has exactly one way forward
        let ring = [(0, 0), (1, 0), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2), (0, 1)];
        let map = road_map(&ring);
        let mut rng = Rng(12345);
        let mut ai = CarAi::new(Vec3::new(0.5, 1.0, 2.5), 0.0); // at (0, 2), heading north
        assert_eq!((ai.cell, ai.dir), (IVec3::new(0, 0, 2), Dir::North));
        for _ in 0..40 {
            ai.advance(&map, &mut rng);
            assert!(map.is_road(ai.cell), "left the road at {}", ai.cell);
        }
    }

    #[test]
    fn drivers_never_turn_back_unless_dead_end() {
        // a T: from the stem heading north, it can go east or west, not back south
        let map = road_map(&[(1, 2), (1, 1), (0, 1), (2, 1)]);
        let mut rng = Rng(99);
        for _ in 0..20 {
            let mut ai = CarAi { cell: IVec3::new(1, 0, 1), dir: Dir::North, stuck: 0.0, backing_up: 0.0 };
            ai.advance(&map, &mut rng);
            assert!(matches!(ai.dir, Dir::East | Dir::West), "{:?}", ai.dir);
        }
        // dead end: turn around
        let mut ai = CarAi { cell: IVec3::new(0, 0, 1), dir: Dir::West, stuck: 0.0, backing_up: 0.0 };
        ai.advance(&map, &mut rng);
        assert_eq!((ai.cell, ai.dir), (IVec3::new(1, 0, 1), Dir::East));
    }

    #[test]
    fn drivers_respect_one_way_streets() {
        // a T again, but the junction only lets traffic out to the east
        let mut map = road_map(&[(1, 2), (1, 1), (0, 1), (2, 1)]);
        map.blocks.get_mut(&[1, 0, 1]).unwrap().flow = Dir::East.bit();
        let mut rng = Rng(7);
        for _ in 0..20 {
            let mut ai = CarAi { cell: IVec3::new(1, 0, 1), dir: Dir::North, stuck: 0.0, backing_up: 0.0 };
            ai.advance(&map, &mut rng);
            assert_eq!(ai.dir, Dir::East);
        }
    }

    #[test]
    fn knocked_off_route_picks_up_the_road_it_faces() {
        // a straight east-west road; the car aimed west, got spun round and now faces east
        let map = road_map(&[(0, 0), (1, 0), (2, 0), (3, 0)]);
        let mut ai = CarAi { cell: IVec3::new(0, 0, 0), dir: Dir::West, stuck: 0.0, backing_up: 0.0 };
        ai.replan(&map, Vec3::new(1.5, 1.0, 0.5), FRAC_PI_2);
        assert_eq!((ai.cell, ai.dir), (IVec3::new(2, 0, 0), Dir::East));
        // at the dead end facing off the road: keep the planned turn-around
        let mut ai = CarAi { cell: IVec3::new(2, 0, 0), dir: Dir::West, stuck: 0.0, backing_up: 0.0 };
        ai.replan(&map, Vec3::new(3.5, 1.0, 0.5), FRAC_PI_2);
        assert_eq!((ai.cell, ai.dir), (IVec3::new(2, 0, 0), Dir::West));
    }

    #[test]
    fn keeps_right() {
        let north = CarAi { cell: IVec3::new(0, 0, 0), dir: Dir::North, stuck: 0.0, backing_up: 0.0 };
        assert!(north.waypoint().x > 0.5, "heading north, the lane is east of the middle");
        let west = CarAi { cell: IVec3::new(0, 0, 0), dir: Dir::West, stuck: 0.0, backing_up: 0.0 };
        assert!(west.waypoint().y < 0.5, "heading west, the lane is north of the middle");
    }
}
