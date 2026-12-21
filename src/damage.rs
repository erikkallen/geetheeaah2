//! Car damage: crashes cost health; a badly damaged car shows dents, then catches fire, burns down
//! and explodes, leaving a burnt-out wreck on a scorch mark. The blast hurts cars around it (so
//! fires spread) and kills people. All numbers per vehicle kind: "damage" in assets/defs.json.

use crate::defs::{Damage, VehicleDef};
use crate::play::{Car, Driving, InPlay, Player, RespawnPoint, Sinking};
use crate::sprite;
use bevy::prelude::*;

/// Explosion animation speed, frames per second (8 frames).
const EXPLOSION_FPS: f32 = 16.0;
const FIRE_FPS: f32 = 10.0;
/// The player on foot dies this close to a blast (as a share of its radius).
const PLAYER_BLAST: f32 = 0.7;
/// How hard the blast shoves cars away, cells per second at the centre.
const BLAST_PUSH: f32 = 4.0;

/// A vehicle's health and what it turns into.
#[derive(Component)]
pub(crate) struct Health {
    pub hp: f32,
    def: Damage,
    size: [f32; 2],
    wreck: String,
    /// Overlays riding on the car (dents, fire), removed when it explodes.
    effects: Vec<Entity>,
    smashed: bool,
}

impl Health {
    pub fn new(def: &VehicleDef) -> Health {
        Health { hp: def.damage.health, def: def.damage, size: def.size, wreck: def.wreck.clone(), effects: Vec::new(), smashed: false }
    }
}

/// On fire: losing health until it explodes.
#[derive(Component)]
pub(crate) struct Burning;

/// Burnt out: can't be driven, just pushed around.
#[derive(Component)]
pub(crate) struct Wreck;

/// A sprite sheet playing: frames side by side; once = removed after the last frame.
#[derive(Component)]
pub(crate) struct Anim {
    frames: Vec<Handle<Mesh>>,
    fps: f32,
    t: f32,
    once: bool,
}

/// Health lost in a crash at `speed` (closing speed). Crashes alone never finish a car off:
/// at worst it catches fire, and the fire does the rest.
pub(crate) fn after_crash(def: &Damage, hp: f32, speed: f32) -> f32 {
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
pub(crate) fn take_damage(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cars: Query<(Entity, &mut Car, &mut Health, Has<Burning>), (Without<Wreck>, Without<Sinking>)>,
) {
    let dt = time.delta_secs();
    for (e, mut car, mut h, burning) in &mut cars {
        let def = h.def;
        h.hp = after_crash(&def, h.hp, std::mem::take(&mut car.impact));
        if burning {
            h.hp -= def.burn_rate * dt;
        }
        // overlays are children: they follow the car and go when it sinks
        let [w, l] = h.size;
        if h.hp < def.smash_below && !h.smashed {
            h.smashed = true;
            if let Some(tex) = texture(&assets, "car_damage") {
                let overlay = commands
                    .spawn((Mesh3d(meshes.add(sprite::quad(w, l, 0.0, 1.0))), MeshMaterial3d(materials.add(sprite::material(tex))), Transform::from_xyz(0.0, 0.004, 0.0)))
                    .id();
                commands.entity(e).add_child(overlay);
                h.effects.push(overlay);
            }
        }
        if h.hp <= def.burn_below && !burning {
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

/// Burnt down to 0: boom. Leaves a wreck, hurts and shoves cars around it, kills people nearby.
pub(crate) fn explode(
    mut commands: Commands,
    assets: Res<AssetServer>,
    respawn: Res<RespawnPoint>,
    mut driving: ResMut<Driving>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cars: Query<(Entity, &mut Car, &mut Health, &mut MeshMaterial3d<StandardMaterial>, Has<Wreck>), Without<Sinking>>,
    player: Single<(&mut Player, &mut Visibility)>,
    pedestrians: Query<(Entity, &crate::npc::Pedestrian), Without<crate::npc::Dead>>,
) {
    let blasts: Vec<(Entity, Vec3, Damage)> =
        cars.iter().filter(|(_, _, h, _, wreck)| !wreck && h.hp <= 0.0).map(|(e, c, h, _, _)| (e, c.pos, h.def)).collect();
    if blasts.is_empty() {
        return;
    }
    let (mut p, mut vis) = player.into_inner();
    for &(e, pos, def) in &blasts {
        // the car itself: wreck texture, effects off, no driver
        let Ok((_, mut car, mut h, mut mat, _)) = cars.get_mut(e) else { continue };
        for fx in h.effects.drain(..) {
            commands.entity(fx).despawn();
        }
        if let Some(tex) = texture(&assets, &h.wreck) {
            mat.0 = materials.add(sprite::material(tex));
        }
        car.input = default();
        commands.entity(e).insert(Wreck).remove::<(Burning, crate::npc::CarAi)>();
        let killed_driver = driving.0 == Some(e);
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

        // other cars: damage falls off with distance, and a shove away from the blast
        for (other, mut c, mut oh, _, wreck) in &mut cars {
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
        let on_foot_hit = driving.0.is_none() && p.pos.xz().distance(pos.xz()) < def.explode_radius * PLAYER_BLAST;
        if killed_driver || on_foot_hit {
            driving.0 = None;
            p.pos = respawn.0;
            *vis = Visibility::Inherited;
        }
        for (pe, ped) in &pedestrians {
            if ped.pos.xz().distance(pos.xz()) < def.explode_radius {
                crate::npc::kill(&mut commands, &assets, &mut meshes, &mut materials, pe, ped);
            }
        }
    }
}

/// Plays sprite sheets; one-shot ones (explosions) are removed at the end.
pub(crate) fn animate_effects(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Anim, &mut Mesh3d)>) {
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
    use crate::defs::{DEFS_FILE, Defs};

    #[test]
    fn crashes_hurt_but_only_fire_finishes_a_car() {
        let def = Defs::load(DEFS_FILE).unwrap().vehicle("car_red").damage;
        let full = def.health;
        assert_eq!(after_crash(&def, full, def.min_crash_speed * 0.9), full, "a nudge does nothing");
        let hit = after_crash(&def, full, def.min_crash_speed + 3.0);
        assert_eq!(hit, full - 3.0 * def.crash_damage);
        // a huge crash leaves it burning, not gone
        assert_eq!(after_crash(&def, full, 100.0), 1.0);
        assert!(after_crash(&def, full, 100.0) <= def.burn_below);
    }
}
