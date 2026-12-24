//! Shared files (common.rs, events.rs, schedule.rs, this one): only small additions, see
//! AGENTS.md. A feature is a plugin in its own file, added with one line below.

// a released game opens no console window beside it on Windows
#![cfg_attr(not(feature = "dev"), windows_subsystem = "windows")]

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
mod explosives;
mod ferry;
mod garage;
mod grid;
mod graphics;
mod guards;
mod guidance;
mod hints;
mod hud;
mod kerbs;
mod map;
mod melee;
mod menu;
mod missions;
mod newyork;
mod parking;
mod pedestrians;
mod pickups;
mod player;
mod police;
mod roadblocks;
mod save;
mod scenario;
#[cfg(test)]
mod checks;
mod schedule;
mod shapes;
mod script;
mod shops;
mod sim_area;
mod sprite;
mod taxis;
mod tracks;
mod traffic;
mod vehicles;
mod water;
mod weapons;
mod weather;
mod world;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;

/// Where the game is (menu.rs switches). The pause menu is no state: it's `Play` with time stopped.
#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AppState {
    #[default]
    Title,
    /// Building the map.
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
    // a downloaded build may be started from anywhere: its assets lie next to it
    if !std::path::Path::new("assets").is_dir()
        && let Some(dir) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()))
        && dir.join("assets").is_dir()
    {
        let _ = std::env::set_current_dir(dir);
    }
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return AppExit::Success;
    }
    let start = match start_state(std::env::args().skip(1)) {
        // scenarios load the map in the editor and go on from there
        Ok(_) if std::env::var("SCENARIO").is_ok() => AppState::Editor,
        Ok(start) => start,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return AppExit::from_code(2);
        }
    };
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
        // set in Startup, so it's entered right after: play needs the map that Startup loads
        .add_systems(Startup, move |mut next: ResMut<NextState<AppState>>| next.set(start))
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
            explosives::ExplosivesPlugin,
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
            menu::MenuPlugin,
        ))
        .add_plugins((guards::GuardsPlugin, roadblocks::RoadBlocksPlugin, water::WaterPlugin, weather::WeatherPlugin, newyork::NewYorkPlugin, ferry::FerryPlugin, save::SavePlugin, scenario::ScenarioPlugin));
    if fast {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)));
    }
    app.run()
}

const USAGE: &str = "usage: geetheeaah2 [--play | --editor]
  (nothing)  start on the title screen
  --play     skip it: straight into play, with the player you chose last
  --editor   start in the map editor
  --help     this text";

/// Where the command line (without the program's name) says to start; `Err`: what's wrong.
fn start_state(args: impl Iterator<Item = String>) -> Result<AppState, String> {
    let mut start = AppState::Title;
    for arg in args {
        let to = match arg.as_str() {
            "--play" => AppState::Play,
            "--editor" => AppState::Editor,
            _ => return Err(format!("unknown argument {arg}")),
        };
        if start != AppState::Title && start != to {
            return Err("--play and --editor don't go together".into());
        }
        start = to;
    }
    Ok(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flags_pick_where_the_game_starts() {
        let start = |args: &str| start_state(args.split_whitespace().map(String::from));
        assert_eq!(start(""), Ok(AppState::Title));
        assert_eq!(start("--play"), Ok(AppState::Play));
        assert_eq!(start("--editor"), Ok(AppState::Editor));
        assert!(start("--paly").is_err_and(|e| e.contains("--paly")));
        assert!(start("--play extra").is_err());
        assert!(start("--play --editor").is_err());
    }
}
