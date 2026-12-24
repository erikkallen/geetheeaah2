//! Rockets, grenades and petrol bombs: what a weapon with a "projectile" in
//! assets/defs/weapons.json sends off instead of pellets (weapons.rs `fire` spawns it).
//!
//! A rocket flies straight and goes off on the first wall, object, car or person, or at the end
//! of its range. Thrown things fly in an arc (landing up to `range` cells ahead on flat ground, by how long
//! the key was held; a ring shows where, `aim`): a
//! grenade bounces and rolls until its fuse is up, a petrol bomb breaks on what it hits first
//! and leaves a `Fire`. In water they are gone.
//!
//! Blasts and fire send `Damage` from whoever fired (so kills are theirs, and it hurts them
//! too), `Exploded` (the bang; people run) and `Crime` for people killed; damage.rs burns and
//! blows up the cars.

use crate::common::{Car, Dead, Driving, Health, InPlay, Pedestrian, Player, Sinking, Weapon, forward, right, walker_floor};
use crate::damage::{self, Anim, VehicleDamage, Wreck};
use crate::defs::{Defs, ProjectileDef, WeaponDef};
use crate::editor::MapRes;
use crate::events::{Crime, CrimeKind, Damage, Exploded};
use crate::map::{Map, Surface};
use crate::pedestrians::Panic;
use crate::schedule::Stage;
use crate::weapons::{HAND_HEIGHT, Windup, object_distance, ray_car, ray_circle, throw_range, wall_distance};
use crate::{shapes, sprite};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

pub struct ExplosivesPlugin;

impl Plugin for ExplosivesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (fly, burn).in_set(Stage::Combat)).add_systems(Update, (draw, show_held, aim).in_set(Stage::Effects));
    }
}

/// How fast thrown things fall (cells/s²): lower than people fall, for a visible arc.
const GRAVITY: f32 = 9.0;
/// Share of the speed kept bouncing off the ground or a wall.
const BOUNCE: f32 = 0.35;
/// Hitting the ground slower than this (cells/s), it rolls on instead of bouncing...
const ROLLS_BELOW: f32 = 0.5;
/// ...and slows down this fast (per second).
const ROLL_DRAG: f32 = 5.0;
/// Things more than this far above or below (another level) are out of a rocket's or fire's reach.
const LEVEL_REACH: f32 = 0.6;
/// People this close to a fire's edge (cells) run from it, for this long (seconds).
const FIRE_SCARE: f32 = 0.7;
const FIRE_PANIC: f32 = 2.0;
/// The held weapon, from the player's middle: ahead, to the right, up.
const HELD_AT: Vec3 = Vec3::new(0.06, 0.09, 0.2);

/// A rocket or something thrown, on its way.
#[derive(Component)]
#[require(Transform, Visibility)]
pub struct Projectile {
    pub pos: Vec3,
    vel: Vec3,
    /// Seconds until it goes off by itself.
    left: f32,
    /// Which way it points (radians); thrown things turn as they go.
    angle: f32,
    damage: f32,
    def: ProjectileDef,
    by: Entity,
}

/// What a frame of flying led to.
#[derive(Debug, PartialEq)]
enum Fate {
    Flying,
    Bang,
    /// Fell in the water.
    Gone,
}

impl Projectile {
    /// Fired or thrown by `by` the way they face, `range` cells far.
    pub fn launch(weapon: &WeaponDef, def: &ProjectileDef, range: f32, from: &Player, by: Entity) -> Projectile {
        let secs = range / def.speed;
        // up so fast that it is back on the ground after `secs`
        let up = if def.thrown { GRAVITY * secs / 2.0 - HAND_HEIGHT / secs } else { 0.0 };
        let ahead = forward(from.heading) * def.speed;
        Projectile {
            pos: from.pos + Vec3::Y * HAND_HEIGHT,
            vel: Vec3::new(ahead.x, up, ahead.y),
            left: if def.thrown { def.fuse.unwrap_or(f32::INFINITY) } else { secs },
            angle: from.heading,
            damage: weapon.damage,
            def: def.clone(),
            by,
        }
    }

    /// Straight on, up to the first thing in the way.
    fn streak(&mut self, map: &Map, cars: &[&Car], people: impl Iterator<Item = Vec3>, dt: f32) -> Fate {
        let (from, feet) = (self.pos.xz(), self.pos.y - HAND_HEIGHT);
        let Some((dir, len)) = Dir2::new_and_length(self.vel.xz() * dt).ok() else { return Fate::Flying };
        let near = |y: f32| (y - feet).abs() < LEVEL_REACH;
        let free = object_distance(map, from, *dir, feet, wall_distance(map, self.pos, *dir, len));
        let hits = cars.iter().filter(|c| near(c.pos.y)).filter_map(|c| ray_car(from, *dir, c));
        let hits = hits.chain(people.filter(|p| near(p.y)).filter_map(|p| ray_circle(from, *dir, p.xz(), crate::common::PERSON_RADIUS)));
        let end = hits.fold(free, f32::min);
        self.pos += Vec3::new(dir.x, 0.0, dir.y) * end;
        if end < len { Fate::Bang } else { Fate::Flying }
    }

    /// Falling, bouncing and rolling; without a fuse it breaks on the first thing it touches.
    fn tumble(&mut self, map: &Map, cars: &[&Car], dt: f32) -> Fate {
        let breaks = self.def.fuse.is_none();
        for axis in [Vec3::X, Vec3::Z] {
            let v = self.vel.dot(axis);
            let to = self.pos + axis * v * dt;
            if walker_floor(map, cars, to, &[]).is_some() {
                self.pos = to;
            } else if breaks {
                return Fate::Bang;
            } else {
                self.vel -= axis * v * (1.0 + BOUNCE);
            }
        }
        self.angle += self.vel.xz().length() * 4.0 * dt;
        // no floor: a car drove over it; it waits there
        let Some(floor) = walker_floor(map, cars, self.pos, &[]) else { return Fate::Flying };
        self.vel.y -= GRAVITY * dt;
        self.pos.y += self.vel.y * dt;
        if self.pos.y > floor {
            return Fate::Flying;
        }
        self.pos.y = floor;
        if map.surface_at(self.pos.x, floor, self.pos.z, 0.1, 0.1) == Some(Surface::Water) {
            return Fate::Gone;
        }
        if breaks {
            return Fate::Bang;
        }
        let bounces = self.vel.y < -ROLLS_BELOW;
        let keep = if bounces { 0.5 } else { (-ROLL_DRAG * dt).exp() };
        self.vel = Vec3::new(self.vel.x * keep, if bounces { -self.vel.y * BOUNCE } else { 0.0 }, self.vel.z * keep);
        Fate::Flying
    }
}

/// Burning petrol on the ground.
#[derive(Component)]
pub struct Fire {
    pub pos: Vec3,
    pub left: f32,
    radius: f32,
    /// Health it takes per second off whoever stands in it.
    damage: f32,
    by: Entity,
}

/// Moves what is in the air; what goes off blasts or starts a fire.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fly(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shots: Query<(Entity, &mut Projectile)>,
    cars: Query<(Entity, &Car), Without<Sinking>>,
    people: Query<(Entity, &Pedestrian, &Health), Without<Dead>>,
    player: Single<(Entity, &Player)>,
    mut damage: MessageWriter<Damage>,
    mut exploded: MessageWriter<Exploded>,
    mut crimes: MessageWriter<Crime>,
) {
    if shots.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    let map = &map.map;
    let (pe, p) = *player;
    let all_cars: Vec<&Car> = cars.iter().map(|(_, c)| c).collect();
    for (e, mut s) in &mut shots {
        s.left -= dt;
        let fate = if s.def.thrown { s.tumble(map, &all_cars, dt) } else { s.streak(map, &all_cars, people.iter().map(|(_, p, _)| p.pos), dt) };
        if fate == Fate::Flying && s.left > 0.0 {
            continue;
        }
        commands.entity(e).despawn();
        if fate == Fate::Gone {
            continue;
        }
        let (at, radius) = (s.pos, s.def.radius);
        let ground = at.with_y(map.ground_at(at.x, at.y, at.z, 0.1, 0.1).unwrap_or(at.y));
        exploded.write(Exploded { at, radius });
        let flat = |name: &str| damage::texture(&assets, name).map(sprite::material);
        if let Some(scorch) = flat("scorch") {
            // just under a wreck's own scorch mark
            commands.spawn((InPlay, Mesh3d(meshes.add(sprite::quad(radius, radius, 0.0, 1.0))), MeshMaterial3d(materials.add(scorch)), sprite::transform(ground, s.angle, 0.008)));
        }
        if let Some(secs) = s.def.burn {
            let fire = commands.spawn((InPlay, Fire { pos: ground, left: secs, radius, damage: s.damage, by: s.by }, Transform::from_translation(ground), Visibility::default())).id();
            if let Some(flame) = flat("fire") {
                let flame = materials.add(flame);
                let frames = damage::sheet(&mut meshes, radius, radius, 4);
                // one in the middle, six around it, each at another frame
                for i in 0..7 {
                    let out = if i == 0 { Vec2::ZERO } else { forward(i as f32 * std::f32::consts::TAU / 6.0) * radius * 0.6 };
                    commands.entity(fire).with_child((
                        Mesh3d(frames[0].clone()),
                        MeshMaterial3d(flame.clone()),
                        Transform::from_xyz(out.x, 0.1 + i as f32 * 0.004, out.y),
                        NotShadowCaster,
                        Anim::new(frames.clone(), damage::FIRE_FPS, i as f32 * 0.13, false),
                    ));
                }
            }
            continue;
        }
        if let Some(blast) = flat("explosion") {
            let frames = damage::sheet(&mut meshes, radius * 1.6, radius * 1.6, 8);
            commands.spawn((InPlay, Mesh3d(frames[0].clone()), MeshMaterial3d(materials.add(blast)), sprite::transform(ground, 0.0, 0.5), Anim::new(frames, damage::EXPLOSION_FPS, 0.0, true)));
        }
        // less further out, nothing at the edge
        let mut hurt = |target: Entity, dist: f32| {
            let amount = s.damage * (1.0 - dist / radius).max(0.0);
            if amount > 0.0 {
                damage.write(Damage { target, amount, source: Some(s.by) });
            }
            amount
        };
        for (car, c) in &cars {
            hurt(car, (c.pos.distance(at) - c.half.y).max(0.0));
        }
        for (ped, q, h) in &people {
            let amount = hurt(ped, q.pos.distance(at));
            if h.hp > 0.0 && amount >= h.hp {
                crimes.write(Crime { by: s.by, kind: CrimeKind::Murder, at: p.pos });
            }
        }
        if driving.0.is_none() {
            hurt(pe, p.pos.distance(at));
        }
    }
}

/// Fires hurt who stands in them, set cars over them burning and scare people off.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn burn(
    mut commands: Commands,
    time: Res<Time>,
    driving: Res<Driving>,
    mut fires: Query<(Entity, &mut Fire, &mut Transform)>,
    cars: Query<(Entity, &Car, &Health, &VehicleDamage), (Without<Wreck>, Without<Sinking>)>,
    people: Query<(Entity, &Pedestrian, &Health, Has<Panic>), Without<Dead>>,
    player: Single<(Entity, &Player)>,
    mut damage: MessageWriter<Damage>,
    mut crimes: MessageWriter<Crime>,
) {
    let dt = time.delta_secs();
    let (pe, p) = *player;
    for (e, mut f, mut t) in &mut fires {
        f.left -= dt;
        if f.left <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        t.scale = Vec3::splat(f.left.min(1.0)); // dies down in its last second
        let (at, amount, source) = (f.pos, f.damage * dt, Some(f.by));
        // how far outside the fire; `None` on another level
        let outside = |q: Vec3| ((q.y - at.y).abs() < LEVEL_REACH).then(|| q.xz().distance(at.xz()) - f.radius);
        for (ped, q, h, panics) in &people {
            let Some(d) = outside(q.pos).filter(|&d| d < FIRE_SCARE) else { continue };
            if !panics {
                commands.entity(ped).insert(Panic { from: at.xz(), left: FIRE_PANIC });
            }
            if d < 0.0 {
                damage.write(Damage { target: ped, amount, source });
                if h.hp > 0.0 && amount >= h.hp {
                    crimes.write(Crime { by: f.by, kind: CrimeKind::Murder, at: p.pos });
                }
            }
        }
        if driving.0.is_none() && outside(p.pos).is_some_and(|d| d < 0.0) {
            damage.write(Damage { target: pe, amount, source });
        }
        for (car, c, h, v) in &cars {
            // down to where damage.rs lets it burn
            let to_burning = h.hp - v.def().burn_below;
            if to_burning > 0.0 && outside(c.pos).is_some() && c.covers(at.xz(), f.radius) {
                damage.write(Damage { target: car, amount: to_burning + 1.0, source });
            }
        }
    }
}

/// `texture` as a small thing in the air: thick, like the items to pick up.
fn look(assets: &AssetServer, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, texture: &str, size: f32) -> impl Bundle {
    (Mesh3d(meshes.add(shapes::object("gun_pistol", [size, size], 0.0))), MeshMaterial3d(materials.add(sprite::material(assets.load(format!("textures/{texture}.png"))))))
}

/// Shows projectiles where they are.
fn draw(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shots: Query<(Entity, &Projectile, &mut Transform, Has<Mesh3d>)>,
) {
    for (e, s, mut t, drawn) in &mut shots {
        *t = sprite::transform(s.pos, s.angle, 0.02);
        if !drawn {
            commands.entity(e).insert(look(&assets, &mut meshes, &mut materials, &s.def.sprite, s.def.size));
        }
    }
}

/// The ring on the ground where a throw would land now.
#[derive(Component)]
struct Aim;

/// Shows the ring while winding up for a throw.
// ponytail: on flat ground; a wall or a car on the way stops the throw short of it
#[allow(clippy::too_many_arguments)]
fn aim(
    mut commands: Commands,
    windup: Res<Windup>,
    defs: Res<Defs>,
    driving: Res<Driving>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<(&Player, Option<&Weapon>, Has<Sinking>, Has<crate::common::Fallen>)>,
    mut ring: Query<(Entity, &mut Transform), With<Aim>>,
) {
    let (p, weapon, swimming, fallen) = *player;
    let can = driving.0.is_none() && !swimming && !fallen;
    let range = windup.0.filter(|_| can).zip(weapon.and_then(|w| defs.weapons.get(&w.kind))).map(|(held, def)| throw_range(def.range, held));
    let at = range.map(|r| Transform::from_translation(p.pos + Vec3::new(forward(p.heading).x, 0.0, forward(p.heading).y) * r + Vec3::Y * 0.03));
    match (at, ring.single_mut()) {
        (Some(at), Ok((_, mut t))) => *t = at,
        (Some(at), Err(_)) => {
            let ring = Mesh::from(Annulus::new(0.09, 0.12)).rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
            let look = StandardMaterial { base_color: Color::srgba(1.0, 0.35, 0.1, 0.9), unlit: true, alpha_mode: AlphaMode::Blend, ..default() };
            commands.spawn((InPlay, Aim, NotShadowCaster, Mesh3d(meshes.add(ring)), MeshMaterial3d(materials.add(look)), at));
        }
        (None, Ok((e, _))) => commands.entity(e).despawn(),
        (None, Err(_)) => {}
    }
}

/// The launcher, grenade or bottle in the player's hand, of this kind of weapon.
#[derive(Component)]
pub struct Held(String);

/// Shows what the player has in hand while there is any left.
// ponytail: only weapons with a projectile; guns have no held art yet
#[allow(clippy::too_many_arguments)]
fn show_held(
    mut commands: Commands,
    defs: Res<Defs>,
    driving: Res<Driving>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<(&Player, Option<&Weapon>, Has<Sinking>)>,
    mut held: Query<(Entity, &Held, &mut Transform)>,
) {
    let (p, weapon, swimming) = *player;
    let want = weapon.filter(|w| w.ammo > 0 && !swimming && driving.0.is_none()).and_then(|w| Some((&w.kind, defs.weapons.get(&w.kind)?.projectile.as_ref()?)));
    let side = forward(p.heading) * HELD_AT.x + right(p.heading) * HELD_AT.y;
    let at = sprite::transform(p.pos + Vec3::new(side.x, HELD_AT.z, side.y), p.heading, 0.0);
    if let Ok((e, h, mut t)) = held.single_mut() {
        if want.is_some_and(|(kind, _)| *kind == h.0) {
            *t = at;
            return;
        }
        commands.entity(e).despawn();
    }
    if let Some((kind, def)) = want {
        let (texture, size) = def.held.as_ref().map_or((&def.sprite, def.size), |(t, s)| (t, *s));
        commands.spawn((InPlay, Held(kind.clone()), look(&assets, &mut meshes, &mut materials, texture, size), at));
    }
}
