//! Sound: what the game does asks for the right sounds (`audio::Requests`). Nothing is played
//! in tests; distance, the limit and the settings are unit tests in audio.rs.

use super::*;
use crate::alarms::Alarm;
use crate::audio::{HORN_KEY, Requests, Sfx, SoundPlugin};
use crate::common::{Car, Driver, Wanted};
use crate::events::{BrokeIn, Busted, Died, Exploded, ShotFired};
use crate::police::Police;
use crate::sim_area::Frozen;

const EAST: f32 = std::f32::consts::FRAC_PI_2;

fn once(game: &Game) -> Vec<Sfx> {
    game.res::<Requests>().once.iter().map(|o| o.0).collect()
}

fn loops(game: &Game) -> Vec<(Entity, Sfx)> {
    game.res::<Requests>().loops.iter().map(|l| (l.owner, l.sfx)).collect()
}

#[test]
fn game_events_ask_for_their_sounds() {
    // (tile 0, soft ground: no tyre marks there; road at the east end)
    let mut map = maps::ground(40, 5);
    maps::paint(&mut map, 30..40, 0..5, Surface::Road);
    let mut game = Game::build(map, SpawnSettings::none(), |app| {
        app.add_plugins(SoundPlugin);
    });
    let at = Vec3::new(20.5, 1.0, 2.5);
    game.place(at);
    // breaking in (below) never sets off an alarm here: that would be a crime the cop sees
    game.res_mut::<crate::alarms::AlarmDefs>().chance = 0.0;
    let car = game.car("car_red", at + Vec3::X, EAST, true);
    let alarm = game.car("car_blue", at + Vec3::X * 3.0, EAST, true);
    let frozen = game.car("car_blue", at + Vec3::X * 5.0, EAST, true);
    game.world().entity_mut(alarm).insert(Alarm(5.0));
    game.world().entity_mut(frozen).insert((Alarm(5.0), Frozen));
    let cop = game.car("police_car", at - Vec3::X * 6.0, EAST, true);
    game.world().entity_mut(cop).insert((Police::default(), Driver));
    game.frame();

    // messages: one sound each; the player's death is WASTED
    let player = game.player;
    let w = game.world();
    w.write_message(ShotFired { shooter: player, from: at, heading: 0.0 });
    w.write_message(Exploded { at, radius: 1.0 });
    w.write_message(BrokeIn { by: player, car });
    w.write_message(Busted { player });
    w.write_message(Died { entity: player, source: None, at });
    game.get_mut::<Car>(car).impact = 3.0;
    game.frame();
    let heard = once(&game);
    for s in [Sfx::Gunshot, Sfx::Explosion, Sfx::Door, Sfx::Busted, Sfx::Wasted, Sfx::Smash] {
        assert!(heard.contains(&s), "{s:?} not asked for: {heard:?}");
    }
    game.get_mut::<Car>(car).impact = 3.0;
    game.frame();
    assert!(!once(&game).contains(&Sfx::Smash), "one crash sound per bump, not per frame");

    // loops: the alarm (not the frozen car's), the siren only while wanted
    assert!(loops(&game).contains(&(alarm, Sfx::Alarm)));
    assert!(!loops(&game).iter().any(|l| l.0 == frozen), "frozen cars are silent");
    assert!(!loops(&game).iter().any(|l| l.1 == Sfx::PoliceSiren));
    game.res_mut::<Wanted>().level = 1;
    game.frame();
    assert!(loops(&game).contains(&(cop, Sfx::PoliceSiren)));

    // at the wheel: the engine, faster with speed; the horn while held
    game.drive(Some(car));
    game.press(HORN_KEY);
    game.frame();
    assert!(loops(&game).contains(&(car, Sfx::Engine)) && loops(&game).contains(&(car, Sfx::Horn)));
    let idle = game.res::<Requests>().loops.iter().find(|l| l.sfx == Sfx::Engine).unwrap().speed;
    game.release(HORN_KEY);
    game.get_mut::<Car>(car).vel = Vec2::X * 3.0;
    game.frame();
    let fast = game.res::<Requests>().loops.iter().find(|l| l.sfx == Sfx::Engine).unwrap().speed;
    assert!(fast > idle, "engine pitch {idle} -> {fast}");
    assert!(!loops(&game).iter().any(|l| l.1 == Sfx::Horn));

    // the tyres: braking hard on the road, not on soft ground and not just driving
    let mut screech = |x: f32, brake: bool| {
        let mut c = game.get_mut::<Car>(car);
        (c.pos, c.heading, c.vel) = (Vec3::new(x, 1.0, 3.5), EAST, Vec2::X * c.handling.max_speed);
        if brake {
            game.press(KeyCode::ArrowDown);
        }
        game.frame();
        game.release(KeyCode::ArrowDown);
        loops(&game).contains(&(car, Sfx::Tyres))
    };
    assert_eq!([screech(33.5, true), screech(33.5, false), screech(10.5, true)], [true, false, false]);

    // an AI car going by, not one standing still
    let ai = game.car("car_blue", at + Vec3::new(-2.0, 0.0, 1.5), EAST, false);
    game.frame();
    assert!(!loops(&game).contains(&(ai, Sfx::Traffic)), "standing still");
    game.get_mut::<Car>(ai).vel = Vec2::X;
    game.frame();
    assert!(loops(&game).contains(&(ai, Sfx::Traffic)) && !loops(&game).contains(&(car, Sfx::Traffic)), "{:?}", loops(&game));
    game.world().entity_mut(ai).despawn();

    // someone in the road: the driver who has to stop honks
    game.drive(None);
    game.place(Vec3::new(36.5, 1.0, 3.7));
    let ai = game.car("car_blue", Vec3::new(35.3, 1.0, 3.7), EAST, false);
    assert!(game.until(5.0, |g| loops(g).contains(&(ai, Sfx::Horn))), "no horn: {}", game.get::<Car>(ai).pos);
    game.world().entity_mut(ai).despawn();
    game.drive(Some(car));

    // the gun in hand has its own shot
    game.world().entity_mut(player).insert(crate::common::Weapon { kind: "shotgun".into(), ammo: 0 });
    game.world().write_message(ShotFired { shooter: player, from: at, heading: 0.0 });
    game.frame();
    assert!(once(&game).contains(&Sfx::Shotgun) && !once(&game).contains(&Sfx::Gunshot));
    game.world().entity_mut(player).remove::<crate::common::Weapon>();

    // on foot: footsteps, by the ground
    game.drive(None);
    game.place(at - Vec3::Z * 1.5);
    game.press(KeyCode::KeyA);
    assert!(game.until(1.0, |g| once(g).contains(&Sfx::StepSoft)), "no footsteps on the grass");
    game.release(KeyCode::KeyA);
    game.place(Vec3::new(35.5, 1.0, 1.5));
    game.press(KeyCode::KeyA);
    assert!(game.until(1.0, |g| once(g).contains(&Sfx::Step)), "no footsteps on the road");

    // MISSION PASSED and a dialog line going by
    game.world().insert_resource(crate::missions::Guidance { banner: Some((true, String::new())), ..default() });
    let mut dialog = crate::dialog::Dialog::default();
    dialog.open([("Jake".to_string(), "Hi".to_string())]);
    game.world().insert_resource(dialog);
    game.frame();
    assert!(once(&game).contains(&Sfx::Passed) && once(&game).contains(&Sfx::Click), "{:?}", once(&game));
    game.frame();
    assert!(!once(&game).contains(&Sfx::Passed), "the banner once");
}
