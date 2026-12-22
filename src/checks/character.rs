//! The character screen's choices (how the sprite looks is the `character` scenario's).

use super::*;
use crate::character::{Action, CharacterScreen, CharacterSelect, Field, PlayerLook};
use crate::common::SpawnSettings;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};

fn type_key(game: &mut Game, key_code: KeyCode, logical_key: Key) {
    // what winit sends along: the text typed
    let text = match &logical_key {
        Key::Character(c) => Some(c.clone()),
        Key::Space => Some(" ".into()),
        _ => None,
    };
    for state in [ButtonState::Pressed, ButtonState::Released] {
        let text = text.clone().filter(|_| state == ButtonState::Pressed);
        game.world().write_message(KeyboardInput { key_code, logical_key: logical_key.clone(), state, text, repeat: false, window: Entity::PLACEHOLDER });
    }
}

fn open(game: &Game) -> bool {
    game.app.world().iter_entities().any(|e| e.contains::<CharacterScreen>())
}

fn paused(game: &Game) -> bool {
    game.res::<Time<Virtual>>().is_paused()
}

/// was part of `character`: a look picked with the buttons and a name typed, Enter: kept;
/// opened again, Skip gives the default look and "Sam".
#[test]
fn pick_a_look_and_a_name_or_skip() {
    let mut game = Game::build(maps::plain(), SpawnSettings::none(), |app| {
        app.add_message::<KeyboardInput>().add_plugins(crate::character::CharacterPlugin).insert_resource(CharacterSelect { pending: true });
    });
    game.frames(2);
    assert!(open(&game) && paused(&game), "the screen isn't up, or the game doesn't wait");
    for (f, by) in [(Field::Body, 1), (Field::Skin, 3), (Field::Hair, 2), (Field::Shirt, 1), (Field::Cap, 1)] {
        game.world().write_message(Action::Change(f, by));
    }
    for _ in 0..3 {
        type_key(&mut game, KeyCode::Backspace, Key::Backspace);
    }
    for (code, c) in [(KeyCode::KeyA, "A"), (KeyCode::KeyL, "l"), (KeyCode::KeyE, "e"), (KeyCode::KeyX, "x")] {
        type_key(&mut game, code, Key::Character(c.into()));
    }
    game.frames(2);
    type_key(&mut game, KeyCode::Enter, Key::Enter);
    game.frames(2);
    let picked = PlayerLook { body: 2, skin: 3, hair: 3, shirt: 1, cap: 2, name: "Alex".into() };
    assert_eq!(*game.res::<PlayerLook>(), picked);
    assert!(!open(&game) && !paused(&game), "the screen stays up after Enter");

    game.res_mut::<CharacterSelect>().pending = true;
    game.frames(2);
    assert!(open(&game));
    game.world().write_message(Action::Skip);
    game.frames(2);
    assert_eq!(*game.res::<PlayerLook>(), PlayerLook::default());
    assert_eq!(game.res::<PlayerLook>().name, "Sam");
    assert!(!open(&game) && !paused(&game));
}

/// A Space typed into the name doesn't make the player jump, then or once the screen closes.
#[test]
fn typing_space_in_the_name_does_not_jump() {
    let mut game = Game::build(maps::plain(), SpawnSettings::none(), |app| {
        app.add_message::<KeyboardInput>().add_plugins(crate::character::CharacterPlugin).insert_resource(CharacterSelect { pending: true });
    });
    game.frames(2);
    assert!(open(&game));
    // just above the floor, as on the start spot of a sloped street: a paused frame doesn't land
    // you, so a jump started then goes up once play goes on
    let y = game.get::<crate::common::Player>(game.player).pos.y + 0.01;
    game.get_mut::<crate::common::Player>(game.player).pos.y = y;
    // a real key: the text for the name and the key held in `ButtonInput`
    type_key(&mut game, KeyCode::Space, Key::Space);
    game.press(KeyCode::Space);
    game.frames(2);
    assert_eq!(game.res::<PlayerLook>().name, "Sam ");
    type_key(&mut game, KeyCode::Enter, Key::Enter);
    game.frames(2);
    assert!(!open(&game));
    game.release(KeyCode::Space);
    // a jump would be in the air within a few frames
    let jumped = game.until(0.2, |g| g.get::<crate::common::Player>(g.player).pos.y > y);
    assert!(!jumped, "the player jumped");
}
