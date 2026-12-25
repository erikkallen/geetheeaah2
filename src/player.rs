//! The player: walking (W/A/S/D or the arrows move up/left/down/right on screen, diagonals
//! too, facing the way you go; Shift run, Space jump), getting in and out of
//! vehicles (E), riding on motorbikes, dying and respawning. Also animates every walker.
//! E at a car with a `Driver`: a carjacking (`Jacking`): step to the driver's door, pull them
//! out (pedestrians::throw_out), get in. A police car's crew isn't pulled out: they get out
//! themselves and arrest you (police.rs), the attempt is a crime.
//!
//! Running uses `Stamina`: it drains while running and refills while walking, standing or
//! driving; run dry and you walk until it is back to `run_again`. Numbers (and the pill that
//! gives some back, pickups.rs) in assets/defs/stamina.json.

use crate::AppState;
use crate::common::{
    Car, Driver, Driving, Fallen, Health, InPlay, Pedals, PERSON_HEIGHT, PERSON_STEP, Player, RespawnPoint, Sinking, RUN_SPEED, WALK_SPEED, Walk,
    blocking_cars, forward, movement, person_outline, right, slide, walk_frames, walker_floor,
};
use crate::editor::{Editor, MapRes};
use crate::events::{BrokeIn, Crime, CrimeKind, Died};
use crate::map::{Dir, Map, Surface};
use crate::schedule::Stage;
use crate::shapes::{self, PERSON_LIFT};
use crate::sprite;
use crate::water::Swimming;
use bevy::prelude::*;
use serde::Deserialize;

/// Keys (hints.rs names them in its texts).
pub const ENTER_KEY: KeyCode = KeyCode::KeyE;
pub const JUMP_KEY: KeyCode = KeyCode::Space;
pub const RUN_KEYS: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];

/// Distance per walk-cycle frame.
pub const STRIDE: f32 = 0.12;
/// How close to a car's side the player has to be to get in.
const ENTER_RANGE: f32 = 0.3;
const GRAVITY: f32 = 14.0;
/// Jump (Space): reaches about 0.45 of a level, enough to get onto or over a car.
const JUMP_SPEED: f32 = 3.6;
const PLAYER_HEALTH: f32 = 100.0;
/// Carjacking: seconds to step to the driver's door (then the driver is pulled out)...
const JACK_STEP: f32 = 0.25;
/// ...and until the player sits in the car and drives.
const JACK_TIME: f32 = 0.7;
/// Where the pulled-out driver lands: this far out from the door, and this far forward.
const THROW_OUT: f32 = 0.35;
const THROW_FORWARD: f32 = 0.25;

/// Taking `car` from its driver: `t` seconds in, from where the player stood (`from`) to its
/// door. Walking, punching and E wait meanwhile.
#[derive(Component)]
pub struct Jacking {
    pub car: Entity,
    from: Vec3,
    door: Vec3,
    t: f32,
    pulled: bool,
}

/// The "stamina" section of assets/defs/stamina.json (its own section: defs.rs skips it).
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct StaminaDefs {
    pub player: StaminaNumbers,
    pub pill: PillDef,
}

/// Seconds of running = max / drain; from empty to full standing or walking = max / regen.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct StaminaNumbers {
    pub max: f32,
    /// Used per second of running.
    pub drain: f32,
    /// Back per second when not running.
    pub regen: f32,
    /// Run dry, you can't run again until it is back to this.
    pub run_again: f32,
}

/// The pill pickup: its map sprite, the stamina it gives, seconds until it is back.
#[derive(Deserialize, Clone, Debug)]
pub struct PillDef {
    pub sprite: String,
    pub amount: f32,
    pub respawn: f32,
}

impl StaminaDefs {
    pub fn load(dir: &str) -> Result<StaminaDefs, String> {
        let file = format!("{dir}/stamina.json");
        let text = crate::files::read(&file).map_err(|e| format!("{file}: {e}"))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_value(doc["stamina"].clone()).map_err(|e| format!("{file}: stamina: {e}"))
    }
}

/// The player's breath for running.
#[derive(Component, Clone, Copy, Debug)]
pub struct Stamina {
    pub left: f32,
    pub max: f32,
    /// Ran dry: no running until `left` is back to `run_again`.
    pub spent: bool,
}

impl Stamina {
    pub fn full(n: &StaminaNumbers) -> Stamina {
        Stamina { left: n.max, max: n.max, spent: false }
    }

    /// One frame of `dt` s in which the player wants to run (or not); returns whether they do.
    pub fn step(&mut self, n: &StaminaNumbers, want_run: bool, dt: f32) -> bool {
        if self.spent && self.left >= n.run_again {
            self.spent = false;
        }
        let run = want_run && !self.spent && self.left > 0.0;
        if run {
            self.left -= n.drain * dt;
            if self.left <= 0.0 {
                (self.left, self.spent) = (0.0, true);
            }
        } else {
            self.left = (self.left + n.regen * dt).min(self.max);
        }
        run
    }

    /// A pill: `amount` more, up to the max. False (and it stays lying there) when already full.
    pub fn take(&mut self, amount: f32) -> bool {
        if self.left >= self.max {
            return false;
        }
        self.left = (self.left + amount).min(self.max);
        true
    }
}

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        let stamina = StaminaDefs::load(crate::defs::DEFS_DIR).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(stamina)
            .add_systems(OnEnter(AppState::Play), spawn_player)
            .add_systems(Update, (enter_exit, walk, jack).chain().in_set(Stage::Input))
            .add_systems(Update, player_death.in_set(Stage::Deaths))
            .add_systems(Update, (animate_walks, ride).chain().in_set(Stage::Effects));
    }
}

/// How far from the editor focus a doorway still counts as "near" (cells).
const DOOR_RANGE: f32 = 8.0;
/// How far from the editor focus to look for a start at all (cells).
const START_RANGE: i32 = 24;

/// Where the player starts, and their heading: outdoors on the floor of `level` (the editor's
/// edit level, so street level by default), near (x, z). Best is a sidewalk cell (plain ground
/// next to a road, nothing overhead) in front of a building's doorway within `DOOR_RANGE`;
/// then the nearest sidewalk; then the nearest open ground that isn't a roof. Facing the
/// nearest road cell.
pub fn start_spot(map: &Map, x: f32, z: f32, level: i32) -> Option<(Vec3, f32)> {
    let focus = Vec2::new(x, z);
    let sides = Dir::ALL.map(|d| d.step());
    let road = |c: IVec3| map.is_road(c);
    // ground floor gap in a building: an empty cell with blocks over it (a doorway, or any
    // covered spot such as under a bridge; ponytail: good enough for the generated city)
    let doorway = |c: IVec3| !map.blocks.contains_key(&(c + IVec3::Y).to_array()) && map.roof_over(c.x as f32 + 0.5, level as f32 + 1.0, c.z as f32 + 0.5).is_some();
    // (tier, distance, spot): lower tier is better
    let mut best: Option<(u8, f32, Vec3)> = None;
    for dx in -START_RANGE..=START_RANGE {
        for dz in -START_RANGE..=START_RANGE {
            let cell = IVec3::new(x.floor() as i32 + dx, level, z.floor() as i32 + dz);
            let p = Vec3::new(cell.x as f32 + 0.5, level as f32 + 1.0, cell.z as f32 + 0.5);
            // plain ground to stand on, at this level, with open sky above: not in a building,
            // not on water or a road
            let ground = map.blocks.get(&cell.to_array()).is_some_and(|b| b.surface == Surface::Ground);
            let Some(y) = map.ground_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP).filter(|_| ground) else { continue };
            if map.roof_over(p.x, p.y, p.z).is_some() {
                continue;
            }
            let dist = p.xz().distance(focus);
            let tier = if sides.iter().any(|&s| road(cell + s)) {
                if dist <= DOOR_RANGE && sides.iter().any(|&s| doorway(cell + s)) { 0 } else { 1 }
            } else if (1..=8).any(|i| map.blocks.contains_key(&(cell - IVec3::Y * i).to_array())) {
                // standing on something with no road beside it: likely a roof
                // ponytail: also rules out stacked hills; only this fallback tier cares
                continue;
            } else {
                2
            };
            if best.is_none_or(|(t, d, _)| (tier, dist) < (t, d)) {
                best = Some((tier, dist, p.with_y(y)));
            }
        }
    }
    let (_, _, spot) = best?;
    // face the nearest road cell on this level (north if there is none)
    let to_road = map
        .blocks
        .iter()
        .filter(|(k, b)| k[1] == level && b.surface.drivable())
        .map(|(k, _)| Vec2::new(k[0] as f32 + 0.5, k[2] as f32 + 0.5) - spot.xz())
        .min_by(|a, b| a.length().total_cmp(&b.length()));
    // heading 0 = north (-z), clockwise: forward(h) = (sin h, -cos h)
    let heading = to_road.map_or(0.0, |v| v.x.atan2(-v.y));
    Some((spot, heading))
}

fn spawn_player(
    mut commands: Commands,
    assets: Res<AssetServer>,
    map: Res<MapRes>,
    ed: Res<Editor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut driving: ResMut<Driving>,
    stamina: Res<StaminaDefs>,
) {
    driving.0 = None;
    let (pos, heading) = start_spot(&map.map, ed.focus.x, ed.focus.z, ed.level).unwrap_or((ed.focus, 0.0));
    // ponytail: respawn where play started; shops.rs then moves the player to the hospital
    commands.insert_resource(RespawnPoint(pos));
    let frames = walk_frames(&mut meshes, shapes::BODY_HALF);
    commands.spawn((
        InPlay,
        Mesh3d(frames[0].clone()),
        MeshMaterial3d(materials.add(sprite::material(assets.load("textures/player_walk.png")))),
        sprite::transform(pos, heading, PERSON_LIFT),
        Player { pos, heading, vy: 0.0 },
        Walk { frames, walked: 0.0, moving: false },
        Health::new(PLAYER_HEALTH),
        Stamina::full(&stamina.player),
    ));
}

fn walk(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    defs: Res<StaminaDefs>,
    cars: Query<&Car>,
    mut player: Single<(Entity, &mut Player, &mut Walk, &mut Transform, &mut Stamina, Has<Sinking>, Has<Jacking>, Has<crate::common::Ferried>, Has<Fallen>)>,
) {
    let (e, p, w, t, stamina, sinking, jacking, ferried, fallen) = &mut *player;
    w.moving = false;
    let dt = time.delta_secs();
    if driving.0.is_some() || *sinking || *jacking || *ferried || *fallen {
        stamina.step(&defs.player, false, dt);
        return;
    }
    // move by direction on screen (the camera looks down with -z up), facing the way you go
    let dir = walk_dir(movement(&keys));
    if dir != Vec2::ZERO {
        p.heading = dir.x.atan2(-dir.y);
    }
    let outline = person_outline();
    let all_cars: Vec<&Car> = cars.iter().collect();
    let cars = blocking_cars(&map.map, &all_cars, p.pos, &outline);
    let floor_here = walker_floor(&map.map, cars, p.pos, &[]);
    let on_floor = floor_here.is_some_and(|f| p.pos.y - f < 0.02) && p.vy <= 0.0;
    if on_floor && keys.just_pressed(JUMP_KEY) {
        p.vy = JUMP_SPEED;
    }
    let run = stamina.step(&defs.player, dir != Vec2::ZERO && keys.any_pressed(RUN_KEYS), dt);
    if dir != Vec2::ZERO {
        let step = dir * if run { RUN_SPEED } else { WALK_SPEED } * dt;
        // sliding round whatever is in the way instead of sticking to it
        if let Some((next, floor)) = slide(&map.map, cars, p.pos, step, &outline) {
            w.walked += next.xz().distance(p.pos.xz());
            w.moving = true;
            p.pos = next.with_y(next.y.max(floor)); // step up at once
        }
    }
    // jumping and falling
    if let Some(floor) = walker_floor(&map.map, cars, p.pos, &[]) {
        p.vy -= GRAVITY * dt;
        p.pos.y += p.vy * dt;
        if p.pos.y <= floor {
            p.pos.y = floor;
            p.vy = 0.0;
        }
    }
    **t = sprite::transform(p.pos, p.heading, PERSON_LIFT);
    // in the water (not jumping over it): water.rs takes over
    if p.vy == 0.0 && map.map.water_at(p.pos.x, p.pos.y, p.pos.z, PERSON_HEIGHT, PERSON_STEP) {
        commands.entity(*e).insert((Swimming::default(), Sinking(0.0)));
    }
}

/// The walking direction for `movement`'s (up/down, right/left): x east, y south (+z), length
/// 1 or 0. Up on screen is north (-z).
pub fn walk_dir((ahead, side): (f32, f32)) -> Vec2 {
    Vec2::new(side, -ahead).normalize_or_zero()
}

/// Spots to stand beside a car, on the ground: the driver's door first (left), then the other
/// side, then front and back.
fn doors(map: &Map, c: &Car) -> impl Iterator<Item = Vec3> {
    let (s, f) = (right(c.heading) * (c.half.y + 0.15), forward(c.heading) * (c.half.x + 0.15));
    [-s, s, f, -f].into_iter().filter_map(|o| {
        let spot = c.pos + Vec3::new(o.x, 0.0, o.y);
        Some(spot.with_y(map.ground_at(spot.x, spot.y, spot.z, PERSON_HEIGHT, PERSON_STEP)?))
    })
}

/// Where a driver pulled out of `c` by its door `door` lands: a bit further out and forward,
/// or by the door if that's a wall.
fn landing(map: &Map, c: &Car, door: Vec3) -> Vec3 {
    let out = (door - c.pos).with_y(0.0).normalize_or_zero();
    let fwd = forward(c.heading);
    let fwd = Vec3::new(fwd.x, 0.0, fwd.y);
    [door + out * THROW_OUT + fwd * THROW_FORWARD, door + out * THROW_OUT, door + fwd * THROW_FORWARD]
        .into_iter()
        .find_map(|p| Some(p.with_y(map.ground_at(p.x, door.y, p.z, PERSON_HEIGHT, PERSON_STEP)?)))
        .unwrap_or(door)
}

/// E: get into the nearest car in reach (pulling its driver out first), or out of the one
/// you're driving (also while it sinks).
#[allow(clippy::too_many_arguments)]
fn enter_exit(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<MapRes>,
    mut driving: ResMut<Driving>,
    mut crimes: MessageWriter<Crime>,
    mut broke_in: MessageWriter<BrokeIn>,
    player: Single<(Entity, &mut Player, &mut Visibility), (Without<Sinking>, Without<Jacking>, Without<crate::common::Ferried>, Without<Fallen>)>,
    cars: Query<(Entity, &Car, Has<Driver>, Has<crate::police::Police>, Has<Sinking>), Without<crate::damage::Wreck>>,
) {
    if !keys.just_pressed(ENTER_KEY) {
        return;
    }
    let (pe, mut p, mut vis) = player.into_inner();
    match driving.0 {
        Some(e) => {
            let Ok((_, c, ..)) = cars.get(e) else { return };
            if let Some(spot) = doors(&map.map, c).next() {
                p.pos = spot;
                p.heading = c.heading;
                p.vy = 0.0;
                *vis = Visibility::Inherited;
                driving.0 = None;
            }
        }
        None => {
            let near = cars
                .iter()
                .filter(|(_, c, _, _, sinking)| !sinking && c.covers(p.pos.xz(), ENTER_RANGE))
                .min_by(|a, b| a.1.pos.distance(p.pos).total_cmp(&b.1.pos.distance(p.pos)));
            let Some((e, c, driver, police, _)) = near else { return };
            if driver {
                // carjacking: a crime (when a cop sees it); a parked car only if its alarm goes off
                crimes.write(Crime { by: pe, kind: CrimeKind::CarTheft, at: p.pos });
            }
            if driver && police {
                // the crew stays in charge: the crime gets them out of the car and after you
            } else if driver {
                let door = doors(&map.map, c).next().unwrap_or(p.pos);
                commands.entity(e).remove::<(crate::traffic::CarAi, Driver)>().insert(crate::alarms::Stolen);
                commands.entity(pe).insert(Jacking { car: e, from: p.pos, door, t: 0.0, pulled: false });
            } else {
                broke_in.write(BrokeIn { by: pe, car: e });
                driving.0 = Some(e);
                *vis = Visibility::Hidden;
            }
        }
    }
}

/// A carjacking under way: to the door, the driver out, in.
#[allow(clippy::too_many_arguments)]
fn jack(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    mut driving: ResMut<Driving>,
    mut crimes: MessageWriter<Crime>,
    player: Single<(Entity, &mut Player, &mut Walk, &mut Visibility, &mut Transform, &mut Jacking)>,
    mut cars: Query<&mut Car, (Without<Sinking>, Without<crate::damage::Wreck>)>,
) {
    let (pe, mut p, mut w, mut vis, mut t, mut j) = player.into_inner();
    let Ok(mut c) = cars.get_mut(j.car) else {
        // burnt out or sunk meanwhile
        commands.entity(pe).remove::<Jacking>();
        return;
    };
    // the car waits
    (c.vel, c.input) = (Vec2::ZERO, Pedals::default());
    j.t += time.delta_secs();
    let k = (j.t / JACK_STEP).min(1.0);
    let next = j.from.lerp(j.door, k);
    w.walked += next.distance(p.pos);
    w.moving = k < 1.0;
    p.pos = next;
    let to_car = c.pos.xz() - p.pos.xz();
    if to_car.length_squared() > 1e-6 {
        p.heading = to_car.x.atan2(-to_car.y);
    }
    *t = sprite::transform(p.pos, p.heading, PERSON_LIFT);
    if k >= 1.0 && !j.pulled {
        j.pulled = true;
        // from the driver's seat, out past the player
        let seat = c.pos.lerp(j.door, 0.3).with_y(j.door.y);
        crate::pedestrians::throw_out(&mut commands, seat, landing(&map.map, &c, j.door), pe, c.rider.then_some(j.car));
        crimes.write(Crime { by: pe, kind: CrimeKind::Assault, at: p.pos });
    }
    if j.t >= JACK_TIME {
        driving.0 = Some(j.car);
        *vis = Visibility::Hidden;
        commands.entity(pe).remove::<Jacking>();
    }
}

/// Health at 0 (blown up, drowned, later shot): back at the respawn point, healed.
fn player_death(
    mut commands: Commands,
    respawn: Res<RespawnPoint>,
    mut driving: ResMut<Driving>,
    mut died: MessageWriter<Died>,
    cars: Query<&Car>,
    player: Single<(Entity, &mut Player, &mut Health, &mut Stamina, &mut Visibility)>,
) {
    let (e, mut p, mut h, mut stamina, mut vis) = player.into_inner();
    if h.hp > 0.0 {
        return;
    }
    let at = driving.0.and_then(|c| cars.get(c).ok()).map_or(p.pos, |c| c.pos);
    driving.0 = None;
    p.pos = respawn.0;
    p.vy = 0.0;
    h.hp = h.max;
    (stamina.left, stamina.spent) = (stamina.max, false);
    *vis = Visibility::Inherited;
    commands.entity(e).remove::<(Sinking, Swimming, Jacking)>();
    died.write(Died { entity: e, source: None, at });
}

/// On a motorbike (a vehicle with a rider) you stay visible, sitting on it: the seated shape
/// instead of the standing one `animate_walks` just set (which comes back when you get off).
fn ride(
    driving: Res<Driving>,
    cars: Query<&Car>,
    player: Single<(&mut Transform, &mut Visibility, &mut Mesh3d), With<Player>>,
    look: Option<Res<crate::character::PlayerLook>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut seated: Local<Option<(f32, Handle<Mesh>)>>,
) {
    let Some(c) = driving.0.and_then(|e| cars.get(e).ok()).filter(|c| c.rider) else { return };
    let (mut t, mut vis, mut mesh) = player.into_inner();
    let half = look.map_or(shapes::BODY_HALF, |l| crate::character::BODY_HALVES[l.body]);
    if seated.as_ref().is_none_or(|s| s.0 != half) {
        *seated = Some((half, meshes.add(shapes::rider(half))));
    }
    mesh.0 = seated.as_ref().unwrap().1.clone();
    *vis = Visibility::Inherited;
    *t = sprite::transform(c.pos, c.heading, shapes::CAR_LIFT + shapes::saddle()).with_scale(Vec3::splat(shapes::RIDER_SCALE));
}

/// Walk-cycle frames for everyone walking (player and pedestrians).
fn animate_walks(mut q: Query<(&Walk, &mut Mesh3d)>) {
    for (w, mut mesh) in &mut q {
        let frame = if w.moving { (w.walked / STRIDE) as usize % 4 } else { 0 };
        if mesh.0 != w.frames[frame] {
            mesh.0 = w.frames[frame].clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::forward;
    use crate::map::{Block, FULL, Tile};

    fn block(surface: Surface) -> Block {
        Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface, flow: 0 }
    }

    /// Ground at level 0 over x, z in 0..10, with a road along z = 0.
    fn street() -> Map {
        let mut map = Map::default();
        for x in 0..10 {
            for z in 0..10 {
                map.blocks.insert([x, 0, z], block(if z == 0 { Surface::Road } else { Surface::Ground }));
            }
        }
        map
    }

    /// A 3x3 building over x 4..7, z 2..5, two levels high, with a hollow ground floor room at
    /// (5, 3) and a doorway at (5, 2) facing the road side.
    fn with_building(mut map: Map) -> Map {
        for x in 4..7 {
            for z in 2..5 {
                for l in 1..3 {
                    let room = l == 1 && x == 5 && (z == 3 || z == 2);
                    if !room {
                        map.blocks.insert([x, l, z], block(Surface::Ground));
                    }
                }
            }
        }
        map
    }

    #[test]
    fn starts_in_front_of_the_doorway_facing_the_street() {
        let map = with_building(street());
        // the camera looks right into the room
        let (p, heading) = start_spot(&map, 5.5, 3.5, 0).unwrap();
        assert_eq!(p, Vec3::new(5.5, 1.0, 1.5), "sidewalk in front of the doorway");
        assert!(map.building_above(p.x, p.y, p.z).is_empty());
        assert!((forward(heading) - Vec2::new(0.0, -1.0)).length() < 1e-4, "faces the road to the north");
    }

    #[test]
    fn without_a_doorway_the_nearest_sidewalk() {
        let mut map = with_building(street());
        map.blocks.insert([5, 1, 2], block(Surface::Ground)); // brick up the doorway
        let (p, _) = start_spot(&map, 8.5, 6.5, 0).unwrap();
        assert_eq!((p.x, p.z), (8.5, 1.5));
    }

    #[test]
    fn open_ground_without_roads_or_water() {
        let mut map = Map::default();
        map.blocks.insert([0, 0, 0], block(Surface::Water));
        map.blocks.insert([1, 0, 0], block(Surface::Ground));
        let (p, heading) = start_spot(&map, 0.5, 0.5, 0).unwrap();
        assert_eq!((p, heading), (Vec3::new(1.5, 1.0, 0.5), 0.0));
        map.blocks.remove(&[1, 0, 0]);
        assert_eq!(start_spot(&map, 0.5, 0.5, 0), None, "never on water");
    }

    #[test]
    fn running_drains_stamina_and_walking_brings_it_back() {
        let n = StaminaDefs::load(crate::defs::DEFS_DIR).unwrap().player;
        let mut s = Stamina::full(&n);
        let dt = 1.0 / 60.0;
        let mut ran = 0.0;
        while s.step(&n, true, dt) {
            ran += dt;
        }
        assert!((ran - n.max / n.drain).abs() < 2.0 * dt, "runs max / drain seconds, ran {ran}");
        assert!(s.spent && s.left <= n.regen * dt, "run dry (and refilling from the next frame)");
        // holding Shift on: walking, and it refills, but no running before `run_again`
        let mut waited = 0.0;
        while !s.step(&n, true, dt) {
            waited += dt;
            assert!(waited < 60.0, "never ran again");
        }
        assert!((waited - n.run_again / n.regen).abs() < 2.0 * dt, "ran again after {waited} s");
        // not running: back to full and no further
        for _ in 0..(60.0 * n.max / n.regen) as usize + 10 {
            assert!(!s.step(&n, false, dt));
        }
        assert_eq!(s.left, s.max);
    }

    #[test]
    fn a_pill_gives_stamina_up_to_the_max() {
        let d = StaminaDefs::load(crate::defs::DEFS_DIR).unwrap();
        let mut s = Stamina { left: 0.0, max: d.player.max, spent: true };
        assert!(s.take(d.pill.amount));
        assert_eq!(s.left, d.pill.amount.min(s.max));
        assert!(s.step(&d.player, true, 0.01) == (d.pill.amount >= d.player.run_again), "enough to run again at once");
        s.left = s.max;
        assert!(!s.take(d.pill.amount), "full: it stays");
        assert!(crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap().object(&d.pill.sprite).is_some(), "an editor preset");
    }

    #[test]
    fn speeds_on_foot_in_order() {
        // strolling pedestrians < officers on foot = you walking < pedestrians fleeing < you running
        use crate::pedestrians::{PANIC_SPEED, PEDESTRIAN_SPEED};
        use crate::police::OFFICER_SPEED;
        assert!(PEDESTRIAN_SPEED < WALK_SPEED);
        assert_eq!(OFFICER_SPEED, WALK_SPEED, "walking you don't get away, nor do they catch up");
        assert!(WALK_SPEED < PANIC_SPEED && PANIC_SPEED < RUN_SPEED, "running you catch a fleeing pedestrian");
        assert!(RUN_SPEED - PANIC_SPEED < 0.2 * RUN_SPEED, "but only just");
        let n = StaminaDefs::load(crate::defs::DEFS_DIR).unwrap().player;
        // a full run gets you out of the sight of an officer right behind you
        assert!((RUN_SPEED - OFFICER_SPEED) * n.max / n.drain > crate::police::SIGHT);
    }

    #[test]
    fn every_vehicle_beats_running() {
        let d = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap();
        assert!(!d.vehicles.is_empty());
        for (k, v) in &d.vehicles {
            assert!(v.handling.max_speed > RUN_SPEED * 1.1, "{k} ({}) is no faster than running", v.handling.max_speed);
        }
    }

    #[test]
    fn walking_by_direction() {
        // (up/down, right/left) -> direction, and the heading it faces
        for ((ahead, side), dir) in [((1.0, 0.0), Vec2::NEG_Y), ((-1.0, 0.0), Vec2::Y), ((0.0, 1.0), Vec2::X), ((0.0, -1.0), Vec2::NEG_X)] {
            let d = walk_dir((ahead, side));
            assert_eq!(d, dir);
            assert!((forward(d.x.atan2(-d.y)) - d).length() < 1e-5);
        }
        let diag = walk_dir((1.0, 1.0));
        assert!((diag.length() - 1.0).abs() < 1e-5 && diag.x > 0.0 && diag.y < 0.0, "up-right, not faster");
        assert_eq!(walk_dir((0.0, 0.0)), Vec2::ZERO);
    }

    /// Headless: the keys walk the player that way on the play camera's screen, facing it.
    #[test]
    fn keys_walk_that_way_on_screen() {
        use bevy::time::TimeUpdateStrategy;
        use KeyCode::{ArrowLeft, ArrowRight, KeyD, KeyS, KeyW};
        let d = std::f32::consts::FRAC_1_SQRT_2;
        // keys, and the way they should go on screen: (right, up)
        let moves: [(&[KeyCode], Vec2); 5] = [(&[KeyW], Vec2::Y), (&[ArrowLeft], Vec2::NEG_X), (&[KeyS], Vec2::NEG_Y), (&[ArrowRight], Vec2::X), (&[KeyW, KeyD], Vec2::new(d, d))];
        let defs = StaminaDefs::load(crate::defs::DEFS_DIR).unwrap();
        let start = Vec3::new(5.5, 1.0, 5.5);
        for (ks, want) in moves {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 60.0)))
                .insert_resource(MapRes { map: street(), generation: 0 })
                .insert_resource(defs.clone())
                .init_resource::<Driving>()
                .init_resource::<crate::editor::MeshView>()
                .init_resource::<crate::camera::View>()
                .init_resource::<ButtonInput<KeyCode>>()
                .add_systems(Update, (walk, crate::camera::follow_camera).chain());
            let player = app.world_mut().spawn((Player { pos: start, heading: 0.0, vy: 0.0 }, Walk { frames: default(), walked: 0.0, moving: false }, Transform::default(), Stamina::full(&defs.player))).id();
            let cam = app.world_mut().spawn((Camera3d::default(), Transform::from_translation(start + Vec3::Y * 6.0))).id();
            for &k in ks {
                app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(k);
            }
            for _ in 0..31 {
                app.update();
            }
            let p = app.world().get::<Player>(player).unwrap();
            let c = app.world().get::<Transform>(cam).unwrap();
            let delta = p.pos - start;
            let screen = Vec2::new(delta.dot(*c.right()), delta.dot(*c.up()));
            assert!(screen.normalize_or_zero().dot(want) > 0.999, "{ks:?}: {screen} on screen, want {want}");
            assert!((delta.length() - WALK_SPEED * 0.5).abs() < 0.02, "{ks:?}: walked {} in 0.5 s", delta.length());
            assert!(forward(p.heading).dot(delta.xz().normalize()) > 0.999, "{ks:?}: faces the way it walks");
        }
    }

    #[test]
    fn never_on_a_roof() {
        // looking at the top of a building, with the edit level on its roof
        let map = with_building(street());
        assert_eq!(start_spot(&map, 5.5, 3.5, 2), None);
    }
}
