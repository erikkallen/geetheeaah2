//! Ambulance duty (assets/missions/ambulance.luau): the injured lie at kerbs, the ambulance
//! loads them in any order and takes them to the hospital; crashes cost time; the shift ends when
//! the ambulance is wrecked, you get out, or time runs out. The ambulance is put beside the
//! patients and the hospital instead of driven there.

use super::*;
use crate::ambulance::{Ambulance, AmbulancePlugin, Corpse, DUTY_KEY};
use crate::common::{Car, Money, Pedestrian, Rng};
use crate::damage::Wreck;
use crate::map::Object;
use crate::missions::{Guidance, Missions, Patient};
use crate::pedestrians::Down;

const EAST: f32 = std::f32::consts::FRAC_PI_2;
/// The hospital's sign, on the sidewalk north of the road; the ambulance stops on the road by it.
const SIGN: Vec3 = Vec3::new(20.5, 1.0, 0.5);
const BAY: Vec3 = Vec3::new(20.5, 1.0, 2.5);

/// The strip (road at z = 2) with a hospital, and an ambulance you drive, at x = 5.5.
fn game() -> (Game, Entity) {
    let mut map = maps::strip(40);
    map.objects.push(Object { pos: SIGN.into(), angle: 0.0, sprite: "shop_hospital".into(), size: [0.3, 0.3], lift: 0.0, radius: 0.0, trunk: 0.0 });
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.init_resource::<crate::character::PlayerLook>()
            .insert_resource(crate::shops::ShopDefs::load(crate::shops::SHOPS_FILE).unwrap())
            .add_plugins((crate::missions::MissionsPlugin, crate::dialog::DialogPlugin, AmbulancePlugin));
    });
    game.res_mut::<Rng>().0 = 7;
    let amb = game.car("ambulance", Vec3::new(5.5, 1.0, 2.69), EAST, true);
    game.world().entity_mut(amb).insert(Ambulance::default());
    game.drive(Some(amb));
    (game, amb)
}

fn on(game: &Game) -> bool {
    game.res::<Missions>().run.is_some()
}

fn patients(game: &mut Game) -> Vec<(Entity, Vec3)> {
    let es: Vec<Entity> = game.world().query_filtered::<Entity, With<Patient>>().iter(game.app.world()).collect();
    es.into_iter().map(|e| (e, game.get::<Pedestrian>(e).pos)).collect()
}

/// The ambulance standing still on the road beside `at`.
fn stop_at(game: &mut Game, car: Entity, at: Vec3) {
    let mut c = game.get_mut::<Car>(car);
    (c.pos, c.vel) = (Vec3::new(at.x, 1.0, 2.5), Vec2::ZERO);
}

fn banner(game: &mut Game) -> Option<(bool, String)> {
    game.res_mut::<Guidance>().banner.take()
}

fn time_left(game: &Game) -> f32 {
    game.res::<Missions>().run.as_ref().and_then(|r| r.time_left).unwrap_or(0.0)
}

/// C in the ambulance: duty on, `n` injured lie at the kerb (alive, lying down).
fn start(game: &mut Game, n: usize) -> Vec<(Entity, Vec3)> {
    game.tap(DUTY_KEY);
    assert!(game.until(0.2, |g| patients(g).len() == n), "not {n} patients");
    let p = patients(game);
    for &(e, _) in &p {
        assert!(game.has::<Down>(e) && !game.has::<crate::common::Walk>(e), "not lying down");
    }
    p
}

/// Picks up `p` and waits until aboard (the patient taken off the street).
fn pick_up(game: &mut Game, amb: Entity, p: (Entity, Vec3)) {
    stop_at(game, amb, p.1);
    assert!(game.until(0.3, |g| g.app.world().get_entity(p.0).is_err()), "not loaded");
}

/// Round 1 (one patient), round 2 (two, picked up in the other order), a crash costing time;
/// then each way the shift ends, and C again starts a new one at round 1.
#[test]
fn ambulance_duty() {
    let (mut game, amb) = game();
    let d = serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(format!("{}/ambulance.json", crate::defs::DEFS_DIR)).unwrap()).unwrap()["ambulance_job"].clone();
    let n = |k: &str| d[k].as_f64().unwrap() as f32;

    // round 1
    let first = start(&mut game, 1);
    assert_eq!(game.res::<Guidance>().objective.split("  ").next(), Some("Pick up the injured (1 left)"));
    assert!(game.res::<Guidance>().target.is_some_and(|t| t.distance(first[0].1) < 0.01), "the arrow at the patient");
    pick_up(&mut game, amb, first[0]);
    game.frame();
    assert_eq!(game.res::<Guidance>().objective.split("  ").next(), Some("Take them to the hospital"));
    assert_eq!(game.res::<Guidance>().target, Some(BAY), "hospital(): the road by its sign");
    let (money, people) = (game.res::<Money>().0, game.all::<Pedestrian>().len());
    stop_at(&mut game, amb, BAY);
    assert!(game.until(0.3, |g| g.res::<Guidance>().banner.is_some()));
    let left = time_left(&game); // the timer is off after paying: what's left is from before
    let paid = game.res::<Money>().0 - money;
    let base = (n("pay_per_patient") + n("pay_per_level")) as u32;
    assert!(paid > base && paid as f32 <= base as f32 + n("per_second") * (n("time_base") + n("seconds_per_patient") + 30.0), "paid {paid} {left}");
    assert_eq!(banner(&mut game).map(|b| b.0), Some(true));
    game.frame();
    assert_eq!(game.all::<Pedestrian>().len(), people, "drop_off: the patient went in, nobody walks off");

    // round 2: two patients, any order; a crash costs time
    assert!(game.until(n("next_round") + 0.3, |g| patients(g).len() == 2), "no round 2");
    let two = patients(&mut game);
    assert!(two[0].1.distance(two[1].1) >= n("apart"));
    let before = time_left(&game);
    game.get_mut::<Car>(amb).impact = 10.0;
    game.frames(2);
    let lost = before - time_left(&game);
    assert!((lost - n("crash_seconds")).abs() < 0.1, "a crash cost {lost} s");
    pick_up(&mut game, amb, two[1]);
    game.frame();
    assert_eq!(game.res::<Guidance>().objective.split("  ").next(), Some("Pick up the injured (1 left)"));
    pick_up(&mut game, amb, two[0]);
    let money = game.res::<Money>().0;
    stop_at(&mut game, amb, BAY);
    assert!(game.until(0.3, |g| g.res::<Guidance>().banner.is_some()));
    assert!(game.res::<Money>().0 - money > 2 * (n("pay_per_patient") + 2.0 * n("pay_per_level")) as u32, "round 2 pays more per patient");
    banner(&mut game);

    // round 3 waits: out of time ends the shift; the injured left get up
    assert!(game.until(n("next_round") + 0.3, |g| patients(g).len() == 3), "no round 3");
    let three = patients(&mut game);
    assert!(three.iter().all(|&(e, _)| !game.has::<Corpse>(e)), "alive: no AI ambulance's job");
    game.res_mut::<Missions>().run.as_mut().unwrap().time_left = Some(0.01);
    game.frames(2);
    assert_eq!(banner(&mut game), Some((false, "Out of time".into())));
    assert!(!on(&game) && patients(&mut game).is_empty());
    assert!(game.get::<Down>(three[0].0).left <= 0.0, "they get up");

    // a new shift starts at round 1; getting out ends it (with the patient aboard climbing out)
    let p = start(&mut game, 1);
    pick_up(&mut game, amb, p[0]);
    let people = game.all::<Pedestrian>().len();
    game.drive(None);
    game.frames(2);
    assert_eq!(banner(&mut game), Some((false, "You left the ambulance".into())));
    assert_eq!(game.all::<Pedestrian>().len(), people + 1);

    // wrecked; and C off ends duty without a banner
    game.drive(Some(amb));
    start(&mut game, 1);
    game.tap(DUTY_KEY);
    assert!(!on(&game) && banner(&mut game).is_none());
    start(&mut game, 1);
    game.world().entity_mut(amb).insert(Wreck);
    game.frames(2);
    assert_eq!(banner(&mut game), Some((false, "The car was destroyed".into())));
    assert!(!on(&game));
}
