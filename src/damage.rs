//! Damage: every `Damage` event comes off its target's `Health` here. For vehicles also:
//! crashes are counted (bumps from `min_crash_speed` up). The first one dents the car, the 4th
//! or 5th lights a small flame, the 8th a big one, and 3 s later it explodes, leaving a
//! burnt-out wreck on a scorch mark. Bullets and blasts go through `Health` instead: low health dents it too, and at `burn_below` it
//! catches fire (the big flame) and burns down to 0. Either way the blast hurts cars around it
//! (so fires spread) and people (`Damage`); their owners decide what dying means. Numbers per
//! vehicle kind: "damage" in assets/defs/vehicles.json.
//!
//! Cars also knock over trash cans (litter left behind) and hydrants (a puddle and a water
//! spray): vehicles.rs sends `Knocked`; shown here, undone when play mode ends.

use crate::AppState;
use crate::common::{Armor, Car, Dead, Driving, Health, InPlay, Pedestrian, Player, Rng, Sinking};
use crate::defs::{Damage as DamageDef, Defs, VehicleDef};
use crate::editor::{MapRes, ObjectSprite};
use crate::events::{Damage, Exploded, Knocked};
use crate::schedule::Stage;
use crate::sprite;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

pub struct DamagePlugin;

impl Plugin for DamagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KnockedOver>()
            .add_systems(Update, (take_damage, explode, apply_damage).chain().in_set(Stage::Damage))
            .add_systems(Update, (animate_effects, flicker, knock_over, fly_debris).in_set(Stage::Effects))
            .add_systems(Update, hide_knocked)
            .add_systems(OnExit(AppState::Play), stand_up);
    }
}

/// Explosion animation speed, frames per second (8 frames).
pub const EXPLOSION_FPS: f32 = 16.0;
pub const FIRE_FPS: f32 = 10.0;
const FIRE_FRAMES: usize = 8;
/// How bright a fire lights up what is around it (lumens), by day and by night.
const FIRE_LUMENS: [f32; 2] = [3500.0, 9000.0];
/// The player on foot dies this close to a blast (as a share of its radius).
const PLAYER_BLAST: f32 = 0.7;
/// How hard the blast shoves cars away, cells per second at the centre.
const BLAST_PUSH: f32 = 4.0;
/// A crash only counts after this long without touching anything: one bump is one hit, however
/// many frames it scrapes along.
const HIT_GAP: f32 = 0.4;
/// Flame sizes, times the car's width (or 0.6 of its length, if more).
const SMALL_FLAME: f32 = 0.8;
const BIG_FLAME: f32 = 1.15;
/// The dents are the car's own shape, this much bigger so they lie on top of it.
const DENTS_SCALE: f32 = 1.02;
/// Knocked-over objects fly off at this share of the car's speed and slow down this fast.
const DEBRIS_SPEED: f32 = 0.7;
const DEBRIS_DRAG: f32 = 4.0;
/// Litter and puddle sizes, times the object's width; the water spray plays this long.
const LITTER_SIZE: f32 = 3.5;
const PUDDLE_SIZE: f32 = 7.0;
const SPRAY_SECS: f32 = 3.0;

/// How a vehicle takes damage and what it turns into (its hit points: `Health`).
#[derive(Component)]
pub struct VehicleDamage {
    def: DamageDef,
    size: [f32; 2],
    shape: crate::shapes::Shape,
    wreck: String,
    /// Crashes so far.
    hits: u32,
    /// The hit that lights the small flame, picked at the first hit (0 before).
    flame_hit: u32,
    /// Seconds since it last touched anything (see `HIT_GAP`).
    quiet: f32,
    /// Seconds until the big flame blows it up.
    fuse: Option<f32>,
    /// Overlays riding on the car, removed when it explodes: dents; flame and whether it's big.
    dents: Option<Entity>,
    flame: Option<(Entity, bool)>,
}

impl VehicleDamage {
    pub fn new(def: &VehicleDef) -> VehicleDamage {
        VehicleDamage {
            def: def.damage,
            size: def.size,
            shape: def.shape,
            wreck: def.wreck.clone(),
            hits: 0,
            flame_hit: 0,
            quiet: HIT_GAP,
            fuse: None,
            dents: None,
            flame: None,
        }
    }

    /// The numbers it takes damage by (garage.rs changes them for armour upgrades).
    pub fn def(&self) -> DamageDef {
        self.def
    }

    pub fn set_def(&mut self, def: DamageDef) {
        self.def = def;
    }

    /// Height of the vehicle's roof above its origin.
    pub fn roof(&self) -> f32 {
        self.shape.roof()
    }

    /// Crashes so far (0 again after a repair).
    pub fn hits(&self) -> u32 {
        self.hits
    }

    /// The flame showing: `Some(true)` big, `Some(false)` small.
    pub fn flame(&self) -> Option<bool> {
        self.flame.map(|(_, big)| big)
    }

    #[cfg(test)]
    pub fn dented(&self) -> bool {
        self.dents.is_some()
    }

    /// Dents, fire and crash count off (garage.rs); the caller also removes `Burning` and heals `Health`.
    pub fn repair(&mut self, commands: &mut Commands) {
        self.clear_effects(commands);
        (self.hits, self.flame_hit, self.fuse) = (0, 0, None);
    }

    fn clear_effects(&mut self, commands: &mut Commands) {
        for fx in self.dents.take().into_iter().chain(self.flame.take().map(|f| f.0)) {
            commands.entity(fx).despawn();
        }
    }

    /// This frame's bump (closing speed, 0 = none): whether it counts as a new crash.
    fn bump(&mut self, impact: f32, dt: f32, rng: &mut Rng) -> bool {
        let counts = impact >= self.def.min_crash_speed && self.quiet >= HIT_GAP;
        self.quiet = if impact > 0.0 { 0.0 } else { self.quiet + dt };
        if counts {
            self.hits += 1;
            if self.flame_hit == 0 {
                let [lo, hi] = self.def.small_flame_hits;
                self.flame_hit = lo + rng.pick((hi.max(lo) - lo + 1) as usize) as u32;
            }
        }
        counts
    }

    /// The flame it should show: big when burning, small after enough crashes.
    fn wanted_flame(&self, burning: bool) -> Option<bool> {
        if burning {
            Some(true)
        } else {
            (self.flame_hit > 0 && self.hits >= self.flame_hit).then_some(false)
        }
    }
}

/// On fire (the big flame): losing health until it explodes.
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

impl Anim {
    /// Starting `t` seconds in.
    pub fn new(frames: Vec<Handle<Mesh>>, fps: f32, t: f32, once: bool) -> Anim {
        Anim { frames, fps, t, once }
    }
}

/// The texture, if it exists: a missing image would show as a white square.
pub fn texture(assets: &AssetServer, name: &str) -> Option<Handle<Image>> {
    std::path::Path::new(&format!("assets/textures/{name}.png")).exists().then(|| assets.load(format!("textures/{name}.png")))
}

pub fn sheet(meshes: &mut Assets<Mesh>, w: f32, h: f32, n: usize) -> Vec<Handle<Mesh>> {
    (0..n).map(|i| meshes.add(sprite::quad(w, h, i as f32 / n as f32, (i + 1) as f32 / n as f32))).collect()
}

/// Crashes (recorded by `drive` in `Car::impact`), dents, flames, the fuse and burning down.
#[allow(clippy::too_many_arguments)]
fn take_damage(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    mut rng: ResMut<Rng>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cars: Query<(Entity, &mut Car, &mut Health, &mut VehicleDamage, Has<Burning>), (Without<Wreck>, Without<Sinking>)>,
) {
    let dt = time.delta_secs();
    for (e, mut car, mut health, mut h, burning) in &mut cars {
        let def = h.def;
        let impact = std::mem::take(&mut car.impact);
        h.bump(impact, dt, &mut rng);
        if h.hits >= def.big_flame_hits && h.fuse.is_none() {
            h.fuse = Some(def.boom_after);
            commands.entity(e).insert(Burning);
        }
        if let Some(fuse) = &mut h.fuse {
            *fuse -= dt;
            if *fuse <= 0.0 {
                health.hp = 0.0;
            }
        }
        if burning {
            health.hp -= def.burn_rate * dt;
        }
        if health.hp <= def.burn_below && !burning {
            commands.entity(e).insert(Burning);
        }
        // overlays are children: they follow the car and go when it sinks
        let [w, l] = h.size;
        if (h.hits > 0 || health.hp < def.smash_below) && h.dents.is_none() {
            if let Some(tex) = texture(&assets, "car_damage") {
                let overlay = commands
                    .spawn((Mesh3d(meshes.add(h.shape.mesh(h.size))), MeshMaterial3d(materials.add(sprite::material(tex))), Transform::from_xyz(0.0, 0.004, 0.0).with_scale(Vec3::splat(DENTS_SCALE))))
                    .id();
                commands.entity(e).add_child(overlay);
                h.dents = Some(overlay);
            }
        }
        let flame = h.wanted_flame(burning);
        if flame != h.flame() {
            if let Some((old, _)) = h.flame.take() {
                commands.entity(old).despawn();
            }
            if let (Some(big), Some(tex)) = (flame, texture(&assets, "fire")) {
                let size = w.max(l * 0.6) * if big { BIG_FLAME } else { SMALL_FLAME };
                // the small one on the bonnet (the front: -z in the car's frame), the big ones all over
                // above the roof: lower, the cabin would cut through it
                let y = h.shape.roof() + 0.008;
                let spots: &[(f32, f32)] = if big { &[(-0.3, 0.85), (0.05, 1.0), (0.32, 0.8)] } else { &[(-0.25, 1.0)] };
                let spots = spots.iter().map(|&(z, s)| (Vec3::new(0.0, y, z * l), s * size));
                let fire = flames(&mut commands, &mut meshes, &mut materials, tex, spots);
                commands.entity(e).add_child(fire);
                h.flame = Some((fire, big));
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
        h.clear_effects(&mut commands);
        h.fuse = None;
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
fn apply_damage(
    mut commands: Commands,
    driving: Res<Driving>,
    mut events: MessageReader<Damage>,
    mut health: Query<(&mut Health, Option<&mut Armor>)>,
    player: Query<Entity, With<Player>>,
    hurt: Query<&HurtBy, With<Wreck>>,
) {
    for d in events.read() {
        if let Ok((mut h, armor)) = health.get_mut(d.target) {
            let amount = armor.map_or(d.amount, |mut a| absorb(&mut a, d.amount));
            h.hp = (h.hp - amount).max(0.0);
            if let Some(by) = d.source.map(|s| culprit(s, driving.0, player.single().ok(), |car| hurt.get(car).ok().map(|h| h.0))) {
                commands.entity(d.target).insert(HurtBy(by));
            }
        }
    }
}

/// Who last hurt this (see `culprit`; for a car also who last crashed into it, vehicles.rs); pedestrians.rs sends it as `Died::source`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct HurtBy(pub Entity);

/// Who is to blame for damage from `source`: the player for the car they drive, and for a car
/// that blows up after they hurt it or drove into it (`car_hurt_by`, for wrecks); otherwise the source itself.
fn culprit(source: Entity, driven: Option<Entity>, player: Option<Entity>, car_hurt_by: impl Fn(Entity) -> Option<Entity>) -> Entity {
    match player {
        Some(p) if driven == Some(source) => p,
        _ => car_hurt_by(source).unwrap_or(source),
    }
}

/// The light of a fire, its flames are its children.
#[derive(Component)]
pub struct Flames;

/// A fire of flames at `spots` (where from the fire's middle, how big), to put on the ground or a car.
pub fn flames(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    texture: Handle<Image>,
    spots: impl Iterator<Item = (Vec3, f32)>,
) -> Entity {
    // unlit: it gives light itself, so it is as bright at night
    let look = materials.add(StandardMaterial { unlit: true, ..sprite::material(texture) });
    let light = PointLight { color: Color::srgb(1.0, 0.55, 0.2), range: 2.2, intensity: FIRE_LUMENS[0], ..default() };
    let fire = commands.spawn((Flames, Transform::default(), Visibility::default(), children![(light, Transform::from_xyz(0.0, 0.5, 0.0))])).id();
    for (i, (at, size)) in spots.enumerate() {
        let frames = sheet(meshes, size, size, FIRE_FRAMES);
        commands.entity(fire).with_child((
            Mesh3d(frames[0].clone()),
            MeshMaterial3d(look.clone()),
            // (a little higher each, or they'd flicker through each other)
            Transform::from_translation(at + Vec3::Y * i as f32 * 0.004),
            NotShadowCaster,
            Anim::new(frames, FIRE_FPS, i as f32 * 0.37, false),
        ));
    }
    fire
}

/// Flames lick up the screen whichever way the car under them faces, and their light flickers.
fn flicker(
    time: Res<Time>,
    lit: Option<Res<crate::car_lights::LightsOn>>,
    fires: Query<(&Children, &GlobalTransform), With<Flames>>,
    mut parts: Query<(&mut Transform, Option<&mut PointLight>)>,
) {
    let most = FIRE_LUMENS[lit.is_some_and(|l| l.0) as usize];
    for (children, at) in &fires {
        for &c in children {
            let Ok((mut t, light)) = parts.get_mut(c) else { continue };
            if let Some(mut light) = light {
                let x = time.elapsed_secs() * 9.0 + c.index_u32() as f32;
                light.intensity = most * (0.8 + 0.12 * x.sin() + 0.08 * (x * 2.7).sin());
            } else {
                t.rotation = at.rotation().inverse();
            }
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

/// Map objects knocked over this session (index into `Map::objects`) and their old `radius`,
/// put back when play ends; their map sprites are hidden meanwhile.
#[derive(Resource, Default)]
pub struct KnockedOver(pub Vec<(usize, f32)>);

/// A knocked-over object flying off and sliding to a stop, lying on its side.
#[derive(Component)]
pub struct Debris {
    /// Which map object it was (roadblocks.rs clears its barriers away).
    pub object: usize,
    pos: Vec3,
    vel: Vec2,
    angle: f32,
    spin: f32,
    lift: f32,
}

/// A car knocked something over: its sprite flies off as `Debris`, its decal (litter, a
/// puddle) stays where it stood, a hydrant sprays water for a while.
#[allow(clippy::too_many_arguments)]
fn knock_over(
    mut commands: Commands,
    assets: Res<AssetServer>,
    defs: Res<Defs>,
    map: Res<MapRes>,
    mut rng: ResMut<Rng>,
    mut knocked: MessageReader<Knocked>,
    mut list: ResMut<KnockedOver>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for k in knocked.read() {
        let Some(o) = map.map.objects.get(k.object) else { continue };
        list.0.push((k.object, k.radius));
        let pos = Vec3::from(o.pos);
        let w = o.size[0];
        // a flat sprite where it stood, at a random angle
        let mut flat = |commands: &mut Commands, name: &str, mesh: Handle<Mesh>, lift: f32| {
            let tex = texture(&assets, name)?;
            let angle = rng.range(0.0, std::f32::consts::TAU);
            Some(commands.spawn((InPlay, Mesh3d(mesh), MeshMaterial3d(materials.add(sprite::material(tex))), sprite::transform(pos, angle, lift))).id())
        };
        let def = defs.object(&o.sprite);
        if let Some(decal) = def.and_then(|d| d.knock.as_deref()) {
            let size = w * if decal == "puddle" { PUDDLE_SIZE } else { LITTER_SIZE };
            flat(&mut commands, decal, meshes.add(sprite::quad(size, size, 0.0, 1.0)), 0.006);
        }
        if def.is_some_and(|d| d.spray) {
            let size = w * 3.0;
            let frames = sheet(&mut meshes, size, size, 4);
            // ponytail: "once" over the frames repeated, so the spray stops by itself
            let frames: Vec<_> = frames.iter().cycle().take((SPRAY_SECS * FIRE_FPS) as usize).cloned().collect();
            if let Some(e) = flat(&mut commands, "water_spray", frames[0].clone(), 0.3) {
                commands.entity(e).insert(Anim { frames, fps: FIRE_FPS, t: 0.0, once: true });
            }
        }
        // the object itself, tumbling off the way the car went
        let tex = assets.load(format!("textures/{}.png", o.sprite));
        let lift = o.lift.min(0.03);
        let vel = k.vel * DEBRIS_SPEED + Vec2::new(rng.range(-0.5, 0.5), rng.range(-0.5, 0.5));
        commands.spawn((
            InPlay,
            Debris { object: k.object, pos, vel, angle: o.angle, spin: rng.range(-12.0, 12.0), lift },
            Mesh3d(meshes.add(crate::shapes::object(&o.sprite, o.size, lift))),
            MeshMaterial3d(materials.add(sprite::material(tex))),
            sprite::transform(pos, o.angle, lift),
        ));
    }
}

/// Knocked-over objects slide and spin to a stop, squashed a little: lying on their side.
fn fly_debris(time: Res<Time>, mut debris: Query<(&mut Debris, &mut Transform)>) {
    let dt = time.delta_secs();
    for (mut d, mut t) in &mut debris {
        if d.vel == Vec2::ZERO {
            continue;
        }
        let step = d.vel * dt;
        d.pos += Vec3::new(step.x, 0.0, step.y);
        d.angle += d.spin * dt;
        let slow = (-DEBRIS_DRAG * dt).exp();
        d.vel *= slow;
        d.spin *= slow;
        if d.vel.length() < 0.05 {
            d.vel = Vec2::ZERO;
        }
        *t = sprite::transform(d.pos, d.angle, d.lift).with_scale(Vec3::new(1.0, 1.0, 0.7));
    }
}

/// The map sprites of knocked-over objects stay hidden (shrunk to nothing: pickups.rs owns
/// their `Visibility`), also when the editor redraws them.
fn hide_knocked(list: Res<KnockedOver>, mut sprites: Query<(&ObjectSprite, &mut Transform)>) {
    if list.0.is_empty() {
        return;
    }
    for (o, mut t) in &mut sprites {
        if list.0.iter().any(|&(i, _)| i == o.0) {
            t.scale = Vec3::ZERO;
        }
    }
}

/// Play ends: everything knocked over stands where it was again, in the way as before.
fn stand_up(mut list: ResMut<KnockedOver>, mut map: ResMut<MapRes>, mut sprites: Query<(&ObjectSprite, &mut Transform)>) {
    for (i, radius) in list.0.drain(..) {
        if let Some(o) = map.map.objects.get_mut(i) {
            o.radius = radius;
        }
        for (o, mut t) in &mut sprites {
            if o.0 == i {
                t.scale = Vec3::ONE;
            }
        }
    }
    map.map.objects_changed(); // ground_at's object index
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{DEFS_DIR, Defs};

    #[test]
    fn the_player_is_to_blame_for_their_car_and_the_cars_they_blew_up() {
        let mut w = World::new();
        let [player, car, other, cop] = [(); 4].map(|_| w.spawn_empty().id());
        assert_eq!(culprit(car, Some(car), Some(player), |_| None), player, "run over");
        assert_eq!(culprit(other, Some(car), Some(player), |_| None), other, "someone else's car");
        assert_eq!(culprit(other, None, Some(player), |c| (c == other).then_some(player)), player, "a car the player blew up");
        assert_eq!(culprit(cop, None, Some(player), |_| None), cop, "shot by a cop");
    }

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
    fn crashes_count_once_each_and_light_flames() {
        let defs = Defs::load(DEFS_DIR).unwrap();
        let def = defs.vehicle("car_red");
        let (mut h, mut rng, hard) = (VehicleDamage::new(def), Rng(7), def.damage.min_crash_speed + 1.0);
        let dt = 1.0 / 60.0;
        assert!(!h.bump(def.damage.min_crash_speed * 0.5, dt, &mut rng), "a light touch");
        for _ in 0..30 {
            h.bump(0.0, dt, &mut rng);
        }
        assert!(h.bump(hard, dt, &mut rng), "a crash");
        assert!(!h.bump(hard, dt, &mut rng), "the same crash, next frame");
        assert_eq!(h.hits, 1);
        assert!((4..=5).contains(&h.flame_hit));
        assert_eq!(h.wanted_flame(false), None);
        while h.hits < h.flame_hit {
            for _ in 0..30 {
                h.bump(0.0, dt, &mut rng);
            }
            h.bump(hard, dt, &mut rng);
        }
        assert_eq!(h.wanted_flame(false), Some(false), "small flame");
        assert_eq!(h.wanted_flame(true), Some(true), "burning: big flame");
        assert!(def.damage.big_flame_hits > def.damage.small_flame_hits[1]);
    }
}
