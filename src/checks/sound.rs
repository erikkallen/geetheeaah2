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

/// Radios heard from outside: some gangster cars' and not all, near the player and not far off, only
/// with somebody in the car, and one song at a time once it's yours.
#[test]
fn some_cars_play_loud_music() {
    use crate::audio::{LoudRadio, choose_loops};
    use crate::common::Sinking;
    let mut game = Game::build(maps::strip(40), SpawnSettings::none(), |app| {
        app.add_plugins((SoundPlugin, crate::weather::WeatherPlugin));
    });
    game.place(Vec3::new(5.5, 1.0, 1.5));
    for (sprite, share) in [("car_lowrider", 0.35..0.85), ("ny_brougham", 0.35..0.85), ("car_sport", 0.0..0.35), ("car_red", 0.0..0.001), ("police_car", 0.0..0.001)] {
        let cars: Vec<Entity> = (0..40).map(|_| game.car(sprite, Vec3::new(30.5, 1.0, 2.5), EAST, true)).collect();
        let loud = cars.iter().filter(|&&e| game.has::<LoudRadio>(e)).count() as f32 / 40.0;
        assert!(share.contains(&loud), "{sprite}: {loud}");
        for e in cars {
            game.world().entity_mut(e).despawn();
        }
    }

    let mut loud = |x: f32| {
        let e = game.car("car_lowrider", Vec3::new(x, 1.0, 2.5), EAST, true);
        game.world().entity_mut(e).insert((LoudRadio, Driver));
        e
    };
    let (near, far) = (loud(7.5), loud(35.5));
    // what is heard: whose, inside or outside, which song, how loud
    let music = |g: &Game| -> Vec<(Entity, Sfx, usize, f32)> {
        let r = g.res::<Requests>();
        choose_loops(&r.loops, r.ear).into_iter().filter(|(l, v)| *v > 0.0 && matches!(l.sfx, Sfx::Radio | Sfx::RadioOut)).map(|(l, v)| (l.owner, l.sfx, l.take, v)).collect()
    };
    game.frame();
    let heard = music(&game);
    assert!(matches!(heard[..], [(e, Sfx::RadioOut, _, v)] if e == near && v > 0.5), "{heard:?}, far is {far}");
    let song = heard[0].2;
    game.get_mut::<Car>(near).pos.x = 11.5;
    game.frame();
    assert!(music(&game)[0].3 < heard[0].3, "it moves off with the car");
    game.get_mut::<Car>(near).pos.x = 5.5;
    game.place(Vec3::new(5.5, 1.0, 2.2));

    // taking it: the music doesn't stop on the way in, and it's the same song inside
    game.press(KeyCode::KeyE);
    let mut quiet = 0;
    assert!(game.until(5.0, |g| {
        quiet += (music(g).len() != 1) as u32;
        g.res::<crate::common::Driving>().0 == Some(near)
    }));
    game.release(KeyCode::KeyE);
    game.frames(2);
    assert_eq!(quiet, 0, "one song all the way");
    let heard = music(&game);
    assert!(matches!(heard[..], [(e, Sfx::Radio, s, _)] if e == near && s == song), "{heard:?}");

    // nobody in it, burnt out or sinking: silent
    game.drive(None);
    game.frame();
    assert_eq!(music(&game), [], "left standing");
    game.world().entity_mut(near).insert(Driver);
    game.frame();
    assert_eq!(music(&game).len(), 1);
    game.world().entity_mut(near).insert(Sinking(0.0));
    game.frame();
    assert_eq!(music(&game), [], "sinking");
    game.world().entity_mut(near).remove::<Sinking>().insert(crate::damage::Wreck);
    game.frame();
    assert_eq!(music(&game), [], "burnt out");
}
