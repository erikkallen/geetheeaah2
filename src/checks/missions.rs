//! Mission scripts' game functions that need the whole game: people and cars spawned.

use super::*;
use crate::common::Car;
use crate::missions::{Guidance, Missions, Waiting};
use crate::script::Scripts;

#[test]
fn scripts_spawn_people_and_cars() {
    let mut game = taxis::mission_game(maps::plain());
    let mut sources = Scripts::load(crate::missions::MISSIONS_DIR).unwrap().sources;
    sources.push(("t".into(), "local p = spawn_person(vec(3.5, 1, 3.5), 1, true)\nspawn_car('car_red', vec(6.5, 1, 6.5))\ntarget(p)\nwait_seconds(0.1)\nreturn 'spawned'".into()));
    game.app.insert_resource(Scripts::new(sources));
    game.res_mut::<Missions>().start_side("t", None);
    game.frames(2);
    let waving = game.all::<Waiting>();
    assert_eq!(waving.len(), 1);
    assert_eq!(game.all::<Car>().len(), 1);
    assert!(game.res::<Guidance>().target.is_some_and(|t| t.distance(Vec3::new(3.5, 1.0, 3.5)) < 0.01), "{:?}", game.res::<Guidance>().target);
    assert!(game.until(0.3, |g| g.res::<Guidance>().banner.is_some()));
    assert_eq!(game.res::<Guidance>().banner, Some((true, "spawned".into())));
    game.frames(2);
    assert!(game.all::<Waiting>().is_empty(), "no mission on: on their own again");
}
