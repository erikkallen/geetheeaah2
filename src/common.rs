//! The shared game vocabulary: components, resources and small helpers that several features
//! use. Keep it small and stable: only add to it (AGENTS.md). Behaviour lives in the feature
//! files; nothing here runs on its own.
//!
//! Directions: heading in radians, 0 = north (-Z), clockwise seen from above. Positions are at
//! the feet / on the ground; one cell = 1 unit, one level = 1 unit high.

use crate::defs::Handling;
use crate::map::Map;
use crate::shapes;
use bevy::prelude::*;

/// Player walking speed, cells per second (a cell is ~8 m: a car, 0.5 cells, is ~4.5 m long).
/// 0.61 is ~2.3 body widths a second: on the 6-cell-high walking camera (~5 cells on screen
/// top to bottom) you cross the screen in ~8 s. Pedestrians and officers on foot go by it.
/// Every vehicle is faster than running (vehicles.rs checks the defs).
pub const WALK_SPEED: f32 = 0.61;
/// Player running (Shift): nearly twice walking, so running gets you away from officers on
/// foot, who only walk-pace (police.rs).
pub const RUN_SPEED: f32 = 1.15;
pub const PERSON_RADIUS: f32 = 0.08;
pub const PERSON_HEIGHT: f32 = 0.4;
/// The highest step a person walks up without jumping.
pub const PERSON_STEP: f32 = 0.3;
/// A car roof is always at least this much higher than a person can step: walk around or jump.
const ROOF_MARGIN: f32 = 0.05;

/// Everything spawned for a game; removed when going back to the editor.
#[derive(Component)]
pub struct InPlay;

#[derive(Component)]
pub struct Player {
    pub pos: Vec3,
    pub heading: f32,
    /// Vertical speed: jumping and falling.
    pub vy: f32,
}

/// Someone out for a walk.
#[derive(Component)]
pub struct Pedestrian {
    pub pos: Vec3,
    pub heading: f32,
    /// Seconds until the next random change of direction.
    pub turn_in: f32,
    /// Which pedestrian look (sprite) they have; see pedestrians.rs.
    pub look: usize,
}

/// Lying dead where it happened (pedestrians).
#[derive(Component)]
pub struct Dead;

/// Hit points of anything that can be hurt: the player, pedestrians, vehicles. `Damage` events
/// take them off (damage.rs); the owner of the thing decides what happens at 0.
#[derive(Component, Clone, Copy, Debug)]
pub struct Health {
    pub hp: f32,
    pub max: f32,
}

impl Health {
    pub fn new(max: f32) -> Health {
        Health { hp: max, max }
    }
}

/// Body armour (pickups.rs): damage comes off it before `Health` (damage.rs). Only the player
/// wears it, after picking some up.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Armor {
    pub points: f32,
    pub max: f32,
}

/// The player's cash: picked up from the map and from dead pedestrians (pickups.rs), shown on
/// the HUD.
#[derive(Resource, Default, Debug)]
pub struct Money(pub u32);

/// A walking sprite (player or pedestrian): walk-cycle frames, advanced by distance walked.
#[derive(Component)]
pub struct Walk {
    pub frames: [Handle<Mesh>; 4],
    pub walked: f32,
    pub moving: bool,
}

/// The four walk-cycle frames of a 4-frame sheet, for a body `half` px wide each side
/// (`shapes::BODY_HALF`); frame 0 doubles as the standing pose.
pub fn walk_frames(meshes: &mut Assets<Mesh>, half: f32) -> [Handle<Mesh>; 4] {
    [0, 1, 2, 3].map(|i| meshes.add(shapes::walker(i, half)))
}

/// A vehicle (car, truck, motorbike); its kind's numbers come from assets/defs.
#[derive(Component)]
pub struct Car {
    pub pos: Vec3,
    pub heading: f32,
    /// Velocity in the ground plane (x, z).
    pub vel: Vec2,
    /// Half length and half width of the hitbox.
    pub half: Vec2,
    /// Front wheels, -1 (full left) .. 1 (full right).
    pub steer: f32,
    /// What the AI driver presses; the player's car reads the keyboard instead.
    pub input: Pedals,
    pub handling: Handling,
    /// The driver sits on top, visible (motorbikes).
    pub rider: bool,
    /// Hardest crash this frame (closing speed), for damage.rs to turn into damage.
    pub impact: f32,
}

impl Car {
    /// Whether ground point `p` is on the car's footprint, grown by `margin`.
    pub fn covers(&self, p: Vec2, margin: f32) -> bool {
        let rel = p - self.pos.xz();
        rel.dot(forward(self.heading)).abs() < self.half.x + margin && rel.dot(right(self.heading)).abs() < self.half.y + margin
    }

    /// Height of the roof, too high to step onto.
    pub fn roof(&self) -> f32 {
        self.pos.y + self.handling.height.max(PERSON_STEP + ROOF_MARGIN)
    }

    pub fn speed(&self) -> f32 {
        self.vel.dot(forward(self.heading))
    }
}

#[derive(Default, Clone, Copy)]
pub struct Pedals {
    /// 1 full throttle, -1 full brake (then reverse).
    pub throttle: f32,
    /// -1 full left .. 1 full right.
    pub steer: f32,
}

/// The car the player is driving.
#[derive(Resource, Default)]
pub struct Driving(pub Option<Entity>);

/// Someone sits at the wheel (AI traffic, a police crew, a parked car the map says so of):
/// taking the car means pulling them out first (player.rs).
#[derive(Component)]
pub struct Driver;

/// Where the player comes back after dying.
// ponytail: the start spot; a hospital object can take over later
#[derive(Resource)]
pub struct RespawnPoint(pub Vec3);

/// In the water: a car going under, seconds so far; on the player it goes with
/// `water::Swimming` and keeps their hands off everything else (water.rs).
#[derive(Component)]
pub struct Sinking(pub f32);

/// The player, knocked over by a car (bumps.rs): `left` more seconds on the ground, sliding on at
/// `vel`; they can't do anything until they are up again.
#[derive(Component)]
pub struct Fallen {
    pub left: f32,
    pub vel: Vec2,
}

/// The player, on the ferry (ferry.rs): it carries them, they don't move by themselves.
#[derive(Component)]
pub struct Ferried;

/// How much the police want the player (police.rs, HUD). 0 = not at all.
// ponytail: interface for the police and HUD features; nothing raises it yet
#[allow(dead_code)]
#[derive(Resource, Default)]
pub struct Wanted {
    pub level: u32,
    /// Unseen long enough that a star is about to go: the HUD blinks the stars (police.rs).
    pub blinking: bool,
}

/// What gets spawned when play starts. The game spawns everything; a scenario on a test map
/// turns the random parts off and places exactly what it needs.
#[derive(Resource, Clone, Debug)]
pub struct SpawnSettings {
    /// Random pedestrians; `None` = the game's usual number (pedestrians.rs).
    pub pedestrians: Option<usize>,
    /// The map's AI-driven cars (vehicles.rs).
    pub traffic: bool,
    /// The map's parked cars (vehicles.rs).
    pub parked_cars: bool,
    /// Police cars on patrol while not wanted (police.rs).
    pub police_patrols: bool,
}

impl Default for SpawnSettings {
    fn default() -> Self {
        SpawnSettings { pedestrians: None, traffic: true, parked_cars: true, police_patrols: true }
    }
}

impl SpawnSettings {
    /// Nothing random: for scenarios that place their own people and cars.
    pub fn none() -> Self {
        SpawnSettings { pedestrians: Some(0), traffic: false, parked_cars: false, police_patrols: false }
    }
}

/// A weapon someone carries (weapons.rs, HUD).
// ponytail: interface for the shooting feature; nobody carries one yet
#[allow(dead_code)]
#[derive(Component, Clone, Debug)]
pub struct Weapon {
    /// Entry name in assets/defs (e.g. "pistol").
    pub kind: String,
    pub ammo: u32,
}

/// Small random numbers without a dependency (xorshift).
#[derive(Resource)]
pub struct Rng(pub u64);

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

/// Moving the player (walking and driving): the arrow keys, or WASD.
pub const KEYS_FORWARD: [KeyCode; 2] = [KeyCode::ArrowUp, KeyCode::KeyW];
pub const KEYS_BACK: [KeyCode; 2] = [KeyCode::ArrowDown, KeyCode::KeyS];
pub const KEYS_LEFT: [KeyCode; 2] = [KeyCode::ArrowLeft, KeyCode::KeyA];
pub const KEYS_RIGHT: [KeyCode; 2] = [KeyCode::ArrowRight, KeyCode::KeyD];

/// (forward, right) from the movement keys, each -1, 0 or 1.
pub fn movement(keys: &ButtonInput<KeyCode>) -> (f32, f32) {
    let held = |ks: [KeyCode; 2]| keys.any_pressed(ks) as i32 as f32;
    (held(KEYS_FORWARD) - held(KEYS_BACK), held(KEYS_RIGHT) - held(KEYS_LEFT))
}

pub fn forward(heading: f32) -> Vec2 {
    Vec2::new(heading.sin(), -heading.cos())
}

pub fn right(heading: f32) -> Vec2 {
    Vec2::new(heading.cos(), heading.sin())
}

/// A person's outline for collision checks: four points around the feet.
pub fn person_outline() -> [Vec2; 4] {
    let r = PERSON_RADIUS;
    [Vec2::new(r, 0.0), Vec2::new(-r, 0.0), Vec2::new(0.0, r), Vec2::new(0.0, -r)]
}

/// Floor under a mover at `p`, if it can be there: every point of its outline must have
/// ground it can step onto. Returns the floor at the centre.
pub fn floor_for(map: &Map, p: Vec3, outline: &[Vec2], height: f32, step: f32) -> Option<f32> {
    for o in outline {
        map.ground_at(p.x + o.x, p.y, p.z + o.y, height, step)?;
    }
    map.ground_at(p.x, p.y, p.z, height, step)
}

/// Settle onto the floor: step up at once, fall gradually.
pub fn settle(y: f32, floor: f32, dt: f32) -> f32 {
    if floor >= y { floor } else { (y - 6.0 * dt).max(floor) }
}

/// Floor for a person at `p`: the map's floor, or the roof of a car under them. `None` when a
/// wall or a car is in the way: a car is too high to step onto, so jump onto it or over it.
pub fn walker_floor(map: &Map, cars: &[&Car], p: Vec3, outline: &[Vec2]) -> Option<f32> {
    let mut floor = floor_for(map, p, outline, PERSON_HEIGHT, PERSON_STEP)?;
    for o in outline.iter().copied().chain([Vec2::ZERO]) {
        for c in cars.iter().filter(|c| c.covers(p.xz() + o, 0.0)) {
            if c.roof() <= p.y + PERSON_STEP {
                floor = floor.max(c.roof());
            } else if c.pos.y < p.y + PERSON_HEIGHT {
                return None;
            }
        }
    }
    Some(floor)
}

/// Where a person at `p` gets to walking by `d` (x, z), and the floor there (`walker_floor`):
/// the whole way when it's free, else they slide instead of stopping. The body is a circle
/// (`PERSON_RADIUS`): it is pushed out to the edge of an object's circle (`radius`) and of a cell
/// it can't stand in (a wall, a block edge), so the part of the move along it is kept, you inch
/// round a post and a corner rounds off; along a car, the free part of the move along x or z.
/// In steps of at most `PERSON_RADIUS`, so nothing is passed through at speed. `None`: nothing
/// of the move is free (straight into a wall or a post).
pub fn slide(map: &Map, cars: &[&Car], p: Vec3, d: Vec2, outline: &[Vec2]) -> Option<(Vec3, f32)> {
    let n = (d.length() / PERSON_RADIUS).ceil().max(1.0) as usize;
    let s = d / n as f32;
    let mut at = None;
    let mut pos = p;
    for _ in 0..n {
        let try_move = |a: Vec2| {
            let mut q = out_of_objects(map, pos.y, pos.xz() + a);
            for _ in 0..3 {
                let v = Vec3::new(q.x, pos.y, q.y);
                if let Some(floor) = walker_floor(map, cars, v, outline) {
                    return (q.distance(pos.xz()) > 1e-5).then_some((v, floor));
                }
                let pushed = out_of_objects(map, pos.y, out_of_cells(map, pos.y, q, outline));
                if pushed == q {
                    return None;
                }
                q = pushed;
            }
            None
        };
        let Some((next, floor)) = [s, Vec2::new(s.x, 0.0), Vec2::new(0.0, s.y)].into_iter().filter(|a| *a != Vec2::ZERO).find_map(try_move) else { break };
        pos = next;
        at = Some((next, floor));
    }
    at
}

/// `q` (x, z) pushed out to the edge of every blocking object's circle a body there (at height
/// `y`) overlaps.
fn out_of_objects(map: &Map, y: f32, mut q: Vec2) -> Vec2 {
    let r = Vec2::splat(PERSON_RADIUS);
    for i in map.objects_in(q - r, q + r) {
        let o = &map.objects[i];
        let (c, reach) = (Vec2::new(o.pos[0], o.pos[2]), o.radius + PERSON_RADIUS);
        let off = q - c;
        if (o.pos[1] - y).abs() < PERSON_HEIGHT && off.length() < reach {
            q = c + off.normalize_or(Vec2::X) * (reach + 1e-4);
        }
    }
    q
}

/// `q` (x, z) pushed out to the edge of the cells under the points of `outline` a person can't
/// stand on (see `floor_for`): out of a wall, round its corner.
fn out_of_cells(map: &Map, y: f32, mut q: Vec2, outline: &[Vec2]) -> Vec2 {
    for o in outline {
        let t = q + *o;
        if map.ground_at(t.x, y, t.y, PERSON_HEIGHT, PERSON_STEP).is_none() {
            let lo = t.floor();
            let off = q - q.clamp(lo, lo + Vec2::ONE);
            // ponytail: the centre inside the cell (off = 0): no way out known, the caller stops
            if off != Vec2::ZERO && off.length() <= PERSON_RADIUS {
                q += off.normalize() * (PERSON_RADIUS + 1e-4) - off;
            }
        }
    }
    q
}

/// Cars to walk around: all of them, unless one already overlaps you (it drove into you),
/// then none, so you can always walk out.
pub fn blocking_cars<'a>(map: &Map, cars: &'a [&'a Car], p: Vec3, outline: &[Vec2]) -> &'a [&'a Car] {
    if walker_floor(map, cars, p, outline).is_some() { cars } else { &[] }
}

/// Where the camera and the see-through check follow: the player, or the car they drive.
pub fn focus(player: &Player, driving: &Driving, cars: &Query<&Car>) -> Vec3 {
    driving.0.and_then(|e| cars.get(e).ok()).map_or(player.pos, |c| c.pos)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::defs::{DEFS_DIR, Defs};
    use crate::map::{Block, FULL, Surface, Tile};

    /// A normal car standing at (x, 1, z), for tests.
    pub fn car_at(x: f32, z: f32, heading: f32) -> Car {
        let def = Defs::load(DEFS_DIR).unwrap().vehicle("car_red").clone();
        let half = Vec2::new(def.hitbox[1], def.hitbox[0]) / 2.0;
        Car { pos: Vec3::new(x, 1.0, z), heading, vel: Vec2::ZERO, half, steer: 0.0, input: Pedals::default(), handling: def.handling, rider: def.rider, impact: 0.0 }
    }

    #[test]
    fn arrows_and_wasd_move_alike() {
        let mut keys = ButtonInput::<KeyCode>::default();
        assert_eq!(movement(&keys), (0.0, 0.0));
        keys.press(KeyCode::ArrowUp);
        keys.press(KeyCode::ArrowLeft);
        assert_eq!(movement(&keys), (1.0, -1.0));
        keys.release_all();
        keys.press(KeyCode::KeyS);
        keys.press(KeyCode::KeyD);
        assert_eq!(movement(&keys), (-1.0, 1.0));
        keys.press(KeyCode::ArrowUp); // up and down together cancel out
        assert_eq!(movement(&keys).0, 0.0);
    }

    #[test]
    fn people_walk_around_cars_or_jump_onto_them() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Road, flow: 0 });
        let car = car_at(0.5, 0.5, 0.0);
        let cars = [&car];
        let on_car = Vec3::new(0.5, 1.0, 0.5);
        assert_eq!(walker_floor(&map, &cars, on_car, &[]), None, "can't walk into a car");
        let jumping = on_car.with_y(1.2);
        assert_eq!(walker_floor(&map, &cars, jumping, &[]), Some(car.roof()), "lands on the roof");
        assert_eq!(walker_floor(&map, &cars, Vec3::new(0.95, 1.0, 0.5), &[]), Some(1.0), "beside it");
        // a car that drove into you doesn't trap you
        assert!(blocking_cars(&map, &cars, on_car, &[]).is_empty());
    }

    /// Walking from `from` along `dir` (normalised) at `speed` for `frames` 1/60 s frames with
    /// `slide`: every position on the way.
    fn walk(map: &Map, from: Vec3, dir: Vec2, speed: f32, frames: usize) -> Vec<Vec3> {
        let mut at = vec![from];
        for _ in 0..frames {
            let p = *at.last().unwrap();
            at.push(slide(map, &[], p, dir.normalize() * speed / 60.0, &person_outline()).map_or(p, |(q, _)| q));
        }
        at
    }

    /// 12 x 12 cells of ground on level 0 with a post of `radius` at (6.5, 6.5).
    fn with_post(radius: f32) -> (Map, Vec2) {
        let mut map = crate::checks::maps::ground(12, 12);
        map.objects.push(crate::map::Object { pos: [6.5, 1.0, 6.5], angle: 0.0, sprite: "post".into(), size: [0.1, 0.1], lift: 0.0, radius, trunk: 0.0 });
        (map, Vec2::new(6.5, 6.5))
    }

    /// The closest any of `path` comes to `c`.
    fn closest(path: &[Vec3], c: Vec2) -> f32 {
        path.iter().map(|p| p.xz().distance(c)).fold(f32::INFINITY, f32::min)
    }

    #[test]
    fn people_slide_round_posts() {
        let (map, post) = with_post(0.1);
        let reach = 0.1 + PERSON_RADIUS;
        // diagonally (south-east), 0.07 off its middle: round it and on, hardly slower
        let path = walk(&map, Vec3::new(6.0, 1.0, 6.1), Vec2::ONE, WALK_SPEED, 200);
        let end = path.last().unwrap().xz();
        assert!(end.x > 7.0 && end.y > 7.0, "stuck on the post at {end}");
        assert!(closest(&path, post) > reach - 1e-3, "went through the post");
        // straight at its middle: stops at its edge and stays there, not a hair of jitter
        let path = walk(&map, Vec3::new(5.5, 1.0, 6.5), Vec2::X, RUN_SPEED, 120);
        let end = *path.last().unwrap();
        assert!((end.x - (post.x - reach)).abs() < 1e-3 && end.z == 6.5, "stopped at {end}");
        assert!(path[90..].iter().all(|p| *p == end), "jitters: {:?}", &path[90..]);
        // straight at it, 0.04 off its middle: inches round it
        let path = walk(&map, Vec3::new(5.5, 1.0, 6.54), Vec2::X, WALK_SPEED, 240);
        assert!(path.last().unwrap().x > 7.0, "caught on the post at {}", path.last().unwrap());
        assert!(closest(&path, post) > reach - 1e-3, "went through the post");
    }

    #[test]
    fn nothing_is_passed_through_at_speed() {
        // the thinnest post, and a frame of 0.4 s (a hitch) at running speed, both ways
        let (mut map, post) = with_post(0.02);
        crate::checks::maps::wall(&mut map, 9..10, 0..12);
        for dt in [1.0 / 60.0, 0.4] {
            let mut p = Vec3::new(5.5, 1.0, 6.5);
            for _ in 0..40 {
                p = slide(&map, &[], p, Vec2::X * RUN_SPEED * dt, &person_outline()).map_or(p, |(q, _)| q);
                assert!(p.x < post.x, "through the post at {p} (frame of {dt} s)");
            }
            let mut p = Vec3::new(7.5, 1.0, 6.5);
            for _ in 0..40 {
                p = slide(&map, &[], p, Vec2::X * RUN_SPEED * dt, &person_outline()).map_or(p, |(q, _)| q);
                assert!(p.x <= 9.0 - PERSON_RADIUS, "into the wall at {p} (frame of {dt} s)");
            }
        }
    }

    #[test]
    fn people_slide_along_walls_and_round_corners() {
        // a wall along z = 3 (cells z 3..4, x 0..12); walking 30 degrees into it from the south
        let mut map = crate::checks::maps::ground(12, 12);
        crate::checks::maps::wall(&mut map, 0..12, 3..4);
        let dir = Vec2::new(30f32.to_radians().cos(), -30f32.to_radians().sin());
        let path = walk(&map, Vec3::new(1.5, 1.0, 4.3), dir, WALK_SPEED, 120);
        let (a, b) = (path[100], path[120]);
        assert!((a.z - (4.0 + PERSON_RADIUS)).abs() < 1e-3, "not against the wall: {a}");
        let along = (b.x - a.x) * 60.0 / 20.0;
        assert!((along - WALK_SPEED * dir.x).abs() < 1e-3, "{along} cells/s along the wall, not {}", WALK_SPEED * dir.x);
        // a block x 5..12, z 0..5 with its corner at (5, 5): walking east 0.04 south of the line
        // of its south side rounds the corner and goes on along that side
        let mut map = crate::checks::maps::ground(12, 12);
        crate::checks::maps::wall(&mut map, 5..12, 0..5);
        let path = walk(&map, Vec3::new(4.0, 1.0, 5.04), Vec2::X, WALK_SPEED, 300);
        let end = *path.last().unwrap();
        assert!(end.x > 6.0, "caught on the corner at {end}");
        assert!(end.z > 5.0 + PERSON_RADIUS - 1e-3 && end.z < 5.2, "off the wall at {end}");
    }
}
