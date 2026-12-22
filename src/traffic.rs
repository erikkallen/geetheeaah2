//! AI drivers. Each one plans a short route of road cells (mostly straight on, random turns,
//! U-turns only at dead ends), turns it into a path along the right-hand lanes with arcs for
//! the turns, and follows that path with pure pursuit. It slows for the arcs before reaching
//! them, keeps its distance to whatever is ahead in the lane, waits at junctions until it may
//! claim them, and gets back onto a lane when it has been pushed off. Now and then a driver
//! pulls into a free parking bay beside its lane, stands there a while and pulls out again.

use crate::common::{Car, Dead, Driving, PERSON_RADIUS, Pedals, Pedestrian, Player, Rng, Sinking, floor_for, forward, right};
use crate::defs::Handling;
use crate::editor::MapRes;
use crate::grid::Grid;
use crate::map::{Dir, Map, Surface};
use crate::schedule::Stage;
use bevy::prelude::*;
use std::collections::{HashMap, VecDeque};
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
/// Turn arcs at junctions have this radius, unless the vehicle can't turn that tight. Up to
/// about 1.06 a right turn stays off the sidewalk corner (and its tree).
const TURN_RADIUS: f32 = 0.75;
/// A vehicle's tightest turn (standing still) times this is the smallest arc it is given.
const TURN_MARGIN: f32 = 1.25;
/// Share of full lock an arc may need at its speed; the rest is left for corrections.
const STEER_BUDGET: f32 = 0.9;
/// Sideways acceleration allowed in an arc.
const CORNER_GRIP: f32 = 2.0;
const MIN_CORNER_SPEED: f32 = 0.5;
/// Dead ends: arrive this slowly, start turning round this far before the cell's centre, at
/// this speed, back and forth, changing direction after this much of a turn (or at the road's
/// edge), until turned this far round.
const UTURN_SPEED: f32 = 0.6;
const KTURN_START: f32 = 0.25;
const KTURN_SPEED: f32 = 0.5;
const KTURN_PHASE: f32 = 1.4;
const KTURN_DONE: f32 = 2.7;
/// Not moving for this long during a turn round: go the other way.
const KTURN_STILL: f32 = 0.5;
/// Waiting for a car turning round in a dead end: stop this much further back, out of its way.
const DEAD_END_ROOM: f32 = 0.5;
/// Still not turned round after this long: give up (take whichever lane it faces).
const KTURN_GIVE_UP: f32 = 20.0;
/// Path points this far apart.
const SAMPLE: f32 = 0.1;
/// Route cells planned ahead (about 4 cells of path in front of the car).
const ROUTE_LEN: usize = 6;
/// Comfortable braking: for slowing before arcs, stop lines and the car in front.
const DECEL: f32 = 2.5;
/// Pure pursuit aims this far along the path, plus this many seconds of travel.
const LOOK_MIN: f32 = 0.35;
const LOOK_TIME: f32 = 0.3;
/// Further than this from the path: knocked off it, take the nearest lane again.
const OFF_PATH: f32 = 0.8;
/// Look this far along the path for traffic in the lane.
const FOLLOW_AHEAD: f32 = 3.0;
/// Something counts as in the lane when it is within half our width, its own size and this
/// of the path. The other lane is 0.38 away, so oncoming traffic doesn't count.
const LANE_CLEAR: f32 = 0.08;
/// Bumper to bumper, stopped behind something.
const MIN_GAP: f32 = 0.15;
/// Claim a junction when it is this far beyond the stopping distance.
const CLAIM_AHEAD: f32 = 0.6;
/// At a junction, keep going straight this often (when possible).
const STRAIGHT_ON: f32 = 0.6;
/// Throttle on but not moving (against a curb, a parked car) for this long: back up...
const STUCK_TIME: f32 = 1.2;
/// ...for this long, wheels turned the other way.
const BACK_UP_TIME: f32 = 0.8;
/// Stopped nose to nose with a car coming the other way for this long (plus up to a second
/// of chance, so they don't both give way at once): back up.
const STANDOFF_TIME: f32 = 2.5;
/// Waiting for a junction this long (whoever holds it is stuck there): go anyway.
const JUNCTION_PATIENCE: f32 = 8.0;
/// Stopped behind something that isn't traffic (a wreck, a parked car pushed into the road,
/// someone standing there) for this long: drive round it, this far to the left, for at most
/// this long. The path moves over within `DODGE_SPAN` of it, easing in and out over `DODGE_EASE`.
const DODGE_AFTER: f32 = 3.0;
const DODGE_BY: f32 = 0.38;
const DODGE_TIME: f32 = 8.0;
const DODGE_SPAN: f32 = 1.2;
const DODGE_EASE: f32 = 0.6;
/// Parking: a driver wants a bay this often (chance per second), unless this share of the
/// traffic is parking already; then takes the first free one beside its lane within this long.
const PARK_CHANCE: f32 = 1.0 / 120.0;
const PARK_SHARE: f32 = 0.2;
const PARK_LOOK: f32 = 30.0;
/// Seconds in the bay.
const PARK_STAY: (f32, f32) = (10.0, 40.0);
/// The bends between the lane and a bay, tried in turn until one is clear of lamp posts and
/// the like: how long, how far before the bay's centre it ends going in (so the car comes in
/// straight), and how fast (a tighter bend needs more of the steering lock).
#[derive(Clone, Copy, Debug)]
struct Bend {
    len: f32,
    straight: f32,
    speed: f32,
}
const BENDS: [Bend; 2] = [Bend { len: 1.15, straight: 0.2, speed: 0.3 }, Bend { len: 1.0, straight: 0.0, speed: 0.2 }];
/// Aim to stop this far past the bay's centre; it pulls up a little short of that.
const STOP_PAST: f32 = 0.1;
/// How hard the parking steering pulls back onto the path.
const STANLEY_GAIN: f32 = 2.5;
/// ...and looks this far ahead of the front axle (plus 0.3 s of travel) for the way to go.
const STANLEY_PREVIEW: f32 = 0.1;
/// The bend starts this far ahead at the nearest; at most this far it plans ahead.
const PARK_AHEAD: (f32, f32) = (1.0, 3.5);
/// A bay this far to the right of the lane's centre counts as beside it.
const BAY_BESIDE: (f32, f32) = (0.3, 0.8);
/// Room around a vehicle in a bay, along and across it.
const BAY_ROOM: Vec2 = Vec2::new(0.15, 0.05);
/// In the bay, more askew than this (radians): back up this slowly, at most this far, to
/// straighten up.
const STRAIGHT_ENOUGH: f32 = 0.015;
const STRAIGHTEN_SPEED: f32 = 0.15;
const STRAIGHTEN_ROOM: f32 = 0.25;
/// Pulling out: wait until no car is in the lane this far behind (or for this long at most).
const CLEAR_BEHIND: f32 = 3.0;
const MERGE_PATIENCE: f32 = 10.0;
/// Pulling in or out this long without getting there: give up, take the lane again.
const PARK_GIVE_UP: f32 = 12.0;

/// An AI driver: the route it plans and the junctions it holds.
#[derive(Component)]
pub struct CarAi {
    /// Direction it travels into the first route cell.
    came: Dir,
    /// The cells ahead, the first one the car is in, each with the direction it leaves it in.
    route: VecDeque<(IVec3, Dir)>,
    /// Junction (and crossing) cells it has claimed and not left yet.
    holds: Vec<IVec3>,
    /// Seconds pressing the throttle without getting anywhere.
    stuck: f32,
    /// Seconds of backing up left (getting unstuck).
    backing_up: f32,
    /// Seconds waiting at a junction, and nose to nose with an oncoming car.
    waiting: f32,
    standoff: f32,
    /// Turning round at a dead end.
    kturn: Option<KTurn>,
    /// Seconds stopped behind something that isn't traffic; what it's driving round, and
    /// for how many seconds more.
    blocked: f32,
    dodge: Option<(Entity, f32)>,
    /// Seconds left looking for a parking bay; and the bay it's pulling into, standing in or
    /// pulling out of.
    looking: f32,
    park: Option<Park>,
    /// Where it was last frame, and how fast it really moved since: a car pushing against
    /// another keeps its speed (`Car::vel`) without getting anywhere.
    was: Vec2,
    moving: f32,
}

/// Parking in a bay beside the lane. `lane` is a point on the lane's centre line, `dir` the
/// way the lane goes, the bay (index into `Map::parking`) to the right of it.
struct Park {
    bay: usize,
    lane: Vec2,
    dir: Vec2,
    /// The bends it takes into the bay and out of it.
    bend_in: Bend,
    bend_out: Bend,
    phase: Phase,
    /// Seconds in this phase.
    time: f32,
}

enum Phase {
    /// Still on the route; the bend into the bay starts at this point of the lane.
    Approach(Vec2),
    /// Along `path`, stopping `stop` along it, in the bay.
    In { path: Path, stop: f32 },
    /// Stopped in the bay a little askew: backing up from here with the wheels turned, to
    /// straighten up.
    Straighten(Vec2),
    /// Standing in the bay, this many seconds more.
    Parked(f32),
    /// Along `path` back to the lane, which it reaches `merged` along it.
    Out { path: Path, merged: f32 },
}

/// A turn in a few moves (three-point turn): the road is too narrow for a loop.
struct KTurn {
    /// Heading when it began, and when this move began.
    from: f32,
    move_from: f32,
    reverse: bool,
    /// Seconds into this move, and seconds not moving; seconds in all.
    time: f32,
    still: f32,
    total: f32,
}

fn heading_of(d: Dir) -> f32 {
    d as usize as f32 * FRAC_PI_2
}

/// Angle difference wrapped to -PI..PI.
fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// The road cell under a car standing at `pos`.
fn cell_of(pos: Vec3) -> IVec3 {
    IVec3::new(pos.x.floor() as i32, (pos.y - 0.5).floor() as i32, pos.z.floor() as i32)
}

fn centre(cell: IVec3) -> Vec2 {
    Vec2::new(cell.x as f32 + 0.5, cell.z as f32 + 0.5)
}

/// Same cell seen from above (path points carry no level).
fn in_cell(p: Vec2, cell: IVec3) -> bool {
    p.x.floor() as i32 == cell.x && p.y.floor() as i32 == cell.z
}

/// A road cell where cars turn and so may cross each other's way: where roads meet or bend,
/// and dead ends (turning round). One car at a time.
fn is_junction(map: &Map, cell: IVec3) -> bool {
    let roads: Vec<Dir> = Dir::ALL.into_iter().filter(|d| map.is_road(cell + d.step())).collect();
    map.is_road(cell) && (roads.len() != 2 || roads[0].rotated(2) != roads[1])
}

fn is_crossing(map: &Map, cell: IVec3) -> bool {
    map.blocks.get(&cell.to_array()).is_some_and(|b| b.surface == Surface::Crossing)
}

/// The arc radius a vehicle turns at junctions.
fn turn_radius(h: &Handling) -> f32 {
    TURN_RADIUS.max(h.wheelbase / h.max_steer.tan() * TURN_MARGIN)
}

/// How fast a vehicle can take an arc of `radius`: full lock shrinks with speed, so a tight
/// arc needs a slow car; and it shouldn't slide.
fn corner_speed(h: &Handling, radius: f32) -> f32 {
    let need = (h.wheelbase / radius).atan();
    let by_steer = (STEER_BUDGET * h.max_steer / need - 1.0) / h.steer_falloff;
    by_steer.min((CORNER_GRIP * radius).sqrt()).clamp(MIN_CORNER_SPEED, CRUISE_SPEED)
}

/// Which way to leave road `cell` when coming in going `came`: one of its traffic exits
/// (`map.exits`, its `flow`). Mostly straight on, otherwise a random turn, never back the way
/// it came unless it's the only way.
// ponytail: roads on one level only; ramps between road levels need neighbours at +-1
fn choose(map: &Map, cell: IVec3, came: Dir, rng: &mut Rng) -> Option<Dir> {
    let back = came.rotated(2);
    let exits = map.exits(cell);
    let options: Vec<Dir> = exits.iter().copied().filter(|&d| d != back).collect();
    if options.contains(&came) && rng.next() < STRAIGHT_ON {
        Some(came)
    } else if !options.is_empty() {
        Some(options[rng.pick(options.len())])
    } else {
        exits.contains(&back).then_some(back)
    }
}

/// Points along the lanes, every `SAMPLE`, each with the top speed there and the distance
/// along the path to it.
#[derive(Default, Debug)]
struct Path {
    pts: Vec<Vec2>,
    limit: Vec<f32>,
    s: Vec<f32>,
}

/// The closest point of a path to the car.
struct Near {
    /// Distance along the path.
    s: f32,
    /// Distance from the car.
    off: f32,
}

impl Path {
    fn push(&mut self, p: Vec2, limit: f32) {
        let s = self.pts.last().map_or(0.0, |&q| self.s[self.s.len() - 1] + q.distance(p));
        self.pts.push(p);
        self.limit.push(limit);
        self.s.push(s);
    }

    fn line_to(&mut self, to: Vec2, limit: f32) {
        let from = *self.pts.last().unwrap();
        let n = (from.distance(to) / SAMPLE).ceil() as usize;
        for i in 1..=n {
            self.push(from.lerp(to, i as f32 / n as f32), limit);
        }
    }

    /// From the last point round `centre` by `sweep` (positive = clockwise seen from above =
    /// turning right).
    fn arc(&mut self, centre: Vec2, sweep: f32, limit: f32) {
        let from = *self.pts.last().unwrap() - centre;
        let n = (from.length() * sweep.abs() / SAMPLE).ceil() as usize;
        for i in 1..=n {
            self.push(centre + from.rotate_angle(sweep * i as f32 / n as f32), limit);
        }
    }

    /// From the last point, going `dir`, over to `to` (going `dir` again) along two arcs of the
    /// same radius, bending one way and back.
    fn s_bend(&mut self, dir: Vec2, to: Vec2, limit: f32) {
        let from = *self.pts.last().unwrap();
        let side = dir.perp(); // perp() is to the right here
        let (along, lat) = ((to - from).dot(dir), (to - from).dot(side));
        if lat.abs() < 1e-3 {
            return self.line_to(to, limit);
        }
        let turn = 2.0 * (lat.abs() / along).atan();
        let radius = along / (2.0 * turn.sin());
        let sign = lat.signum();
        self.arc(from + side * sign * radius, sign * turn, limit);
        self.arc(to - side * sign * radius, -sign * turn, limit);
    }

    /// Into a bay beside the lane going `dir`, along `bend` starting at `start` (in the lane):
    /// straight in, stopping a little past the bay's centre `bay` (how far along the path
    /// that is, too), and on a little for steering.
    fn pull_in(start: Vec2, dir: Vec2, bay: Vec2, bend: Bend) -> (Path, f32) {
        let mut path = Path::default();
        path.push(start - dir * 0.3, bend.speed);
        path.line_to(start, bend.speed);
        path.s_bend(dir, bay - dir * bend.straight, bend.speed);
        path.line_to(bay + dir * STOP_PAST, bend.speed);
        let stop = *path.s.last().unwrap();
        path.line_to(bay + dir * 1.0, bend.speed);
        (path, stop)
    }

    /// From a car in a bay at `at` along `bend` back over to the lane through `lane` going
    /// `dir`, and on along it; and how far along the path it is back in the lane.
    fn pull_out(at: Vec2, lane: Vec2, dir: Vec2, bend: Bend, cruise: f32) -> (Path, f32) {
        let lat = (at - lane).dot(dir.perp());
        let mut path = Path::default();
        path.push(at - dir * 0.3, bend.speed);
        path.line_to(at, bend.speed);
        path.s_bend(dir, at + dir * bend.len - dir.perp() * lat, bend.speed);
        let merged = *path.s.last().unwrap();
        path.line_to(at + dir * (bend.len + 1.5) - dir.perp() * lat, cruise);
        (path, merged)
    }

    /// Whether the car fits all along the path up to `until` (no wall, step or object in the way).
    fn fits(&self, map: &Map, c: &Car, until: f32) -> bool {
        (0..self.pts.len()).filter(|&i| self.s[i] <= until).all(|i| {
            let d = self.dir(i);
            let (f, s) = (d * c.half.x * 1.05, d.perp() * c.half.y * 1.1);
            let outline = [f + s, f - s, -f + s, -f - s, f, -f, s, -s];
            let p = self.pts[i];
            floor_for(map, Vec3::new(p.x, c.pos.y, p.y), &outline, c.handling.height, c.handling.step).is_some()
        })
    }

    /// The path for a route: the lane of each cell, joined by arcs where it turns. Starts a
    /// cell before the route's first cell, since a turn's arc may begin there.
    fn new(came: Dir, route: &VecDeque<(IVec3, Dir)>, h: &Handling) -> Path {
        let mut path = Path::default();
        let Some(&(first, _)) = route.front() else { return path };
        let cruise = CRUISE_SPEED.min(h.max_speed);
        path.push(centre(first) - forward(heading_of(came)) * 1.5 + right(heading_of(came)) * LANE, cruise);
        let mut d_in = came;
        for &(cell, d_out) in route {
            let c = centre(cell);
            let (f_in, r_in, r_out) = (forward(heading_of(d_in)), right(heading_of(d_in)), right(heading_of(d_out)));
            match (d_out as i32 - d_in as i32).rem_euclid(4) {
                0 => {}
                2 => {
                    // dead end: slow down on the way in, over to the other lane (a `KTurn`
                    // does the turning round)
                    let limit = UTURN_SPEED.min(cruise);
                    path.line_to(c - f_in * 0.5 + r_in * LANE, cruise);
                    path.line_to(c + r_in * LANE, limit);
                    path.line_to(c - r_in * LANE, limit);
                    path.line_to(c - f_in * 0.5 - r_in * LANE, cruise);
                }
                turn => {
                    // where the two lanes cross; the arc touches both, starting no further
                    // back than where the last bend ended
                    let corner = c + (r_in + r_out) * LANE;
                    let radius = turn_radius(h).min(path.pts.last().unwrap().distance(corner));
                    let (side, sweep) = if turn == 1 { (r_in, FRAC_PI_2) } else { (-r_in, -FRAC_PI_2) };
                    path.line_to(corner - f_in * radius, cruise);
                    path.arc(corner - f_in * radius + side * radius, sweep, corner_speed(h, radius));
                }
            }
            d_in = d_out;
        }
        let &(last, d) = route.back().unwrap();
        path.line_to(centre(last) + forward(heading_of(d)) * 0.5 + right(heading_of(d)) * LANE, cruise);
        path
    }

    /// The point closest to `p` for a car facing `heading`: stretches that run against the
    /// heading count as further away, so the lane back from a dead end isn't mistaken for ours.
    fn nearest(&self, p: Vec2, heading: f32) -> Near {
        let mut best = Near { s: 0.0, off: f32::INFINITY };
        for i in 1..self.pts.len() {
            let (a, b) = (self.pts[i - 1], self.pts[i]);
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
            let against = if ab.normalize_or_zero().dot(forward(heading)) < -0.3 { 1.0 } else { 0.0 };
            let off = p.distance(a + ab * t) + against;
            if off < best.off {
                best = Near { s: self.s[i - 1] + ab.length() * t, off };
            }
        }
        best
    }

    /// The point `s` along the path (the end if it's shorter).
    fn at(&self, s: f32) -> Vec2 {
        let i = self.s.partition_point(|&x| x < s);
        if i == 0 {
            return self.pts[0];
        }
        if i >= self.pts.len() {
            return *self.pts.last().unwrap();
        }
        let t = (s - self.s[i - 1]) / (self.s[i] - self.s[i - 1]).max(1e-6);
        self.pts[i - 1].lerp(self.pts[i], t)
    }

    /// Direction of travel at point `i`.
    fn dir(&self, i: usize) -> Vec2 {
        let (a, b) = if i + 1 < self.pts.len() { (i, i + 1) } else { (i.saturating_sub(1), i) };
        (self.pts[b] - self.pts[a]).normalize_or_zero()
    }

    /// The point between `from` and `to` along the path closest to `p`, if within `width`:
    /// its distance along the path and the direction there.
    fn beside(&self, p: Vec2, from: f32, to: f32, width: f32) -> Option<(f32, Vec2)> {
        (0..self.pts.len())
            .filter(|&i| self.s[i] >= from && self.s[i] <= to)
            .map(|i| (i, self.pts[i].distance(p)))
            .filter(|&(_, d)| d < width)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| (self.s[i], self.dir(i)))
    }

    /// Move the stretch of path around `at` (distance along it) over by `by`, to the left.
    fn shift(&mut self, at: f32, by: f32) {
        let left: Vec<Vec2> = (0..self.pts.len()).map(|i| -self.dir(i).perp()).collect(); // perp() is to the right here
        for (i, p) in self.pts.iter_mut().enumerate() {
            let ease = ((DODGE_SPAN - (self.s[i] - at).abs()) / DODGE_EASE).clamp(0.0, 1.0);
            *p += left[i] * by * ease;
        }
    }

    /// Top speed at `s`, so as to be slow enough for every arc ahead when reaching it.
    fn speed_limit(&self, s: f32, cruise: f32) -> f32 {
        let ahead = (0..self.pts.len()).filter(|&i| self.s[i] > s);
        ahead.fold(cruise, |v, i| v.min((self.limit[i].powi(2) + 2.0 * DECEL * (self.s[i] - s)).sqrt()))
    }
}

/// Speed at which a car `gap` behind something going `ahead` along the lane can still stop
/// in time: it only stops dead for something close that isn't moving away.
fn follow_speed(gap: f32, ahead: f32) -> f32 {
    if gap <= MIN_GAP { 0.0 } else { (ahead.max(0.0).powi(2) + 2.0 * DECEL * (gap - MIN_GAP)).sqrt() }
}

impl CarAi {
    /// For a car standing at `pos` (on top of a road block) facing `heading`. It plans its
    /// route on its first frame, from the nearest lane.
    pub fn new(_pos: Vec3, heading: f32) -> CarAi {
        let came = Dir::ALL[((heading / FRAC_PI_2).round() as i32).rem_euclid(4) as usize];
        CarAi { came, route: VecDeque::new(), holds: Vec::new(), stuck: 0.0, backing_up: 0.0, waiting: 0.0, standoff: 0.0, kturn: None, blocked: 0.0, dodge: None, looking: 0.0, park: None, was: Vec2::NAN, moving: 0.0 }
    }

    /// Look for a parking bay from now on (it takes the first free one beside its lane).
    pub fn want_bay(&mut self) {
        if self.park.is_none() {
            self.looking = PARK_LOOK;
        }
    }

    /// Pulling into a parking bay, standing in it or pulling out (on purpose, not stuck).
    pub fn parking(&self) -> bool {
        self.park.as_ref().is_some_and(|p| !matches!(p.phase, Phase::Approach(_)))
    }

    /// Standing in a parking bay.
    pub fn parked(&self) -> bool {
        self.park.as_ref().is_some_and(|p| matches!(p.phase, Phase::Parked(_)))
    }

    /// A free bay beside the lane a little ahead, on a straight stretch of the route, that
    /// the car fits into and can drive into and out of. `taken`: bays other cars are parking
    /// in; `cars`: where all cars are.
    fn find_bay(&self, map: &Map, c: &Car, taken: &[usize], cars: &[Vec2]) -> Option<Park> {
        let &(first, _) = self.route.front()?;
        let dir = forward(heading_of(self.came));
        let side = dir.perp(); // to the right
        let lane = centre(first) + side * LANE;
        let pos = c.pos.xz();
        if (pos - lane).dot(side).abs() > 0.15 {
            return None; // not in its lane
        }
        let straight: Vec<IVec3> = self.route.iter().take_while(|r| r.1 == self.came).map(|r| r.0).collect();
        let cell = |p: Vec2| IVec3::new(p.x.floor() as i32, first.y, p.y.floor() as i32);
        let plain_road = |p: Vec2| map.is_road(cell(p)) && !is_junction(map, cell(p));
        let room = 2.0 * c.half + BAY_ROOM;
        let cruise = CRUISE_SPEED.min(c.handling.max_speed);
        map.parking.iter().enumerate().find_map(|(i, b)| {
            let at = Vec2::new(b.pos[0], b.pos[2]);
            let (along, lat) = ((at - lane).dot(dir), (at - lane).dot(side));
            let ok = room.x <= b.size[1]
                && room.y <= b.size[0]
                && forward(b.angle).dot(dir).abs() > 0.99
                && (BAY_BESIDE.0..BAY_BESIDE.1).contains(&lat)
                && !taken.contains(&i)
                && !cars.iter().any(|&p| b.covers(p));
            if !ok {
                return None;
            }
            // a bend in that starts far enough ahead, on a straight stretch of the route; a bend
            // out back onto a road that isn't a junction; both clear of things in the way
            let bend_in = BENDS.into_iter().find(|&bend| {
                let start = lane + dir * (along - bend.len - bend.straight);
                (PARK_AHEAD.0..PARK_AHEAD.1).contains(&(start - pos).dot(dir))
                    && [start, at - side * lat].iter().all(|&p| straight.contains(&cell(p)) && plain_road(p))
                    && {
                        let (into, stop) = Path::pull_in(start, dir, at, bend);
                        into.fits(map, c, stop)
                    }
            })?;
            let bend_out = BENDS.into_iter().find(|&bend| {
                let (out, merged) = Path::pull_out(at, lane, dir, bend, cruise);
                plain_road(out.at(merged)) && out.fits(map, c, f32::INFINITY)
            })?;
            let start = lane + dir * (along - bend_in.len - bend_in.straight);
            Some(Park { bay: i, lane, dir, bend_in, bend_out, phase: Phase::Approach(start), time: 0.0 })
        })
    }

    /// Start a new route on the lane nearest to the car (in its cell or next to it) that goes
    /// roughly the way it faces.
    fn attach(&mut self, map: &Map, pos: Vec3, heading: f32) {
        let here = cell_of(pos);
        let mut best: Option<(f32, IVec3, Dir)> = None;
        for dx in -1..=1 {
            for dz in -1..=1 {
                let cell = here + IVec3::new(dx, 0, dz);
                for d in map.exits(cell) {
                    let (f, r) = (forward(heading_of(d)), right(heading_of(d)));
                    let entry = centre(cell) - f * 0.5 + r * LANE;
                    let along = (pos.xz() - entry).dot(f).clamp(0.0, 1.0);
                    let score = pos.xz().distance(entry + f * along) + 0.5 * (1.0 - (heading - heading_of(d)).cos());
                    if best.is_none_or(|b| score < b.0) {
                        best = Some((score, cell, d));
                    }
                }
            }
        }
        self.route.clear();
        if let Some((_, cell, d)) = best {
            self.came = d;
            self.route.push_back((cell, d));
        }
        // still in the cell it holds (after turning round): keep it until it leaves
        self.holds.retain(|&h| best.is_some_and(|b| b.1 == h));
    }

    /// Drop the route cells the car has left behind: it is now in the next one (or the one
    /// after, when it cut across). Leaving a cell gives up the claim on it.
    fn advance(&mut self, at: IVec3) {
        for k in 1..=2 {
            if self.route.len() > k && self.route[k].0 == at && (k == 1 || at != self.route[0].0) {
                for _ in 0..k {
                    let (cell, d) = self.route.pop_front().unwrap();
                    self.holds.retain(|&h| h != cell);
                    self.came = d;
                }
                return;
            }
        }
    }

    /// Plan up to `ROUTE_LEN` cells ahead.
    fn extend(&mut self, map: &Map, rng: &mut Rng) {
        while self.route.len() < ROUTE_LEN {
            let Some(&(cell, d)) = self.route.back() else { return };
            let next = cell + d.step();
            let Some(out) = choose(map, next, d, rng) else { return };
            self.route.push_back((next, out));
        }
    }

    /// The next junction ahead that isn't claimed yet, with the crossings around it: the
    /// cells to claim together, so the car never has to stop halfway.
    fn next_junction(&self, map: &Map) -> Vec<IVec3> {
        let claimable = |c: IVec3| is_junction(map, c) || is_crossing(map, c);
        let mut ahead = self.route.iter().skip(1).map(|r| r.0).skip_while(|&c| !claimable(c) || self.holds.contains(&c));
        ahead.by_ref().take_while(|&c| claimable(c)).collect()
    }
}

/// Everything to keep clear of, and where: a grid by the middle circle, which none of the
/// circles (with its radius) is more than `reach` from.
struct Obstacles {
    list: Vec<Obstacle>,
    grid: Grid,
    reach: f32,
}

impl Obstacles {
    fn new(list: Vec<Obstacle>) -> Obstacles {
        let mid = |o: &Obstacle| o.circles[o.circles.len() / 2];
        let reach = list.iter().flat_map(|o| o.circles.iter().map(move |q| q.distance(mid(o)) + o.radius)).fold(0.0, f32::max);
        Obstacles { grid: Grid::new(list.iter().map(mid)), reach, list }
    }
}

/// Something to keep clear of: circles along it, how it moves, which way it faces.
struct Obstacle {
    entity: Entity,
    circles: Vec<Vec2>,
    radius: f32,
    vel: Vec2,
    heading: Option<f32>,
    /// An AI car: traffic, it will move on by itself.
    traffic: bool,
}

/// AI drivers press the pedals: steer along the path, keep to the speed the path, the
/// traffic ahead and the junctions allow, and get unstuck.
fn traffic(
    time: Res<Time>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    driving: Res<Driving>,
    player: Single<(Entity, &Player)>,
    pedestrians: Query<(Entity, &Pedestrian), Without<Dead>>,
    mut cars: Query<(Entity, &mut Car, Option<&mut CarAi>), Without<Sinking>>,
) {
    let map = &map.map;
    let dt = time.delta_secs();
    let mut obstacles: Vec<Obstacle> = cars
        .iter()
        .map(|(e, c, ai)| {
            let f = forward(c.heading) * (c.half.x - c.half.y).max(0.0);
            let p = c.pos.xz();
            Obstacle { entity: e, circles: vec![p + f, p, p - f], radius: c.half.y, vel: c.vel, heading: Some(c.heading), traffic: ai.is_some_and(|a| !a.parked()) }
        })
        .collect();
    let mut people: Vec<(Entity, Vec2)> = pedestrians.iter().map(|(e, p)| (e, p.pos.xz())).collect();
    if driving.0.is_none() {
        people.push((player.0, player.1.pos.xz()));
    }
    obstacles.extend(people.iter().map(|&(e, p)| Obstacle { entity: e, circles: vec![p], radius: PERSON_RADIUS, vel: Vec2::ZERO, heading: None, traffic: false }));
    let obstacles = Obstacles::new(obstacles);
    // who holds which junction
    let mut held: HashMap<IVec3, Entity> = HashMap::new();
    for (e, _, ai) in &cars {
        for &cell in ai.iter().flat_map(|ai| ai.holds.iter()) {
            if is_junction(map, cell) {
                held.insert(cell, e);
            }
        }
    }

    // parking: the cars' positions (a bay with one in it isn't free), the bays taken, and how
    // many drivers are parking or looking for a bay
    let positions: Vec<Vec2> = cars.iter().map(|(_, c, _)| c.pos.xz()).collect();
    let mut taken: Vec<usize> = cars.iter().filter_map(|(_, _, ai)| ai?.park.as_ref().map(|p| p.bay)).collect();
    let drivers = cars.iter().filter(|(_, _, ai)| ai.is_some()).count();
    let mut parking = cars.iter().filter(|(_, _, ai)| ai.is_some_and(|a| a.park.is_some() || a.looking > 0.0)).count();

    for (e, mut c, ai) in &mut cars {
        let Some(mut ai) = ai else { continue };
        let moved = c.pos.xz().distance(ai.was);
        (ai.was, ai.moving) = (c.pos.xz(), if moved.is_nan() { 0.0 } else { moved / dt.max(1e-4) });
        let ai_moving = ai.moving;
        if ai.park.is_none() && ai.looking <= 0.0 && rng.next() < PARK_CHANCE * dt && (parking as f32) < PARK_SHARE * drivers as f32 {
            ai.looking = PARK_LOOK;
            parking += 1;
        }
        if ai.park.as_ref().is_some_and(|p| !matches!(p.phase, Phase::Approach(_))) {
            park(&mut ai, e, &mut c, map, &obstacles, &mut rng, dt);
            continue;
        }
        let h = c.handling;
        let pos = c.pos.xz();
        // no faster than it really moves (pushing against a car it keeps its speed)
        let (fwd, speed) = (forward(c.heading), c.speed().clamp(-ai_moving, ai_moving));
        let cruise = CRUISE_SPEED.min(h.max_speed);

        // the route, and where the car is on it
        ai.advance(cell_of(c.pos));
        ai.extend(map, &mut rng);
        let mut path = Path::new(ai.came, &ai.route, &h);
        let mut near = path.nearest(pos, c.heading);
        if near.off > OFF_PATH {
            ai.attach(map, c.pos, c.heading);
            ai.extend(map, &mut rng);
            path = Path::new(ai.came, &ai.route, &h);
            near = path.nearest(pos, c.heading);
        }
        if path.pts.is_empty() {
            c.input = Pedals::default();
            continue;
        }

        // now and then: find a free parking bay beside the lane ahead
        if ai.looking > 0.0 && ai.park.is_none() && ai.kturn.is_none() && ai.dodge.is_none() {
            ai.looking -= dt;
            if let Some(p) = ai.find_bay(map, &c, &taken, &positions) {
                taken.push(p.bay);
                (ai.park, ai.looking) = (Some(p), 0.0);
            }
        }

        // dead end: turn round in a few moves, then take the lane back
        if ai.kturn.is_none()
            && let Some(&(cell, d)) = ai.route.front()
            && d == ai.came.rotated(2)
            && (pos - centre(cell)).dot(forward(heading_of(ai.came))) > -KTURN_START
            && fwd.dot(forward(heading_of(ai.came))) > 0.7
        {
            ai.kturn = Some(KTurn { from: c.heading, move_from: c.heading, reverse: false, time: 0.0, still: 0.0, total: 0.0 });
        }
        if let Some(k) = &mut ai.kturn {
            // left is anticlockwise: heading goes down
            // turned round, or boxed in: take the lane it faces (backing up if need be)
            if wrap(k.from - c.heading) > KTURN_DONE || k.total > KTURN_GIVE_UP {
                ai.kturn = None;
                ai.attach(map, c.pos, c.heading);
                ai.extend(map, &mut rng);
            } else {
                (k.time, k.total) = (k.time + dt, k.total + dt);
                k.still = if ai_moving < 0.05 { k.still + dt } else { 0.0 };
                let bumper = pos + fwd * if k.reverse { -c.half.x } else { c.half.x };
                let edge = k.time > KTURN_STILL && !map.is_road(cell_of(Vec3::new(bumper.x, c.pos.y, bumper.y)));
                if edge || k.still > KTURN_STILL || wrap(k.move_from - c.heading).abs() > KTURN_PHASE {
                    (k.reverse, k.move_from, k.time, k.still) = (!k.reverse, c.heading, 0.0, 0.0);
                }
                // forward on full left lock, back on full right: both turn the nose left
                let (want, steer) = if k.reverse { (-KTURN_SPEED, 1.0) } else { (KTURN_SPEED, -1.0) };
                c.input = Pedals { throttle: ((want - speed) * 2.0).clamp(-1.0, 1.0), steer };
                continue;
            }
        }

        // driving round something: move that stretch of the path over to the left
        if let Some((dodged, left)) = &mut ai.dodge {
            *left -= dt;
            let at = obstacles.list.iter().find(|o| o.entity == *dodged).and_then(|o| path.beside(o.circles[0], near.s - 1.0, near.s + FOLLOW_AHEAD, 0.6));
            match at {
                Some((s, _)) if *left > 0.0 && s > near.s - c.half.x - 0.3 => {
                    path.shift(s, DODGE_BY);
                    near = path.nearest(pos, c.heading);
                }
                _ => ai.dodge = None,
            }
        }

        let (steer, alpha) = pursue(&path, &near, &c);

        // speed: the arcs ahead, then whatever is in the lane
        let (mut target, blocker, nose_to_nose) = traffic_ahead(&path, &near, &c, e, &obstacles, ai.dodge.map(|d| d.0), near.s + FOLLOW_AHEAD, path.speed_limit(near.s, cruise));

        // on the way to a parking bay: slow down for the bend into it, which starts in the lane
        if let Some(p) = &mut ai.park
            && let Phase::Approach(start) = p.phase
        {
            p.time += dt;
            let to_go = (start - pos).dot(p.dir);
            let gone = map.parking.get(p.bay).is_none_or(|b| positions.iter().any(|&q| q != pos && b.covers(q)));
            if gone || to_go < -0.3 || (pos - p.lane).dot(p.dir.perp()).abs() > 0.3 || p.time > PARK_GIVE_UP {
                ai.park = None;
            } else if to_go < 0.05 {
                let (path, stop) = Path::pull_in(start, p.dir, Vec2::new(map.parking[p.bay].pos[0], map.parking[p.bay].pos[2]), p.bend_in);
                (p.phase, p.time) = (Phase::In { path, stop }, 0.0);
                ai.holds.clear();
            } else {
                target = target.min((p.bend_in.speed.powi(2) + 2.0 * DECEL * (to_go - 0.3).max(0.0)).sqrt());
            }
        }

        // junctions: claim the next one (and its crossings) in good time, or stop before it
        let next = ai.next_junction(map);
        if let Some(&first) = next.first()
            && let Some(i) = (0..path.pts.len()).find(|&i| path.s[i] >= near.s && in_cell(path.pts[i], first))
        {
            let dist = path.s[i] - near.s;
            // only the first in line claims it: something stopping us before the junction
            // goes first (or we'd hold the junction it waits for)
            let stop_before = follow_speed(dist - c.half.x, 0.0);
            let first_in_line = blocker.is_none_or(|(_, v)| v >= stop_before);
            if first_in_line && dist < speed * speed / (2.0 * DECEL) + CLAIM_AHEAD {
                let taken = next.iter().any(|cell| held.get(cell).is_some_and(|&o| o != e));
                let people_on = next.iter().any(|&cell| is_crossing(map, cell) && people.iter().any(|&(_, p)| in_cell(p, cell)));
                // whoever holds a dead end is turning round in it and leaves by itself: never
                // squeeze in after it, there is no room for two
                let dead_end = next.iter().any(|&cell| held.get(&cell).is_some_and(|&o| o != e) && map.exits(cell).len() <= 1);
                if (taken || people_on) && (ai.waiting < JUNCTION_PATIENCE || dead_end) {
                    ai.waiting += dt;
                    // and keep out of the way of the one turning round there
                    let room = if dead_end { DEAD_END_ROOM } else { 0.0 };
                    target = target.min(follow_speed(dist - c.half.x - room, 0.0));
                } else {
                    ai.waiting = 0.0;
                    for &cell in &next {
                        ai.holds.push(cell);
                        if is_junction(map, cell) {
                            held.insert(cell, e);
                        }
                    }
                }
            }
        }

        // stopped for something that won't move off by itself: drive round it before long
        let stuck_behind = blocker.filter(|&(o, v)| !o.traffic && o.vel.length() < 0.1 && v < 0.05 && ai_moving < 0.1).map(|(o, _)| o);
        ai.blocked = if stuck_behind.is_some() { ai.blocked + dt } else { 0.0 };
        if let Some(o) = stuck_behind
            && ai.blocked > DODGE_AFTER
        {
            (ai.blocked, ai.dodge) = (0.0, Some((o.entity, DODGE_TIME)));
        }

        let throttle = throttle_for(target, speed);

        // wedged against something that isn't traffic, or nose to nose with an oncoming car:
        // back up with the wheels the other way, which swings the nose towards the path
        ai.stuck = if throttle > 0.3 && ai_moving < 0.1 { ai.stuck + dt } else { 0.0 };
        ai.standoff = if nose_to_nose && ai_moving < 0.1 { ai.standoff + dt } else { 0.0 };
        if ai.stuck > STUCK_TIME || ai.standoff > STANDOFF_TIME + rng.next() {
            (ai.stuck, ai.standoff, ai.backing_up) = (0.0, 0.0, BACK_UP_TIME);
        }
        c.input = if ai.backing_up > 0.0 {
            ai.backing_up -= dt;
            Pedals { throttle: -0.8, steer: if alpha >= 0.0 { -1.0 } else { 1.0 } }
        } else {
            Pedals { throttle, steer }
        };
    }
}

/// Pure pursuit: the steering that puts the car on the arc from its rear axle through a point
/// ahead on the path; and the angle to that point.
fn pursue(path: &Path, near: &Near, c: &Car) -> (f32, f32) {
    let (h, speed) = (c.handling, c.speed());
    let rear = c.pos.xz() - forward(c.heading) * h.wheelbase / 2.0;
    let to = path.at(near.s + LOOK_MIN + LOOK_TIME * speed.abs()) - rear;
    let alpha = wrap(to.x.atan2(-to.y) - c.heading);
    let wheel = (2.0 * h.wheelbase * alpha.sin() / to.length().max(0.05)).atan();
    ((wheel * (1.0 + speed.abs() * h.steer_falloff) / h.max_steer).clamp(-1.0, 1.0), alpha)
}

/// The speed (at most `target`) that lets the car keep its distance to whatever is on the path
/// between it and `until` along it (but `skip`); what that is and how fast it may go behind it,
/// and whether it's a car coming the other way.
#[allow(clippy::too_many_arguments)]
fn traffic_ahead<'a>(path: &Path, near: &Near, c: &Car, e: Entity, obstacles: &'a Obstacles, skip: Option<Entity>, until: f32, mut target: f32) -> (f32, Option<(&'a Obstacle, f32)>, bool) {
    let (mut blocker, mut nose_to_nose) = (None, false);
    // the path from `near.s` to `until` is no further from the car than its length plus `off`
    // (plus a dodge's shift, which moves points without changing `s`)
    let r = (until - near.s).max(0.0) + near.off + c.half.y + LANE_CLEAR + obstacles.reach + 2.0 * DODGE_BY;
    let around = obstacles.grid.near(c.pos.xz(), r);
    for o in around.into_iter().map(|i| &obstacles.list[i]).filter(|o| o.entity != e && Some(o.entity) != skip) {
        for &p in &o.circles {
            let Some((s, dir)) = path.beside(p, near.s, until, c.half.y + o.radius + LANE_CLEAR) else { continue };
            let v = follow_speed(s - near.s - c.half.x - o.radius, o.vel.dot(dir));
            if v < target {
                target = v;
                blocker = Some((o, v));
                nose_to_nose = o.heading.is_some_and(|oh| forward(oh).dot(dir) < -0.5);
            }
        }
    }
    (target, blocker, nose_to_nose)
}

/// Pedals from the speed wanted: no braking at a standstill (that would reverse).
fn throttle_for(target: f32, speed: f32) -> f32 {
    let throttle = if target == 0.0 && speed < 0.05 { 0.0 } else { ((target - speed) * 1.5).clamp(-1.0, 1.0) };
    if speed < 0.1 { throttle.max(0.0) } else { throttle }
}

/// The throttle that brings the car to `target` speed this frame, as near as it can (slow
/// manoeuvres: a fixed gain overshoots into reversing on a long frame).
fn throttle_to(c: &Car, target: f32, dt: f32) -> f32 {
    let (h, v) = (c.handling, c.speed());
    if target == 0.0 && v.abs() < 0.05 {
        return 0.0;
    }
    let dv = target - v;
    let rate = if dv > 0.0 { h.accel } else if v > 0.1 { h.brake } else { h.accel * 0.6 };
    (dv / (rate * dt.max(1e-3))).clamp(-1.0, 1.0)
}

/// Steering for slow manoeuvres (Stanley): turn the front wheels the way the path goes a
/// little ahead of the front axle, plus back towards the path when off it. Follows tight bends
/// closely, where pure pursuit cuts the corner.
fn stanley(path: &Path, c: &Car) -> f32 {
    let (h, speed) = (c.handling, c.speed());
    let front = c.pos.xz() + forward(c.heading) * h.wheelbase / 2.0;
    let near = path.nearest(front, c.heading);
    let s = near.s + STANLEY_PREVIEW + speed.abs() * 0.3;
    let d = path.at(s + 0.05) - path.at(s - 0.05);
    let heading = d.x.atan2(-d.y);
    let off = (path.at(near.s) - front).dot(right(heading));
    let wheel = wrap(heading - c.heading) + (STANLEY_GAIN * off).atan2(speed.abs() + 0.3);
    (wheel * (1.0 + speed.abs() * h.steer_falloff) / h.max_steer).clamp(-1.0, 1.0)
}

/// Into the bay, standing there, out again: steering and speed like on the route. When done
/// (or it gives up) it takes the lane again and drives on.
fn park(ai: &mut CarAi, e: Entity, c: &mut Car, map: &Map, obstacles: &Obstacles, rng: &mut Rng, dt: f32) {
    let Some(p) = &mut ai.park else { return };
    p.time += dt;
    let (pos, speed) = (c.pos.xz(), c.speed());
    let cruise = CRUISE_SPEED.min(c.handling.max_speed);
    let (path, end, into) = match &mut p.phase {
        Phase::Parked(left) => {
            *left -= dt;
            c.input = Pedals { throttle: throttle_to(c, 0.0, dt), steer: 0.0 };
            if *left > 0.0 {
                return;
            }
            // out when nobody is coming along the lane (or it's been waiting long enough)
            let merge = p.lane + p.dir * (pos - p.lane).dot(p.dir);
            let coming = obstacles.list.iter().filter(|o| o.entity != e && o.heading.is_some()).any(|o| {
                let r = o.circles[1] - merge;
                (-CLEAR_BEHIND..1.0).contains(&r.dot(p.dir)) && r.dot(p.dir.perp()).abs() < 0.3
            });
            if !coming || -*left > MERGE_PATIENCE {
                let (path, merged) = Path::pull_out(pos, p.lane, p.dir, p.bend_out, cruise);
                (p.phase, p.time) = (Phase::Out { path, merged }, 0.0);
            }
            return;
        }
        Phase::Straighten(from) => {
            let askew = wrap(c.heading - p.dir.x.atan2(-p.dir.y));
            if askew.abs() < STRAIGHT_ENOUGH || pos.distance(*from) > STRAIGHTEN_ROOM || p.time > PARK_GIVE_UP {
                (p.phase, p.time) = (Phase::Parked(rng.range(PARK_STAY.0, PARK_STAY.1)), 0.0);
                c.input = Pedals { throttle: throttle_to(c, 0.0, dt), steer: 0.0 };
            } else {
                // backing up, wheels turned right swing the nose left
                c.input = Pedals { throttle: throttle_to(c, -STRAIGHTEN_SPEED, dt), steer: (askew * 8.0).clamp(-1.0, 1.0) };
            }
            return;
        }
        Phase::In { path, stop } => (&*path, *stop, true),
        Phase::Out { path, merged } => (&*path, *merged, false),
        Phase::Approach(_) => return,
    };
    let near = path.nearest(pos, c.heading);
    let left = end - near.s;
    if into && (left < 0.03 || (left < 0.1 && speed.abs() < 0.03)) {
        (p.phase, p.time) = (Phase::Straighten(pos), 0.0);
        c.input = Pedals { throttle: throttle_to(c, 0.0, dt), steer: 0.0 };
        return;
    }
    if left <= 0.0 || p.time > PARK_GIVE_UP || near.off > OFF_PATH || ai.stuck > STUCK_TIME {
        // done, or not getting there: back to the route from wherever it is
        (ai.park, ai.stuck) = (None, 0.0);
        ai.attach(map, c.pos, c.heading);
        return;
    }
    let steer = stanley(path, c);
    let mut target = path.speed_limit(near.s, cruise);
    if into {
        target = target.min((2.0 * DECEL * left).sqrt()); // stop in the bay
    }
    let until = if into { end + c.half.x } else { near.s + FOLLOW_AHEAD };
    let target = traffic_ahead(path, &near, c, e, obstacles, None, until, target).0;
    let throttle = throttle_to(c, target, dt);
    ai.stuck = if throttle > 0.3 && ai.moving < 0.1 { ai.stuck + dt } else { 0.0 };
    c.input = Pedals { throttle, steer };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::car_at;
    use crate::map::{Block, FULL, Tile};

    fn road_map(cells: &[(i32, i32)]) -> Map {
        let mut map = Map::default();
        for &(x, z) in cells {
            let b = Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 };
            map.blocks.insert([x, 0, z], b);
        }
        map
    }

    fn route(steps: &[((i32, i32), Dir)]) -> VecDeque<(IVec3, Dir)> {
        steps.iter().map(|&((x, z), d)| (IVec3::new(x, 0, z), d)).collect()
    }

    fn handling() -> Handling {
        car_at(0.0, 0.0, 0.0).handling
    }

    #[test]
    fn straight_lanes_keep_right() {
        let north = Path::new(Dir::North, &route(&[((0, 5), Dir::North), ((0, 4), Dir::North)]), &handling());
        assert!(north.pts.iter().all(|p| (p.x - 0.69).abs() < 1e-4), "heading north, the lane is east of the middle");
        let west = Path::new(Dir::West, &route(&[((5, 0), Dir::West)]), &handling());
        assert!(west.pts.iter().all(|p| (p.y - 0.31).abs() < 1e-4), "heading west, the lane is north of the middle");
        assert!(north.pts.windows(2).all(|w| w[0].distance(w[1]) <= SAMPLE + 1e-4));
    }

    #[test]
    fn turns_fit_the_road() {
        // north through a crossing at (0, 2) into the junction (0, 1), then out east or west
        let h = handling();
        for (out, side) in [(Dir::East, 1), (Dir::West, -1)] {
            let path = Path::new(Dir::North, &route(&[((0, 2), Dir::North), ((0, 1), out), ((side, 1), out)]), &h);
            let end = *path.pts.last().unwrap();
            assert!((end.y - (1.5 + LANE * side as f32)).abs() < 1e-3, "{out:?}: ends in the right-hand lane, {end}");
            // never over the sidewalk corners: stays in the road cells
            let road = [(0, 4), (0, 3), (0, 2), (0, 1), (side, 1), (side * 2, 1)];
            for p in &path.pts {
                assert!(road.iter().any(|&(x, z)| in_cell(*p, IVec3::new(x, 0, z))), "{out:?}: {p} off the road");
            }
            // slow in the arc, cruising before it, and already slowing on the way
            assert!(path.limit.iter().any(|&l| l < 1.0) && path.limit[0] == CRUISE_SPEED);
            let arc = path.limit.iter().position(|&l| l < CRUISE_SPEED).unwrap();
            assert!(path.speed_limit(path.s[arc] - 0.3, CRUISE_SPEED) < CRUISE_SPEED);
        }
    }

    #[test]
    fn dead_end_turns_round() {
        let path = Path::new(Dir::North, &route(&[((0, 1), Dir::North), ((0, 0), Dir::South), ((0, 1), Dir::South)]), &handling());
        let end = *path.pts.last().unwrap();
        assert!((end - Vec2::new(0.31, 2.0)).length() < 1e-3, "back in the other lane, {end}");
        assert!(path.pts.iter().all(|p| p.y > 0.0 && p.x > 0.0 && p.x < 1.0), "turns round within the road");
        // the way back runs right past the way in: in the lane going in, it's the way in
        let near = path.nearest(Vec2::new(0.6, 1.5), 0.0);
        assert!(near.s < 1.6 && near.off < 0.1, "{} {}", near.s, near.off);
    }

    #[test]
    fn arcs_suit_the_vehicle() {
        let car = handling();
        let mut truck = car;
        (truck.wheelbase, truck.max_steer) = (0.55, 0.5);
        assert_eq!(turn_radius(&car), TURN_RADIUS);
        assert!(turn_radius(&truck) > TURN_RADIUS, "a truck swings wider");
        for h in [car, truck] {
            // at the arc's speed the wheels can still turn tighter than the arc
            let (r, v) = (turn_radius(&h), corner_speed(&h, turn_radius(&h)));
            let lock = h.max_steer / (1.0 + v * h.steer_falloff);
            assert!(h.wheelbase / lock.tan() < r, "{r} {v}");
        }
    }

    #[test]
    fn dodging_moves_over_to_the_left() {
        let mut north = Path::new(Dir::North, &route(&[((0, 9), Dir::North), ((0, 8), Dir::North), ((0, 7), Dir::North)]), &handling());
        north.shift(2.0, DODGE_BY);
        let x = |s: f32| north.at(s).x;
        assert!((x(2.0) - (0.69 - DODGE_BY)).abs() < 1e-3, "beside it: in the other lane");
        assert!((x(0.0) - 0.69).abs() < 1e-3 && (x(3.9) - 0.69).abs() < 1e-3, "back in lane before and after");
    }

    /// An east-west road at z = 0 with a sidewalk south of it (z = 1) and a bay on its curb,
    /// and a car in the eastbound lane, its route planned.
    fn street_with_bay(car_x: f32) -> (Map, Car, CarAi) {
        let mut map = road_map(&(0..10).map(|x| (x, 0)).collect::<Vec<_>>());
        for x in 0..10 {
            map.blocks.insert([x, 0, 1], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Ground, flow: 0 });
        }
        map.parking.push(crate::map::ParkingSpace { pos: [5.5, 1.0, 1.2], angle: FRAC_PI_2, size: crate::parking::BAY_SIZE });
        let car = car_at(car_x, 0.5 + LANE, FRAC_PI_2);
        let mut ai = CarAi::new(car.pos, car.heading);
        ai.attach(&map, car.pos, car.heading);
        ai.extend(&map, &mut Rng(5));
        (map, car, ai)
    }

    #[test]
    fn bends_join_lane_and_bay() {
        let h = handling();
        for bend in BENDS {
            let mut path = Path::default();
            path.push(Vec2::ZERO, 1.0);
            path.s_bend(Vec2::new(1.0, 0.0), Vec2::new(bend.len, 0.51), 1.0);
            let end = *path.pts.last().unwrap();
            assert!(end.distance(Vec2::new(bend.len, 0.51)) < 1e-3, "{end}");
            assert!(path.dir(0).y.abs() < 0.2 && path.dir(path.pts.len() - 1).y.abs() < 0.2, "level at both ends");
            assert!(path.pts.windows(2).all(|w| w[1].x >= w[0].x - 1e-4), "never goes back");
            // the car can turn that tight at the bend's speed, with some lock to spare
            let turn = 2.0 * (0.51 / bend.len).atan();
            let radius = bend.len / (2.0 * turn.sin());
            let lock = h.max_steer / (1.0 + bend.speed * h.steer_falloff);
            assert!(h.wheelbase / lock.tan() < radius * 0.9, "{bend:?}: radius {radius}");
        }
    }

    #[test]
    fn pulls_into_a_bay_beside_the_lane_and_out() {
        let (map, car, ai) = street_with_bay(1.5);
        let bay = Vec2::new(5.5, 1.2);
        let p = ai.find_bay(&map, &car, &[], &[car.pos.xz()]).expect("the bay ahead");
        let Phase::Approach(start) = p.phase else { panic!() };
        assert!((start.y - car.pos.z).abs() < 1e-4 && start.x > car.pos.x, "the bend starts ahead in the lane, {start}");
        let (into, stop) = Path::pull_in(start, p.dir, bay, p.bend_in);
        assert!(into.at(stop).distance(bay + p.dir * STOP_PAST) < 1e-3, "stops in the bay");
        assert!(into.pts.iter().all(|q| q.y > 0.5 && q.y < 1.45), "in the lane or the bay, not over the far lane or the wall");
        let (out, merged) = Path::pull_out(bay, p.lane, p.dir, p.bend_out, CRUISE_SPEED);
        assert!((out.at(merged).y - (0.5 + LANE)).abs() < 1e-3 && out.at(merged).x > 5.5, "back in the lane, ahead");
        // taken, or a car in it: no
        assert!(ai.find_bay(&map, &car, &[0], &[]).is_none() && ai.find_bay(&map, &car, &[], &[Vec2::new(5.4, 1.2)]).is_none());
        let (_, near, ai) = street_with_bay(4.5);
        assert!(ai.find_bay(&map, &near, &[], &[]).is_none(), "too late to pull in");
        // a wall in front of the bay: can't pull out
        let mut walled = map.clone();
        walled.blocks.insert([6, 1, 1], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Ground, flow: 0 });
        assert!(ai_at(&walled, 1.5).is_none());
        // a lamp post at the curb before the bay: only the tighter bend gets past it
        let mut post = map.clone();
        post.objects.push(crate::map::Object { pos: [4.5, 1.0, 0.94], angle: 0.0, sprite: "street_light".into(), size: [0.5, 0.5], lift: 0.6, radius: 0.04, trunk: 0.015 });
        let tight = ai_at(&post, 1.5).expect("the tighter bend");
        assert_eq!(tight.bend_in.len, BENDS[1].len);
    }

    fn ai_at(map: &Map, x: f32) -> Option<Park> {
        let (_, car, ai) = street_with_bay(x);
        ai.find_bay(map, &car, &[], &[])
    }

    #[test]
    fn following_keeps_a_gap() {
        assert_eq!(follow_speed(0.1, 0.0), 0.0, "stop behind a stopped car");
        assert!(follow_speed(1.0, 0.0) > 1.0, "a cell away is no reason to stop");
        assert!(follow_speed(0.1, 0.0) < follow_speed(0.5, 1.0));
    }

    #[test]
    fn drivers_follow_the_road() {
        // a loop: around a 3x3 square, so every cell has exactly one way forward
        let ring = [(0, 0), (1, 0), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2), (0, 1)];
        let map = road_map(&ring);
        let mut rng = Rng(12345);
        let mut ai = CarAi::new(Vec3::ZERO, 0.0);
        ai.attach(&map, Vec3::new(0.69, 1.0, 2.5), 0.0); // at (0, 2), heading north
        assert_eq!(ai.route[0], (IVec3::new(0, 0, 2), Dir::North));
        for _ in 0..10 {
            ai.extend(&map, &mut rng);
            assert!(ai.route.iter().all(|r| map.is_road(r.0)));
            let next = ai.route[1].0;
            ai.advance(next);
            assert_eq!(ai.route[0].0, next);
        }
    }

    #[test]
    fn drivers_never_turn_back_unless_dead_end() {
        // a T: from the stem heading north, it can go east or west, not back south
        let map = road_map(&[(1, 2), (1, 1), (0, 1), (2, 1)]);
        let mut rng = Rng(99);
        for _ in 0..20 {
            let d = choose(&map, IVec3::new(1, 0, 1), Dir::North, &mut rng);
            assert!(matches!(d, Some(Dir::East | Dir::West)), "{d:?}");
        }
        // dead end: turn around
        assert_eq!(choose(&map, IVec3::new(0, 0, 1), Dir::West, &mut rng), Some(Dir::East));
    }

    #[test]
    fn drivers_respect_one_way_streets() {
        // a T again, but the junction only lets traffic out to the east
        let mut map = road_map(&[(1, 2), (1, 1), (0, 1), (2, 1)]);
        map.blocks.get_mut(&[1, 0, 1]).unwrap().flow = Dir::East.bit();
        let mut rng = Rng(7);
        for _ in 0..20 {
            assert_eq!(choose(&map, IVec3::new(1, 0, 1), Dir::North, &mut rng), Some(Dir::East));
        }
    }

    #[test]
    fn knocked_off_route_picks_up_the_lane_it_faces() {
        // a straight east-west road; the car got spun round and now faces east, on the sidewalk
        let map = road_map(&[(0, 0), (1, 0), (2, 0), (3, 0)]);
        let mut ai = CarAi::new(Vec3::ZERO, -FRAC_PI_2);
        ai.attach(&map, Vec3::new(1.5, 1.0, 1.2), FRAC_PI_2);
        assert_eq!(ai.route[0], (IVec3::new(1, 0, 0), Dir::East));
        assert_eq!(ai.came, Dir::East);
    }

    #[test]
    fn junctions_claimed_with_their_crossings() {
        // north along x = 1 through a crossing, a junction and another crossing
        let mut map = road_map(&[(1, 6), (1, 5), (1, 4), (1, 3), (1, 2), (1, 1), (1, 0), (0, 3), (2, 3)]);
        for z in [4, 2] {
            map.blocks.get_mut(&[1, 0, z]).unwrap().surface = Surface::Crossing;
        }
        assert!(is_junction(&map, IVec3::new(1, 0, 3)) && !is_junction(&map, IVec3::new(1, 0, 4)));
        let mut ai = CarAi::new(Vec3::ZERO, 0.0);
        ai.route = route(&[((1, 5), Dir::North), ((1, 4), Dir::North), ((1, 3), Dir::North), ((1, 2), Dir::North), ((1, 1), Dir::North)]);
        let next = ai.next_junction(&map);
        assert_eq!(next, vec![IVec3::new(1, 0, 4), IVec3::new(1, 0, 3), IVec3::new(1, 0, 2)]);
        ai.holds = next;
        ai.advance(IVec3::new(1, 0, 4));
        ai.advance(IVec3::new(1, 0, 3));
        assert_eq!(ai.holds, vec![IVec3::new(1, 0, 3), IVec3::new(1, 0, 2)], "gives up what it left behind");
        assert!(ai.next_junction(&map).is_empty());
    }
}
