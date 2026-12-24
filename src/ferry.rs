//! The ferry between the city and New York, each a level of its own (levels.rs). Stand or stop at the
//! sign on the end of its pier and press Enter: it sails, the screen goes dark, and you're on the
//! pier of the other one. A car stays behind. Out costs a fare, back is free, so nobody gets
//! stranded. It runs once `FERRY` is in `Missions::unlocked` (assets/missions/jake_4_ferry.luau),
//! or with FERRY=1 in the environment to try it out; not while the police want you, nor during a
//! mission, which would be lost (but for one that waits to arrive: `wait_arrive`).

use crate::AppState;
use crate::common::{Car, Driving, Ferried, Health, InPlay, Money, Player, Sinking, Wanted, forward};
use crate::editor::MapRes;
use crate::hud::PANEL;
use crate::levels::{CITY, Edited, GoTo, Level, Levels};
use crate::map::Map;
use crate::missions::{Guidance, Missions, Wait};
use crate::save::{Loading, Now};
use crate::schedule::Stage;
use crate::shapes::{self, PERSON_LIFT};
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
/// Width and length (cells), and how high above the pier the deck is.
pub const SIZE: [f32; 2] = [2.2, 5.13];
const DECK: f32 = 0.03;
/// From the sign to the middle of the ferry in its berth.
const BERTH: f32 = 0.9 + SIZE[1] / 2.0;
/// From the sign back to where it puts you down.
const ASHORE: f32 = 1.4;
/// Seconds to get on, and to sail off; how far that is (cells, straight out), and the seconds of it
/// in which it goes dark.
const BOARD_TIME: f32 = 1.4;
const SAIL_TIME: f32 = 4.0;
pub const SAIL: f32 = 7.0;
const DARKEN: f32 = 1.2;
/// The other side: dark for at least this long, at most that long while its tiles load, and the
/// seconds in which it gets light.
const DARK: [f32; 2] = [1.0, 6.0];
const LIGHTEN: f32 = 0.8;
const ENTER: KeyCode = KeyCode::Enter;

/// A pier: its sign, and the way out to the water.
#[derive(Clone, Copy, Debug)]
pub struct Dock {
    pub sign: Vec3,
    pub out: Vec2,
}

impl Dock {
    pub fn berth(&self) -> Vec2 {
        self.sign.xz() + self.out * BERTH
    }

    /// Where it puts you down, facing the land.
    pub fn ashore(&self) -> (Vec3, f32) {
        let at = self.sign.xz() - self.out * ASHORE;
        (Vec3::new(at.x, self.sign.y, at.y), heading(-self.out))
    }
}

/// The pier of `map`.
pub fn dock(map: &Map) -> Option<Dock> {
    map.objects.iter().find(|o| o.sprite == SIGN).map(|o| Dock { sign: o.pos.into(), out: forward(o.angle) })
}

fn heading(way: Vec2) -> f32 {
    way.x.atan2(-way.y)
}

/// A trip: seconds so far, and where the player got on from.
#[derive(Clone, Debug)]
struct Trip {
    t: f32,
    from: Vec2,
    from_heading: f32,
    fare: u32,
}

/// Just off it: seconds so far, and the banner of the mission that ended on the way. A resource from
/// one level to the other, then in `Ferry`.
#[derive(Resource, Default)]
pub struct Landing {
    t: f32,
    /// How light it is again (0..1).
    light: f32,
    banner: Option<(bool, String)>,
}

#[derive(Resource, Default)]
pub struct Ferry {
    dock: Option<Dock>,
    trip: Option<Trip>,
    pub landing: Option<Landing>,
    /// The level it is about to reach: `wait_arrive` (missions.rs) is over.
    pub nears: Option<String>,
    /// Runs without the mission (FERRY=1).
    always: bool,
}

#[derive(Component)]
pub struct Vessel;

/// The question at the pier.
#[derive(Component)]
pub struct FerryText;

/// The dark of the crossing over the whole screen, with where you're going on it.
#[derive(Component)]
pub struct Curtain;

pub struct FerryPlugin;

impl Plugin for FerryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Ferry>()
            .add_systems(OnEnter(AppState::Play), launch)
            .add_systems(Update, ask.in_set(Stage::Input))
            // over whatever moved them, before anything looks at where they are
            .add_systems(Update, sail.after(Stage::Movement).before(Stage::Combat).run_if(in_state(AppState::Play)))
            // the mission it ends is over and paid by now
            .add_systems(Update, cross.after(Stage::Effects).before(Stage::Presentation).run_if(in_state(AppState::Play)))
            .add_systems(Update, curtain.in_set(Stage::Presentation));
    }
}

fn launch(
    mut commands: Commands,
    map: Res<MapRes>,
    assets: Res<AssetServer>,
    mut ferry: ResMut<Ferry>,
    landing: Option<ResMut<Landing>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    *ferry = Ferry { always: std::env::var("FERRY").is_ok_and(|v| v == "1"), landing: landing.map(|mut l| std::mem::take(&mut *l)), dock: dock(&map.map), ..default() };
    commands.remove_resource::<Landing>();
    // over the HUD, under the pause menu
    let dark = if ferry.landing.is_some() { 1.0 } else { 0.0 };
    commands.spawn((
        InPlay,
        Curtain,
        GlobalZIndex(10),
        Node { position_type: PositionType::Absolute, width: percent(100.0), height: percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
        BackgroundColor(Color::BLACK.with_alpha(dark)),
        Visibility::Hidden,
        children![(Text::new(""), TextFont::from_font_size(72.0), TextColor(Color::NONE))],
    ));
    if ferry.dock.is_none() {
        return;
    }
    commands.spawn((
        InPlay,
        Vessel,
        Mesh3d(meshes.add(shapes::ferry(SIZE))),
        MeshMaterial3d(materials.add(sprite::material(assets.load("textures/ferry.png")))),
        Transform::default(), // `sail` puts it in its berth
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

/// What the ferry to `to` (free from anywhere but the city) says to someone at its pier; `Ok`: Enter
/// boards, for that much.
fn offer(to: &str, fare: u32, runs: bool, busy: bool, wanted: u32, money: u32) -> Result<(u32, String), String> {
    if !runs {
        Err("The ferry isn't running".into())
    } else if wanted > 0 {
        Err("The ferry won't take you while the police want you".into())
    } else if busy {
        Err("The ferry won't take you in the middle of a job".into())
    } else if fare > money {
        Err(format!("The ferry to {to} costs ${fare}"))
    } else if fare == 0 {
        Ok((0, format!("Enter: take the ferry to {to}, free")))
    } else {
        Ok((fare, format!("Enter: take the ferry to {to}, ${fare}")))
    }
}

/// At the pier: the question, and Enter.
fn ask(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Virtual>>,
    mut driving: ResMut<Driving>,
    (missions, wanted, mut money): (Res<Missions>, Res<Wanted>, ResMut<Money>),
    (levels, level): (Res<Levels>, Res<Level>),
    mut ferry: ResMut<Ferry>,
    player: Single<(Entity, &Player, &Health, &mut Visibility, Has<Sinking>), Without<FerryText>>,
    cars: Query<(&Car, Has<Sinking>)>,
    text: Option<Single<(&mut Text, &mut Visibility), With<FerryText>>>,
) {
    let Some(text) = text else { return };
    let (mut line, mut vis) = text.into_inner();
    let (pe, p, health, mut seen, swimming) = player.into_inner();
    let car = driving.0.and_then(|e| cars.get(e).ok());
    let in_water = swimming || car.is_some_and(|c| c.1);
    let (at, turned, speed) = car.map_or((p.pos, p.heading, 0.0), |(c, _)| (c.pos, c.heading, c.vel.length()));
    let here = ferry.trip.is_none() && !in_water && health.hp > 0.0 && speed < STOPPED && ferry.dock.is_some_and(|d| d.sign.distance(at) < REACH);
    let to = levels.across(&level).filter(|_| here);
    vis.set_if_neq(if to.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some(to) = to else { return };
    let busy = missions.run.as_ref().is_some_and(|r| !matches!(&r.wait, Some(Wait::Arrive(l)) if *l == to.name));
    let fare = if level.name == CITY { FARE } else { 0 };
    let offer = offer(&to.title, fare, ferry.always || missions.unlocked.contains(FERRY), busy, wanted.level, money.0);
    let says = offer.as_ref().map_or_else(|e| e.clone(), |o| o.1.clone());
    if line.0 != says {
        line.0 = says;
    }
    if let Ok((fare, _)) = offer
        && keys.just_pressed(ENTER)
        && !time.is_paused()
    {
        money.0 -= fare;
        ferry.trip = Some(Trip { t: 0.0, from: at.xz(), from_heading: turned, fare });
        // out of the car, which stays on the pier
        driving.0 = None;
        *seen = Visibility::Inherited;
        commands.entity(pe).insert(Ferried);
    }
}

/// The shortest way from heading `a` to `b`, `t` of it.
fn turn(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    a + d * t
}

/// Moves the ferry and the player on it: on board, and off to sea.
#[allow(clippy::type_complexity)]
fn sail(
    mut commands: Commands,
    time: Res<Time>,
    mut ferry: ResMut<Ferry>,
    vessel: Option<Single<&mut Transform, (With<Vessel>, Without<Player>)>>,
    player: Single<(Entity, &mut Player, &mut Transform, &Health)>,
) {
    let (Some(mut vessel), Some(dock)) = (vessel, ferry.dock) else { return };
    let ground = |v: Vec2, y: f32| Vec3::new(v.x, dock.sign.y + y, v.y);
    let course = heading(dock.out);
    let Some(trip) = &mut ferry.trip else {
        vessel.set_if_neq(sprite::transform(ground(dock.berth(), 0.0), course, 0.0));
        return;
    };
    let (pe, mut p, mut pt, health) = player.into_inner();
    trip.t += time.delta_secs();
    if health.hp <= 0.0 {
        commands.entity(pe).remove::<Ferried>();
        ferry.trip = None;
        return;
    }
    let k = (trip.t / BOARD_TIME).min(1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let out = ((trip.t - BOARD_TIME) / SAIL_TIME).clamp(0.0, 1.0);
    let ship = dock.berth() + dock.out * SAIL * out * out;
    let pos = ground(trip.from.lerp(ship, k), DECK * k);
    **vessel = sprite::transform(ground(ship, 0.0), course, 0.0);
    (p.pos, p.heading, p.vy) = (pos, turn(trip.from_heading, course, k.min(0.5) * 2.0), 0.0);
    *pt = sprite::transform(pos, p.heading, PERSON_LIFT);
}

/// Out at sea in the dark: the mission that waited for this ends, and then it's the other level.
fn cross(
    mut commands: Commands,
    mut ferry: ResMut<Ferry>,
    (levels, level, mut edited): (Res<Levels>, Res<Level>, ResMut<Edited>),
    now: Now,
    mut guidance: ResMut<Guidance>,
    mut next: ResMut<NextState<AppState>>,
) {
    let (Some(trip), Some(dock), Some(to)) = (&ferry.trip, ferry.dock, levels.across(&level)) else { return };
    let (over, fare) = (trip.t - BOARD_TIME - SAIL_TIME, trip.fare);
    if over < 0.0 {
        return;
    }
    if ferry.nears.is_none() {
        ferry.nears = Some(to.name.clone());
        return;
    }
    // (a script that goes on after `wait_arrive` gets a second)
    if now.missions.run.is_some() && over < 1.0 {
        return;
    }
    match GoTo::new(to, &mut edited) {
        Ok(go) => {
            commands.insert_resource(go);
            commands.insert_resource(Loading(now.save(Vec3::ZERO).cross(&to.name)));
            commands.insert_resource(Landing { banner: guidance.banner.take(), ..default() });
            next.set(AppState::Play); // from Play: out of it and in again
        }
        // the map can't be read: back where you were
        Err(e) => {
            error!("{e}");
            (ferry.trip, ferry.nears) = (None, None);
            commands.queue(move |world: &mut World| {
                world.resource_mut::<Money>().0 += fare;
                if let Ok((e, mut p)) = world.query::<(Entity, &mut Player)>().single_mut(world) {
                    (p.pos, p.heading) = dock.ashore();
                    world.entity_mut(e).remove::<Ferried>();
                }
            });
        }
    }
}

/// It goes dark out at sea, and light again on the other side, once its tiles are there.
#[allow(clippy::too_many_arguments)]
fn curtain(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    (levels, level): (Res<Levels>, Res<Level>),
    mut ferry: ResMut<Ferry>,
    mut guidance: ResMut<Guidance>,
    player: Single<Entity, With<Player>>,
    curtain: Single<(&mut BackgroundColor, &mut Visibility, &Children), With<Curtain>>,
    mut texts: Query<(&mut Text, &mut TextColor)>,
) {
    let (mut back, mut vis, children) = curtain.into_inner();
    let (mut dark, mut to) = (0.0, Some(&*level));
    if let Some(trip) = &ferry.trip {
        // dark a moment before the map is read, which holds up the picture
        dark = ((trip.t - (BOARD_TIME + SAIL_TIME - DARKEN - 0.3)) / DARKEN).clamp(0.0, 1.0);
        to = levels.across(&level);
    } else if let Some(l) = &mut ferry.landing {
        l.t += time.delta_secs();
        let ready = l.light > 0.0 || l.t > DARK[1] || l.t > DARK[0] && assets.is_loaded_with_dependencies(&assets.load::<Image>(&level.atlas));
        if ready {
            if l.light == 0.0 {
                commands.entity(*player).remove::<Ferried>();
                guidance.banner = l.banner.take();
            }
            l.light += time.delta_secs() / LIGHTEN;
        }
        dark = (1.0 - l.light).max(0.0);
        if dark == 0.0 {
            ferry.landing = None;
        }
    }
    vis.set_if_neq(if dark > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
    if dark > 0.0
        && let Some(to) = to
        && let Ok((mut text, mut colour)) = texts.get_mut(children[0])
    {
        back.0.set_alpha(dark);
        colour.0 = Color::WHITE.with_alpha(dark);
        text.0 = to.title.to_uppercase();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_ferry_says() {
        let says = |fare, runs, busy, wanted, money| offer("New York", fare, runs, busy, wanted, money);
        assert!(says(FARE, false, false, 0, 1000).is_err_and(|e| e.contains("isn't running")));
        assert!(says(FARE, true, false, 1, 1000).is_err_and(|e| e.contains("police")));
        assert!(says(FARE, true, true, 0, 1000).is_err_and(|e| e.contains("job")));
        assert!(says(FARE, true, false, 0, FARE - 1).is_err_and(|e| e.contains("$50")));
        assert_eq!(says(FARE, true, false, 0, FARE).unwrap().0, FARE);
        assert_eq!(says(0, true, false, 0, 0).unwrap().0, 0, "the way back is free: nobody gets stranded");
    }
}
