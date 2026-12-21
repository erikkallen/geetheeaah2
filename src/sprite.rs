//! Flat top-down sprites lying on the ground: characters, cars and map objects.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// World units per sprite pixel: map tiles are 128 px per cell.
pub const PX: f32 = 1.0 / 128.0;

/// Flat quad lying on the ground, image top pointing north, showing `u0..u1` of the texture.
pub fn quad(w: f32, h: f32, u0: f32, u1: f32) -> Mesh {
    let (x, z) = (w / 2.0, h / 2.0);
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-x, 0.0, z], [x, 0.0, z], [x, 0.0, -z], [-x, 0.0, -z]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[u0, 1.0], [u1, 1.0], [u1, 0.0], [u0, 0.0]])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

pub fn material(texture: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(texture),
        alpha_mode: AlphaMode::Mask(0.5),
        cull_mode: None,
        perceptual_roughness: 1.0,
        ..default()
    }
}

/// Heading: radians, 0 = north (-Z), clockwise seen from above.
pub fn transform(pos: Vec3, heading: f32, lift: f32) -> Transform {
    Transform::from_translation(pos + Vec3::Y * lift).with_rotation(Quat::from_rotation_y(-heading))
}
