//! Damage: every `Damage` event comes off its target's `Health` here. For vehicles also: crashes
//! cost health; a badly damaged car shows dents, then catches fire, burns down and explodes,
//! leaving a burnt-out wreck on a scorch mark. The blast hurts cars around it (so fires spread)
//! and hurts people (`Damage`); their owners decide what dying means. All numbers per vehicle
//! kind: "damage" in assets/defs/vehicles.json.

use crate::common::{Armor, Car, Dead, Driving, Health, InPlay, Pedestrian, Player, Sinking};
use crate::defs::{Damage as DamageDef, VehicleDef};
use crate::events::{Damage, Exploded};
use crate::schedule::Stage;
use crate::sprite;
use bevy::prelude::*;

pub struct DamagePlugin;

impl Plugin for DamagePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (take_damage, explode, apply_damage).chain().in_set(Stage::Damage))
            .add_systems(Update, animate_effects.in_set(Stage::Effects));
    }
}

/// Explosion animation speed, frames per second (8 frames).
const EXPLOSION_FPS: f32 = 16.0;
const FIRE_FPS: f32 = 10.0;
/// The player on foot dies this close to a blast (as a share of its radius).
const PLAYER_BLAST: f32 = 0.7;
/// How hard the blast shoves cars away, cells per second at the centre.
const BLAST_PUSH: f32 = 4.0;

/// How a vehicle takes damage and what it turns into (its hit points: `Health`).
#[derive(Component)]
pub struct VehicleDamage {
    def: DamageDef,
    size: [f32; 2],
    wreck: String,
    /// Overlays riding on the car (dents, fire), removed when it explodes.
    effects: Vec<Entity>,
    smashed: bool,
}

impl VehicleDamage {
    pub fn new(def: &VehicleDef) -> VehicleDamage {
        VehicleDamage { def: def.damage, size: def.size, wreck: def.wreck.clone(), effects: Vec::new(), smashed: false }
    }

    /// The numbers it takes damage by (garage.rs changes them for armour upgrades).
    pub fn def(&self) -> DamageDef {
        self.def
    }

    pub fn set_def(&mut self, def: DamageDef) {
        self.def = def;
    }

    /// Dents and fire off (garage.rs); the caller also removes `Burning` and heals `Health`.
    pub fn repair(&mut self, commands: &mut Commands) {
        for fx in self.effects.drain(..) {
            commands.entity(fx).despawn();
        }
        self.smashed = false;
    }
}

/// On fire: losing health until it explodes.
#[derive(Component)]
pub struct Burning;

/// Burnt out: can't be driven, just pushed around.
#[derive(Component)]
pub struct Wreck;

/// A sprite sheet playing: frames side by side; once = removed after the last frame.
#[derive(Component)]
pub struct Anim {
    frames: Vec<Handle<Mesh>>,
    fps: f32,
    t: f32,
    once: bool,
}

/// Health lost in a crash at `speed` (closing speed). Crashes alone never finish a car off:
/// at worst it catches fire, and the fire does the rest.
fn after_crash(def: &DamageDef, hp: f32, speed: f32) -> f32 {
    let loss = (speed - def.min_crash_speed).max(0.0) * def.crash_damage;
    if loss > 0.0 { (hp - loss).max(1.0_f32.min(hp)) } else { hp }
}

/// The texture, if it exists: a missing image would show as a white square.
fn texture(assets: &AssetServer, name: &str) -> Option<Handle<Image>> {
    std::path::Path::new(&format!("assets/textures/{name}.png")).exists().then(|| assets.load(format!("textures/{name}.png")))
}

fn sheet(meshes: &mut Assets<Mesh>, w: f32, h: f32, n: usize) -> Vec<Handle<Mesh>> {
    (0..n).map(|i| meshes.add(sprite::quad(w, h, i as f32 / n as f32, (i + 1) as f32 / n as f32))).collect()
}

/// Crashes (recorded by `drive` in `Car::impact`), dents, catching fire and burning down.
fn take_damage(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cars: Query<(Entity, &mut Car, &mut Health, &mut VehicleDamage, Has<Burning>), (Without<Wreck>, Without<Sinking>)>,
) {
    let dt = time.delta_secs();
    for (e, mut car, mut health, mut h, burning) in &mut cars {
        let def = h.def;
        health.hp = after_crash(&def, health.hp, std::mem::take(&mut car.impact));
        if burning {
            health.hp -= def.burn_rate * dt;
        }
        // overlays are children: they follow the car and go when it sinks
        let [w, l] = h.size;
        if health.hp < def.smash_below && !h.smashed {
            h.smashed = true;
            if let Some(tex) = texture(&assets, "car_damage") {
                let overlay = commands
                    .spawn((Mesh3d(meshes.add(sprite::quad(w, l, 0.0, 1.0))), MeshMaterial3d(materials.add(sprite::material(tex))), Transform::from_xyz(0.0, 0.004, 0.0)))
                    .id();
                commands.entity(e).add_child(overlay);
                h.effects.push(overlay);
            }
        }
        if health.hp <= def.burn_below && !burning {
            commands.entity(e).insert(Burning);
            if let Some(tex) = texture(&assets, "fire") {
                let size = w.max(l * 0.6) * 1.3;
                let frames = sheet(&mut meshes, size, size, 4);
                let fire = commands
                    .spawn((
                        Mesh3d(frames[0].clone()),
                        MeshMaterial3d(materials.add(sprite::material(tex))),
                        Transform::from_xyz(0.0, 0.008, 0.0),
                        Anim { frames, fps: FIRE_FPS, t: 0.0, once: false },
                    ))
                    .id();
                commands.entity(e).add_child(fire);
                h.effects.push(fire);
            }
        }
    }
}

/// Burnt down to 0: boom. Leaves a wreck, hurts and shoves cars around it, and hurts people
/// nearby (the driver, the player close by on foot, pedestrians in range) through `Damage`.
fn explode(
    mut commands: Commands,
    assets: Res<AssetServer>,
    driving: Res<Driving>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cars: Query<(Entity, &mut Car, &mut Health, &mut VehicleDamage, &mut MeshMaterial3d<StandardMaterial>, Has<Wreck>), Without<Sinking>>,
    player: Single<(Entity, &Player, &Health), Without<Car>>,
    pedestrians: Query<(Entity, &Pedestrian, &Health), (Without<Dead>, Without<Car>)>,
    mut damage: MessageWriter<Damage>,
    mut exploded: MessageWriter<Exploded>,
) {
    let blasts: Vec<(Entity, Vec3, DamageDef)> =
        cars.iter().filter(|(_, _, hp, _, _, wreck)| !wreck && hp.hp <= 0.0).map(|(e, c, _, h, _, _)| (e, c.pos, h.def)).collect();
    let (pe, p, ph) = *player;
    for &(e, pos, def) in &blasts {
        // the car itself: wreck texture, effects off, no driver
        let Ok((_, mut car, _, mut h, mut mat, _)) = cars.get_mut(e) else { continue };
        for fx in h.effects.drain(..) {
            commands.entity(fx).despawn();
        }
        if let Some(tex) = texture(&assets, &h.wreck) {
            mat.0 = materials.add(sprite::material(tex));
        }
        car.input = default();
        commands.entity(e).insert(Wreck).remove::<(Burning, crate::traffic::CarAi)>();
        let size = h.size[0].max(h.size[1]);
        if let Some(tex) = texture(&assets, "scorch") {
            commands.spawn((
                InPlay,
                Mesh3d(meshes.add(sprite::quad(size * 1.5, size * 1.5, 0.0, 1.0))),
                MeshMaterial3d(materials.add(sprite::material(tex))),
                sprite::transform(pos, 0.0, 0.01),
            ));
        }
        if let Some(tex) = texture(&assets, "explosion") {
            let r = def.explode_radius * 1.6;
            let frames = sheet(&mut meshes, r, r, 8);
            commands.spawn((
                InPlay,
                Mesh3d(frames[0].clone()),
                MeshMaterial3d(materials.add(sprite::material(tex))),
                sprite::transform(pos, 0.0, 0.5),
                Anim { frames, fps: EXPLOSION_FPS, t: 0.0, once: true },
            ));
        }
        exploded.write(Exploded { at: pos, radius: def.explode_radius });

        // other cars: damage falls off with distance, and a shove away from the blast
        for (other, mut c, mut oh, _, _, wreck) in &mut cars {
            let d = c.pos.xz().distance(pos.xz());
            if other == e || d >= def.explode_radius {
                continue;
            }
            let near = 1.0 - d / def.explode_radius;
            if !wreck {
                oh.hp = (oh.hp - def.explode_damage * near).max(oh.hp.min(1.0));
            }
            let away = (c.pos.xz() - pos.xz()).normalize_or_zero();
            c.vel += away * BLAST_PUSH * near;
        }

        // people: the driver, the player on foot close by, pedestrians in range
        let driver = driving.0 == Some(e);
        let on_foot_hit = driving.0.is_none() && p.pos.xz().distance(pos.xz()) < def.explode_radius * PLAYER_BLAST;
        if driver || on_foot_hit {
            damage.write(Damage { target: pe, amount: ph.max, source: Some(e) });
        }
        for (ped, at, hp) in &pedestrians {
            if at.pos.xz().distance(pos.xz()) < def.explode_radius {
                damage.write(Damage { target: ped, amount: hp.max, source: Some(e) });
            }
        }
    }
}

/// Armor takes `amount` of damage as far as its points go; returns what is left for health.
fn absorb(armor: &mut Armor, amount: f32) -> f32 {
    let taken = amount.min(armor.points).max(0.0);
    armor.points -= taken;
    amount - taken
}

/// Every `Damage` event comes off its target's armor first (if it wears any), then its health.
/// What 0 health means is up to the target's owner (pedestrians die, the player respawns, cars
/// burn and explode).
fn apply_damage(mut events: MessageReader<Damage>, mut health: Query<(&mut Health, Option<&mut Armor>)>) {
    for d in events.read() {
        if let Ok((mut h, armor)) = health.get_mut(d.target) {
            let amount = armor.map_or(d.amount, |mut a| absorb(&mut a, d.amount));
            h.hp = (h.hp - amount).max(0.0);
        }
    }
}

/// Plays sprite sheets; one-shot ones (explosions) are removed at the end.
fn animate_effects(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Anim, &mut Mesh3d)>) {
    for (e, mut a, mut mesh) in &mut q {
        a.t += time.delta_secs();
        let frame = (a.t * a.fps) as usize;
        if a.once && frame >= a.frames.len() {
            commands.entity(e).despawn();
            continue;
        }
        let next = &a.frames[frame % a.frames.len()];
        if mesh.0 != *next {
            mesh.0 = next.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{DEFS_DIR, Defs};

    #[test]
    fn armor_takes_damage_first() {
        let mut armor = Armor { points: 30.0, max: 100.0 };
        assert_eq!(absorb(&mut armor, 20.0), 0.0);
        assert_eq!(armor.points, 10.0);
        assert_eq!(absorb(&mut armor, 25.0), 15.0, "the rest goes through");
        assert_eq!(armor.points, 0.0);
        assert_eq!(absorb(&mut armor, 5.0), 5.0, "used up");
    }

    #[test]
    fn crashes_hurt_but_only_fire_finishes_a_car() {
        let def = Defs::load(DEFS_DIR).unwrap().vehicle("car_red").damage;
        let full = def.health;
        assert_eq!(after_crash(&def, full, def.min_crash_speed * 0.9), full, "a nudge does nothing");
        let hit = after_crash(&def, full, def.min_crash_speed + 3.0);
        assert_eq!(hit, full - 3.0 * def.crash_damage);
        // a huge crash leaves it burning, not gone
        assert_eq!(after_crash(&def, full, 100.0), 1.0);
        assert!(after_crash(&def, full, 100.0) <= def.burn_below);
    }
}
