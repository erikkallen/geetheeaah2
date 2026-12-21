//! Weapons: picking up guns and ammo from the map, and shooting (Left Ctrl, on foot).
//!
//! A shot is hitscan: each pellet flies along the player's heading (plus some spread) and hits
//! the nearest pedestrian, car or wall in range. Hits send `Damage`; damage.rs and the victim's
//! owner do the rest (pedestrians die, cars smash, burn and explode). Every shot sends
//! `ShotFired` (pedestrians panic) and shooting is a `Crime` (police). Numbers per gun:
//! assets/defs/weapons.json.

use crate::AppState;
use crate::common::{Car, Dead, Driving, Health, InPlay, PERSON_RADIUS, Pedestrian, Player, Rng, Sinking, Weapon, forward, right};
use crate::defs::Defs;
use crate::editor::{MapRes, ObjectSprite};
use crate::events::{Crime, CrimeKind, Damage, ShotFired};
use crate::map::{Map, raycast};
use crate::schedule::Stage;
use crate::sprite;
use bevy::prelude::*;

pub struct WeaponsPlugin;

impl Plugin for WeaponsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PickedUp>()
            .add_systems(Startup, load_effects)
            .add_systems(Update, (pick_up, fire).chain().in_set(Stage::Combat))
            .add_systems(Update, fade.in_set(Stage::Effects))
            // in the editor too: shows the picked-up items again after playing
            .add_systems(Update, hide_picked)
            .add_systems(OnExit(AppState::Play), |mut picked: ResMut<PickedUp>| picked.0.clear());
    }
}

/// The fire button (Space jumps, E enters cars, Shift runs).
pub const FIRE_KEY: KeyCode = KeyCode::ControlLeft;
/// Map objects with this sprite refill the gun you hold.
const AMMO_SPRITE: &str = "ammo";
/// Walk this close to an item (centre to centre) to pick it up.
const PICKUP_RANGE: f32 = 0.2;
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

/// Map objects (index into `Map::objects`) picked up this session. The map itself never
/// changes in play mode; these are only hidden until going back to the editor.
#[derive(Resource, Default)]
pub struct PickedUp(pub Vec<usize>);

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

/// The weapon held after picking up the item with `sprite`, or `None` if it isn't one (or is
/// ammo without a gun to load it into: then it stays where it is). The same gun again or an
/// ammo box adds that gun's ammo; another gun replaces the one held.
pub fn after_pickup(held: Option<&Weapon>, sprite: &str, defs: &Defs) -> Option<Weapon> {
    if sprite == AMMO_SPRITE {
        let held = held?;
        let ammo = held.ammo + defs.weapons.get(&held.kind)?.ammo;
        return Some(Weapon { kind: held.kind.clone(), ammo });
    }
    let (kind, def) = defs.weapons.iter().find(|(_, w)| w.sprite == sprite)?;
    let ammo = match held {
        Some(h) if h.kind == *kind => h.ammo + def.ammo,
        _ => def.ammo,
    };
    Some(Weapon { kind: kind.clone(), ammo })
}

/// Walking over a gun or ammo picks it up; one item per frame.
fn pick_up(
    mut commands: Commands,
    map: Res<MapRes>,
    defs: Res<Defs>,
    driving: Res<Driving>,
    mut picked: ResMut<PickedUp>,
    player: Single<(Entity, &Player, Option<&Weapon>), Without<Sinking>>,
) {
    let (e, p, held) = *player;
    if driving.0.is_some() {
        return;
    }
    for (i, o) in map.map.objects.iter().enumerate() {
        let at = Vec3::from(o.pos);
        if picked.0.contains(&i) || at.xz().distance(p.pos.xz()) > PICKUP_RANGE || (at.y - p.pos.y).abs() > LEVEL_REACH {
            continue;
        }
        if let Some(w) = after_pickup(held, &o.sprite, &defs) {
            commands.entity(e).insert(w);
            picked.0.push(i);
            return;
        }
    }
}

/// Picked-up items are hidden; everything else shows (sync_objects may respawn the sprites).
fn hide_picked(picked: Res<PickedUp>, mut sprites: Query<(&ObjectSprite, &mut Visibility)>) {
    for (o, mut vis) in &mut sprites {
        vis.set_if_neq(if picked.0.contains(&o.0) { Visibility::Hidden } else { Visibility::Inherited });
    }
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
    // in the car's frame: x along its length, y across
    let (f, r) = (forward(car.heading), right(car.heading));
    let rel = from - car.pos.xz();
    let (o, d) = (Vec2::new(rel.dot(f), rel.dot(r)), Vec2::new(dir.dot(f), dir.dot(r)));
    let (mut near, mut far) = (0.0_f32, f32::INFINITY);
    for a in 0..2 {
        if d[a] == 0.0 {
            if o[a].abs() > car.half[a] {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((-car.half[a] - o[a]) / d[a], (car.half[a] - o[a]) / d[a]);
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
    }
    (near <= far).then_some(near)
}

/// How far a shot from `from` (at hand height) along `dir` gets before a wall, up to `range`.
pub fn wall_distance(map: &Map, from: Vec3, dir: Vec2, range: f32) -> f32 {
    raycast(map, from, Vec3::new(dir.x, 0.0, dir.y), None).map_or(range, |h| h.point.xz().distance(from.xz()).min(range))
}

/// Left Ctrl held: fire at the gun's rate while there is ammo.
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
    player: Single<(Entity, &Player, &mut Weapon), Without<Sinking>>,
    pedestrians: Query<(Entity, &Pedestrian, &Health), Without<Dead>>,
    cars: Query<(Entity, &Car), Without<Sinking>>,
    mut damage: MessageWriter<Damage>,
    mut shots: MessageWriter<ShotFired>,
    mut crimes: MessageWriter<Crime>,
    mut cooldown: Local<f32>,
    mut next_crime: Local<f32>,
) {
    *cooldown = (*cooldown - time.delta_secs()).max(0.0);
    let (pe, p, mut weapon) = player.into_inner();
    // ponytail: no shooting from a car yet
    if driving.0.is_some() || !keys.pressed(FIRE_KEY) || *cooldown > 0.0 || weapon.ammo == 0 {
        return;
    }
    let Some(def) = defs.weapons.get(&weapon.kind) else { return };
    *cooldown = 1.0 / def.shots_per_second;
    weapon.ammo -= 1;

    let (fwd, side) = (forward(p.heading), right(p.heading));
    let hand2 = p.pos.xz() + fwd * HAND_FORWARD + side * HAND_RIGHT;
    let hand = Vec3::new(hand2.x, p.pos.y + HAND_HEIGHT, hand2.y);
    shots.write(ShotFired { shooter: pe, from: hand, heading: p.heading });
    if time.elapsed_secs() >= *next_crime {
        *next_crime = time.elapsed_secs() + CRIME_EVERY;
        crimes.write(Crime { by: pe, kind: CrimeKind::Shooting, at: p.pos });
    }
    spawn_fade(&mut commands, &fx.flash, sprite::transform(hand + Vec3::new(fwd.x, 0.0, fwd.y) * FLASH_SIZE / 2.0, p.heading, 0.0), FLASH_SIZE, FLASH_SIZE, FLASH_TIME);

    // ponytail: a pedestrian dies of one hit, so "killed" is per frame; track health if they get tougher
    let mut killed = Vec::new();
    let near_level = |y: f32| (y - p.pos.y).abs() < LEVEL_REACH;
    for _ in 0..def.pellets {
        let heading = p.heading + rng.range(-0.5, 0.5) * def.spread;
        let dir = forward(heading);
        let mut end = wall_distance(&map.map, hand, dir, def.range);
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
    use crate::defs::DEFS_DIR;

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
    fn pickups_give_replace_and_refill() {
        let defs = Defs::load(DEFS_DIR).unwrap();
        let ammo_of = |k: &str| defs.weapons[k].ammo;
        assert_eq!(after_pickup(None, "ammo", &defs).map(|w| w.kind), None, "ammo without a gun stays");
        assert_eq!(after_pickup(None, "tree_top", &defs).map(|w| w.kind), None);
        let pistol = after_pickup(None, "gun_pistol", &defs).unwrap();
        assert_eq!((pistol.kind.as_str(), pistol.ammo), ("pistol", ammo_of("pistol")));
        let more = after_pickup(Some(&pistol), "ammo", &defs).unwrap();
        assert_eq!(more.ammo, 2 * ammo_of("pistol"));
        assert_eq!(after_pickup(Some(&more), "gun_pistol", &defs).unwrap().ammo, 3 * ammo_of("pistol"));
        let smg = after_pickup(Some(&more), "gun_smg", &defs).unwrap();
        assert_eq!((smg.kind.as_str(), smg.ammo), ("smg", ammo_of("smg")), "another gun replaces it");
        assert!(defs.weapons["shotgun"].pellets > 1);
    }
}
