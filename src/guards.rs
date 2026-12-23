//! Armed guards and the people they guard, for the hit missions: scripts spawn them
//! (`spawn_guard`, `spawn_target`, missions.rs; docs/missions.md). Numbers: assets/defs/guards.json.
//!
//! A guard strolls round a post, or round their boss. The alarm goes when one of them sees the
//! player with a gun in hand, or right next to them (on foot or in a car), hears the player shoot,
//! or when one of them or the boss gets hurt by the player; it spreads to everyone with the same
//! boss and to who stands close. Then they shoot at the player or the player's car (police.rs
//! `Gunfire`), keep a few cells away, and come after the player, but not far from their post.
//! They calm down once the player has been away for a while. They leave the police alone.
//!
//! The target is unarmed and runs when the alarm goes: to a car whose driver takes them away
//! (`Guard::flee_in`), else on foot (`Panic`, pedestrians.rs moves them). In the car they are
//! `Aboard`, and no `Pedestrian`; pull the driver out or set the car on fire and they get out and
//! run on. An armed target is a tougher guard in the target's suit, and stays.
//!
//! Like officers they are pedestrians (`Pedestrian` + `Health`) without a `Walk`, moved and drawn
//! here (`suits` puts their sprites back). Once the mission is over they stop caring, and are gone
//! when out of view. A dead guard drops their gun (`GunDrop`).

use crate::common::{
    Car, Dead, Driver, Driving, Health, InPlay, PERSON_HEIGHT, PERSON_STEP, Pedestrian, Player, Sinking, Walk, Weapon, blocking_cars, floor_for, focus, forward, person_outline, right,
    walk_frames,
};
use crate::damage::{Burning, HurtBy, Wreck};
use crate::defs::Defs;
use crate::editor::MapRes;
use crate::events::{Damage, Died, ShotFired};
use crate::kerbs;
use crate::map::{Map, Surface};
use crate::missions::Missions;
use crate::pedestrians::{Down, PANIC_SPEED, PEDESTRIAN_SPEED, Panic};
use crate::pickups::{GlowLook, in_reach, make_glow};
use crate::police::{Gunfire, TURNS, clear_shot, walk_step};
use crate::schedule::Stage;
use crate::shapes::{self, Lying, PERSON_LIFT};
use crate::sim_area::Frozen;
use crate::sprite;
use crate::traffic::{CarAi, Destination};
use crate::weapons::WeaponBar;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::HashMap;

/// Distance per walk-cycle frame (as player.rs).
const STRIDE: f32 = 0.12;
/// This close to the getaway car's side, the target gets in.
const BOARD_MARGIN: f32 = 0.2;
/// How high a dropped gun is drawn above the ground.
const DROP_LIFT: f32 = 0.03;

pub struct GuardsPlugin;

impl Plugin for GuardsPlugin {
    fn build(&self, app: &mut App) {
        let numbers: Numbers = crate::defs::settings(crate::defs::DEFS_DIR, "guards.json", "guards").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(numbers)
            .add_systems(Startup, load_looks)
            .add_systems(Update, (stand_down, raise_alarm).chain().in_set(Stage::Ai))
            .add_systems(Update, (guard, flee).in_set(Stage::Movement))
            .add_systems(Update, take_guns.in_set(Stage::Combat))
            .add_systems(Update, ride.in_set(Stage::Deaths))
            .add_systems(Update, (suits, drop_guns).in_set(Stage::Effects));
    }
}

/// The "guards" section of assets/defs/guards.json. Distances in cells, times in seconds.
#[derive(Resource, serde::Deserialize)]
pub struct Numbers {
    /// Of a guard, an unarmed target and an armed one. A pistol bullet takes 20.
    health: f32,
    target_health: f32,
    boss_health: f32,
    /// What they drop (assets/defs/weapons.json), the ammo in it, and how long it lies there.
    gun: String,
    drop_ammo: u32,
    drop_secs: f32,
    /// They see a drawn gun this far away, and anyone this close; they hear shots, and each
    /// other's alarm, this far.
    notice: f32,
    close: f32,
    hear: f32,
    shout: f32,
    /// From the alarm to the first shot (random in between).
    react: [f32; 2],
    /// They calm down once the player has been further off than `near` for `calm` seconds.
    near: f32,
    calm: f32,
    speed: f32,
    /// How far they stroll from their place.
    stroll: f32,
    /// They come this close to shoot (each a bit different), back off when the player is closer
    /// than `keep`, and don't go further than `leash` from their place.
    stand: f32,
    keep: f32,
    leash: f32,
    /// One shot per `every` seconds, give or take, `spread` radians wide.
    range: f32,
    every: f32,
    spread: f32,
    damage: f32,
    /// A target who isn't in their car after this long runs off on foot.
    run_to_car: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Guard,
    /// Runs when the alarm goes.
    Target,
    /// Shoots back.
    ArmedTarget,
}

/// A guard, or the target they guard.
#[derive(Component)]
pub struct Guard {
    role: Role,
    boss: Option<Entity>,
    /// Their post; with a boss: from where the boss is.
    home: Vec3,
    /// The way they look while they stand there.
    heading: f32,
    /// Seconds until they calm down; 0: no alarm.
    alert: f32,
    shoot_in: f32,
    /// How close they come, times `Numbers::stand`.
    stand: f32,
    /// Strolling to this spot from their place, and seconds until the next one.
    stroll: (Vec2, f32),
    walked: f32,
    /// The car a target runs to; `None`: on foot.
    car: Option<Entity>,
    /// Seconds a target has been running.
    fled: f32,
    /// The mission is over.
    off: bool,
}

impl Guard {
    /// A target on the run (they can get away).
    pub fn fleeing(&self) -> bool {
        self.fled > 0.0
    }

    /// Runs to `car` when the alarm goes.
    pub fn flee_in(&mut self, car: Entity) {
        self.car = Some(car);
    }

    /// Shooting, or after the player.
    #[cfg(test)]
    pub fn alarmed(&self) -> bool {
        self.alert > 0.0
    }
}

/// A target in the car that takes them away. No `Pedestrian` meanwhile, and not drawn.
#[derive(Component)]
pub struct Aboard(pub Entity);

/// The sprites: the guards' dark suit and the target's white one.
#[derive(Resource)]
struct Looks {
    frames: [Handle<Mesh>; 4],
    lying: [Handle<Mesh>; 2],
    /// walk, down, dead; per suit.
    suits: [[Handle<StandardMaterial>; 3]; 2],
}

fn load_looks(mut commands: Commands, assets: Res<AssetServer>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let suits = ["guard", "mobster"].map(|n| ["walk", "down", "dead"].map(|pose| materials.add(sprite::material(assets.load(format!("textures/{n}_{pose}.png"))))));
    let frames = walk_frames(&mut meshes, shapes::BODY_HALF);
    commands.insert_resource(Looks { frames, lying: [Lying::Down, Lying::Dead].map(|l| meshes.add(shapes::lying(l))), suits });
}

impl Looks {
    fn suit(&self, g: &Guard) -> &[Handle<StandardMaterial>; 3] {
        &self.suits[(g.role != Role::Guard) as usize]
    }
}

/// The nearest place to `at` where someone can stand off the road, at most 2 cells away; `at`
/// itself when there is none.
fn free_spot(map: &Map, at: Vec3) -> Vec3 {
    let free = |p: &Vec3| {
        floor_for(map, *p, &person_outline(), PERSON_HEIGHT, PERSON_STEP).is_some() && map.surface_at(p.x, p.y, p.z, PERSON_HEIGHT, PERSON_STEP).is_some_and(Surface::for_pedestrians)
    };
    let ring = |r: i32| (0..12).map(move |k| forward(k as f32 * std::f32::consts::TAU / 12.0) * 0.25 * r as f32);
    (0..=8).flat_map(ring).map(|o| at + Vec3::new(o.x, 0.0, o.y)).find(free).unwrap_or(at)
}

/// Spawns someone of `role` at the free spot nearest `at`; a guard with a `boss` stays with them.
/// The entity is there at once, its parts follow.
pub fn spawn(commands: &mut Commands, at: Vec3, heading: f32, role: Role, boss: Option<Entity>) -> Entity {
    let e = commands.spawn(InPlay).id();
    commands.queue(move |world: &mut World| {
        let pos = free_spot(&world.resource::<MapRes>().map, at);
        let boss = boss.filter(|&b| world.get::<Pedestrian>(b).is_some());
        let home = pos - boss.map_or(Vec3::ZERO, |b| world.get::<Pedestrian>(b).unwrap().pos);
        let stand = world.resource_mut::<crate::common::Rng>().range(0.8, 1.2);
        let n = world.resource::<Numbers>();
        let health = match role {
            Role::Guard => n.health,
            Role::Target => n.target_health,
            Role::ArmedTarget => n.boss_health,
        };
        let g = Guard { role, boss, home, heading, alert: 0.0, shoot_in: 0.0, stand, stroll: (Vec2::ZERO, 2.0 * stand), walked: 0.0, car: None, fled: 0.0, off: false };
        let looks = world.resource::<Looks>();
        let (mesh, material) = (looks.frames[0].clone(), looks.suit(&g)[0].clone());
        let ped = Pedestrian { pos, heading, turn_in: 0.0, look: 0 };
        world.entity_mut(e).insert((Mesh3d(mesh), MeshMaterial3d(material), sprite::transform(pos, heading, PERSON_LIFT), ped, Health::new(health), g));
    });
    e
}

/// The player as a guard sees them: what to shoot at.
#[derive(SystemParam)]
struct Prey<'w, 's> {
    player: Single<'w, 's, (Entity, &'static Player, Option<&'static Weapon>)>,
    driving: Res<'w, Driving>,
    cars: Query<'w, 's, &'static Car>,
}

impl Prey<'_, '_> {
    fn at(&self) -> Vec3 {
        focus(self.player.1, &self.driving, &self.cars)
    }

    fn car(&self) -> Option<&Car> {
        self.driving.0.and_then(|e| self.cars.get(e).ok())
    }

    fn entity(&self) -> Entity {
        self.driving.0.filter(|&e| self.cars.contains(e)).unwrap_or(self.player.0)
    }
}

/// The mission is over: they stop caring, and go once out of view. A getaway car is traffic then.
fn stand_down(mut commands: Commands, missions: Option<Res<Missions>>, prey: Prey, n: Res<Numbers>, mut guards: Query<(Entity, &mut Guard, Option<&Pedestrian>, Option<&Aboard>), Without<Dead>>, mut ais: Query<&mut CarAi>) {
    if missions.is_some_and(|m| m.run.is_some()) {
        return;
    }
    for (e, mut g, p, aboard) in &mut guards {
        (g.off, g.alert) = (true, 0.0);
        if let Some(mut ai) = aboard.and_then(|a| ais.get_mut(a.0).ok()) {
            (ai.dest, ai.leave_area) = (None, false);
        }
        if p.is_none_or(|p| p.pos.xz().distance(prey.at().xz()) > n.near + 2.0) {
            commands.entity(e).despawn();
        }
    }
}

/// Who notices the player, and who hears of it.
fn raise_alarm(
    map: Res<MapRes>,
    n: Res<Numbers>,
    prey: Prey,
    mut rng: ResMut<crate::common::Rng>,
    mut shots: MessageReader<ShotFired>,
    mut damage: MessageReader<Damage>,
    mut guards: Query<(Entity, &mut Guard, &Pedestrian, Has<Dead>)>,
) {
    let (pe, at, car) = (prey.player.0, prey.at(), prey.car());
    let shots: Vec<Vec2> = shots.read().filter(|s| s.shooter == pe).map(|s| s.from.xz()).collect();
    let hurt: Vec<Entity> = damage.read().filter(|d| d.source.is_some_and(|s| s == pe || Some(s) == prey.driving.0)).map(|d| d.target).collect();
    let sight = if car.is_none() && prey.player.2.is_some() { n.notice } else { n.close };
    // whose party they are of (the boss's), and where
    let party = |e: Entity, g: &Guard| g.boss.unwrap_or(e);
    let alarms: Vec<(Entity, Vec2)> = guards
        .iter()
        .filter(|(e, g, p, dead)| {
            let noticed = !dead && (clear_shot(&map.map, p.pos, at, car, sight) || shots.iter().any(|s| s.distance(p.pos.xz()) < n.hear));
            !g.off && (noticed || hurt.contains(e))
        })
        .map(|(e, g, p, _)| (party(e, g), p.pos.xz()))
        .collect();
    if alarms.is_empty() {
        return;
    }
    for (e, mut g, p, _) in &mut guards {
        if g.alert <= 0.0 && !g.off && alarms.iter().any(|&(who, from)| who == party(e, &g) || from.distance(p.pos.xz()) < n.shout) {
            (g.alert, g.shoot_in) = (n.calm, rng.range(n.react[0], n.react[1]));
        }
    }
}

/// Heading (0 = north, clockwise) that points along `dir`.
fn heading_of(dir: Vec2) -> f32 {
    dir.x.atan2(-dir.y)
}

/// One step of `dist` from `ped` towards heading `want`, or the nearest turn that isn't blocked.
fn walk(map: &Map, cars: &[&Car], ped: &mut Pedestrian, want: f32, dist: f32, dt: f32) -> bool {
    let outline = person_outline();
    let cars = blocking_cars(map, cars, ped.pos, &outline);
    let step = TURNS.iter().find_map(|turn| Some((want + turn, walk_step(map, cars, &outline, ped.pos, want + turn, dist, dt)?)));
    if let Some((h, next)) = step {
        (ped.heading, ped.pos) = (h, next);
    }
    step.is_some()
}

/// Shows `ped` where they are, a step on when `moving`.
fn draw(looks: &Looks, g: &mut Guard, ped: &Pedestrian, moving: f32, t: &mut Transform, mesh: &mut Mesh3d) {
    g.walked += moving;
    let frame = if moving > 0.0 { (g.walked / STRIDE) as usize % 4 } else { 0 };
    if mesh.0 != looks.frames[frame] {
        mesh.0 = looks.frames[frame].clone();
    }
    *t = sprite::transform(ped.pos, ped.heading, PERSON_LIFT);
}

/// The armed ones: strolling round their place, or fighting.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn guard(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    n: Res<Numbers>,
    looks: Res<Looks>,
    prey: Prey,
    mut gun: Gunfire,
    mut guards: Query<(Entity, &mut Guard, &mut Pedestrian, &mut Transform, &mut Mesh3d), (Without<Dead>, Without<Down>, Without<Frozen>)>,
) {
    if guards.is_empty() {
        return;
    }
    let (dt, map) = (time.delta_secs(), &map.map);
    let (at, car, target) = (prey.at(), prey.car(), prey.entity());
    let cars: Vec<&Car> = prey.cars.iter().collect();
    let places: HashMap<Entity, Vec3> = guards.iter().map(|(e, _, p, ..)| (e, p.pos)).collect();
    for (e, mut g, mut ped, mut t, mut mesh) in &mut guards {
        if g.role == Role::Target {
            continue;
        }
        let place = match g.boss.map(|b| places.get(&b)) {
            Some(Some(&boss)) => boss + g.home,
            // the boss is dead, down or driven off: hold on here
            Some(None) => {
                (g.boss, g.home) = (None, ped.pos);
                ped.pos
            }
            None => g.home,
        };
        let to = (at - ped.pos).xz();
        let (dist, mut moved) = (to.length(), 0.0);
        if g.alert > 0.0 {
            let clear = clear_shot(map, ped.pos, at, car, n.range);
            g.alert = if dist < n.near { n.calm } else { g.alert - dt };
            g.shoot_in -= dt;
            let step = n.speed * dt;
            let ahead = ped.pos.xz() + to.normalize_or_zero() * step;
            if clear && dist < n.keep {
                if walk(map, &cars, &mut ped, heading_of(-to), step, dt) {
                    moved = step;
                }
            } else if (!clear || dist > n.stand * g.stand) && (ahead.distance(place.xz()) < n.leash) && walk(map, &cars, &mut ped, heading_of(to), step, dt) {
                moved = step;
            }
            if clear || moved == 0.0 {
                ped.heading = heading_of(to);
            }
            if clear && g.shoot_in <= 0.0 {
                g.shoot_in = n.every * gun.rng.range(0.8, 1.2);
                gun.shoot(&mut commands, map, e, ped.pos, (target, at), car, n.range, n.spread, n.damage);
            }
        } else {
            g.stroll.1 -= dt;
            if g.stroll.1 <= 0.0 {
                g.stroll = (Vec2::new(gun.rng.range(-1.0, 1.0), gun.rng.range(-1.0, 1.0)) * n.stroll, gun.rng.range(2.0, 6.0));
            }
            let way = place.xz() + g.stroll.0 - ped.pos.xz();
            // on the way back from a chase they don't dawdle
            let step = dt * if way.length() > 2.0 * n.stroll { n.speed } else { PEDESTRIAN_SPEED };
            if way.length() > 0.1 && walk(map, &cars, &mut ped, heading_of(way), step, dt) {
                moved = step;
            } else {
                ped.heading = g.heading;
            }
        }
        draw(&looks, &mut g, &ped, moved, &mut t, &mut mesh);
    }
}

/// Unarmed targets stand where they are until the alarm goes; then to their car, or away from
/// the player on foot.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn flee(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    n: Res<Numbers>,
    looks: Res<Looks>,
    prey: Prey,
    wrecks: Query<(), With<Wreck>>,
    mut targets: Query<(Entity, &mut Guard, &mut Pedestrian, &mut Transform, &mut Mesh3d, Option<&mut Panic>, Has<Walk>), (Without<Dead>, Without<Down>, Without<Frozen>)>,
) {
    let (dt, map) = (time.delta_secs(), &map.map);
    for (e, mut g, mut ped, mut t, mut mesh, panic, on_foot) in &mut targets {
        if g.role != Role::Target || (g.alert <= 0.0 && !g.fleeing()) {
            continue;
        }
        g.fled += dt;
        if let Some(car) = g.car {
            let there = prey.cars.get(car).ok().filter(|_| !wrecks.contains(car) && prey.driving.0 != Some(car) && g.fled < n.run_to_car);
            let Some(c) = there else {
                g.car = None;
                continue;
            };
            if c.covers(ped.pos.xz(), BOARD_MARGIN) {
                // as far as the roads go
                let roads = kerbs::road_distances(map, kerbs::road_cell(c.pos));
                let far = roads.into_iter().max_by_key(|(c, cells)| (*cells, c.x, c.z)).map_or(kerbs::road_cell(c.pos), |f| f.0);
                let mut ai = CarAi::new(c.pos, c.heading);
                (ai.dest, ai.leave_area) = (Some(Destination::new(map, far, |_| true)), true);
                commands.entity(car).insert((ai, Driver));
                commands.entity(e).remove::<(Pedestrian, Walk, Panic)>().insert((Aboard(car), Visibility::Hidden));
                continue;
            }
            let (step, cars) = (PANIC_SPEED * dt, prey.cars.iter().collect::<Vec<_>>());
            let want = heading_of((c.pos - ped.pos).xz());
            let moved = if walk(map, &cars, &mut ped, want, step, dt) { step } else { 0.0 };
            draw(&looks, &mut g, &ped, moved, &mut t, &mut mesh);
            continue;
        }
        let from = prey.at().xz();
        match panic {
            Some(mut p) if on_foot => (p.from, p.left) = (from, 1.0),
            _ => {
                commands.entity(e).insert((Walk { frames: looks.frames.clone(), walked: 0.0, moving: false }, Panic { from, left: 1.0 }));
            }
        }
    }
}

/// Targets in their getaway car: out again when it burns or its driver was pulled out, dead when
/// it blew up (or sank).
#[allow(clippy::type_complexity)]
fn ride(
    mut commands: Commands,
    map: Res<MapRes>,
    mut died: MessageWriter<Died>,
    mut aboard: Query<(Entity, &Aboard, &mut Guard)>,
    cars: Query<(&Car, Has<Wreck>, Has<Burning>, Has<Driver>, Option<&HurtBy>), Without<Sinking>>,
) {
    for (e, a, mut g) in &mut aboard {
        let car = cars.get(a.0).ok();
        match car {
            Some((c, false, burning, manned, _)) => {
                if burning || !manned {
                    let side = right(c.heading) * (c.half.y + 0.2);
                    let pos = free_spot(&map.map, c.pos + Vec3::new(side.x, 0.0, side.y));
                    g.car = None;
                    let ped = Pedestrian { pos, heading: c.heading, turn_in: 0.0, look: 0 };
                    commands.entity(e).remove::<Aboard>().insert((ped, sprite::transform(pos, c.heading, PERSON_LIFT), Visibility::Inherited));
                }
            }
            _ => {
                commands.entity(e).remove::<Aboard>().insert(Dead);
                died.write(Died { entity: e, source: car.and_then(|c| c.4).map(|h| h.0), at: car.map_or(Vec3::ZERO, |c| c.0.pos) });
            }
        }
    }
}

/// pedestrians.rs knocks them down, gets them up and lays them out with a pedestrian's sprites:
/// their own again. Up again they fight on, but for a target running on foot.
#[allow(clippy::type_complexity)]
fn suits(
    mut commands: Commands,
    looks: Res<Looks>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    guards: Query<(Entity, &Guard, Has<Dead>, Has<Down>), (With<Pedestrian>, Or<(Added<Walk>, Added<Down>, Added<Dead>)>)>,
) {
    for (e, g, dead, down) in &guards {
        let [walk, lying, body] = looks.suit(g);
        let mut someone = commands.entity(e);
        if dead {
            // a material of its own: whoever clears the body away may fade it out
            let own = materials.get(body).cloned().unwrap_or_default();
            someone.insert((Mesh3d(looks.lying[1].clone()), MeshMaterial3d(materials.add(own))));
        } else if down {
            someone.insert(MeshMaterial3d(lying.clone()));
        } else {
            someone.insert((Mesh3d(looks.frames[0].clone()), MeshMaterial3d(walk.clone())));
            if g.role != Role::Target {
                someone.remove::<(Walk, Panic)>();
            }
        }
    }
}

/// A dead guard's gun on the ground, gone after `left` seconds.
#[derive(Component)]
pub struct GunDrop {
    pos: Vec3,
    left: f32,
}

#[allow(clippy::too_many_arguments)]
fn drop_guns(
    mut commands: Commands,
    n: Res<Numbers>,
    defs: Res<Defs>,
    assets: Res<AssetServer>,
    glow: Res<GlowLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut died: MessageReader<Died>,
    guards: Query<(&Guard, &Pedestrian)>,
) {
    for (g, p) in died.read().filter_map(|d| guards.get(d.entity).ok()) {
        if g.role == Role::Target {
            continue;
        }
        // beside the money (pickups.rs)
        let pos = p.pos + Vec3::X * 0.2;
        let at = sprite::transform(pos, 0.0, DROP_LIFT);
        let look = sprite::material(assets.load(format!("textures/{}.png", defs.weapons[&n.gun].sprite)));
        let e = commands.spawn((InPlay, GunDrop { pos, left: n.drop_secs }, Mesh3d(meshes.add(sprite::quad(0.25, 0.25, 0.0, 1.0))), MeshMaterial3d(materials.add(look)), at)).id();
        make_glow(&mut commands, &glow, e, at.translation.y, pos, DROP_LIFT - 0.01);
    }
}

/// Walking over a dropped gun takes it, or its ammo.
fn take_guns(mut commands: Commands, time: Res<Time>, n: Res<Numbers>, driving: Res<Driving>, player: Single<(&Player, &mut WeaponBar)>, mut drops: Query<(Entity, &mut GunDrop)>) {
    let (p, mut bar) = player.into_inner();
    for (e, mut d) in &mut drops {
        d.left -= time.delta_secs();
        let taken = driving.0.is_none() && in_reach(p.pos, d.pos);
        if taken {
            bar.add(&n.gun, n.drop_ammo);
        }
        if taken || d.left <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}
