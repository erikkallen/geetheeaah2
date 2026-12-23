//! Car alarms and car crimes: only an alarm or a carjacking a cop sees makes you wanted; a car
//! you stole before is yours; an unseen crime draws a patrol.

use super::*;
use crate::alarms::{Alarm, AlarmDefs, Stolen};
use crate::car_lights::Lamp;
use crate::common::{Car, Driver, Driving, Wanted};
use crate::events::{Crime, CrimeKind};
use crate::police::Police;

const EAST: f32 = std::f32::consts::FRAC_PI_2;
const CAR_AT: Vec3 = Vec3::new(20.5, 1.0, 2.5);

/// Open ground (no road: no police car turns up while you're wanted) with a parked car on it, the player at its driver's door, alarms going off
/// with `chance`; a manned police car beside it when `cop`.
fn parked(chance: f32, cop: bool) -> (Game, Entity) {
    let mut game = Game::new(maps::ground(40, 5));
    game.res_mut::<AlarmDefs>().chance = chance;
    let car = game.car("car_red", CAR_AT, EAST, true);
    if cop {
        let cop = game.car("police_car", CAR_AT - Vec3::X * 4.0, EAST, true);
        game.world().entity_mut(cop).insert((Police::default(), Driver));
    }
    game.frame();
    // the driver's door is on the left: north of a car heading east
    let half = game.get::<Car>(car).half.y;
    game.place(CAR_AT - Vec3::Z * (half + 0.1));
    game.record::<Crime>();
    (game, car)
}

fn get_in(game: &mut Game, car: Entity) {
    game.tap(KeyCode::KeyE);
    game.frames(3);
    assert_eq!(game.res::<Driving>().0, Some(car), "not in the car");
}

#[test]
fn no_alarm_no_crime_even_beside_a_cop() {
    let (mut game, car) = parked(0.0, true);
    get_in(&mut game, car);
    assert!(game.seen::<Crime>().is_empty(), "crimes: {:?}", game.seen::<Crime>());
    assert_eq!(game.wanted(), 0);
    assert!(game.has::<Stolen>(car) && !game.has::<Alarm>(car));
}

/// The lamps of `car` that are lit, and the material of each.
fn lit(game: &mut Game, car: Entity) -> Vec<(Lamp, Handle<StandardMaterial>)> {
    let children: Vec<Entity> = game.get::<Children>(car).iter().collect();
    children.into_iter().filter(|&c| *game.get::<Visibility>(c) != Visibility::Hidden).map(|c| (*game.get::<Lamp>(c), game.get::<MeshMaterial3d<StandardMaterial>>(c).0.clone())).collect()
}

/// ...until one comes by while it still goes on, once. Also: the alarm blinks only the headlights and indicators, never the car's own material;
/// the foot brake and the handbrake light the brake lights, for a moment longer than they're held.
#[test]
fn an_alarm_no_cop_sees_is_nothing() {
    let (mut game, car) = parked(1.0, false);
    let material = game.get::<MeshMaterial3d<StandardMaterial>>(car).0.clone();
    let before = format!("{:?}", game.res::<Assets<StandardMaterial>>().get(&material));
    assert!(lit(&mut game, car).is_empty(), "lights on before anything happened");
    get_in(&mut game, car);
    assert!(game.has::<Alarm>(car), "no alarm");
    assert!(game.seen::<Crime>().iter().any(|c| c.kind == CrimeKind::CarAlarm), "no alarm reported");
    assert_eq!(game.wanted(), 0);
    let mut seen = Vec::new();
    for _ in 0..40 {
        game.frame();
        seen.extend(lit(&mut game, car).into_iter().map(|l| l.0));
    }
    assert!(seen.contains(&Lamp::Head) && seen.contains(&Lamp::Indicator(true)) && seen.contains(&Lamp::Indicator(false)), "{seen:?}");
    assert!(seen.iter().all(|l| matches!(l, Lamp::Head | Lamp::Indicator(_))), "{seen:?}");
    assert_eq!(game.get::<MeshMaterial3d<StandardMaterial>>(car).0, material, "the car's material swapped");
    assert_eq!(format!("{:?}", game.res::<Assets<StandardMaterial>>().get(&material)), before, "the car's material changed");
    let cop = game.car("police_car", CAR_AT - Vec3::X * 4.0, EAST, true);
    game.world().entity_mut(cop).insert((Police::default(), Driver));
    game.frames(2);
    assert_eq!(game.wanted(), 1, "a cop at a car with its alarm going");
    game.res_mut::<Wanted>().level = 0;
    game.frames(2);
    assert!(game.has::<Alarm>(car) && game.wanted() == 0, "the same alarm counted twice");
    game.world().despawn(cop);
    // brake while rolling: the brake lights, out again a moment after
    game.get_mut::<Alarm>(car).0 = 0.0;
    let braking = |game: &mut Game| lit(game, car).iter().any(|l| l.0 == Lamp::Brake);
    for key in [KeyCode::KeyS, crate::vehicles::HANDBRAKE_KEY] {
        game.seconds(0.3);
        assert!(!braking(&mut game), "brake lights on before {key:?}");
        game.get_mut::<Car>(car).vel = Vec2::new(1.0, 0.0);
        game.tap(key);
        assert!(braking(&mut game), "no brake lights with {key:?}");
        game.frames(6);
        assert!(braking(&mut game), "{key:?}: a dab is too short to see");
    }
    // the gas while rolling backwards brakes too
    game.seconds(0.3);
    game.get_mut::<Car>(car).vel = Vec2::new(-1.0, 0.0);
    game.tap(KeyCode::KeyW);
    assert!(braking(&mut game), "no brake lights with the gas while rolling backwards");
}

/// The alarm a cop sees is one star; out and back in, the car is yours: nothing more.
#[test]
fn an_alarm_a_cop_sees_is_one_star_getting_back_in_is_free() {
    let (mut game, car) = parked(1.0, true);
    get_in(&mut game, car);
    assert_eq!(game.wanted(), 1);
    let crimes = game.seen::<Crime>().len();
    game.tap(KeyCode::KeyE);
    assert_eq!(game.res::<Driving>().0, None, "still in the car");
    get_in(&mut game, car);
    assert_eq!(game.seen::<Crime>().len(), crimes, "getting back in was a crime");
}

/// A car with a driver in it (no AI: it stands still), pulled out by the player at `wanted`.
fn carjack(cop: bool, wanted: u32) -> Game {
    let (mut game, car) = parked(1.0, cop);
    game.world().entity_mut(car).insert(Driver);
    game.res_mut::<Wanted>().level = wanted;
    game.tap(KeyCode::KeyE);
    assert!(game.until(1.5, |g| g.res::<Driving>().0 == Some(car)), "not in the car after 1.5 s");
    assert!(!game.has::<Alarm>(car), "an alarm on a car with someone in it");
    assert!(game.has::<Stolen>(car));
    game
}

#[test]
fn carjacking_a_cop_sees_is_a_crime() {
    assert_eq!(carjack(true, 0).wanted(), 1);
}

#[test]
fn carjacking_no_cop_sees_is_nothing_even_while_wanted() {
    assert_eq!(carjack(false, 2).wanted(), 2);
}
