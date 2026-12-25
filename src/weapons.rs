//! Weapons: the weapon bar and shooting (F or Left Ctrl, on foot). Guns and ammo are picked up in pickups.rs.
//!
//! The bar (`WeaponBar` on the player) holds the fists, always there, and every gun carried;
//! 1-9 or the scroll wheel pick a slot, Z / X step back and forth (E is enter car). `Weapon` on
//! the player is the gun in hand, kept in step with the bar by `bar_input`: no `Weapon` with the
//! fists in hand.
//!
//! A shot is hitscan: each pellet flies along the player's heading (plus some spread) and hits
//! the nearest pedestrian, car or wall in range. Hits send `Damage`; damage.rs and the victim's
//! owner do the rest (pedestrians die, cars smash, burn and explode). Every shot sends
//! `ShotFired` (pedestrians panic) and shooting is a `Crime` (police). Numbers per gun:
//! assets/defs/weapons.json. A weapon with a "projectile" there sends that off instead of
//! pellets: explosives.rs takes it from there. What is thrown goes when the key is let go, further
//! the longer it was held (`Windup`).

use crate::common::{Car, Dead, Driving, Health, InPlay, PERSON_RADIUS, Pedestrian, Player, Rng, Sinking, Weapon, forward, right};
use crate::defs::Defs;
use crate::editor::MapRes;
use crate::events::{Busted, Crime, CrimeKind, Damage, Died, ShotFired};
use crate::map::{Map, raycast};
use crate::schedule::Stage;
use crate::sprite;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;

pub struct WeaponsPlugin;

impl Plugin for WeaponsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Windup>()
            .add_systems(Startup, load_effects)
            .add_systems(Update, bar_input.in_set(Stage::Input))
            .add_systems(Update, fire.in_set(Stage::Combat))
            .add_systems(Update, (fade, drop_on_death).in_set(Stage::Effects));
    }
}

/// The fire button (Space jumps, E enters cars, Shift runs).
pub const FIRE_KEY: KeyCode = KeyCode::KeyF;
/// All that fire; hints name the first.
pub const FIRE_KEYS: [KeyCode; 2] = [FIRE_KEY, KeyCode::ControlLeft];
/// A tap throws this far (cells), holding for `WINDUP_SECS` the weapon's whole `range`.
const MIN_THROW: f32 = 1.2;
const WINDUP_SECS: f32 = 1.0;

/// About to throw: seconds the fire key has been held.
#[derive(Resource, Default)]
pub struct Windup(pub Option<f32>);

/// How far a throw goes after holding the key for `held` seconds, for a weapon that throws up to `range`.
pub fn throw_range(range: f32, held: f32) -> f32 {
    MIN_THROW.min(range).lerp(range, (held / WINDUP_SECS).min(1.0))
}
/// Keys that pick a weapon bar slot: 1 the fists, 2.. the guns.
pub const SLOT_KEYS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];
/// Step to the previous / next slot (Q / E would clash with E, enter car).
pub const PREV_KEY: KeyCode = KeyCode::KeyZ;
pub const NEXT_KEY: KeyCode = KeyCode::KeyX;
/// Things more than this far above or below the shooter (another level) are out of reach.
const LEVEL_REACH: f32 = 0.6;
/// Where the gun is, from the player's feet: a bit ahead, to the right, at hip height.
const HAND_FORWARD: f32 = 0.1;
const HAND_RIGHT: f32 = 0.04;
pub const HAND_HEIGHT: f32 = 0.25;
/// Seconds a muzzle flash and a tracer stay on screen (they thin out meanwhile).
const FLASH_TIME: f32 = 0.05;
const TRACER_TIME: f32 = 0.08;
const FLASH_SIZE: f32 = 0.18;
const TRACER_WIDTH: f32 = 0.025;
/// Shooting is reported to the police at most this often (seconds).
const CRIME_EVERY: f32 = 1.0;

/// The weapons the player carries: slot 0 the fists, then the guns in the order picked up.
#[derive(Component, Clone, Debug, Default)]
pub struct WeaponBar {
    pub guns: Vec<Weapon>,
    /// The slot in hand: 0 the fists, `i` is `guns[i - 1]`.
    pub selected: usize,
    /// The `Weapon` `bar_input` last put in the player's hand, to see what others did to it since.
    hand: Option<Weapon>,
}

impl WeaponBar {
    /// The gun in hand; `None` with the fists.
    pub fn held(&self) -> Option<&Weapon> {
        self.guns.get(self.selected.checked_sub(1)?)
    }

    /// Adds `ammo` to gun `kind`, a new one going at the end of the bar (and in hand when the
    /// fists are). Returns its slot.
    pub fn add(&mut self, kind: &str, ammo: u32) -> usize {
        if let Some(i) = self.guns.iter().position(|g| g.kind == kind) {
            self.guns[i].ammo += ammo;
            return i + 1;
        }
        self.guns.push(Weapon { kind: kind.into(), ammo });
        if self.selected == 0 {
            self.selected = self.guns.len();
        }
        self.guns.len()
    }

    /// Takes slot `slot` in hand, if there is one.
    pub fn select(&mut self, slot: usize) {
        if slot <= self.guns.len() {
            self.selected = slot;
        }
    }

    /// `step` slots on (negative: back), round the end to the start.
    pub fn cycle(&mut self, step: i32) {
        self.selected = (self.selected as i32 + step).rem_euclid(self.guns.len() as i32 + 1) as usize;
    }

    /// What others did to the `Weapon` in hand since `bar_input` last set it: shots fired take
    /// ammo off its slot, a gun put in hand (scenarios) joins the bar in hand, the gun taken away
    /// (busted) leaves only the fists.
    fn take_hand(&mut self, now: Option<&Weapon>) {
        let key = |w: Option<&Weapon>| w.map(|w| (w.kind.clone(), w.ammo));
        let was = self.hand.take();
        match (now, was.as_ref()) {
            _ if key(now) == key(was.as_ref()) => {}
            // by difference, so ammo picked up meanwhile stays
            (Some(w), Some(was)) if w.kind == was.kind => {
                let slot = self.add(&w.kind, w.ammo);
                self.guns[slot - 1].ammo -= was.ammo.min(self.guns[slot - 1].ammo);
            }
            (Some(w), _) => self.selected = self.add(&w.kind, w.ammo),
            (None, _) => *self = WeaponBar::default(),
        }
    }
}

/// Meshes and materials for the shot effects, made once.
#[derive(Resource)]
struct ShotFx {
    flash: (Handle<Mesh>, Handle<StandardMaterial>),
    tracer: (Handle<Mesh>, Handle<StandardMaterial>),
}

/// A short-lived effect: thins out sideways and is removed after `total` seconds.
#[derive(Component)]
struct Fade {
    left: f32,
    total: f32,
    width: f32,
}

fn load_effects(mut commands: Commands, assets: Res<AssetServer>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    // bright and see-through: unlit, blended
    let mut glow = |name: &str| {
        materials.add(StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, ..sprite::material(assets.load(format!("textures/{name}.png"))) })
    };
    let (flash, tracer) = (glow("muzzle_flash"), glow("tracer"));
    commands.insert_resource(ShotFx {
        flash: (meshes.add(sprite::quad(1.0, 1.0, 0.0, 1.0)), flash),
        tracer: (meshes.add(sprite::quad(1.0, 1.0, 0.0, 1.0)), tracer),
    });
}

/// Distance along a ray (`dir` normalised) to where it enters a circle; 0 if it starts inside.
pub fn ray_circle(from: Vec2, dir: Vec2, centre: Vec2, radius: f32) -> Option<f32> {
    let to = centre - from;
    let along = to.dot(dir);
    let miss2 = to.length_squared() - along * along;
    if miss2 > radius * radius {
        return None;
    }
    let half_chord = (radius * radius - miss2).sqrt();
    (along + half_chord >= 0.0).then(|| (along - half_chord).max(0.0))
}

/// Distance along a ray to where it enters a car's footprint (the box `Car::covers` tests).
pub fn ray_car(from: Vec2, dir: Vec2, car: &Car) -> Option<f32> {
    ray_box(from, dir, (car.pos.xz(), car.heading, car.half))
}

/// Distance along a ray to where it enters a box: its middle, heading, and half its length and width.
fn ray_box(from: Vec2, dir: Vec2, (at, heading, half): (Vec2, f32, Vec2)) -> Option<f32> {
    // in the box's frame: x along its length, y across
    let (f, r) = (forward(heading), right(heading));
    let rel = from - at;
    let (o, d) = (Vec2::new(rel.dot(f), rel.dot(r)), Vec2::new(dir.dot(f), dir.dot(r)));
    let (mut near, mut far) = (0.0_f32, f32::INFINITY);
    for a in 0..2 {
        if d[a] == 0.0 {
            if o[a].abs() > half[a] {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((-half[a] - o[a]) / d[a], (half[a] - o[a]) / d[a]);
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
    }
    (near <= far).then_some(near)
}

/// How far a shot from `from` (at hand height) along `dir` gets before a wall, up to `range`.
pub fn wall_distance(map: &Map, from: Vec3, dir: Vec2, range: f32) -> f32 {
    raycast(map, from, Vec3::new(dir.x, 0.0, dir.y), None).map_or(range, |h| h.point.xz().distance(from.xz()).min(range))
}

/// How far a shot from `from` along `dir` gets before an object standing in the way (tree
/// trunk, lamp post, bench: anything with a blocking radius) on level `y`, up to `range`.
pub fn object_distance(map: &Map, from: Vec2, dir: Vec2, y: f32, range: f32) -> f32 {
    let to = from + dir * range;
    map.objects_in(from.min(to), from.max(to))
        .into_iter()
        .map(|i| &map.objects[i])
        .filter(|o| (o.pos[1] - y).abs() < LEVEL_REACH)
        .filter_map(|o| {
            let at = Vec2::new(o.pos[0], o.pos[2]);
            if o.long() { ray_box(from, dir, (at, o.angle, Vec2::new(o.radius, o.size[0] / 2.0))) } else { ray_circle(from, dir, at, o.radius) }
        })
        .fold(range, f32::min)
}

/// Picks a weapon bar slot (1-9, Z / X, the scroll wheel) and puts its gun in the player's
/// hand as `Weapon` (none for the fists).
fn bar_input(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    player: Single<(Entity, Option<&Weapon>, Option<&mut WeaponBar>), With<Player>>,
) {
    let (pe, now, bar) = player.into_inner();
    let missing = bar.is_none();
    let mut new = WeaponBar::default();
    let bar = match bar {
        Some(b) => b.into_inner(),
        None => &mut new,
    };
    bar.take_hand(now);
    if let Some(slot) = SLOT_KEYS.iter().position(|&k| keys.just_pressed(k)) {
        bar.select(slot);
    }
    // wheel up: back, down: on
    let wheel = scroll.delta.y;
    bar.cycle(keys.just_pressed(NEXT_KEY) as i32 - keys.just_pressed(PREV_KEY) as i32 + (wheel < 0.0) as i32 - (wheel > 0.0) as i32);
    let held = bar.held().cloned();
    if held.as_ref().map(|w| (&w.kind, w.ammo)) != now.map(|w| (&w.kind, w.ammo)) {
        match &held {
            Some(w) => commands.entity(pe).insert(w.clone()),
            None => commands.entity(pe).remove::<Weapon>(),
        };
    }
    bar.hand = held;
    if missing {
        commands.entity(pe).insert(new);
    }
}

/// The fire key held: fire at the gun's rate while there is ammo; let go: throw.
#[allow(clippy::too_many_arguments)]
fn fire(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<MapRes>,
    defs: Res<Defs>,
    driving: Res<Driving>,
    fx: Res<ShotFx>,
    mut rng: ResMut<Rng>,
    player: Single<(Entity, &Player, &mut Weapon), (Without<Sinking>, Without<crate::common::Fallen>)>,
    pedestrians: Query<(Entity, &Pedestrian, &Health), Without<Dead>>,
    cars: Query<(Entity, &Car), Without<Sinking>>,
    mut damage: MessageWriter<Damage>,
    mut shots: MessageWriter<ShotFired>,
    mut crimes: MessageWriter<Crime>,
    mut windup: ResMut<Windup>,
    // (a pair: a system takes at most 16 parameters)
    (mut cooldown, mut next_crime): (Local<f32>, Local<f32>),
) {
    *cooldown = (*cooldown - time.delta_secs()).max(0.0);
    let (pe, p, mut weapon) = player.into_inner();
    // ponytail: no shooting from a car yet
    let held = windup.0.take();
    let pressed = keys.any_pressed(FIRE_KEYS);
    if driving.0.is_some() || *cooldown > 0.0 || weapon.ammo == 0 {
        return;
    }
    let Some(def) = defs.weapons.get(&weapon.kind) else { return };
    let mut range = def.range;
    if def.projectile.as_ref().is_some_and(|s| s.thrown) {
        if pressed {
            windup.0 = Some(held.map_or(0.0, |t| t + time.delta_secs()));
            return;
        }
        // (let go while they couldn't throw, say knocked over: no throw)
        let Some(held) = held.filter(|_| keys.any_just_released(FIRE_KEYS)) else { return };
        range = throw_range(range, held);
    } else if !pressed {
        return;
    }
    *cooldown = 1.0 / def.shots_per_second;
    weapon.ammo -= 1;

    let (fwd, side) = (forward(p.heading), right(p.heading));
    let hand2 = p.pos.xz() + fwd * HAND_FORWARD + side * HAND_RIGHT;
    let hand = Vec3::new(hand2.x, p.pos.y + HAND_HEIGHT, hand2.y);
    // a throw makes no noise
    if !def.projectile.as_ref().is_some_and(|s| s.thrown) {
        shots.write(ShotFired { shooter: pe, from: hand, heading: p.heading });
    }
    if time.elapsed_secs() >= *next_crime {
        *next_crime = time.elapsed_secs() + CRIME_EVERY;
        crimes.write(Crime { by: pe, kind: CrimeKind::Shooting, at: p.pos });
    }
    if let Some(shot) = &def.projectile {
        commands.spawn((InPlay, crate::explosives::Projectile::launch(def, shot, range, p, pe)));
        return;
    }
    spawn_fade(&mut commands, &fx.flash, sprite::transform(hand + Vec3::new(fwd.x, 0.0, fwd.y) * FLASH_SIZE / 2.0, p.heading, 0.0), FLASH_SIZE, FLASH_SIZE, FLASH_TIME);

    // ponytail: a pedestrian dies of one hit, so "killed" is per frame; track health if they get tougher
    let mut killed = Vec::new();
    let near_level = |y: f32| (y - p.pos.y).abs() < LEVEL_REACH;
    for _ in 0..def.pellets {
        let heading = p.heading + rng.range(-0.5, 0.5) * def.spread;
        let dir = forward(heading);
        let mut end = wall_distance(&map.map, hand, dir, def.range);
        end = object_distance(&map.map, hand2, dir, p.pos.y, end);
        let mut target = None;
        let peds = pedestrians.iter().filter(|(_, ped, _)| near_level(ped.pos.y)).filter_map(|(e, ped, h)| Some((ray_circle(hand2, dir, ped.pos.xz(), PERSON_RADIUS)?, e, Some(h))));
        let hit_cars = cars.iter().filter(|(_, c)| near_level(c.pos.y)).filter_map(|(e, c)| Some((ray_car(hand2, dir, c)?, e, None)));
        for (t, e, h) in peds.chain(hit_cars) {
            if t < end {
                (end, target) = (t, Some((e, h)));
            }
        }
        if let Some((e, h)) = target {
            damage.write(Damage { target: e, amount: def.damage, source: Some(pe) });
            if let Some(h) = h
                && h.hp > 0.0
                && def.damage >= h.hp
                && !killed.contains(&e)
            {
                killed.push(e);
                crimes.write(Crime { by: pe, kind: CrimeKind::Murder, at: p.pos });
            }
        }
        let mid = hand2 + dir * end / 2.0;
        spawn_fade(&mut commands, &fx.tracer, sprite::transform(Vec3::new(mid.x, hand.y, mid.y), heading, 0.0), TRACER_WIDTH, end, TRACER_TIME);
    }
}

/// WASTED or BUSTED: the player starts again with only the fists (player.rs sends `Died`,
/// police.rs `Busted`).
fn drop_on_death(mut commands: Commands, mut deaths: MessageReader<Died>, mut busted: MessageReader<Busted>, players: Query<(), With<Player>>) {
    for e in deaths.read().map(|d| d.entity).chain(busted.read().map(|b| b.player)) {
        if players.contains(e) {
            commands.entity(e).remove::<(Weapon, WeaponBar)>();
        }
    }
}

/// A flat effect quad `width` x `length`, gone after `secs`.
fn spawn_fade(commands: &mut Commands, (mesh, mat): &(Handle<Mesh>, Handle<StandardMaterial>), at: Transform, width: f32, length: f32, secs: f32) {
    commands.spawn((
        InPlay,
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mat.clone()),
        at.with_scale(Vec3::new(width, 1.0, length)),
        Fade { left: secs, total: secs, width },
    ));
}

fn fade(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Fade, &mut Transform)>) {
    for (e, mut f, mut t) in &mut q {
        f.left -= time.delta_secs();
        if f.left <= 0.0 {
            commands.entity(e).despawn();
        } else {
            t.scale.x = f.width * f.left / f.total;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::car_at;

    #[test]
    fn rays_hit_the_near_side_of_circles_and_cars() {
        let east = Vec2::X;
        assert_eq!(ray_circle(Vec2::ZERO, east, Vec2::new(2.0, 0.0), 0.5), Some(1.5));
        assert_eq!(ray_circle(Vec2::ZERO, east, Vec2::new(2.0, 0.6), 0.5), None, "passes beside");
        assert_eq!(ray_circle(Vec2::ZERO, east, Vec2::new(-2.0, 0.0), 0.5), None, "behind");
        assert_eq!(ray_circle(Vec2::ZERO, east, Vec2::new(0.1, 0.0), 0.5), Some(0.0), "starts inside");
        // a car pointing north at (3, 0): its side faces the ray, half a width away from the centre
        let car = car_at(3.0, 0.0, 0.0);
        let t = ray_car(Vec2::ZERO, east, &car).unwrap();
        assert!((t - (3.0 - car.half.y)).abs() < 1e-5, "{t}");
        assert!(car.covers(Vec2::new(t + 0.01, 0.0), 0.0));
        assert_eq!(ray_car(Vec2::ZERO, -east, &car), None, "behind");
        assert_eq!(ray_car(Vec2::new(0.0, 1.0), east, &car), None, "passes behind its back");
    }

    #[test]
    fn weapon_bar_adds_merges_and_cycles() {
        let mut b = WeaponBar::default();
        assert!(b.held().is_none(), "fists");
        b.cycle(1);
        assert_eq!(b.selected, 0, "only the fists: nowhere to go");
        assert_eq!(b.add("pistol", 24), 1);
        assert_eq!(b.held().unwrap().kind, "pistol", "a first gun goes in hand");
        assert_eq!(b.add("smg", 90), 2);
        assert_eq!(b.selected, 1, "another gun doesn't replace the one in hand");
        assert_eq!(b.add("pistol", 10), 1);
        let kinds: Vec<_> = b.guns.iter().map(|g| (g.kind.as_str(), g.ammo)).collect();
        assert_eq!(kinds, [("pistol", 34), ("smg", 90)], "the same gun again: its ammo");
        b.cycle(1);
        assert_eq!(b.held().unwrap().kind, "smg");
        b.cycle(1);
        assert!(b.held().is_none(), "round to the fists");
        b.cycle(-1);
        assert_eq!(b.selected, 2, "back round to the last");
        b.select(5);
        assert_eq!(b.selected, 2, "no such slot");
        b.select(0);
        assert!(b.held().is_none());
    }

    #[test]
    fn weapon_bar_follows_the_hand() {
        let w = |kind: &str, ammo| Weapon { kind: kind.into(), ammo };
        let mut b = WeaponBar::default();
        b.take_hand(Some(&w("pistol", 12)));
        assert_eq!((b.selected, b.guns.len()), (1, 1), "a gun put in hand joins the bar");
        b.hand = b.held().cloned();
        b.guns[0].ammo += 24; // ammo picked up ...
        b.take_hand(Some(&w("pistol", 10))); // ... while two shots were fired
        assert_eq!(b.guns[0].ammo, 34);
        b.add("smg", 90);
        b.select(0);
        b.hand = None;
        b.take_hand(None);
        assert_eq!(b.guns.len(), 2, "fists in hand: guns kept");
        b.select(2);
        b.hand = b.held().cloned();
        b.take_hand(None);
        assert!(b.guns.is_empty() && b.selected == 0, "the gun taken away: fists only");
    }

    #[test]
    fn shots_stop_at_trunks_and_posts() {
        let mut map = Map::default();
        let tree = |x: f32, y: f32, radius: f32| crate::map::Object { pos: [x, y, 0.5], angle: 0.0, sprite: "tree_top".into(), size: [0.5, 0.5], lift: 0.5, radius, trunk: 0.03 };
        // a tree 3 cells east, one on the roof above it, a knocked-over can (radius 0) on the way
        map.objects.extend([tree(3.5, 1.0, 0.1), tree(2.0, 3.0, 0.1), tree(1.5, 1.0, 0.0)]);
        let (from, east) = (Vec2::new(0.5, 0.5), Vec2::X);
        assert!((object_distance(&map, from, east, 1.0, 8.0) - 2.9).abs() < 1e-5, "stops at the trunk");
        assert_eq!(object_distance(&map, from, east, 1.0, 2.0), 2.0, "out of range");
        assert_eq!(object_distance(&map, from, -east, 1.0, 8.0), 8.0, "behind");
        assert_eq!(object_distance(&map, Vec2::new(0.5, 1.5), east, 1.0, 8.0), 8.0, "beside");
    }
}
