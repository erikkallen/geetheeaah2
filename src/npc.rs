//! Life in the city: AI drivers that follow the roads, and pedestrians wandering the sidewalks.

use crate::editor::{Editor, MapRes};
use crate::map::{Dir, FULL, Map, Surface};
use crate::play::{PERSON_HEIGHT, PERSON_STEP};
use crate::play::{
    Car, Driving, InPlay, PERSON_RADIUS, Pedals, Player, Sinking, WALK_SPEED, Walk, blocking_cars, forward, right,
    walk_frames, walker_floor,
};
use crate::sprite::PX;
use crate::sprite;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Drive on the right: lane centre this far from the road's middle.
const LANE: f32 = 0.19;
const CRUISE_SPEED: f32 = 2.2;
/// Slow down to this for corners.
const CORNER_SPEED: f32 = 1.0;
/// A waypoint counts as reached this close.
const WAYPOINT_REACHED: f32 = 0.45;
/// Brake for anything this far ahead in the lane.
const LOOK_AHEAD: f32 = 1.0;
/// At a junction, keep going straight this often (when possible).
const STRAIGHT_ON: f32 = 0.6;

const PEDESTRIANS: usize = 40;
/// A car going faster than this kills whoever it hits.
const RUN_OVER_SPEED: f32 = 1.0;
const PEDESTRIAN_SPEED: f32 = WALK_SPEED * 0.45;
const PEDESTRIAN_SPRITES: [&str; 5] = ["person_1", "person_2", "person_3", "person_4", "person_5"];

/// Small random numbers without a dependency (xorshift).
#[derive(Resource)]
pub(crate) struct Rng(u64);

impl Default for Rng {
    fn default() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Rng(seed | 1)
    }
}

impl Rng {
    /// 0..1
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }

    pub fn pick(&mut self, n: usize) -> usize {
        ((self.next() * n as f32) as usize).min(n.saturating_sub(1))
    }
}

/// An AI driver: drives from road cell to road cell in the right-hand lane.
#[derive(Component)]
pub(crate) struct CarAi {
    /// The road cell it's heading for, and the direction it's travelling in.
    cell: IVec3,
    dir: Dir,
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
        CarAi { cell, dir }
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
pub(crate) fn traffic(
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    driving: Res<Driving>,
    player: Single<(Entity, &Player)>,
    pedestrians: Query<(Entity, &Pedestrian), Without<Dead>>,
    mut cars: Query<(Entity, &mut Car, Option<&mut CarAi>), Without<Sinking>>,
) {
    let mut obstacles: Vec<(Entity, Vec2)> = cars.iter().map(|(e, c, _)| (e, c.pos.xz())).collect();
    obstacles.extend(pedestrians.iter().map(|(e, p)| (e, p.pos.xz())));
    if driving.0.is_none() {
        obstacles.push((player.0, player.1.pos.xz()));
    }
    for (e, mut c, ai) in &mut cars {
        let Some(mut ai) = ai else { continue };
        let pos = c.pos.xz();
        if pos.distance(ai.waypoint()) < WAYPOINT_REACHED {
            ai.advance(&map.map, &mut rng);
        }
        let to = ai.waypoint() - pos;
        let turn = wrap(to.x.atan2(-to.y) - c.heading);
        let (fwd, side) = (forward(c.heading), right(c.heading));
        let speed = c.vel.dot(fwd);
        let blocked = obstacles.iter().any(|&(other, at)| {
            let rel = at - pos;
            let (ahead, beside) = (rel.dot(fwd), rel.dot(side).abs());
            other != e && ahead > 0.05 && ahead < LOOK_AHEAD && beside < 0.3
        });
        // a corner is where the road's direction differs from where the car points
        let cornering = wrap(heading_of(ai.dir) - c.heading).abs() > 0.3;
        let cruise = CRUISE_SPEED.min(c.handling.max_speed);
        let target = if blocked { 0.0 } else if cornering { CORNER_SPEED.min(cruise) } else { cruise };
        let throttle = if target == 0.0 && speed < 0.05 { 0.0 } else { ((target - speed) * 1.5).clamp(-1.0, 1.0) };
        c.input = Pedals { throttle, steer: (turn * 2.5).clamp(-1.0, 1.0) };
    }
}

/// Someone out for a walk: wanders, keeps off roads (crossings are fine) and out of the water.
#[derive(Component)]
pub(crate) struct Pedestrian {
    pos: Vec3,
    heading: f32,
    /// Seconds until the next random change of direction.
    turn_in: f32,
    /// Which of PEDESTRIAN_SPRITES they look like.
    look: usize,
}

/// Run over: lies where it was hit.
#[derive(Component)]
pub(crate) struct Dead;

/// Put people on the open ground of the start level (sidewalks, parks), not on roofs.
pub(crate) fn spawn_pedestrians(
    mut commands: Commands,
    assets: Res<AssetServer>,
    map: Res<MapRes>,
    ed: Res<Editor>,
    mut rng: ResMut<Rng>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let map = &map.map;
    let open: Vec<[i32; 3]> = map
        .blocks
        .iter()
        .filter(|&(&[x, y, z], b)| {
            y == ed.level
                && b.surface == Surface::Ground
                && b.corners == [FULL; 4]
                && (y + 1..y + 16).all(|l| !map.blocks.contains_key(&[x, l, z]))
        })
        .map(|(k, _)| *k)
        .collect();
    if open.is_empty() {
        return;
    }
    let frames = walk_frames(&mut meshes);
    let looks: Vec<_> = PEDESTRIAN_SPRITES
        .iter()
        .map(|n| materials.add(sprite::material(assets.load(format!("textures/{n}_walk.png")))))
        .collect();
    for _ in 0..PEDESTRIANS {
        let [x, y, z] = open[rng.pick(open.len())];
        let pos = Vec3::new(x as f32 + rng.range(0.2, 0.8), y as f32 + 1.0, z as f32 + rng.range(0.2, 0.8));
        if map.ground_at(pos.x, pos.y, pos.z, PERSON_HEIGHT, PERSON_STEP).is_none() {
            continue; // a tree trunk
        }
        let heading = rng.range(0.0, TAU);
        let look = rng.pick(looks.len());
        commands.spawn((
            InPlay,
            Mesh3d(frames[0].clone()),
            MeshMaterial3d(looks[look].clone()),
            sprite::transform(pos, heading, 0.03),
            Pedestrian { pos, heading, turn_in: rng.range(1.0, 4.0), look },
            Walk { frames: frames.clone(), walked: 0.0, moving: false },
        ));
    }
}

pub(crate) fn wander(
    time: Res<Time>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    cars: Query<&Car>,
    mut pedestrians: Query<(&mut Pedestrian, &mut Walk, &mut Transform), Without<Dead>>,
) {
    let dt = time.delta_secs();
    let r = PERSON_RADIUS;
    let outline = [Vec2::new(r, 0.0), Vec2::new(-r, 0.0), Vec2::new(0.0, r), Vec2::new(0.0, -r)];
    let all_cars: Vec<&Car> = cars.iter().collect();
    for (mut p, mut w, mut t) in &mut pedestrians {
        let cars = blocking_cars(&map.map, &all_cars, p.pos, &outline);
        p.turn_in -= dt;
        if p.turn_in <= 0.0 {
            p.heading += rng.range(-0.8, 0.8);
            p.turn_in = rng.range(1.0, 4.0);
        }
        let fwd = forward(p.heading);
        let next = p.pos + Vec3::new(fwd.x, 0.0, fwd.y) * PEDESTRIAN_SPEED * dt;
        let look = next + Vec3::new(fwd.x, 0.0, fwd.y) * 0.2;
        let floor = walker_floor(&map.map, cars, next, &outline);
        // only ground or a crossing ahead: no roads, no water, no walls, no cars
        let surface = map.map.surface_at(look.x, look.y, look.z, PERSON_HEIGHT, PERSON_STEP);
        match floor {
            Some(floor) if surface.is_some_and(Surface::for_pedestrians) => {
                p.pos = next.with_y(crate::play::settle(next.y, floor, dt));
                w.walked += PEDESTRIAN_SPEED * dt;
                w.moving = true;
            }
            _ => {
                // turn away, left or right, a bit more than a quarter turn
                let side = if rng.next() < 0.5 { -1.0 } else { 1.0 };
                p.heading += side * (FRAC_PI_2 + rng.range(0.0, 0.6));
                w.moving = false;
            }
        }
        *t = sprite::transform(p.pos, p.heading, 0.03);
    }
}

/// A car going faster than walking pace that hits a pedestrian kills them. They lie still,
/// showing `<sprite>_dead.png` when there is one, otherwise their standing frame tinted red.
pub(crate) fn run_over(
    mut commands: Commands,
    assets: Res<AssetServer>,
    cars: Query<&Car, Without<Sinking>>,
    pedestrians: Query<(Entity, &Pedestrian), Without<Dead>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (e, p) in &pedestrians {
        let hit = cars.iter().any(|c| c.speed().abs() > RUN_OVER_SPEED && c.covers(p.pos.xz(), PERSON_RADIUS));
        if !hit {
            continue;
        }
        let name = PEDESTRIAN_SPRITES[p.look];
        let mut body = commands.entity(e);
        body.insert(Dead).remove::<Walk>();
        if std::path::Path::new(&format!("assets/textures/{name}_dead.png")).exists() {
            body.insert((
                Mesh3d(meshes.add(sprite::quad(32.0 * PX, 32.0 * PX, 0.0, 1.0))),
                MeshMaterial3d(materials.add(sprite::material(assets.load(format!("textures/{name}_dead.png"))))),
            ));
        } else {
            // ponytail: placeholder until the dead sprites exist
            let tinted = StandardMaterial { base_color: Color::srgb(0.6, 0.1, 0.1), ..sprite::material(assets.load(format!("textures/{name}_walk.png"))) };
            body.insert(MeshMaterial3d(materials.add(tinted)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Block, Tile};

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
            let mut ai = CarAi { cell: IVec3::new(1, 0, 1), dir: Dir::North };
            ai.advance(&map, &mut rng);
            assert!(matches!(ai.dir, Dir::East | Dir::West), "{:?}", ai.dir);
        }
        // dead end: turn around
        let mut ai = CarAi { cell: IVec3::new(0, 0, 1), dir: Dir::West };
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
            let mut ai = CarAi { cell: IVec3::new(1, 0, 1), dir: Dir::North };
            ai.advance(&map, &mut rng);
            assert_eq!(ai.dir, Dir::East);
        }
    }

    #[test]
    fn keeps_right() {
        let north = CarAi { cell: IVec3::new(0, 0, 0), dir: Dir::North };
        assert!(north.waypoint().x > 0.5, "heading north, the lane is east of the middle");
        let west = CarAi { cell: IVec3::new(0, 0, 0), dir: Dir::West };
        assert!(west.waypoint().y < 0.5, "heading west, the lane is north of the middle");
    }
}
