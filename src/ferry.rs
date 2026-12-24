//! The ferry between the city and New York. Stop (or stand) at the sign on the end of its pier and
//! press Enter: it takes you across, with the car you drive. Out costs a fare, back is free, so
//! nobody gets stranded. It runs once `FERRY` is in `Missions::unlocked` (assets/missions/jake_4_ferry.luau),
//! or with FERRY=1 in the environment to try it out; and not while the police want you.

use crate::AppState;
use crate::common::{Car, Driving, Ferried, Health, InPlay, Money, Player, Sinking, Wanted, forward};
use crate::editor::MapRes;
use crate::hud::PANEL;
use crate::map::Map;
use crate::missions::Missions;
use crate::newyork;
use crate::schedule::Stage;
use crate::shapes::{self, CAR_LIFT, PERSON_LIFT};
use crate::sprite;
use bevy::prelude::*;

/// Its name among the unlocks, and what the way out costs.
pub const FERRY: &str = "ferry";
pub const FARE: u32 = 50;
/// The sign on each pier (gen_map.py and newyork.py), its image top towards the water.
const SIGN: &str = "ferry_dock";
/// This close to the sign, and slower than this, it asks.
const REACH: f32 = 0.8;
const STOPPED: f32 = 0.3;
/// Width and length (cells), and how high above the pier the car deck is.
pub const SIZE: [f32; 2] = [2.2, 5.13];
const DECK: f32 = 0.03;
/// From the sign to the middle of the ferry in its berth.
const BERTH: f32 = 0.9 + SIZE[1] / 2.0;
/// From the sign back to where it puts you down.
const ASHORE: f32 = 1.4;
/// Seconds to drive on (and off), and to cross.
const BOARD_TIME: f32 = 1.4;
const CROSS_TIME: f32 = 15.0;
/// Between the berths, city to New York (x, z): clear of the islands on the way.
const WAY: [Vec2; 6] = [Vec2::new(55.0, 15.0), Vec2::new(60.5, 6.0), Vec2::new(62.5, -7.0), Vec2::new(66.0, -24.0), Vec2::new(71.0, -39.0), Vec2::new(77.0, -45.0)];
const ENTER: KeyCode = KeyCode::Enter;

/// A pier: its sign, and the way out to the water.
#[derive(Clone, Copy, Debug)]
pub struct Dock {
    pub sign: Vec3,
    pub out: Vec2,
}

impl Dock {
    fn berth(&self) -> Vec2 {
        self.sign.xz() + self.out * BERTH
    }

    fn ashore(&self) -> Vec2 {
        self.sign.xz() - self.out * ASHORE
    }
}

/// The piers of `map`: the city's, then New York's.
pub fn docks(map: &Map) -> Vec<Dock> {
    let mut found: Vec<Dock> = map.objects.iter().filter(|o| o.sprite == SIGN).map(|o| Dock { sign: o.pos.into(), out: forward(o.angle) }).collect();
    found.sort_by_key(|d| newyork::there(d.sign.x, d.sign.z));
    found
}

/// Points along the crossing from the city's berth to New York's, evenly spaced.
pub fn course(city: Dock, ny: Dock) -> Vec<Vec2> {
    const N: usize = 160;
    // a run straight out of each berth, so it leaves and lands along the pier
    let mut via = vec![city.berth() - city.out, city.berth()];
    via.extend(WAY);
    via.extend([ny.berth(), ny.berth() - ny.out]);
    // a smooth curve through them all (Catmull-Rom)
    let mut fine = Vec::new();
    for p in via.windows(4) {
        for k in 0..40 {
            let t = k as f32 / 40.0;
            let (t2, t3) = (t * t, t * t * t);
            fine.push(0.5 * (2.0 * p[1] + (p[2] - p[0]) * t + (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]) * t2 + (3.0 * p[1] - p[0] - 3.0 * p[2] + p[3]) * t3));
        }
    }
    fine.push(ny.berth());
    let mut far = vec![0.0];
    for w in fine.windows(2) {
        far.push(far[far.len() - 1] + w[0].distance(w[1]));
    }
    let total = far[far.len() - 1];
    (0..=N)
        .map(|i| {
            let want = total * i as f32 / N as f32;
            let j = far.partition_point(|&f| f < want).clamp(1, fine.len() - 1);
            fine[j - 1].lerp(fine[j], (want - far[j - 1]) / (far[j] - far[j - 1]).max(1e-6))
        })
        .collect()
}

/// Where the ferry is at `t` (0..1) of the crossing along `course`, and its heading; it gets
/// going and slows down gently.
fn place(course: &[Vec2], t: f32) -> (Vec2, f32) {
    let t = t.clamp(0.0, 1.0);
    let s = t * t * t * (t * (6.0 * t - 15.0) + 10.0) * (course.len() - 1) as f32;
    let i = (s as usize).min(course.len() - 2);
    let at = course[i].lerp(course[i + 1], s - i as f32);
    let (a, b) = (course[i.saturating_sub(2)], course[(i + 3).min(course.len() - 1)]);
    (at, heading(b - a))
}

fn heading(way: Vec2) -> f32 {
    way.x.atan2(-way.y)
}

/// A trip: seconds so far, and where the car or walker drove on from.
#[derive(Clone, Debug)]
struct Trip {
    t: f32,
    from: Vec2,
    from_heading: f32,
}

#[derive(Resource, Default)]
pub struct Ferry {
    docks: Vec<Dock>,
    /// City to New York.
    course: Vec<Vec2>,
    /// The pier it lies at, or left from.
    pub at: usize,
    trip: Option<Trip>,
    /// Runs without the mission (FERRY=1).
    always: bool,
}

#[derive(Component)]
pub struct Vessel;

/// The question at the pier.
#[derive(Component)]
pub struct FerryText;

pub struct FerryPlugin;

impl Plugin for FerryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Ferry>()
            .add_systems(OnEnter(AppState::Play), launch)
            .add_systems(Update, ask.in_set(Stage::Input))
            // over whatever moved them, before anything looks at where they are
            .add_systems(Update, sail.after(Stage::Movement).before(Stage::Combat).run_if(in_state(AppState::Play)));
    }
}

fn launch(
    mut commands: Commands,
    map: Res<MapRes>,
    assets: Res<AssetServer>,
    mut ferry: ResMut<Ferry>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let docks = docks(&map.map);
    *ferry = Ferry { always: std::env::var("FERRY").is_ok_and(|v| v == "1"), ..default() };
    let &[city, ny] = &docks[..] else { return };
    ferry.course = course(city, ny);
    ferry.docks = docks;
    commands.spawn((
        InPlay,
        Vessel,
        Mesh3d(meshes.add(shapes::ferry(SIZE))),
        MeshMaterial3d(materials.add(sprite::material(assets.load("textures/ferry.png")))),
        sprite::transform(city.sign.with_x(city.berth().x).with_z(city.berth().y), heading(city.out), 0.0),
    ));
    commands.spawn((
        InPlay,
        GlobalZIndex(4),
        Node { position_type: PositionType::Absolute, bottom: percent(22.0), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(
            FerryText,
            Text::new(""),
            TextFont::from_font_size(24.0),
            TextColor(Color::WHITE),
            Node { padding: UiRect::axes(px(16.0), px(8.0)), ..default() },
            BackgroundColor(PANEL),
            Visibility::Hidden,
        )],
    ));
}

/// What the ferry says to someone at pier `dock`; `Ok`: Enter boards, for that much.
fn offer(dock: usize, runs: bool, wanted: u32, money: u32) -> Result<(u32, String), String> {
    let (to, fare) = if dock == 0 { ("New York", FARE) } else { ("the city", 0) };
    if !runs {
        Err("The ferry isn't running".into())
    } else if wanted > 0 {
        Err("The ferry won't take you while the police want you".into())
    } else if fare > money {
        Err(format!("The ferry to {to} costs ${fare}"))
    } else if fare == 0 {
        Ok((0, format!("Enter: take the ferry to {to}, free")))
    } else {
        Ok((fare, format!("Enter: take the ferry to {to}, ${fare}")))
    }
}

/// At a pier: the question, and Enter.
fn ask(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Virtual>>,
    driving: Res<Driving>,
    (missions, wanted, mut money): (Res<Missions>, Res<Wanted>, ResMut<Money>),
    mut ferry: ResMut<Ferry>,
    player: Single<(Entity, &Player, &Health, Has<Sinking>)>,
    cars: Query<(&Car, Has<Sinking>)>,
    text: Option<Single<(&mut Text, &mut Visibility), With<FerryText>>>,
) {
    let Some(text) = text else { return };
    let (mut line, mut vis) = text.into_inner();
    let (pe, p, health, swimming) = *player;
    let car = driving.0.and_then(|e| Some((e, cars.get(e).ok()?)));
    let in_water = swimming || car.is_some_and(|(_, (_, sinking))| sinking);
    let (at, turned, speed) = car.map_or((p.pos, p.heading, 0.0), |(_, (c, _))| (c.pos, c.heading, c.vel.length()));
    // out of sight it is always at the pier you'd find it at
    if ferry.trip.is_none()
        && let Some(near) = (0..ferry.docks.len()).min_by(|&a, &b| ferry.docks[a].sign.distance_squared(at).total_cmp(&ferry.docks[b].sign.distance_squared(at)))
    {
        ferry.at = near;
    }
    let here = ferry.trip.is_none() && !in_water && health.hp > 0.0 && speed < STOPPED && ferry.docks.get(ferry.at).is_some_and(|d| d.sign.distance(at) < REACH);
    vis.set_if_neq(if here { Visibility::Inherited } else { Visibility::Hidden });
    if !here {
        return;
    }
    let offer = offer(ferry.at, ferry.always || missions.unlocked.contains(FERRY), wanted.level, money.0);
    let says = offer.as_ref().map_or_else(|e| e.clone(), |o| o.1.clone());
    if line.0 != says {
        line.0 = says;
    }
    if let Ok((fare, _)) = offer
        && keys.just_pressed(ENTER)
        && !time.is_paused()
    {
        money.0 -= fare;
        ferry.trip = Some(Trip { t: 0.0, from: at.xz(), from_heading: turned });
        commands.entity(pe).insert(Ferried);
        if let Some((e, _)) = car {
            commands.entity(e).insert(Ferried);
        }
    }
}

/// The shortest way from heading `a` to `b`, `t` of it.
fn turn(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    a + d * t
}

/// Moves the ferry, and who is on it: on, across, and off.
#[allow(clippy::type_complexity)]
fn sail(
    mut commands: Commands,
    time: Res<Time>,
    mut driving: ResMut<Driving>,
    mut ferry: ResMut<Ferry>,
    vessel: Option<Single<&mut Transform, (With<Vessel>, Without<Car>, Without<Player>)>>,
    player: Single<(Entity, &mut Player, &mut Transform, &mut Visibility, &Health), Without<Car>>,
    mut cars: Query<(&mut Car, &mut Transform), Without<Player>>,
    aboard: Query<Entity, With<Ferried>>,
) {
    let Some(mut vessel) = vessel else { return };
    let ferry = &mut *ferry;
    let (from, to) = (ferry.docks[ferry.at], ferry.docks[1 - ferry.at]);
    let level = from.sign.y;
    let back = ferry.at == 1;
    let (_, mut p, mut pt, mut vis, health) = player.into_inner();
    let ground = |v: Vec2, y: f32| Vec3::new(v.x, level + y, v.y);
    let berth = |d: Dock| (d.berth(), heading(d.out));
    let Some(trip) = &mut ferry.trip else {
        let (at, h) = berth(from);
        vessel.set_if_neq(sprite::transform(ground(at, 0.0), h, 0.0));
        return;
    };
    trip.t += time.delta_secs();
    let t = trip.t;
    let along = |t: f32| {
        let (at, h) = place(&ferry.course, if back { 1.0 - t } else { t });
        (at, if back { h + std::f32::consts::PI } else { h })
    };
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let end = BOARD_TIME + CROSS_TIME;
    let ((ship, course), (at, facing, y)) = if t < BOARD_TIME {
        let (ship, course) = along(0.0);
        let k = ease(t / BOARD_TIME);
        ((ship, course), (trip.from.lerp(ship, k), turn(trip.from_heading, course, k.min(0.5) * 2.0), DECK * k))
    } else if t < end {
        let (ship, course) = along((t - BOARD_TIME) / CROSS_TIME);
        ((ship, course), (ship, course, DECK))
    } else {
        let (ship, course) = along(1.0);
        let k = ease(((t - end) / BOARD_TIME).min(1.0));
        ((ship, course), (ship.lerp(to.ashore(), k), course, DECK * (1.0 - k)))
    };
    vessel.set_if_neq(sprite::transform(ground(ship, 0.0), course, 0.0));

    // the car may be gone (blown up), the player dead: then it goes on without them
    if driving.0.is_some_and(|e| !cars.contains(e)) {
        driving.0 = None;
        *vis = Visibility::Inherited;
    }
    if health.hp > 0.0 {
        let pos = ground(at, y);
        (p.pos, p.heading, p.vy) = (pos, facing, 0.0);
        if let Some((mut c, mut ct)) = driving.0.and_then(|e| cars.get_mut(e).ok()) {
            (c.pos, c.heading, c.vel, c.steer) = (pos, facing, Vec2::ZERO, 0.0);
            *ct = sprite::transform(pos, facing, CAR_LIFT);
        } else {
            *pt = sprite::transform(pos, facing, PERSON_LIFT);
        }
    }
    if t >= end + BOARD_TIME || health.hp <= 0.0 {
        for e in &aboard {
            commands.entity(e).remove::<Ferried>();
        }
        ferry.at = 1 - ferry.at;
        ferry.trip = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_ferry_says() {
        assert!(offer(0, false, 0, 1000).is_err_and(|e| e.contains("isn't running")));
        assert!(offer(0, true, 1, 1000).is_err_and(|e| e.contains("police")));
        assert!(offer(0, true, 0, FARE - 1).is_err_and(|e| e.contains("$50")));
        assert_eq!(offer(0, true, 0, FARE).unwrap().0, FARE);
        assert_eq!(offer(1, true, 0, 0).unwrap().0, 0, "the way back is free: nobody gets stranded");
    }
}
