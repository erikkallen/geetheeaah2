//! Tyre marks: under the rear wheels in a handbrake skid, none driving straight or on grass;
//! they fade away; their number is capped.

use super::*;
use crate::common::{Car, forward, right};
use crate::tracks::{Mark, Marks, TrackDefs};
use crate::vehicles::{HANDBRAKE_KEY, Tyres};

const EAST: f32 = std::f32::consts::FRAC_PI_2;

/// Where the rear wheels of `car` are now.
fn rear_wheels(game: &Game, car: Entity) -> [Vec2; 2] {
    let (c, t) = (game.get::<Car>(car), game.get::<Tyres>(car));
    [0, 1].map(|i| c.pos.xz() + right(c.heading) * t.wheels[i].x + forward(c.heading) * t.wheels[i].y)
}

#[test]
fn skids_leave_marks_on_the_road_that_fade() {
    // road at z 0..6, grass (tile 0) at z 6..12
    let mut map = maps::ground(20, 12);
    maps::paint(&mut map, 0..20, 0..6, Surface::Road);
    let mut game = Game::new(map);
    let car = game.car("car_red", Vec3::new(3.5, 1.0, 2.5), EAST, true);
    game.drive(Some(car));
    game.frame();
    let top = game.get::<Car>(car).handling.max_speed;
    game.get_mut::<Car>(car).vel = forward(EAST) * top;
    let count = |g: &Game| g.res::<Marks>().marks.len();

    // flat out in a straight line: nothing
    game.press(KeyCode::ArrowUp);
    game.seconds(0.5);
    game.release(KeyCode::ArrowUp);
    assert_eq!(count(&game), 0, "driving straight");

    // a handbrake turn: marks, each piece ending where a rear wheel was
    game.press(KeyCode::ArrowRight);
    game.press(HANDBRAKE_KEY);
    let mut trail = Vec::new();
    for _ in 0..30 {
        game.frame();
        trail.extend(rear_wheels(&game, car));
    }
    let n = count(&game);
    assert!(n > 4, "skid marks: {n}");
    let off = game.res::<Marks>().marks.iter().map(|m| trail.iter().map(|w| w.distance(m.b.xz())).fold(f32::MAX, f32::min)).fold(0.0, f32::max);
    assert!(off < 0.01, "a mark {off:.3} from the rear wheels");

    // the same on grass: nothing more
    {
        let mut c = game.get_mut::<Car>(car);
        (c.pos, c.heading, c.vel) = (Vec3::new(3.5, 1.0, 8.5), EAST, forward(EAST) * top);
    }
    game.seconds(0.5);
    assert_eq!(count(&game), n, "on grass");
    game.release(KeyCode::ArrowRight);
    game.release(HANDBRAKE_KEY);

    // nearly faded: gone a moment later
    let (now, fade) = (game.res::<Time>().elapsed_secs(), game.res::<TrackDefs>().fade);
    game.res_mut::<Marks>().marks.iter_mut().for_each(|m| m.born = now - fade + 0.1);
    game.seconds(0.2);
    assert_eq!(count(&game), 0, "faded away");

    // a long drift: the oldest marks go first
    let max = game.res::<TrackDefs>().max;
    let mut marks = game.res_mut::<Marks>();
    for i in 0..max + 100 {
        marks.push(Mark { a: Vec3::ZERO, b: Vec3::X, born: now + i as f32 * 0.001 }, max);
    }
    assert_eq!(marks.marks.len(), max, "capped");
    assert_eq!(marks.marks[0].born, now + 100.0 * 0.001, "the oldest went first");
}
