//! The game world around the player: clearing up when leaving play mode
//! and see-through buildings (the building over the player is drawn faint).

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Player, focus};
use crate::editor::{MapRes, MeshView, ObjectSprite};
use bevy::light::NotShadowCaster;
use std::collections::{BTreeSet, HashMap};
use crate::schedule::Stage;
use bevy::prelude::*;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnExit(AppState::Play), (despawn, unfade_objects))
            .add_systems(Update, (roofs, fade_roof_objects).chain().in_set(Stage::Presentation));
    }
}

fn despawn(mut commands: Commands, q: Query<Entity, With<InPlay>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Indoors (or under a bridge): the building over you turns see-through; the rest stays.
pub fn roofs(map: Res<MapRes>, driving: Res<Driving>, player: Single<&Player>, cars: Query<&Car>, mut view: ResMut<MeshView>) {
    let at = focus(&player, &driving, &cars);
    let see_through = map.map.building_above(at.x, at.y, at.z);
    view.set_if_neq(MeshView { hide_above: None, see_through });
}

/// How faint objects on a see-through building are (the building's blocks: editor.rs, 0.2).
const FADED_ALPHA: f32 = 0.2;

/// An object drawn faint because it stands on the see-through building; its normal material.
#[derive(Component)]
pub struct Faded(Handle<StandardMaterial>);

/// Whether a map object stands on (or above) one of the `see_through` blocks: a roof
/// decoration, a water tank, a tree in a roof garden.
fn on_see_through(see_through: &BTreeSet<[i32; 3]>, pos: [f32; 3]) -> bool {
    let (x, z) = (pos[0].floor() as i32, pos[2].floor() as i32);
    see_through.range([x, i32::MIN, z]..=[x, i32::MAX, z]).any(|k| k[0] == x && k[2] == z && (k[1] as f32) < pos[1] + 0.01)
}

/// Objects on the see-through building fade with it (and cast no shadow), and come back when
/// you leave it. Runs after `roofs`; also catches objects the editor respawned this frame.
fn fade_roof_objects(
    mut commands: Commands,
    view: Res<MeshView>,
    map: Res<MapRes>,
    mut objects: Query<(Entity, &ObjectSprite, &mut MeshMaterial3d<StandardMaterial>, Option<&Faded>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut faint: Local<HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>>,
    added: Query<(), Added<ObjectSprite>>,
) {
    if !view.is_changed() && added.is_empty() {
        return;
    }
    for (e, sprite, mut mat, faded) in &mut objects {
        let Some(o) = map.map.objects.get(sprite.0) else { continue };
        match (on_see_through(&view.see_through, o.pos), faded) {
            (true, None) => {
                let normal = mat.0.clone();
                let faint_mat = faint.entry(normal.id()).or_insert_with(|| {
                    let mut m = materials.get(&normal).cloned().unwrap_or_default();
                    m.base_color.set_alpha(FADED_ALPHA);
                    m.alpha_mode = AlphaMode::Blend;
                    materials.add(m)
                });
                mat.0 = faint_mat.clone();
                commands.entity(e).insert((Faded(normal), NotShadowCaster));
            }
            (false, Some(Faded(normal))) => {
                mat.0 = normal.clone();
                commands.entity(e).remove::<(Faded, NotShadowCaster)>();
            }
            _ => {}
        }
    }
}

/// Back to the editor: every object looks normal again.
fn unfade_objects(mut commands: Commands, mut objects: Query<(Entity, &Faded, &mut MeshMaterial3d<StandardMaterial>)>) {
    for (e, Faded(normal), mut mat) in &mut objects {
        mat.0 = normal.clone();
        commands.entity(e).remove::<(Faded, NotShadowCaster)>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_on_the_building_fade_with_it() {
        // the player is in a room at level 1 of a building at (2, 5): the floors above it
        // (levels 2 and 3) are see-through, the roof top is at 4
        let see_through: BTreeSet<[i32; 3]> = [[2, 2, 5], [2, 3, 5]].into();
        assert!(on_see_through(&see_through, [2.4, 4.0, 5.6]), "aircon on the roof");
        assert!(!on_see_through(&see_through, [3.4, 4.0, 5.6]), "next column: another roof");
        assert!(!on_see_through(&see_through, [2.4, 1.0, 5.6]), "below the faded floors: the room you're in");
    }
}
