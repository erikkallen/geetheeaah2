//! Fire: flames that lick up the screen from a burning car (damage.rs) or petrol on the ground
//! (explosives.rs), and the light they give. Drawn by a shader, assets/shaders/flames.wesl.

use crate::car_lights::LightsOn;
use crate::schedule::Stage;
use crate::sprite;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

pub struct FlamesPlugin;

impl Plugin for FlamesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<FlameMaterial>::default()).add_systems(Update, flicker.in_set(Stage::Presentation));
    }
}

/// How bright a fire lights up what is around it (lumens), by day and by night.
const LUMENS: [f32; 2] = [3500.0, 9000.0];

/// What burns, in cells; the shader's `Fire`.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct Burn {
    /// Which way the burning line runs, on the ground (`flicker` keeps it along the car).
    axis: Vec2,
    half: f32,
    line: f32,
    radius: f32,
    lick: f32,
    seed: f32,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct FlameMaterial {
    #[uniform(0)]
    burn: Burn,
}

impl Material for FlameMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/flames.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// A fire, its light is its child.
#[derive(Component)]
pub struct Flames;

/// A fire at `at`: a line `line` cells long along what it is put on (0: a round patch) burning
/// `radius` around it, with flames about `lick` high. `seed`: any number, so no two are alike.
pub fn flames(meshes: &mut Assets<Mesh>, materials: &mut Assets<FlameMaterial>, at: Vec3, line: f32, radius: f32, lick: f32, seed: f32) -> impl Bundle {
    let line = line / 2.0;
    let half = line + radius + lick * 1.6;
    let burn = Burn { axis: Vec2::NEG_Y, half, line, radius, lick, seed: seed.fract() };
    let light = PointLight { color: Color::srgb(1.0, 0.55, 0.2), range: 2.2, intensity: LUMENS[0], ..default() };
    (
        Flames,
        Mesh3d(meshes.add(sprite::quad(half * 2.0, half * 2.0, 0.0, 1.0))),
        MeshMaterial3d(materials.add(FlameMaterial { burn })),
        Transform::from_translation(at),
        NotShadowCaster,
        children![(light, Transform::from_xyz(0.0, 0.4, 0.0))],
    )
}

/// Flames go up the screen whichever way the car under them faces, and their light flickers.
fn flicker(
    time: Res<Time>,
    lit: Option<Res<LightsOn>>,
    mut materials: ResMut<Assets<FlameMaterial>>,
    mut fires: Query<(&mut Transform, &MeshMaterial3d<FlameMaterial>, &ChildOf, &Children), With<Flames>>,
    under: Query<&GlobalTransform>,
    mut lights: Query<&mut PointLight>,
) {
    let most = LUMENS[lit.is_some_and(|l| l.0) as usize];
    for (mut t, material, on, children) in &mut fires {
        let Ok(on) = under.get(on.parent()) else { continue };
        let turned = on.rotation().inverse();
        if t.rotation != turned {
            t.rotation = turned;
        }
        let axis = on.forward().xz().normalize_or(Vec2::NEG_Y);
        if materials.get(material).is_some_and(|m| m.burn.axis.distance(axis) > 0.002)
            && let Some(mut m) = materials.get_mut(material)
        {
            m.burn.axis = axis;
        }
        for &c in children {
            if let Ok(mut light) = lights.get_mut(c) {
                let x = time.elapsed_secs() * 9.0 + c.index_u32() as f32;
                light.intensity = most * (0.8 + 0.12 * x.sin() + 0.08 * (x * 2.7).sin());
            }
        }
    }
}
