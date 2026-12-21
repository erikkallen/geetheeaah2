//! The play-mode camera: straight down over the player (or their car), zooming out with speed
//! and staying above the roof of a building you're in.

use crate::common::{Car, Driving, Player, focus};
use crate::editor::MeshView;
use crate::schedule::Stage;
use bevy::prelude::*;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        // after roofs: it needs this frame's see-through building
        app.add_systems(Update, follow_camera.in_set(Stage::Presentation).after(crate::world::roofs));
    }
}

fn follow_camera(
    time: Res<Time>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    view: Res<MeshView>,
    mut cam: Single<&mut Transform, (With<Camera3d>, Without<Player>, Without<Car>)>,
) {
    let at = focus(&player, &driving, &cars);
    // zoom out with speed so you can see where you're going
    let speed = driving.0.and_then(|e| cars.get(e).ok()).map_or(0.0, |c| c.vel.length());
    let mut target_height = if driving.0.is_some() { 7.0 + speed * 0.8 } else { 6.0 };
    // indoors: stay above the roof, so its walls don't fill the screen
    if let Some(top) = view.see_through.iter().map(|k| k[1] + 1).max() {
        target_height = target_height.max(top as f32 - at.y + 3.0);
    }
    let height = cam.translation.y - at.y;
    let height = height + (target_height - height) * (3.0 * time.delta_secs()).min(1.0);
    let eye = Vec3::new(at.x, at.y + height.max(3.0), at.z);
    **cam = Transform::from_translation(eye).looking_at(at, Vec3::NEG_Z);
}
