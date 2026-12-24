//! The look: normal or 8-bit (F8, or the editor's checkbox), switched while running.
//!
//! Features keep loading "textures/x.png" and "tiles.png". In 8-bit mode every such image gets
//! the pixels of its counterpart in textures_8bit/ (tiles_8bit.png, made by
//! `python3 tools/gen_textures.py --8bit`) copied into it, so every material, UI node and egui
//! texture using it changes at once; images loaded later are swapped as they arrive. The
//! counterparts have the same size and format, so only the pixel data changes. Back to normal
//! puts the kept original pixels back.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Graphics>().init_resource::<Swap>().add_systems(Update, (toggle, swap).chain());
    }
}

/// The chosen look.
#[derive(Resource, Default)]
pub struct Graphics {
    pub eight_bit: bool,
}

/// The images as they are now.
#[derive(Resource, Default)]
pub struct Swap {
    /// The look the images show (or are being switched to).
    shown: bool,
    /// Original pixels of the images showing 8-bit ones.
    originals: HashMap<AssetId<Image>, Vec<u8>>,
    /// Images waiting for their 8-bit counterpart to load.
    pending: HashMap<AssetId<Image>, Handle<Image>>,
}

impl Swap {
    /// Images showing 8-bit pixels, and images still waiting for theirs.
    pub fn counts(&self) -> (usize, usize) {
        (self.originals.len(), self.pending.len())
    }
}

/// Asset path of the 8-bit counterpart of an image, if it has one.
pub fn eight_bit_path(path: &str) -> Option<String> {
    // each level's atlas: tiles.png, tiles_newyork.png
    if let Some(atlas) = path.strip_suffix(".png").filter(|p| p.starts_with("tiles") && !p.ends_with("_8bit")) {
        return Some(format!("{atlas}_8bit.png"));
    }
    path.strip_prefix("textures/").map(|rest| format!("textures_8bit/{rest}"))
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, mut graphics: ResMut<Graphics>) {
    if keys.just_pressed(KeyCode::F8) {
        graphics.eight_bit = !graphics.eight_bit;
    }
}

fn swap(
    graphics: Res<Graphics>,
    mut state: ResMut<Swap>,
    mut events: MessageReader<AssetEvent<Image>>,
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
) {
    let state = &mut *state;
    let mut fresh = Vec::new();
    for event in events.read() {
        match event {
            AssetEvent::Added { id } => fresh.push(*id),
            AssetEvent::Removed { id } => {
                state.originals.remove(id);
                state.pending.remove(id);
            }
            _ => {}
        }
    }
    if graphics.eight_bit != state.shown {
        state.shown = graphics.eight_bit;
        if state.shown {
            fresh = images.ids().collect();
        } else {
            state.pending.clear();
            for (id, data) in state.originals.drain() {
                if let Some(mut image) = images.get_mut(id) {
                    image.data = Some(data);
                }
            }
        }
    }
    if !state.shown {
        return;
    }
    for id in fresh {
        if state.originals.contains_key(&id) || state.pending.contains_key(&id) {
            continue;
        }
        if let Some(path) = assets.get_path(id).and_then(|p| eight_bit_path(&p.path().to_string_lossy())) {
            state.pending.insert(id, assets.load(path));
        }
    }
    let done: Vec<_> = state
        .pending
        .iter()
        .filter(|(_, h)| images.contains(*h) || assets.load_state(*h).is_failed())
        .map(|(id, _)| *id)
        .collect();
    for id in done {
        let handle = state.pending.remove(&id).unwrap();
        let Some(pixels) = images.get(&handle).and_then(|i| i.data.clone()) else {
            warn!("8-bit texture {:?} did not load", assets.get_path(&handle));
            continue;
        };
        let Some(mut image) = images.get_mut(id) else { continue };
        // a differently sized image (textures_8bit/ out of date) would break the texture
        if image.data.as_ref().is_some_and(|d| d.len() == pixels.len()) {
            let original = image.data.replace(pixels).unwrap();
            state.originals.insert(id, original);
        } else {
            warn!("8-bit texture {:?} doesn't match its original, run tools/gen_textures.py --8bit", assets.get_path(&handle));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counterparts() {
        assert_eq!(eight_bit_path("textures/car_red.png").as_deref(), Some("textures_8bit/car_red.png"));
        assert_eq!(eight_bit_path("tiles.png").as_deref(), Some("tiles_8bit.png"));
        assert_eq!(eight_bit_path("tiles_newyork.png").as_deref(), Some("tiles_newyork_8bit.png"));
        assert_eq!(eight_bit_path("tiles_newyork_8bit.png"), None);
        assert_eq!(eight_bit_path("textures_8bit/car_red.png"), None);
        assert_eq!(eight_bit_path("maps/x.png"), None);
    }
}
