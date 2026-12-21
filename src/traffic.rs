//! AI drivers. Each one plans a short route of road cells (mostly straight on, random turns,
//! U-turns only at dead ends), turns it into a path along the right-hand lanes with arcs for
//! the turns, and follows that path with pure pursuit. It slows for the arcs before reaching
//! them, keeps its distance to whatever is ahead in the lane, waits at junctions until it may
//! claim them, and gets back onto a lane when it has been pushed off.

use crate::common::{Car, Dead, Driving, PERSON_RADIUS, Pedals, Pedestrian, Player, Rng, Sinking, forward, right};
use crate::defs::Handling;
use crate::editor::MapRes;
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
}

/// A turn in a few moves (three-point turn): the road is too narrow for a loop.
struct KTurn {
    /// Heading when it began, and when this move began.
    from: f32,
    move_from: f32,
    reverse: bool,
    /// Seconds into this move, and seconds not moving.
    time: f32,
    still: f32,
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
        CarAi { came, route: VecDeque::new(), holds: Vec::new(), stuck: 0.0, backing_up: 0.0, waiting: 0.0, standoff: 0.0, kturn: None, blocked: 0.0, dodge: None }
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
    let map = &map.map;
    let dt = time.delta_secs();
    let mut obstacles: Vec<Obstacle> = cars
        .iter()
        .map(|(e, c, ai)| {
            let f = forward(c.heading) * (c.half.x - c.half.y).max(0.0);
            let p = c.pos.xz();
            Obstacle { entity: e, circles: vec![p + f, p, p - f], radius: c.half.y, vel: c.vel, heading: Some(c.heading), traffic: ai.is_some() }
        })
        .collect();
    let mut people: Vec<(Entity, Vec2)> = pedestrians.iter().map(|(e, p)| (e, p.pos.xz())).collect();
    if driving.0.is_none() {
        people.push((player.0, player.1.pos.xz()));
    }
    obstacles.extend(people.iter().map(|&(e, p)| Obstacle { entity: e, circles: vec![p], radius: PERSON_RADIUS, vel: Vec2::ZERO, heading: None, traffic: false }));
    // who holds which junction
    let mut held: HashMap<IVec3, Entity> = HashMap::new();
    for (e, _, ai) in &cars {
        for &cell in ai.iter().flat_map(|ai| ai.holds.iter()) {
            if is_junction(map, cell) {
                held.insert(cell, e);
            }
        }
    }

    for (e, mut c, ai) in &mut cars {
        let Some(mut ai) = ai else { continue };
        let h = c.handling;
        let pos = c.pos.xz();
        let (fwd, speed) = (forward(c.heading), c.speed());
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

        // dead end: turn round in a few moves, then take the lane back
        if ai.kturn.is_none()
            && let Some(&(cell, d)) = ai.route.front()
            && d == ai.came.rotated(2)
            && (pos - centre(cell)).dot(forward(heading_of(ai.came))) > -KTURN_START
            && fwd.dot(forward(heading_of(ai.came))) > 0.7
        {
            ai.kturn = Some(KTurn { from: c.heading, move_from: c.heading, reverse: false, time: 0.0, still: 0.0 });
        }
        if let Some(k) = &mut ai.kturn {
            // left is anticlockwise: heading goes down
            if wrap(k.from - c.heading) > KTURN_DONE {
                ai.kturn = None;
                ai.attach(map, c.pos, c.heading);
                ai.extend(map, &mut rng);
            } else {
                k.time += dt;
                k.still = if speed.abs() < 0.05 { k.still + dt } else { 0.0 };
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
            let at = obstacles.iter().find(|o| o.entity == *dodged).and_then(|o| path.beside(o.circles[0], near.s - 1.0, near.s + FOLLOW_AHEAD, 0.6));
            match at {
                Some((s, _)) if *left > 0.0 && s > near.s - c.half.x - 0.3 => {
                    path.shift(s, DODGE_BY);
                    near = path.nearest(pos, c.heading);
                }
                _ => ai.dodge = None,
            }
        }

        // pure pursuit: steer onto the arc from the rear axle through a point ahead on the path
        let rear = pos - fwd * h.wheelbase / 2.0;
        let to = path.at(near.s + LOOK_MIN + LOOK_TIME * speed.abs()) - rear;
        let alpha = wrap(to.x.atan2(-to.y) - c.heading);
        let wheel = (2.0 * h.wheelbase * alpha.sin() / to.length().max(0.05)).atan();
        let steer = (wheel * (1.0 + speed.abs() * h.steer_falloff) / h.max_steer).clamp(-1.0, 1.0);

        // speed: the arcs ahead, then whatever is in the lane
        let mut target = path.speed_limit(near.s, cruise);
        let mut nose_to_nose = false;
        let mut blocker = None;
        let dodged = ai.dodge.map(|d| d.0);
        for o in obstacles.iter().filter(|o| o.entity != e && Some(o.entity) != dodged) {
            for &p in &o.circles {
                let Some((s, dir)) = path.beside(p, near.s, near.s + FOLLOW_AHEAD, c.half.y + o.radius + LANE_CLEAR) else { continue };
                let v = follow_speed(s - near.s - c.half.x - o.radius, o.vel.dot(dir));
                if v < target {
                    target = v;
                    blocker = Some((o, v));
                    nose_to_nose = o.heading.is_some_and(|oh| forward(oh).dot(dir) < -0.5);
                }
            }
        }

        // junctions: claim the next one (and its crossings) in good time, or stop before it
        let next = ai.next_junction(map);
        if let Some(&first) = next.first()
            && let Some(i) = (0..path.pts.len()).find(|&i| path.s[i] >= near.s && in_cell(path.pts[i], first))
        {
            let dist = path.s[i] - near.s;
            if dist < speed * speed / (2.0 * DECEL) + CLAIM_AHEAD {
                let taken = next.iter().any(|cell| held.get(cell).is_some_and(|&o| o != e));
                let people_on = next.iter().any(|&cell| is_crossing(map, cell) && people.iter().any(|&(_, p)| in_cell(p, cell)));
                if (taken || people_on) && ai.waiting < JUNCTION_PATIENCE {
                    ai.waiting += dt;
                    target = target.min(follow_speed(dist - c.half.x, 0.0));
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
        let stuck_behind = blocker.filter(|&(o, v)| !o.traffic && o.vel.length() < 0.1 && v < 0.05 && speed.abs() < 0.1).map(|(o, _)| o);
        ai.blocked = if stuck_behind.is_some() { ai.blocked + dt } else { 0.0 };
        if let Some(o) = stuck_behind
            && ai.blocked > DODGE_AFTER
        {
            (ai.blocked, ai.dodge) = (0.0, Some((o.entity, DODGE_TIME)));
        }

        let mut throttle = if target == 0.0 && speed < 0.05 { 0.0 } else { ((target - speed) * 1.5).clamp(-1.0, 1.0) };
        if speed < 0.1 {
            throttle = throttle.max(0.0); // braking at a standstill would reverse
        }

        // wedged against something that isn't traffic, or nose to nose with an oncoming car:
        // back up with the wheels the other way, which swings the nose towards the path
        ai.stuck = if throttle > 0.3 && speed.abs() < 0.1 { ai.stuck + dt } else { 0.0 };
        ai.standoff = if nose_to_nose && speed.abs() < 0.1 { ai.standoff + dt } else { 0.0 };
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
