//! Shared files (common.rs, events.rs, schedule.rs, this one): only small additions, see
//! AGENTS.md. A feature is a plugin in its own file, added with one line below.

mod camera;
mod common;
mod damage;
mod defs;
mod editor;
mod events;
mod hud;
mod map;
mod melee;
mod parking;
mod pedestrians;
mod pickups;
mod player;
mod police;
mod scenario;
mod schedule;
mod sprite;
mod traffic;
mod vehicles;
mod weapons;
mod world;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;

/// F5 switches between building the map and playing it.
#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AppState {
    #[default]
    Editor,
    Play,
}

/// Exits with the app's exit code (scenarios: 1 on FAIL).
fn main() -> AppExit {
    App::new()
        .add_plugins(DefaultPlugins.set(ImagePlugin::default_nearest()).set(WindowPlugin {
            primary_window: Some(Window { title: "geetheeaah2".into(), ..default() }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .init_state::<AppState>()
        .init_resource::<common::SpawnSettings>()
        .insert_resource(defs::Defs::load(defs::DEFS_DIR).unwrap_or_else(|e| panic!("{}: {e}", defs::DEFS_DIR)))
        // open sea beyond the map's ring of water tiles: water.png as it looks lit by the sun
        .insert_resource(ClearColor(Color::srgb_u8(79, 128, 187)))
        .add_systems(Update, toggle_play)
        .add_plugins((schedule::CorePlugin, editor::EditorPlugin))
        // gameplay features, one plugin each
        .add_plugins((
            player::PlayerPlugin,
            vehicles::VehiclesPlugin,
            traffic::TrafficPlugin,
            pedestrians::PedestriansPlugin,
            damage::DamagePlugin,
            world::WorldPlugin,
            camera::CameraPlugin,
            hud::HudPlugin,
            police::PolicePlugin,
            weapons::WeaponsPlugin,
            melee::MeleePlugin,
            parking::ParkingPlugin,
            pickups::PickupsPlugin,
        ))
        .add_plugins(scenario::ScenarioPlugin)
        .run()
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
