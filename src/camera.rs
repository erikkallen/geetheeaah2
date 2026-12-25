//! The play-mode camera: straight down over the player (or their car), zooming out with speed
//! and staying above the roof of a building you're in.

use crate::common::{Car, Driving, Ferried, Player, focus};
use crate::editor::MeshView;
use crate::schedule::Stage;
use bevy::prelude::*;

/// Camera height over the player on foot, cells. The view is 45 degrees high, so ~0.83 x
/// height cells show top to bottom: ~5 on foot.
const WALK_HEIGHT: f32 = 6.0;
/// Over a car standing still, and how much higher per cell/s of speed: a car at its top speed
/// (1.75) sees ~4 cells ahead, a sports car (2.75) ~5, about two seconds of driving.
const DRIVE_HEIGHT: f32 = 7.0;
const ZOOM_PER_SPEED: f32 = 2.0;
/// On the ferry: all of it, and the water around.
const FERRY_HEIGHT: f32 = 13.0;

/// The camera's, straight down: a wide screen, over a fast car.
const FOV: f32 = std::f32::consts::FRAC_PI_4;
/// Things reach this far from their middle (cells), and a little more.
const VIEW_MARGIN: f32 = 1.0;

/// How much of the ground the player sees. Cars and police only come and go where it doesn't `shows`.
#[derive(Resource, Clone, Copy, Debug)]
pub struct View {
    /// Cells from the middle to the sides, and to the top and bottom.
    half: Vec2,
}

impl Default for View {
    /// A lot, until the camera says.
    fn default() -> Self {
        View::from_height(DRIVE_HEIGHT + 2.75 * ZOOM_PER_SPEED, FOV, 16.0 / 9.0)
    }
}

impl View {
    fn from_height(height: f32, fov: f32, aspect: f32) -> View {
        let half = height * (fov / 2.0).tan();
        View { half: Vec2::new(half * aspect, half) }
    }

    /// Whether something at `p` (x, z) is in view, or just about, with the camera over `at`.
    pub fn shows(&self, at: Vec2, p: Vec2) -> bool {
        (p - at).abs().cmplt(self.half + VIEW_MARGIN).all()
    }
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        // after roofs: it needs this frame's see-through building
        app.add_systems(Update, follow_camera.in_set(Stage::Presentation).after(crate::world::roofs));
    }
}

pub(crate) fn follow_camera(
    time: Res<Time>,
    driving: Res<Driving>,
    player: Single<(&Player, Has<Ferried>)>,
    cars: Query<&Car>,
    view: Res<MeshView>,
    mut shown: ResMut<View>,
    cam: Single<(&mut Transform, &Projection), (With<Camera3d>, Without<Player>, Without<Car>)>,
) {
    let (mut cam, projection) = cam.into_inner();
    let (player, ferried) = *player;
    let at = focus(player, &driving, &cars);
    // zoom out with speed so you can see where you're going
    let speed = driving.0.and_then(|e| cars.get(e).ok()).map_or(0.0, |c| c.vel.length());
    let mut target_height = if driving.0.is_some() { DRIVE_HEIGHT + speed * ZOOM_PER_SPEED } else { WALK_HEIGHT };
    if ferried {
        target_height = FERRY_HEIGHT;
    }
    // indoors: stay above the roof, so its walls don't fill the screen
    if let Some(top) = view.see_through.iter().map(|k| k[1] + 1).max() {
        target_height = target_height.max(top as f32 - at.y + 3.0);
    }
    let height = cam.translation.y - at.y;
    // also what it's zooming out to
    if let Projection::Perspective(p) = projection {
        *shown = View::from_height(height.max(target_height), p.fov, p.aspect_ratio);
    }
    let height = height + (target_height - height) * (3.0 * time.delta_secs()).min(1.0);
    let eye = Vec3::new(at.x, at.y + height.max(3.0), at.z);
    *cam = Transform::from_translation(eye).looking_at(at, Vec3::NEG_Z);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_is_as_wide_as_the_screen() {
        let v = View::from_height(12.0, FOV, 16.0 / 9.0); // 8.8 cells to the sides, 5.0 up and down
        let at = Vec2::new(20.0, 20.0);
        assert!(v.shows(at, at + Vec2::new(9.0, -4.0)) && !v.shows(at, at + Vec2::new(10.0, 0.0)));
        assert!(v.shows(at, at + Vec2::new(0.0, 5.5)) && !v.shows(at, at + Vec2::new(3.0, 6.5)));
    }
}
