//! Shared files (common.rs, events.rs, schedule.rs, this one): only small additions, see
//! AGENTS.md. A feature is a plugin in its own file, added with one line below.

mod alarms;
mod ambulance;
mod audio;
mod camera;
mod car_lights;
mod character;
mod common;
mod damage;
mod daynight;
mod defs;
mod dialog;
mod editor;
mod events;
mod garage;
mod grid;
mod graphics;
mod guidance;
mod hints;
mod hud;
mod map;
mod melee;
mod missions;
mod parking;
mod pedestrians;
mod pickups;
mod player;
mod police;
mod scenario;
#[cfg(test)]
mod checks;
mod schedule;
mod script;
mod shops;
mod sim_area;
mod sprite;
mod taxis;
mod tracks;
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

/// Scenario runs go as fast as frames can be drawn: no frame cap, and every frame moves game
/// time on by exactly 1/60 s, so the game behaves as at a steady 60 fps, only sooner.
/// `SCENARIO_REALTIME=1` runs a scenario at normal speed instead.
fn fast_scenarios() -> bool {
    std::env::var("SCENARIO").is_ok() && std::env::var("SCENARIO_REALTIME").is_err()
}

/// Exits with the app's exit code (scenarios: 1 on FAIL).
fn main() -> AppExit {
    let fast = fast_scenarios();
    let present_mode = if fast { bevy::window::PresentMode::AutoNoVsync } else { default() };
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(ImagePlugin::default_nearest()).set(WindowPlugin {
            primary_window: Some(Window { title: "geetheeaah2".into(), present_mode, ..default() }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .init_state::<AppState>()
        .init_resource::<common::SpawnSettings>()
        .insert_resource(defs::Defs::load(defs::DEFS_DIR).unwrap_or_else(|e| panic!("{}: {e}", defs::DEFS_DIR)))
        // open sea beyond the map's ring of water tiles: water.png as it looks lit by the sun
        // (daynight.rs changes it with the time of day)
        .insert_resource(ClearColor(Color::srgb_u8(78, 170, 183)))
        .add_systems(Update, toggle_play)
        .add_plugins((schedule::CorePlugin, editor::EditorPlugin))
        .add_plugins(graphics::GraphicsPlugin)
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
            garage::GaragePlugin,
            character::CharacterPlugin,
        ))
        // (the tuple above is full)
        .add_plugins((
            missions::MissionsPlugin,
            dialog::DialogPlugin,
            guidance::GuidancePlugin,
            shops::ShopsPlugin,
            sim_area::SimAreaPlugin,
            taxis::TaxisPlugin,
            ambulance::AmbulancePlugin,
            alarms::AlarmsPlugin,
            car_lights::CarLightsPlugin,
            hints::HintsPlugin,
            tracks::TracksPlugin,
            daynight::DayNightPlugin,
            audio::SoundPlugin,
        ))
        .add_plugins(scenario::ScenarioPlugin);
    if fast {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)));
    }
    app.run()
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
