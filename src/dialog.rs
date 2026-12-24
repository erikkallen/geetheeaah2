//! The dialog box: a speaker's name and one line at a time at the bottom of the screen; Enter
//! or E shows the next line, and after the last it closes. Play is paused while it's open
//! (virtual time, like the character screen), and the keys pressed meanwhile are taken away
//! before the game sees them, so the E that closes it doesn't also get you into a car.
//! Missions (missions.rs) open it with `Dialog::open`.

use crate::AppState;
use crate::common::InPlay;
use bevy::input::InputSystems;
use bevy::prelude::*;
use std::collections::VecDeque;

pub const NEXT_KEYS: [KeyCode; 2] = [KeyCode::Enter, KeyCode::KeyE];

/// The lines still to show, (speaker, text); the first is on screen. Empty: closed.
#[derive(Resource, Default)]
pub struct Dialog {
    pub lines: VecDeque<(String, String)>,
    /// It paused the game, so it unpauses it on closing.
    paused: bool,
}

impl Dialog {
    pub fn open(&mut self, lines: impl IntoIterator<Item = (String, String)>) {
        self.lines = lines.into_iter().collect();
    }

    pub fn close(&mut self) {
        self.lines.clear();
    }

    pub fn is_open(&self) -> bool {
        !self.lines.is_empty()
    }
}

#[derive(Component)]
pub struct DialogBox;

#[derive(Component)]
pub struct DialogSpeaker;

#[derive(Component)]
pub struct DialogText;

pub struct DialogPlugin;

impl Plugin for DialogPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Dialog>()
            .add_systems(OnEnter(AppState::Play), spawn_box)
            .add_systems(OnExit(AppState::Play), |mut d: ResMut<Dialog>| *d = Dialog::default())
            // before anything in Update reads the keys
            .add_systems(PreUpdate, keys.after(InputSystems).run_if(in_state(AppState::Play)))
            .add_systems(Update, show.run_if(in_state(AppState::Play)));
    }
}

/// Pauses on opening, takes the keys while open, next line on Enter or E, unpauses on closing.
fn keys(mut dialog: ResMut<Dialog>, mut time: ResMut<Time<Virtual>>, mut keys: ResMut<ButtonInput<KeyCode>>, mut mouse: ResMut<ButtonInput<MouseButton>>) {
    if !dialog.is_open() {
        if std::mem::take(&mut dialog.paused) {
            time.unpause();
        }
        return;
    }
    if !dialog.paused {
        // a key already down when it opened doesn't count
        dialog.paused = true;
        time.pause();
    } else if keys.any_pressed(NEXT_KEYS) {
        dialog.lines.pop_front();
    }
    // every key is taken away each frame, so a key down here was pressed since the last frame
    keys.reset_all();
    mouse.reset_all();
    if !dialog.is_open() {
        dialog.paused = false;
        time.unpause();
    }
}

fn spawn_box(mut commands: Commands, look: crate::style::Look) {
    let kit = look.kit();
    let (font, _, _) = kit.label(23.0);
    commands.spawn((
        InPlay,
        DialogBox,
        GlobalZIndex(5),
        kit.panel(
            Node {
                position_type: PositionType::Absolute,
                bottom: px(60.0),
                left: percent(15.0),
                width: percent(70.0),
                flex_direction: FlexDirection::Column,
                row_gap: px(6.0),
                padding: UiRect::axes(px(20.0), px(14.0)),
                ..default()
            },
            crate::style::PINK,
        ),
        Visibility::Hidden,
        children![
            (DialogSpeaker, Text::new(""), font, TextColor::default()),
            kit.checkers(false),
            (DialogText, Text::new(""), kit.body(22.0), TextColor(Color::WHITE)),
            (Text::new("Enter / E"), kit.body(15.0), TextColor(kit.keys()), Node { align_self: AlignSelf::End, ..default() }),
        ],
    ));
}

fn show(
    dialog: Res<Dialog>,
    callers: Res<crate::missions::Callers>,
    mut panel: Query<&mut Visibility, With<DialogBox>>,
    mut speaker: Query<(&mut Text, &mut TextColor), (With<DialogSpeaker>, Without<DialogText>)>,
    mut text: Query<&mut Text, With<DialogText>>,
) {
    let line = dialog.lines.front();
    for mut v in &mut panel {
        *v = if line.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    }
    let Some((who, said)) = line else { return };
    for (mut t, mut colour) in &mut speaker {
        t.0.clone_from(who);
        // mission givers in their own colour, like their phone and arrow
        colour.0 = callers.get(who).1;
    }
    for mut t in &mut text {
        t.0.clone_from(said);
    }
}
