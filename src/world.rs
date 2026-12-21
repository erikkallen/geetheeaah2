//! The game world around the player: clearing up when leaving play mode, drowning in water,
//! and see-through buildings (the building over the player is drawn faint).

use crate::AppState;
use crate::common::{Car, Driving, Health, InPlay, Player, Sinking, focus};
use crate::editor::{MapRes, MeshView};
use crate::schedule::Stage;
use bevy::prelude::*;

/// How long sinking takes before a car is gone and a person has drowned.
const SINK_TIME: f32 = 1.2;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnExit(AppState::Play), despawn)
            .add_systems(Update, sink.in_set(Stage::Damage))
            .add_systems(Update, roofs.in_set(Stage::Presentation));
    }
}

fn despawn(mut commands: Commands, q: Query<Entity, With<InPlay>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Going under: shrink and drop out of sight. Cars are then gone; the player (or the driver of
/// a drowned car) drowns: health to 0, and player.rs respawns them.
fn sink(
    mut commands: Commands,
    time: Res<Time>,
    driving: Res<Driving>,
    mut cars: Query<(Entity, &mut Sinking, &mut Transform), With<Car>>,
    player: Single<(Entity, Option<&mut Sinking>, &mut Transform, &mut Health), (With<Player>, Without<Car>)>,
) {
    let dt = time.delta_secs();
    let going_under = |s: &mut Sinking, t: &mut Transform| {
        s.0 += dt;
        t.translation.y -= 0.3 * dt;
        t.scale = Vec3::splat((1.0 - s.0 / SINK_TIME).max(0.05));
        s.0 >= SINK_TIME
    };
    let (pe, sinking, mut pt, mut health) = player.into_inner();
    let mut drowned = false;
    if let Some(mut s) = sinking {
        if going_under(&mut s, &mut pt) {
            drowned = true;
            commands.entity(pe).remove::<Sinking>();
        }
    }
    for (e, mut s, mut t) in &mut cars {
        if going_under(&mut s, &mut t) {
            commands.entity(e).despawn();
            drowned |= driving.0 == Some(e);
        }
    }
    if drowned {
        health.hp = 0.0;
    }
}

/// Indoors (or under a bridge): the building over you turns see-through; the rest stays.
pub fn roofs(map: Res<MapRes>, driving: Res<Driving>, player: Single<&Player>, cars: Query<&Car>, mut view: ResMut<MeshView>) {
    let at = focus(&player, &driving, &cars);
    let see_through = map.map.building_above(at.x, at.y, at.z);
    view.set_if_neq(MeshView { hide_above: None, see_through });
}
