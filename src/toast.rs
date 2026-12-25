//! A line on screen for a few seconds: a hidden package found (packages.rs), a stunt jump (jumps.rs).

use crate::AppState;
use crate::common::InPlay;
use crate::schedule::Stage;
use bevy::prelude::*;

/// How long it shows (seconds).
const SHOWN: f32 = 4.0;

pub struct ToastPlugin;

impl Plugin for ToastPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn).add_systems(Update, fade.in_set(Stage::Presentation));
    }
}

/// Adds the plugin unless another feature has.
pub fn add(app: &mut App) {
    if !app.is_plugin_added::<ToastPlugin>() {
        app.add_plugins(ToastPlugin);
    }
}

/// The line, and the seconds left.
#[derive(Component)]
pub struct Toast(f32);

impl Toast {
    pub fn show(&mut self, text: &mut Text, line: String) {
        text.0 = line;
        self.0 = SHOWN;
    }

    pub fn shown(&self) -> bool {
        self.0 > 0.0
    }
}

fn spawn(mut commands: Commands, look: crate::style::Look) {
    commands.spawn((
        InPlay,
        DespawnOnExit(AppState::Play),
        GlobalZIndex(4),
        Node { position_type: PositionType::Absolute, top: percent(26.0), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(Toast(0.0), Text::new(""), look.kit().label(28.0), look.kit().sign(), Visibility::Hidden)],
    ));
}

fn fade(time: Res<Time>, mut text: Single<(&mut Toast, &mut Visibility)>) {
    let (left, vis) = &mut *text;
    vis.set_if_neq(if left.0 > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
    left.0 -= time.delta_secs();
}
