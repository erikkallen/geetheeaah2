//! AI drivers, kept simple. Every road cell has two lanes, the right-hand side in each
//! direction, and a car follows its lane. Entering a cell with more than one exit (its `flow`,
//! `Map::exits`) it picks one at random, straight on, left or right, and follows a fixed arc
//! into the new lane; only at a dead end does it turn round, in a few moves. It brakes for
//! whatever is ahead in its lane, waits while another car is in the junction ahead, and passes
//! something in its lane that doesn't move off (a wreck, a parked car, the player) by the
//! other lane.
//!
//! A driver with a `pace` races (races.rs): faster, past the places of its `course`, through red
//! lights, and past slower traffic as soon as the other lane is free.
//!
//! `keep_traffic` keeps a lively number of these drivers around the player wherever they are,
//! as pedestrians.rs `keep_crowd` does for people: far frozen ones move to the area's edge, out
//! of view, and new ones come in there only when none are spare. Numbers:
//! assets/defs/traffic.json.

use crate::car_lights::Indicate;
use crate::common::{Car, Dead, Driving, PERSON_RADIUS, Pedals, Pedestrian, Player, Rng, Sinking, SpawnSettings, forward, right};
use crate::defs::Handling;
use crate::editor::MapRes;
use crate::grid::Grid;
use crate::levels::Level;
use crate::map::{Dir, Map};
use crate::schedule::Stage;
use crate::newyork::{Lamp, Signals};
use crate::sim_area::{Frozen, SimArea};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub struct TrafficPlugin;

impl Plugin for TrafficPlugin {
    fn build(&self, app: &mut App) {
        let defs = TrafficDefs::load(crate::defs::DEFS_DIR).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs).init_resource::<crate::camera::View>().add_systems(Update, (keep_traffic, traffic).chain().in_set(Stage::Ai));
    }
}

/// The "traffic" section of assets/defs/traffic.json (its own section: defs.rs skips it).
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct TrafficDefs {
    /// Moving AI cars kept in the simulated area...
    pub target: usize,
    /// ...but no more than one per this many road cells in it, so a small island doesn't jam.
    pub cells_per_car: usize,
    /// Moved and new ones appear at least this far (cells) from the player: out of view.
    pub unseen: f32,
    /// New ones: sprite and how often, relative to the others. No police or ambulances: they
    /// have their own dispatch.
    mix: BTreeMap<String, u32>,
}

impl TrafficDefs {
    fn load(dir: &str) -> Result<TrafficDefs, String> {
        let file = format!("{dir}/traffic.json");
        let text = crate::files::read(&file).map_err(|e| format!("{file}: {e}"))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_value(doc["traffic"].clone()).map_err(|e| format!("{file}: traffic: {e}"))
    }

    /// A sprite from the level's mix, by weight.
    fn pick<'a>(&'a self, level: &'a Level, rng: &mut Rng) -> &'a str {
        let mix = if level.traffic.is_empty() { &self.mix } else { &level.traffic };
        let mut n = rng.pick(mix.values().sum::<u32>() as usize) as u32;
        for (sprite, &w) in mix {
            if n < w {
                return sprite;
            }
            n -= w;
        }
        unreachable!("mix is empty")
    }
}

/// Road cells a car can start on, per chunk: straight on (no junction), open sky above.
/// Rebuilt when the map changes.
#[derive(Default)]
struct RoadCells {
    generation: Option<u64>,
    cells: HashMap<(i32, i32), Vec<IVec3>>,
}

impl RoadCells {
    fn update(&mut self, map: &MapRes) {
        if self.generation == Some(map.generation) {
            return;
        }
        let m = &map.map;
        self.generation = Some(map.generation);
        self.cells.clear();
        for &[x, y, z] in m.blocks.keys() {
            let cell = IVec3::new(x, y, z);
            if !m.exits(cell).is_empty() && !is_junction(m, cell) && !m.blocks.contains_key(&[x, y + 1, z]) {
                self.cells.entry(crate::map::chunk_of(x, z)).or_default().push(cell);
            }
        }
        for v in self.cells.values_mut() {
            v.sort_by_key(|c| (c.x, c.z, c.y)); // the same every run, whatever the hash order
        }
    }
}

/// Keeps `TrafficDefs::target` AI cars (not police or ambulances) moving in the simulated area,
/// fewer on few roads, when `SpawnSettings::traffic` is on: when there are too few, far frozen
/// ones move to road cells in the outer chunks of the area, out of view, facing in along their
/// lane; only when none are spare are new ones made. The first time anywhere in the area (still
/// out of view). Never moved: parked cars and wrecks (no driver), police, ambulances, anyone
/// heading somewhere, the player's car and the mission's (a taxi on a fare, a stolen car).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn keep_traffic(
    mut commands: Commands,
    settings: Option<Res<SpawnSettings>>,
    (defs, level, view): (Res<TrafficDefs>, Res<Level>, Res<crate::camera::View>),
    area: Option<Res<SimArea>>,
    map: Res<MapRes>,
    mut roads: Local<RoadCells>,
    mut filled: Local<bool>,
    mut rng: ResMut<Rng>,
    player: Single<Ref<Player>>,
    driving: Res<Driving>,
    missions: Option<Res<crate::missions::Missions>>,
    mut cars: Query<(Entity, &mut Car, Option<&mut CarAi>, &mut Transform, Has<Frozen>, Has<crate::police::Police>, Has<crate::ambulance::Ambulance>)>,
) {
    if player.is_added() {
        *filled = false; // play just started, maybe in another level
    }
    let (Some(area), true) = (area, settings.is_some_and(|s| s.traffic)) else { return };
    roads.update(&map);
    let side = 2 * area.chunks + 1;
    let chunks = (0..side * side).map(|i| (area.centre.x + i % side - area.chunks, area.centre.y + i / side - area.chunks));
    let road_cells: usize = chunks.clone().map(|c| roads.cells.get(&c).map_or(0, Vec::len)).sum();
    let target = defs.target.min(road_cells / defs.cells_per_car.max(1));
    let traffic = |ai: Option<&CarAi>, police: bool, ambulance: bool| ai.is_some_and(|ai| ai.dest.is_none() && !ai.leave_area) && !police && !ambulance;
    let here = cars.iter().filter(|(_, c, ai, _, frozen, police, amb)| !frozen && area.contains(c.pos.xz()) && traffic(ai.as_deref(), *police, *amb)).count();
    if here >= target {
        return;
    }
    let at = driving.0.and_then(|e| cars.get(e).ok()).map_or(player.pos, |c| c.1.pos).xz();
    let first = !*filled;
    *filled = true;
    let mission_car = missions.and_then(|m| Some(m.run.as_ref()?.car?.0));
    let mut spares: Vec<Entity> = cars
        .iter()
        .filter(|(e, c, ai, _, frozen, police, amb)| *frozen && traffic(ai.as_deref(), *police, *amb) && Some(*e) != mission_car && Some(*e) != driving.0 && c.pos.xz().distance(at) > defs.unseen)
        .map(|c| c.0)
        .collect();
    let mut taken: Vec<Vec2> = cars.iter().map(|c| c.1.pos.xz()).collect();
    let (n, chunks): (usize, Vec<(i32, i32)>) = (target - here, chunks.filter(|&c| first || c != (area.centre.x, area.centre.y)).collect());
    let mut placed = 0;
    // ponytail: random tries, a few per car; an edge with little road fills over a few frames
    for _ in 0..n * 8 {
        if placed == n {
            break;
        }
        let Some(cells) = roads.cells.get(&chunks[rng.pick(chunks.len())]) else { continue };
        let cell = cells[rng.pick(cells.len())];
        let mid = centre(cell);
        // along the lane that heads most towards the player: into the area
        let Some(d) = map.map.exits(cell).into_iter().max_by(|a, b| (forward(heading_of(*a)).dot(at - mid)).total_cmp(&forward(heading_of(*b)).dot(at - mid))) else { continue };
        let heading = heading_of(d);
        let p = mid + right(heading) * LANE;
        if p.distance(at) < defs.unseen || view.shows(at, p) || taken.iter().any(|q| q.distance(p) < 1.0) {
            continue; // in view, or something is there
        }
        taken.push(p);
        let pos = Vec3::new(p.x, cell.y as f32 + 1.0, p.y);
        match spares.pop() {
            Some(e) => {
                let (_, mut c, ai, mut t, ..) = cars.get_mut(e).unwrap();
                (c.pos, c.heading, c.vel, c.steer, c.input) = (pos, heading, Vec2::ZERO, 0.0, Pedals::default());
                *ai.unwrap() = CarAi::new(pos, heading);
                *t = crate::sprite::transform(pos, heading, crate::shapes::CAR_LIFT); // sim_area.rs wakes it next frame
            }
            None => {
                let sprite = defs.pick(&level, &mut rng).to_string();
                crate::vehicles::spawn_car(&mut commands, crate::map::CarSpawn { pos: pos.into(), angle: heading, sprite, parked: false, driver: false });
            }
        }
        placed += 1;
    }
}

/// Drive on the right: lane centre this far from the road's middle.
pub(crate) const LANE: f32 = 0.19;
const CRUISE_SPEED: f32 = 1.27;
/// Turn arcs have this radius, unless the vehicle can't turn that tight (`turn_radius`). Up to
/// about 1.06 a right turn stays off the sidewalk corner.
const TURN_RADIUS: f32 = 0.75;
/// Share of full lock an arc may need at its speed; the rest is left for corrections.
const STEER_BUDGET: f32 = 0.95;
/// AI drivers may steer this much further than the player's full lock (`Pedals::steer` past 1:
/// vehicles.rs takes it as it is), so they get round corners and back into their lane quicker
/// and don't jam.
const AI_LOCK: f32 = 1.4;
/// Sideways acceleration allowed in an arc.
const CORNER_GRIP: f32 = 2.0;
const MIN_CORNER_SPEED: f32 = 0.5;
/// Dead ends: arrive this slowly, start turning round this far before the cell's centre, at
/// this speed, back and forth, changing direction after this much of a turn (or at the road's
/// edge, or when not moving for `KTURN_STILL` s), until turned `KTURN_DONE` round. Not done
/// after `KTURN_GIVE_UP` s: take whichever lane it faces.
const UTURN_SPEED: f32 = 0.6;
const KTURN_START: f32 = 0.25;
const KTURN_SPEED: f32 = 0.5;
const KTURN_PHASE: f32 = 1.4;
const KTURN_DONE: f32 = 2.7;
const KTURN_STILL: f32 = 0.5;
const KTURN_GIVE_UP: f32 = 20.0;
/// Path points this far apart.
const SAMPLE: f32 = 0.1;
/// Route cells planned: the one it is in and the next three.
const ROUTE_LEN: usize = 4;
/// Comfortable braking: for arcs, junctions and the car in front.
pub(crate) const DECEL: f32 = 2.5;
/// Pure pursuit aims this far along the path, plus this many seconds of travel.
const LOOK_MIN: f32 = 0.25;
const LOOK_TIME: f32 = 0.18;
/// Further than this from the path: knocked off it, take the nearest lane again.
const OFF_PATH: f32 = 0.8;
/// Look this far along the path for something in the lane.
const FOLLOW_AHEAD: f32 = 2.5;
/// Something is in the lane when within half our width, its own size and this of the path.
/// The other lane is 0.38 away, so oncoming traffic doesn't count.
const LANE_CLEAR: f32 = 0.08;
/// Bumper to bumper, stopped behind something.
const MIN_GAP: f32 = 0.15;
/// Claim a junction when it is this far beyond the stopping distance.
const CLAIM_AHEAD: f32 = 0.6;
/// At a red light the driver aims to stop the nose this far before the junction's cell; it rolls
/// on about 0.2, up to the crosswalk (0.33 to 0.72 from the cell).
const STOP_LINE: f32 = 1.0;
/// Waiting for a junction this long (whatever is in it is stuck there): go anyway.
const JUNCTION_PATIENCE: f32 = 6.0;
/// Throttle on but not moving (against a curb) for this long: back up for `BACK_UP_TIME`.
const STUCK_TIME: f32 = 1.2;
const BACK_UP_TIME: f32 = 0.8;
/// Stopped behind something standing still this long (an AI car: `PASS_TRAFFIC_AFTER`, it
/// is stuck too): pass it in the other lane, for at most `PASS_TIME`.
const PASS_AFTER: f32 = 3.0;
const PASS_TRAFFIC_AFTER: f32 = 10.0;
const PASS_TIME: f32 = 6.0;
/// A racer passes what goes slower than this share of its pace, with this much of the other lane
/// free; it waits this long for a busy junction.
const PASS_SLOWER: f32 = 0.8;
const PASS_FREE: f32 = 4.0;
const RACER_PATIENCE: f32 = 1.0;
/// Back in the lane once this far (plus half its length) past it.
const PASS_CLEAR: f32 = 0.75;
/// Indicators go on for a turn this many road cells ahead.
const SIGNAL_AHEAD: usize = 2;

/// An AI driver: the cells ahead and the junctions it holds.
#[derive(Component)]
pub struct CarAi {
    /// Direction it travels into the first route cell.
    came: Dir,
    /// The cells ahead, the first one the car is in, each with the direction it leaves it in.
    route: VecDeque<(IVec3, Dir)>,
    /// Junction cells it has claimed and not left yet.
    holds: Vec<IVec3>,
    /// Seconds waiting at a junction; stopped behind something standing still.
    waiting: f32,
    blocked: f32,
    /// Passing something in the other lane: what, where it stands, seconds left.
    passing: Option<(Entity, Vec2, f32)>,
    /// Seconds pressing the throttle without getting anywhere; seconds of backing up left.
    stuck: f32,
    backing_up: f32,
    kturn: Option<KTurn>,
    /// Where it was last frame, and how fast it really moved since: a car pushing against
    /// another keeps its speed (`Car::vel`) without getting anywhere.
    was: Vec2,
    moving: f32,
    /// Heading somewhere instead of wandering (ambulance.rs): the exits that get it there
    /// soonest, and a stop in that cell.
    pub dest: Option<Destination>,
    /// Where it goes on to from there without stopping, one after the other.
    pub course: VecDeque<Destination>,
    /// Racing at this speed (cells/s), or its car's top speed.
    pub pace: Option<f32>,
    /// Free to drive out of the simulation area (no turning round at its edge, `choose`).
    pub leave_area: bool,
    /// Doesn't stop for traffic lights: an ambulance on a call, someone getting away.
    pub rush: bool,
    /// Its indicators (`turn_signal`); vehicles.rs puts them on the lamps.
    pub signal: Indicate,
}

impl CarAi {
    /// Whether this driver (of car `e`) sounds the horn now: held up by someone or something in the
    /// road, not by a traffic light or a road block. Some have less patience than others.
    pub fn honks(&self, e: Entity) -> bool {
        honk(self.blocked - 1.0 - (e.index_u32() % 8) as f32 * 0.15)
    }

    /// Road cells still to drive to the end of its course, for a car at `pos`; 0: it's there.
    pub fn to_go(&self, pos: Vec3) -> Option<u32> {
        let Some(dest) = &self.dest else { return Some(0) };
        let mut left = dest.distance(cell_of(pos))?;
        let mut from = dest.cell;
        for next in &self.course {
            left += next.distance(from)?;
            from = next.cell;
        }
        Some(left)
    }

    /// Put down at `pos` facing `heading`, it goes on to where it was going.
    pub fn restart(&mut self, pos: Vec3, heading: f32) {
        let new = CarAi::new(pos, heading);
        let old = std::mem::replace(self, new);
        (self.dest, self.course, self.pace, self.leave_area, self.rush) = (old.dest, old.course, old.pace, old.leave_area, old.rush);
    }

    /// The straight road cells ahead on its route, with the way it drives through them.
    pub fn straight_ahead(&self, map: &Map) -> impl Iterator<Item = (Vec3, f32)> {
        let straight = |&&(c, _): &&(IVec3, Dir)| !is_junction(map, c);
        self.route.iter().skip(1).filter(straight).map(|&(c, d)| lane_spot(c, heading_of(d))).collect::<Vec<_>>().into_iter()
    }
}

/// A short beep and a longer one, every 4 seconds, `t` seconds after losing patience.
fn honk(t: f32) -> bool {
    t >= 0.0 && matches!(t % 4.0, 0.0..0.12 | 0.24..0.8)
}

/// Where a driver is heading: a road cell, and how many cells from it every road cell that leads
/// there is, the way traffic may drive (`Map::exits`).
#[derive(Clone)]
pub struct Destination {
    pub cell: IVec3,
    dist: HashMap<IVec3, u32>,
}

impl Destination {
    /// Searches back from `cell` over the road cells `keep` allows.
    pub fn new(map: &Map, cell: IVec3, keep: impl Fn(IVec3) -> bool) -> Destination {
        let mut dist = HashMap::from([(cell, 0)]);
        let mut queue = VecDeque::from([cell]);
        while let Some(c) = queue.pop_front() {
            let n = dist[&c] + 1;
            for d in Dir::ALL {
                let from = c - d.step();
                if !dist.contains_key(&from) && keep(from) && map.exits(from).contains(&d) {
                    dist.insert(from, n);
                    queue.push_back(from);
                }
            }
        }
        Destination { cell, dist }
    }

    /// Road cells from `from` to it, if it leads there.
    pub fn distance(&self, from: IVec3) -> Option<u32> {
        self.dist.get(&from).copied()
    }

    /// Every cell that leads there, with its distance.
    pub fn cells(&self) -> impl Iterator<Item = (IVec3, u32)> + '_ {
        self.dist.iter().map(|(&c, &n)| (c, n))
    }

    /// The way out of road `cell` (come in going `came`) that leads there soonest: never back
    /// the way it came but at a dead end. None if none leads there.
    fn exit(&self, map: &Map, cell: IVec3, came: Dir) -> Option<Dir> {
        let exits = map.exits(cell);
        let ok = |d: &Dir| *d != came.rotated(2) || exits.len() == 1;
        exits.iter().copied().filter(ok).filter_map(|d| Some((self.distance(cell + d.step())?, d))).min_by_key(|x| x.0).map(|x| x.1)
    }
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

/// In the middle of road `cell`'s lane going `heading`.
fn lane_spot(cell: IVec3, heading: f32) -> (Vec3, f32) {
    let p = centre(cell) + right(heading) * LANE;
    (Vec3::new(p.x, cell.y as f32 + 1.0, p.y), heading)
}

fn heading_of(d: Dir) -> f32 {
    d as usize as f32 * FRAC_PI_2
}

/// Angle difference wrapped to -PI..PI.
fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// The road cell under a car standing at `pos`.
pub(crate) fn cell_of(pos: Vec3) -> IVec3 {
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
/// and dead ends. One car at a time.
pub(crate) fn is_junction(map: &Map, cell: IVec3) -> bool {
    let roads: Vec<Dir> = Dir::ALL.into_iter().filter(|d| map.is_road(cell + d.step())).collect();
    map.is_road(cell) && (roads.len() != 2 || roads[0].rotated(2) != roads[1])
}

/// The arc radius a vehicle turns at junctions: `TURN_RADIUS`, or as tight as it can still
/// turn at `MIN_CORNER_SPEED` within `STEER_BUDGET` of its lock.
fn turn_radius(h: &Handling) -> f32 {
    let lock = STEER_BUDGET * AI_LOCK * h.max_steer / (1.0 + MIN_CORNER_SPEED * h.steer_falloff);
    TURN_RADIUS.max(h.wheelbase / lock.tan())
}

/// How fast a vehicle can take an arc of `radius`: full lock shrinks with speed, so a tight
/// arc needs a slow car; and it shouldn't slide.
fn corner_speed(h: &Handling, radius: f32) -> f32 {
    let need = (h.wheelbase / radius).atan();
    let by_steer = (STEER_BUDGET * AI_LOCK * h.max_steer / need - 1.0) / h.steer_falloff;
    by_steer.min((CORNER_GRIP * radius).sqrt()).clamp(MIN_CORNER_SPEED, CRUISE_SPEED)
}

/// Which way to leave road `cell` when coming in going `came`: one of its exits at random
/// (straight on, left or right), back the way it came only at a dead end. Not out of the
/// simulation `area` while there is another way (sim_area.rs: no traffic comes in from out
/// there); with no other way, it turns round just before the edge (`EDGE_TURN`) rather than
/// drive out and freeze there.
// ponytail: roads on one level only; ramps between road levels need neighbours at +-1
fn choose(map: &Map, cell: IVec3, came: Dir, area: Option<&SimArea>, rng: &mut Rng) -> Option<Dir> {
    let back = came.rotated(2);
    let exits = map.exits(cell);
    let options: Vec<Dir> = exits.iter().copied().filter(|&d| d != back).collect();
    let out = |d: Dir| area.and_then(|a| leads_out(map, a, cell, d));
    let staying: Vec<Dir> = options.iter().copied().filter(|&d| out(d).is_none()).collect();
    let at_edge = options.iter().all(|&d| out(d).is_some_and(|n| n <= EDGE_TURN));
    let options = if !staying.is_empty() { staying } else if at_edge { Vec::new() } else { options };
    if options.is_empty() { exits.contains(&back).then_some(back) } else { Some(options[rng.pick(options.len())]) }
}

/// Every way on leaves the simulation area this many cells (or fewer) past a cell: turn round
/// there.
const EDGE_TURN: usize = 1;

/// How many road cells past `cell` going `d` the road leaves `area` (0: the next cell is out),
/// if it does before it comes to a junction.
fn leads_out(map: &Map, area: &SimArea, mut cell: IVec3, mut d: Dir) -> Option<usize> {
    for n in 0..crate::map::CHUNK as usize {
        cell += d.step();
        if !area.contains_cell(cell.x, cell.z) {
            return Some(n);
        }
        let ahead: Vec<Dir> = map.exits(cell).into_iter().filter(|&e| e != d.rotated(2)).collect();
        let [only] = ahead[..] else { return None };
        d = only;
    }
    None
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

    /// The path for a route along the lane `lane` right of each road's middle (`LANE`, or
    /// `-LANE` when passing), joined by arcs where it turns. Starts a cell before the route's
    /// first cell, since a turn's arc may begin there.
    fn new(came: Dir, route: &VecDeque<(IVec3, Dir)>, h: &Handling, lane: f32) -> Path {
        // ponytail: room for a straight route without growing; arcs may still grow it
        let n = (route.len() + 2) * (1.0 / SAMPLE) as usize;
        let mut path = Path { pts: Vec::with_capacity(n), limit: Vec::with_capacity(n), s: Vec::with_capacity(n) };
        let Some(&(first, _)) = route.front() else { return path };
        // how fast a driver goes at most is up to `traffic`
        let cruise = h.max_speed;
        path.push(centre(first) - forward(heading_of(came)) * 1.5 + right(heading_of(came)) * lane, cruise);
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
                    path.line_to(c - f_in * 0.5 + r_in * lane, cruise);
                    path.line_to(c + r_in * lane, limit);
                    path.line_to(c - r_in * lane, limit);
                    path.line_to(c - f_in * 0.5 - r_in * lane, cruise);
                }
                turn => {
                    // where the two lanes cross; the arc touches both, starting no further
                    // back than where the last bend ended
                    let corner = c + (r_in + r_out) * lane;
                    let radius = turn_radius(h).min(path.pts.last().unwrap().distance(corner));
                    let (side, sweep) = if turn == 1 { (r_in, FRAC_PI_2) } else { (-r_in, -FRAC_PI_2) };
                    path.line_to(corner - f_in * radius, cruise);
                    path.arc(corner - f_in * radius + side * radius, sweep, corner_speed(h, radius));
                }
            }
            d_in = d_out;
        }
        let &(last, d) = route.back().unwrap();
        path.line_to(centre(last) + forward(heading_of(d)) * 0.5 + right(heading_of(d)) * lane, cruise);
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
        // `s` only grows along the path: the points from `from` to `to` are one run
        let (lo, hi) = (self.s.partition_point(|&x| x < from), self.s.partition_point(|&x| x <= to));
        (lo..hi)
            .map(|i| (i, self.pts[i].distance(p)))
            .filter(|&(_, d)| d < width)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| (self.s[i], self.dir(i)))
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
    /// For a car facing `heading`. It picks up the nearest lane on its first frame.
    pub fn new(_pos: Vec3, heading: f32) -> CarAi {
        let came = Dir::ALL[((heading / FRAC_PI_2).round() as i32).rem_euclid(4) as usize];
        CarAi { came, route: VecDeque::new(), holds: Vec::new(), waiting: 0.0, blocked: 0.0, passing: None, stuck: 0.0, backing_up: 0.0, kturn: None, was: Vec2::NAN, moving: 0.0, dest: None, course: VecDeque::new(), pace: None, leave_area: false, rush: false, signal: Indicate::Off }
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
        self.passing = None;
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
    fn extend(&mut self, map: &Map, area: Option<&SimArea>, rng: &mut Rng) {
        while self.route.len() < ROUTE_LEN {
            let Some(&(cell, d)) = self.route.back() else { return };
            let next = cell + d.step();
            // through a place of its course: on to the one after it
            if !self.course.is_empty() && self.dest.as_ref().is_some_and(|dest| dest.cell == next) {
                self.dest = self.course.pop_front();
            }
            let toward = self.dest.as_ref().and_then(|dest| dest.exit(map, next, d));
            let area = area.filter(|_| !self.leave_area);
            let Some(out) = toward.or_else(|| choose(map, next, d, area, rng)) else { return };
            self.route.push_back((next, out));
        }
    }

    /// The side to blink for: the turn it takes at the next place where roads meet, from
    /// `SIGNAL_AHEAD` cells before it until it's out of it. Not for a bend, there is nothing to
    /// choose; turning round goes to the left.
    fn turn_signal(&self, map: &Map) -> Indicate {
        let mut came = self.came;
        for &(cell, out) in self.route.iter().take(SIGNAL_AHEAD + 1) {
            let turn = (out as i32 - came as i32).rem_euclid(4);
            if turn == 2 {
                return Indicate::Left;
            }
            if Dir::ALL.into_iter().filter(|d| map.is_road(cell + d.step())).count() > 2 {
                return [Indicate::Off, Indicate::Right, Indicate::Off, Indicate::Left][turn as usize];
            }
            came = out;
        }
        Indicate::Off
    }

    /// The next traffic light on its route: the junction, and whether it comes from north or south.
    fn next_light(&self, signals: &Signals, now: f32) -> Option<(IVec3, Lamp)> {
        let ways = std::iter::once(self.came).chain(self.route.iter().map(|r| r.1));
        let mut ahead = self.route.iter().zip(ways).skip(1).filter(|((c, _), _)| !self.holds.contains(c));
        ahead.find_map(|(&(c, _), way)| Some((c, signals.lamp(c, matches!(way, Dir::North | Dir::South), now)?)))
    }

    /// The next junction ahead it doesn't hold yet.
    fn next_junction(&self, map: &Map) -> Option<IVec3> {
        self.route.iter().skip(1).map(|r| r.0).find(|&c| is_junction(map, c) && !self.holds.contains(&c))
    }
}

/// Something to keep clear of: circles along it, how it moves.
struct Obstacle {
    entity: Entity,
    circles: Vec<Vec2>,
    radius: f32,
    vel: Vec2,
    /// An AI car: traffic, it will move on by itself.
    traffic: bool,
}

/// Everything to keep clear of, in a grid by the middle circle, which none of the circles
/// (with its radius) is more than `reach` from.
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

/// AI drivers press the pedals: steer along the lane, keep to the speed the arcs, the
/// traffic ahead and the junctions allow, pass what stands in the way, and get unstuck.
fn traffic(
    time: Res<Time>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    driving: Res<Driving>,
    player: Single<(Entity, &Player)>,
    pedestrians: Query<(Entity, &Pedestrian), Without<Dead>>,
    mut cars: Query<(Entity, &mut Car, Option<&mut CarAi>), Without<Sinking>>,
    frozen: Query<(), With<Frozen>>,
    area: Option<Res<SimArea>>,
    barriers: Query<(Entity, &crate::roadblocks::Barrier)>,
    signals: Option<Res<Signals>>,
) {
    let area = area.as_deref();
    let map = &map.map;
    let dt = time.delta_secs();
    let mut list: Vec<Obstacle> = cars
        .iter()
        .map(|(e, c, ai)| {
            let f = forward(c.heading) * (c.half.x - c.half.y).max(0.0);
            let p = c.pos.xz();
            Obstacle { entity: e, circles: vec![p + f, p, p - f], radius: c.half.y, vel: c.vel, traffic: ai.is_some() }
        })
        .collect();
    let on_foot = driving.0.is_none().then(|| (player.0, player.1.pos.xz()));
    let people = pedestrians.iter().map(|(e, p)| (e, p.pos.xz())).chain(on_foot);
    list.extend(people.map(|(e, p)| Obstacle { entity: e, circles: vec![p], radius: PERSON_RADIUS, vel: Vec2::ZERO, traffic: false }));
    list.extend(barriers.iter().map(|(e, b)| Obstacle { entity: e, circles: vec![b.at], radius: crate::roadblocks::KEEP_OFF, vel: Vec2::ZERO, traffic: false }));
    let obstacles = Obstacles::new(list);
    // who holds which junction, and which cars are in one
    let mut held: HashMap<IVec3, Entity> = HashMap::new();
    let mut inside: HashMap<IVec3, Vec<Entity>> = HashMap::new();
    for (e, c, ai) in &cars {
        for &cell in ai.iter().flat_map(|ai| ai.holds.iter()) {
            held.insert(cell, e);
        }
        let cell = cell_of(c.pos);
        if is_junction(map, cell) {
            inside.entry(cell).or_default().push(e);
        }
    }

    for (e, mut c, ai) in &mut cars {
        let Some(mut ai) = ai.filter(|_| !frozen.contains(e)) else { continue };
        let moved = c.pos.xz().distance(ai.was);
        (ai.was, ai.moving) = (c.pos.xz(), if moved.is_nan() { 0.0 } else { moved / dt.max(1e-4) });
        let moving = ai.moving;
        let (h, pos) = (c.handling, c.pos.xz());
        // no faster than it really moves (pushing against a car it keeps its speed)
        let (fwd, speed) = (forward(c.heading), c.speed().clamp(-moving, moving));
        let cruise = ai.pace.unwrap_or(CRUISE_SPEED).min(h.max_speed);

        // over the finish: on it goes, out of the way of the next one
        if ai.pace.is_some() && ai.course.is_empty() && ai.dest.as_ref().is_some_and(|d| d.cell == cell_of(c.pos)) {
            ai.dest = None;
        }

        // the route, and where the car is on it
        ai.advance(cell_of(c.pos));
        ai.extend(map, area, &mut rng);
        let lane = if ai.passing.is_some() { -LANE } else { LANE };
        let mut path = Path::new(ai.came, &ai.route, &h, lane);
        let mut near = path.nearest(pos, c.heading);
        if near.off > OFF_PATH {
            ai.attach(map, c.pos, c.heading);
            ai.extend(map, area, &mut rng);
            path = Path::new(ai.came, &ai.route, &h, LANE);
            near = path.nearest(pos, c.heading);
        }
        ai.signal = ai.turn_signal(map);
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
            ai.kturn = Some(KTurn { from: c.heading, move_from: c.heading, reverse: false, time: 0.0, still: 0.0, total: 0.0 });
        }
        if let Some(k) = &mut ai.kturn {
            if wrap(k.from - c.heading) > KTURN_DONE || k.total > KTURN_GIVE_UP {
                ai.kturn = None;
                ai.attach(map, c.pos, c.heading);
                ai.extend(map, area, &mut rng);
            } else {
                (k.time, k.total) = (k.time + dt, k.total + dt);
                k.still = if moving < 0.05 { k.still + dt } else { 0.0 };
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

        // passing: back into the lane once past it
        let racing = ai.pace.is_some();
        if let Some((passed, at, left)) = &mut ai.passing {
            *left -= dt;
            if racing
                && let Some(o) = obstacles.list.iter().find(|o| o.entity == *passed)
            {
                *at = o.circles[o.circles.len() / 2]; // it drives on meanwhile
            }
            if *left <= 0.0 || (*at - pos).dot(fwd) < -(c.half.x + PASS_CLEAR) {
                ai.passing = None;
            }
        }

        let (steer, alpha) = pursue(&path, &near, &c);
        let (mut target, blocker) = traffic_ahead(&path, &near, &c, e, &obstacles, ai.passing.map(|p| p.0), FOLLOW_AHEAD, path.speed_limit(near.s, cruise));
        if let (Some(_), Some((o, _))) = (ai.pace, blocker) {
            let f = forward(c.heading);
            if ai.passing.is_some() {
                // someone comes the other way: back behind it
                if o.vel.dot(f) < -0.1 {
                    ai.passing = None;
                }
            } else if o.vel.length() < cruise * PASS_SLOWER && o.vel.dot(f) > -0.1 {
                let other = Path::new(ai.came, &ai.route, &h, -LANE);
                let from = other.nearest(pos, c.heading);
                if traffic_ahead(&other, &from, &c, e, &obstacles, None, PASS_FREE, f32::INFINITY).1.is_none() {
                    ai.passing = Some((o.entity, o.circles[o.circles.len() / 2], PASS_TIME));
                }
            }
        }

        // a red light: stop at the line; yellow: unless it's too late for that
        let light = signals.as_ref().filter(|_| !ai.rush).and_then(|s| ai.next_light(s, time.elapsed_secs())).filter(|l| l.1 != Lamp::Green);
        let mut stop_at = None;
        if let Some((cell, lamp)) = light
            && let Some(i) = (0..path.pts.len()).find(|&i| path.s[i] >= near.s && in_cell(path.pts[i], cell))
        {
            let line = path.s[i] - near.s - c.half.x - STOP_LINE;
            // over the line already: go on, don't stand on the crosswalk
            if line > if lamp == Lamp::Yellow { speed * speed / (2.0 * DECEL) - 0.05 } else { -0.25 } {
                target = target.min(follow_speed(line + MIN_GAP, 0.0));
                stop_at = Some(cell);
            }
        }

        // the next junction: claim it in good time, or wait before it while it's busy
        if let Some(cell) = ai.next_junction(map).filter(|&c| stop_at != Some(c))
            && let Some(i) = (0..path.pts.len()).find(|&i| path.s[i] >= near.s && in_cell(path.pts[i], cell))
        {
            let dist = path.s[i] - near.s;
            // only the first in line claims it
            let first_in_line = blocker.is_none_or(|(_, v)| v >= follow_speed(dist - c.half.x, 0.0));
            if first_in_line && dist < speed * speed / (2.0 * DECEL) + CLAIM_AHEAD {
                // whoever holds a dead end is turning round in it: never squeeze in after it
                let dead_end = map.exits(cell).len() <= 1;
                let taken = held.get(&cell).is_some_and(|&o| o != e);
                let busy = taken || (!dead_end && inside.get(&cell).is_some_and(|v| v.iter().any(|&o| o != e)));
                if busy && (ai.waiting < if ai.pace.is_some() { RACER_PATIENCE } else { JUNCTION_PATIENCE } || dead_end) {
                    ai.waiting += dt;
                    target = target.min(follow_speed(dist - c.half.x, 0.0));
                } else {
                    ai.waiting = 0.0;
                    ai.holds.push(cell);
                    held.insert(cell, e);
                }
            }
        }

        // heading somewhere: stop in the middle of its cell
        if let Some(dest) = ai.dest.as_ref().filter(|_| ai.pace.is_none()) {
            let mid = centre(dest.cell);
            let stop = (0..path.pts.len()).filter(|&i| in_cell(path.pts[i], dest.cell)).min_by(|&a, &b| path.pts[a].distance(mid).total_cmp(&path.pts[b].distance(mid)));
            if let Some(i) = stop {
                target = target.min(follow_speed(path.s[i] - near.s + MIN_GAP, 0.0));
            }
        }

        // stopped behind something standing still: pass it before long (a road block: wait)
        let behind = blocker.filter(|&(o, v)| !barriers.contains(o.entity) && v < 0.05 && o.vel.length() < 0.1 && moving < 0.1).map(|(o, _)| o);
        // (a queue at a red light moves on by itself)
        ai.blocked = if behind.is_some() && light.is_none() { ai.blocked + dt } else { 0.0 };
        if let Some(o) = behind
            && ai.blocked > if o.traffic { PASS_TRAFFIC_AFTER } else { PASS_AFTER }
        {
            // backing up a little first swings the nose out, clear of its corner
            (ai.blocked, ai.passing, ai.backing_up) = (0.0, Some((o.entity, o.circles[o.circles.len() / 2], PASS_TIME)), BACK_UP_TIME);
        }

        // wedged against something: back up with the wheels the other way, which swings the
        // nose towards the path
        let throttle = throttle_for(target, speed);
        ai.stuck = if throttle > 0.3 && moving < 0.1 { ai.stuck + dt } else { 0.0 };
        if ai.stuck > STUCK_TIME {
            (ai.stuck, ai.backing_up) = (0.0, BACK_UP_TIME);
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
    let rear = c.pos.xz() - forward(c.heading) * h.rear_axle;
    let to = path.at(near.s + LOOK_MIN + LOOK_TIME * speed.abs()) - rear;
    let alpha = wrap(to.x.atan2(-to.y) - c.heading);
    let wheel = (2.0 * h.wheelbase * alpha.sin() / to.length().max(0.05)).atan();
    ((wheel * (1.0 + speed.abs() * h.steer_falloff) / h.max_steer).clamp(-AI_LOCK, AI_LOCK), alpha)
}

/// The speed (at most `target`) that keeps the car's distance to whatever is in the lane
/// within `ahead` (but `skip`); and what that is, with how fast it may go behind it.
#[allow(clippy::too_many_arguments)]
fn traffic_ahead<'a>(path: &Path, near: &Near, c: &Car, e: Entity, obstacles: &'a Obstacles, skip: Option<Entity>, ahead: f32, mut target: f32) -> (f32, Option<(&'a Obstacle, f32)>) {
    let mut blocker = None;
    let until = near.s + ahead;
    // the path up to `until` is no further from the car than that plus `off`
    let r = ahead + near.off + c.half.y + LANE_CLEAR + obstacles.reach;
    for o in obstacles.grid.near(c.pos.xz(), r).into_iter().map(|i| &obstacles.list[i]).filter(|o| o.entity != e && Some(o.entity) != skip) {
        for &p in &o.circles {
            let Some((s, dir)) = path.beside(p, near.s, until, c.half.y + o.radius + LANE_CLEAR) else { continue };
            let v = follow_speed(s - near.s - c.half.x - o.radius, o.vel.dot(dir));
            if v < target {
                (target, blocker) = (v, Some((o, v)));
            }
        }
    }
    (target, blocker)
}

/// Pedals from the speed wanted: no braking at a standstill (that would reverse).
fn throttle_for(target: f32, speed: f32) -> f32 {
    let throttle = if target == 0.0 && speed < 0.05 { 0.0 } else { ((target - speed) * 1.5).clamp(-1.0, 1.0) };
    if speed < 0.1 { throttle.max(0.0) } else { throttle }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::car_at;
    use crate::map::{Block, FULL, Surface, Tile};

    fn block(surface: Surface) -> Block {
        Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface, flow: 0 }
    }

    fn road_map(cells: &[(i32, i32)]) -> Map {
        let mut map = Map::default();
        for &(x, z) in cells {
            map.blocks.insert([x, 0, z], block(Surface::Road));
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
        let north = Path::new(Dir::North, &route(&[((0, 5), Dir::North), ((0, 4), Dir::North)]), &handling(), LANE);
        assert!(north.pts.iter().all(|p| (p.x - 0.69).abs() < 1e-4), "heading north, the lane is east of the middle");
        let west = Path::new(Dir::West, &route(&[((5, 0), Dir::West)]), &handling(), LANE);
        assert!(west.pts.iter().all(|p| (p.y - 0.31).abs() < 1e-4), "heading west, the lane is north of the middle");
        assert!(north.pts.windows(2).all(|w| w[0].distance(w[1]) <= SAMPLE + 1e-4));
        let passing = Path::new(Dir::North, &route(&[((0, 5), Dir::North)]), &handling(), -LANE);
        assert!(passing.pts.iter().all(|p| (p.x - 0.31).abs() < 1e-4), "passing: in the other lane");
    }

    #[test]
    fn turns_fit_the_road() {
        // north into the junction (0, 1), then out east or west
        let h = handling();
        for (out, side) in [(Dir::East, 1), (Dir::West, -1)] {
            let path = Path::new(Dir::North, &route(&[((0, 2), Dir::North), ((0, 1), out), ((side, 1), out)]), &h, LANE);
            let end = *path.pts.last().unwrap();
            assert!((end.y - (1.5 + LANE * side as f32)).abs() < 1e-3, "{out:?}: ends in the right-hand lane, {end}");
            // never over the sidewalk corners: stays in the road cells
            let road = [(0, 4), (0, 3), (0, 2), (0, 1), (side, 1), (side * 2, 1)];
            for p in &path.pts {
                assert!(road.iter().any(|&(x, z)| in_cell(*p, IVec3::new(x, 0, z))), "{out:?}: {p} off the road");
            }
        }
        // a truck: slow in the arc, cruising before it, and already slowing on the way (a car
        // takes these arcs at cruising speed)
        let mut truck = h;
        (truck.wheelbase, truck.max_steer) = (0.55, 0.35);
        let path = Path::new(Dir::North, &route(&[((0, 2), Dir::North), ((0, 1), Dir::East), ((1, 1), Dir::East)]), &truck, LANE);
        assert!(path.limit.iter().any(|&l| l < 1.0) && path.limit[0] == truck.max_speed);
        // (braking distance goes with speed squared: at half speed a quarter of what it was)
        let arc = path.limit.iter().position(|&l| l < CRUISE_SPEED).unwrap();
        assert!(path.speed_limit(path.s[arc] - 0.05, CRUISE_SPEED) < CRUISE_SPEED);
    }

    #[test]
    fn dead_end_turns_round() {
        let path = Path::new(Dir::North, &route(&[((0, 1), Dir::North), ((0, 0), Dir::South), ((0, 1), Dir::South)]), &handling(), LANE);
        let end = *path.pts.last().unwrap();
        assert!((end - Vec2::new(0.31, 2.0)).length() < 1e-3, "back in the other lane, {end}");
        assert!(path.pts.iter().all(|p| p.y > 0.0 && p.x > 0.0 && p.x < 1.0), "turns round within the road");
        // the way back runs right past the way in: in the lane going in, it's the way in
        let near = path.nearest(Vec2::new(0.6, 1.5), 0.0);
        assert!(near.s < 1.6 && near.off < 0.1, "{} {}", near.s, near.off);
    }

    #[test]
    fn arcs_suit_the_vehicle() {
        let defs = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap();
        assert_eq!(turn_radius(&defs.vehicles["car"].handling), TURN_RADIUS);
        assert!(turn_radius(&defs.vehicles["truck"].handling) > TURN_RADIUS, "a truck swings wider");
        for h in defs.vehicles.values().map(|v| v.handling) {
            // at the arc's speed the wheels can still turn tighter than the arc
            let (r, v) = (turn_radius(&h), corner_speed(&h, turn_radius(&h)));
            let lock = AI_LOCK * h.max_steer / (1.0 + v * h.steer_falloff);
            assert!(h.wheelbase / lock.tan() < r, "{r} {v}");
        }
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
            ai.extend(&map, None, &mut rng);
            assert!(ai.route.iter().all(|r| map.is_road(r.0)));
            let next = ai.route[1].0;
            ai.advance(next);
            assert_eq!(ai.route[0].0, next);
        }
    }

    #[test]
    fn crossings_take_every_exit_but_back() {
        // a + crossing at (1, 1): from the south, straight, left and right all come up
        let map = road_map(&[(1, 2), (1, 1), (0, 1), (2, 1), (1, 0)]);
        let mut rng = Rng(99);
        let seen: Vec<Dir> = (0..60).map(|_| choose(&map, IVec3::new(1, 0, 1), Dir::North, None, &mut rng).unwrap()).collect();
        assert!(!seen.contains(&Dir::South), "no U-turn at a crossing");
        for d in [Dir::North, Dir::East, Dir::West] {
            assert!(seen.contains(&d), "{d:?} never taken");
        }
        // dead end: turn around
        assert_eq!(choose(&map, IVec3::new(0, 0, 1), Dir::West, None, &mut rng), Some(Dir::East));
    }

    #[test]
    fn drivers_turn_back_before_the_simulation_area_ends() {
        // a T junction at (20, 4) on a straight road west-east, a dead end south from it; the area
        // (chunk 0 and its neighbours) ends at x = 32: east from the crossing leads out
        let mut cells: Vec<(i32, i32)> = (0..40).map(|x| (x, 4)).collect();
        cells.extend((5..10).map(|z| (20, z)));
        let map = road_map(&cells);
        let area = SimArea { centre: IVec2::ZERO, chunks: 1, active: (0, 0) };
        let mut rng = Rng(1);
        let at = IVec3::new(20, 0, 4);
        assert_eq!((leads_out(&map, &area, at, Dir::East), leads_out(&map, &area, at, Dir::South)), (Some(11), None));
        for _ in 0..30 {
            assert_eq!(choose(&map, at, Dir::East, Some(&area), &mut rng), Some(Dir::South));
        }
        // no other way: on it goes, and turns round just before the edge
        assert_eq!(choose(&map, IVec3::new(10, 0, 4), Dir::East, Some(&area), &mut rng), Some(Dir::East));
        assert_eq!(choose(&map, IVec3::new(29, 0, 4), Dir::East, Some(&area), &mut rng), Some(Dir::East));
        assert_eq!(choose(&map, IVec3::new(30, 0, 4), Dir::East, Some(&area), &mut rng), Some(Dir::West));
        assert_eq!(choose(&map, IVec3::new(31, 0, 4), Dir::East, Some(&area), &mut rng), Some(Dir::West));
    }

    #[test]
    fn heading_somewhere_takes_the_exits_that_get_there() {
        // a + crossing at (2, 2) with arms two cells long; the destination at the end of the east
        // arm, (4, 2)
        let map = road_map(&[(2, 0), (2, 1), (2, 2), (2, 3), (2, 4), (0, 2), (1, 2), (3, 2), (4, 2)]);
        let dest = Destination::new(&map, IVec3::new(4, 0, 2), |_| true);
        assert_eq!(dest.distance(IVec3::new(2, 0, 4)), Some(4));
        let at = IVec3::new(2, 0, 2);
        // from the south it turns right, from the north left, from the west straight on
        assert_eq!(dest.exit(&map, at, Dir::North), Some(Dir::East));
        assert_eq!(dest.exit(&map, at, Dir::South), Some(Dir::East));
        assert_eq!(dest.exit(&map, at, Dir::East), Some(Dir::East));
        // come in from the east (going west): no U-turn; some other way round
        // ponytail: the search doesn't know a U-turn is only for dead ends, so "some way round"
        // may be a detour into a dead end; fine for ambulances, which mostly come from behind
        assert!(dest.exit(&map, at, Dir::West).is_some_and(|d| d != Dir::East));
        assert_eq!(dest.exit(&map, IVec3::new(0, 0, 2), Dir::West), Some(Dir::East), "a dead end: back");
        // the route a driver plans: from the south arm into the east arm, every time
        let mut ai = CarAi::new(Vec3::ZERO, 0.0);
        ai.attach(&map, Vec3::new(2.69, 1.0, 4.5), 0.0);
        ai.dest = Some(dest);
        for seed in 0..5 {
            ai.route.truncate(1);
            ai.extend(&map, None, &mut Rng(seed));
            let cells: Vec<IVec3> = ai.route.iter().map(|r| r.0).collect();
            assert_eq!(cells, [(2, 4), (2, 3), (2, 2), (3, 2)].map(|(x, z)| IVec3::new(x, 0, z)));
        }
        // one-way: the east arm only enters from the crossing, so from (4, 2) nothing leads back
        let mut one_way = map.clone();
        one_way.blocks.get_mut(&[3, 0, 2]).unwrap().flow = Dir::East.bit();
        let back = Destination::new(&one_way, IVec3::new(2, 0, 0), |_| true);
        assert_eq!(back.distance(IVec3::new(4, 0, 2)), None);
        assert_eq!(back.distance(IVec3::new(2, 0, 4)), Some(4));
    }

    #[test]
    fn drivers_respect_one_way_streets() {
        // a T, but the junction only lets traffic out to the east
        let mut map = road_map(&[(1, 2), (1, 1), (0, 1), (2, 1)]);
        map.blocks.get_mut(&[1, 0, 1]).unwrap().flow = Dir::East.bit();
        let mut rng = Rng(7);
        for _ in 0..20 {
            assert_eq!(choose(&map, IVec3::new(1, 0, 1), Dir::North, None, &mut rng), Some(Dir::East));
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
    fn junctions_are_claimed_one_by_one_and_given_up_when_left() {
        // north along x = 1 through the T at (1, 3)
        let map = road_map(&[(1, 6), (1, 5), (1, 4), (1, 3), (1, 2), (1, 1), (0, 3)]);
        assert!(is_junction(&map, IVec3::new(1, 0, 3)) && !is_junction(&map, IVec3::new(1, 0, 4)));
        assert!(is_junction(&map, IVec3::new(1, 0, 6)), "a dead end too");
        let mut ai = CarAi::new(Vec3::ZERO, 0.0);
        ai.route = route(&[((1, 5), Dir::North), ((1, 4), Dir::North), ((1, 3), Dir::North), ((1, 2), Dir::North)]);
        assert_eq!(ai.next_junction(&map), Some(IVec3::new(1, 0, 3)));
        ai.holds.push(IVec3::new(1, 0, 3));
        assert_eq!(ai.next_junction(&map), None);
        ai.advance(IVec3::new(1, 0, 4));
        ai.advance(IVec3::new(1, 0, 3));
        assert_eq!(ai.holds, vec![IVec3::new(1, 0, 3)], "still in it");
        ai.advance(IVec3::new(1, 0, 2));
        assert!(ai.holds.is_empty(), "gives it up once out");
        // the indicators: on two cells before the T it turns at, off once out of it, and not for
        // going straight on there or for a bend
        let signals = |out: Dir, next: (i32, i32)| {
            let mut ai = CarAi::new(Vec3::ZERO, 0.0);
            ai.route = route(&[((1, 6), Dir::North), ((1, 5), Dir::North), ((1, 4), Dir::North), ((1, 3), out), (next, out)]);
            [(1, 5), (1, 4), (1, 3), next].map(|(x, z)| {
                let before = ai.turn_signal(&map);
                ai.advance(IVec3::new(x, 0, z));
                before
            }).into_iter().chain([ai.turn_signal(&map)]).collect::<Vec<_>>()
        };
        let (off, left) = (Indicate::Off, Indicate::Left);
        assert_eq!(signals(Dir::West, (0, 3)), [off, left, left, left, off]);
        assert_eq!(signals(Dir::North, (1, 2)), [off; 5]);
        ai.came = Dir::North;
        ai.route = route(&[((0, 1), Dir::North), ((0, 0), Dir::East), ((1, 0), Dir::East)]);
        assert_eq!(ai.turn_signal(&road_map(&[(0, 1), (0, 0), (1, 0)])), off, "a bend");
    }

    // Headless runs: the traffic and vehicle plugins on a map built here, 1/60 s a frame, no
    // window, GPU or assets.

    const FPS: f32 = 60.0;

    /// Sidewalk `size` cells square with `roads` on it, a player on foot far off in a corner.
    fn headless(size: i32, roads: &[(i32, i32)]) -> App {
        let mut map = Map::default();
        for x in 0..size {
            for z in 0..size {
                map.blocks.insert([x, 0, z], block(if roads.contains(&(x, z)) { Surface::Road } else { Surface::Ground }));
            }
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TrafficPlugin, crate::vehicles::VehiclesPlugin))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / FPS)))
            .configure_sets(Update, (Stage::Ai, Stage::Movement).chain())
            .init_resource::<crate::levels::Level>()
            .insert_resource(MapRes { map, generation: 0 })
            .insert_resource(crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap())
            .insert_resource(Rng(42))
            .init_resource::<Driving>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<crate::events::Knocked>().add_message::<crate::events::Crime>();
        app.world_mut().spawn(Player { pos: Vec3::new(0.5, 1.0, 0.5), heading: 0.0, vy: 0.0 });
        app
    }

    fn ai_car(app: &mut App, x: f32, z: f32, heading: f32) -> Entity {
        let car = car_at(x, z, heading);
        app.world_mut().spawn((CarAi::new(car.pos, car.heading), car, Transform::default())).id()
    }

    /// The way a car faces, to the nearest of the four.
    fn facing(heading: f32) -> Dir {
        Dir::ALL[((heading / FRAC_PI_2).round() as i32).rem_euclid(4) as usize]
    }

    #[test]
    fn a_beep_and_a_longer_one() {
        assert_eq!([-0.1, 0.1, 0.2, 0.5, 1.0, 4.1].map(honk), [false, true, false, true, false, true]);
    }

    #[test]
    fn traffic_stops_for_a_red_light() {
        // a crossing at (6, 6): red from the south for 5 more seconds, green from the west
        let roads: Vec<(i32, i32)> = (1..=11).flat_map(|a| [(a, 6), (6, a)]).collect();
        let mut app = headless(13, &roads);
        let cross = IVec3::new(6, 0, 6);
        app.insert_resource(Signals::at(cross, 17.0));
        let start = |c: (i32, i32), d: Dir| centre(IVec3::new(c.0, 0, c.1)) + right(heading_of(d)) * LANE;
        let (n, e) = (start((6, 9), Dir::North), start((3, 6), Dir::East));
        let waits = [ai_car(&mut app, n.x, n.y, 0.0), ai_car(&mut app, n.x, n.y + 0.9, 0.0)];
        let goes = ai_car(&mut app, e.x, e.y, FRAC_PI_2);
        let z = |app: &App, e: Entity| app.world().get::<Car>(e).unwrap().pos.z;
        let run = |app: &mut App, secs: f32| (0..(secs * FPS) as usize).for_each(|_| app.update());
        run(&mut app, 3.0);
        assert!(app.world().get::<Car>(goes).unwrap().pos.x > 6.0, "green: straight on");
        run(&mut app, 1.5);
        let nose = z(&app, waits[0]) - app.world().get::<Car>(waits[0]).unwrap().half.x - 7.0;
        assert!((0.73..1.1).contains(&nose), "stops {nose} before the crossing");
        assert!(z(&app, waits[1]) > z(&app, waits[0]) + 0.4, "the next one behind it");
        run(&mut app, 4.0);
        assert!(z(&app, waits[0]) < 7.0, "green now, still at {}", z(&app, waits[0]));
        // in a hurry: right through
        let now = app.world().resource::<Time>().elapsed_secs();
        app.insert_resource(Signals::at(cross, 11.0 - now));
        let rush = ai_car(&mut app, n.x, n.y, 0.0);
        app.world_mut().get_mut::<CarAi>(rush).unwrap().rush = true;
        run(&mut app, 5.0);
        assert!(z(&app, rush) < 7.0, "an ambulance waits at {}", z(&app, rush));
    }

    #[test]
    fn traffic_keeps_its_lane_takes_every_exit_and_keeps_moving() {
        // a square loop round 0..=8 with a road across each way: a crossing at (4, 4), T
        // junctions halfway along each side, bends in the corners; sidewalk round it
        let roads: Vec<(i32, i32)> = (1..=9).flat_map(|a| (1..=9).map(move |b| (a, b))).filter(|&(x, z)| [1, 5, 9].contains(&x) || [1, 5, 9].contains(&z)).collect();
        let mut app = headless(11, &roads);
        // eight cars along the roads, in their lanes
        let mut cars = Vec::new();
        for (x, z, d) in [(3, 1, Dir::East), (7, 1, Dir::East), (9, 3, Dir::South), (9, 7, Dir::South), (7, 9, Dir::West), (3, 9, Dir::West), (5, 3, Dir::North), (3, 5, Dir::West)] {
            let p = centre(IVec3::new(x, 0, z)) + right(heading_of(d)) * LANE;
            cars.push(ai_car(&mut app, p.x, p.y, heading_of(d)));
        }
        // and a police patrol: the same driver, in a police car
        let def = app.world().resource::<crate::defs::Defs>().vehicles["police"].clone();
        let p = centre(IVec3::new(1, 0, 3)) + right(heading_of(Dir::North)) * LANE;
        let mut police = car_at(p.x, p.y, 0.0);
        (police.handling, police.half) = (def.handling, Vec2::new(def.hitbox[1], def.hitbox[0]) / 2.0);
        cars.push(app.world_mut().spawn((CarAi::new(police.pos, 0.0), police, crate::police::Police::default(), Transform::default())).id());
        let map = app.world().resource::<MapRes>().map.clone();
        // worked out once: the loop below asks for every car, every frame
        let junctions: std::collections::HashSet<IVec3> = map.blocks.keys().map(|&k| IVec3::from(k)).filter(|&c| is_junction(&map, c)).collect();
        let is_junction = |_: &Map, c: IVec3| junctions.contains(&c);
        // per car: the junction it is in, coming from; where it last moved off from, and when
        let mut entered: Vec<Option<(IVec3, Dir)>> = vec![None; cars.len()];
        let mut since: Vec<(Vec2, f32)> = vec![(Vec2::NAN, 0.0); cars.len()];
        let (mut exits, mut in_lane, mut on_straights, mut wrong_side, mut longest_stop) = ([0; 4], 0, 0, 0, 0.0f32);
        // twice the longest stop allowed, plenty for every kind of exit (was 40 s: 2,500 M instructions)
        let frames = 16 * FPS as usize;
        for frame in 0..frames {
            app.update();
            let t = frame as f32 / FPS;
            for (i, &e) in cars.iter().enumerate() {
                let c = app.world().get::<Car>(e).unwrap();
                let (pos, cell) = (c.pos.xz(), cell_of(c.pos));
                if !(since[i].0.distance(pos) < 0.3) {
                    since[i] = (pos, t);
                }
                longest_stop = longest_stop.max(t - since[i].1);
                if is_junction(&map, cell) {
                    if entered[i].is_none_or(|(j, _)| j != cell) {
                        entered[i] = Some((cell, facing(c.heading)));
                    }
                } else {
                    if let Some((j, came)) = entered[i].take() {
                        let out = Dir::ALL.into_iter().find(|d| j + d.step() == cell);
                        if let Some(out) = out {
                            exits[(out as usize + 4 - came as usize) % 4] += 1;
                        }
                    }
                    // between junctions: on the right-hand side of the road; away from the
                    // arcs into and out of them, on the lane's centre line
                    let d = facing(c.heading);
                    let off = (pos - centre(cell)).dot(right(heading_of(d)));
                    if !Dir::ALL.iter().any(|n| is_junction(&map, cell + n.step())) {
                        wrong_side += (off < 0.0) as i32;
                        on_straights += 1;
                        in_lane += ((off - LANE).abs() < 0.12) as i32;
                    }
                }
            }
        }
        let share = in_lane as f32 / on_straights.max(1) as f32;
        let [straight, right_turns, back, left_turns] = exits;
        println!("exits: {straight} straight, {left_turns} left, {right_turns} right, {back} back; {:.1}% in lane, {wrong_side} frames on the wrong side; longest stop {longest_stop:.1} s", share * 100.0);
        assert!(straight > 0 && left_turns > 0 && right_turns > 0, "every kind of exit: {exits:?}");
        assert_eq!(back, 0, "no U-turns");
        assert!(share > 0.95, "in lane {share}");
        assert_eq!(wrong_side, 0, "on the wrong side of the road");
        assert!(longest_stop < 8.0, "a car stood still for {longest_stop} s");
    }

    #[test]
    fn passes_a_car_standing_in_its_lane() {
        // a straight east-west road at z = 2; a parked car (no driver) in the eastbound lane at
        // x = 8, an AI car behind it
        let roads: Vec<(i32, i32)> = (0..20).map(|x| (x, 2)).collect();
        let mut app = headless(20, &roads);
        let lane_z = 2.5 + LANE;
        let parked = app.world_mut().spawn((car_at(8.5, lane_z, FRAC_PI_2), Transform::default())).id();
        let e = ai_car(&mut app, 4.5, lane_z, FRAC_PI_2);
        let mut wide = 0.0f32;
        for _ in 0..(15.0 * FPS) as usize {
            app.update();
            let c = app.world().get::<Car>(e).unwrap();
            wide = wide.max((c.pos.z - lane_z).abs());
            if c.pos.x > 12.0 {
                assert!(wide > 0.25, "went round it by the other lane");
                let p = app.world().get::<Car>(parked).unwrap().pos;
                assert!(p.distance(Vec3::new(8.5, 1.0, lane_z)) < 0.01, "without touching it: it's at {p}");
                assert!((c.pos.z - lane_z).abs() < 0.12, "back in its lane after passing, z {}", c.pos.z);
                return;
            }
        }
        let c = app.world().get::<Car>(e).unwrap();
        panic!("not past the parked car after 15 s: at {}", c.pos);
    }
}
