mod editor;
mod map;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(ImagePlugin::default_nearest()).set(WindowPlugin {
            primary_window: Some(Window { title: "geetheeaah2 editor".into(), ..default() }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_plugins(editor::EditorPlugin)
        .insert_resource(ClearColor(Color::srgb(0.12, 0.13, 0.15)))
        .run();
}
