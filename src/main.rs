mod damage;
mod defs;
mod editor;
mod map;
mod npc;
mod play;
mod sprite;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;

/// F5 switches between building the map and playing it.
#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AppState {
    #[default]
    Editor,
    Play,
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(ImagePlugin::default_nearest()).set(WindowPlugin {
            primary_window: Some(Window { title: "geetheeaah2".into(), ..default() }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .init_state::<AppState>()
        .insert_resource(defs::Defs::load(defs::DEFS_FILE).unwrap_or_else(|e| panic!("{}: {e}", defs::DEFS_FILE)))
        .add_plugins((editor::EditorPlugin, play::PlayPlugin))
        // open sea beyond the map's ring of water tiles: water.png as it looks lit by the sun
        .insert_resource(ClearColor(Color::srgb_u8(79, 128, 187)))
        .add_systems(Update, toggle_play)
        .run();
}

fn toggle_play(keys: Res<ButtonInput<KeyCode>>, state: Res<State<AppState>>, mut next: ResMut<NextState<AppState>>) {
    let back = *state.get() == AppState::Play && keys.just_pressed(KeyCode::Escape);
    if keys.just_pressed(KeyCode::F5) || back {
        next.set(match state.get() {
            AppState::Editor => AppState::Play,
            AppState::Play => AppState::Editor,
        });
    }
}
