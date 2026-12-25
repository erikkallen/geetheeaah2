//! What an explosion leaves lying around (wrecks, their oil, scorch marks) goes after a while, once
//! the player can't see it.

use crate::camera::View;
use crate::common::{Car, Driving, Player, focus};
use crate::schedule::Stage;
use bevy::prelude::*;

/// Gone after so many seconds, or when it's next out of view after that.
#[derive(Component)]
pub struct Leftover(pub f32);

impl Default for Leftover {
    fn default() -> Self {
        Leftover(60.0)
    }
}

pub struct CleanupPlugin;

impl Plugin for CleanupPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, clean_up.in_set(Stage::Effects));
    }
}

fn clean_up(mut commands: Commands, time: Res<Time>, view: Res<View>, driving: Res<Driving>, player: Single<&Player>, cars: Query<&Car>, mut left: Query<(Entity, &mut Leftover, &Transform)>) {
    let at = focus(&player, &driving, &cars).xz();
    for (e, mut l, t) in &mut left {
        l.0 -= time.delta_secs();
        if l.0 <= 0.0 && driving.0 != Some(e) && !view.shows(at, t.translation.xz()) {
            commands.entity(e).try_despawn();
        }
    }
}
