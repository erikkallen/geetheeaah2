//! The order gameplay runs in each frame, and the shared setup every feature relies on.
//!
//! Features put their systems in one of the stages (`.in_set(Stage::Movement)`) instead of
//! editing a shared list. Stages run in the order below, only in play mode. Within a stage,
//! systems run in any order (or in parallel) unless a feature orders its own systems.

use crate::AppState;
use crate::common::{Driving, Money, Rng, Wanted};
use crate::events::{BrokeIn, Busted, Crime, Damage, Died, Exploded, Knocked, Punched, ShotFired};
use bevy::prelude::*;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    /// The player's keys: walking, getting in and out, (later) shooting.
    Input,
    /// What computer-controlled cars and people decide to do.
    Ai,
    /// Moving everything: driving, walking, collisions with the map and each other.
    Movement,
    /// Attacks: running people over, (later) bullets. Sends `Damage` and `Crime`.
    Combat,
    /// `Damage` applied to `Health`; fire, explosions, drowning.
    Damage,
    /// Health at 0: dying, respawning. Sends `Died`.
    Deaths,
    /// Animations and visual effects.
    Effects,
    /// What the player sees: see-through buildings, camera, (later) HUD.
    Presentation,
}

/// Stages, events and shared resources. Added first in main.rs.
pub struct CorePlugin;

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            (
                Stage::Input,
                Stage::Ai,
                Stage::Movement,
                Stage::Combat,
                Stage::Damage,
                Stage::Deaths,
                Stage::Effects,
                Stage::Presentation,
            )
                .chain()
                .run_if(in_state(AppState::Play)),
        )
        // the city; LevelsPlugin puts in the one the game starts in
        .init_resource::<crate::levels::Level>()
        .init_resource::<crate::camera::View>()
        .init_resource::<Driving>()
        .init_resource::<Rng>()
        .init_resource::<Wanted>()
        .init_resource::<Money>()
        .add_message::<Damage>()
        .add_message::<Died>()
        .add_message::<Exploded>()
        .add_message::<ShotFired>()
        .add_message::<Crime>()
        .add_message::<Busted>()
        .add_message::<Punched>()
        .add_message::<Knocked>()
        .add_message::<BrokeIn>();
    }
}
