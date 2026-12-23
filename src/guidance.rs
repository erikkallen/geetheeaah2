//! Mission guidance on the HUD (from `missions::Guidance`): the objective line (bottom centre),
//! an arrow to the target (over it while it's on screen, else at the screen edge pointing
//! towards it; yellow with "phone" under it for a ringing phone), and MISSION PASSED / MISSION
//! FAILED with a second line (the money, or why).

use crate::AppState;
use crate::common::InPlay;
use crate::hud::PANEL;
use crate::missions::Guidance;
use crate::schedule::Stage;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;

const ARROW: f32 = 36.0;
/// Kept this far in from the window's edges.
const EDGE: f32 = 40.0;
pub const TARGET_COLOR: Color = Color::srgb(0.3, 1.0, 0.4);
const PHONE_COLOR: Color = Color::srgb(1.0, 0.9, 0.2);
const BANNER_SECS: f32 = 4.0;

#[derive(Component)]
pub struct HudObjective;

/// The arrow; its child text says "phone" when it points to one.
#[derive(Component)]
pub struct HudArrow;

#[derive(Component)]
struct HudArrowLabel;

/// MISSION PASSED / FAILED (the text, a span for the second line) and seconds left.
#[derive(Component)]
pub struct HudBanner {
    pub left: f32,
}

pub struct GuidancePlugin;

impl Plugin for GuidancePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn)
            // after the camera has moved this frame
            .add_systems(Update, (objective, arrow, banner).after(Stage::Presentation).run_if(in_state(AppState::Play)));
    }
}

/// A white arrow pointing up, tinted by the node's colour.
fn arrow_image() -> Image {
    let n = 32u32;
    let mut px = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5 - n as f32 / 2.0, y as f32 + 0.5);
            // a triangle, tip at the top, with a notch at the bottom
            let inside = fy > 2.0 && fy < 30.0 && fx.abs() < (fy - 2.0) * 0.5 && fy < 30.0 - fx.abs() * 0.6;
            if inside {
                px[((y * n + x) * 4) as usize..][..4].copy_from_slice(&[255; 4]);
            }
        }
    }
    Image::new(Extent3d { width: n, height: n, depth_or_array_layers: 1 }, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default())
}

fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.spawn((
        InPlay,
        Node { position_type: PositionType::Absolute, bottom: px(16.0), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(
            HudObjective,
            Text::new(""),
            TextFont::from_font_size(22.0),
            TextColor(Color::WHITE),
            Node { padding: UiRect::axes(px(12.0), px(4.0)), ..default() },
            BackgroundColor(PANEL),
            Visibility::Hidden,
        )],
    ));
    commands.spawn((
        InPlay,
        HudArrow,
        Node { position_type: PositionType::Absolute, width: px(ARROW), height: px(ARROW), justify_content: JustifyContent::Center, ..default() },
        ImageNode::new(images.add(arrow_image())).with_color(TARGET_COLOR),
        UiTransform::IDENTITY,
        Visibility::Hidden,
    ));
    // beside the arrow, not on it: it would turn with it
    commands.spawn((InPlay, HudArrowLabel, Text::new(""), TextFont::from_font_size(14.0), TextColor(PHONE_COLOR), Node { position_type: PositionType::Absolute, ..default() }, Visibility::Hidden));
    commands.spawn((
        InPlay,
        // over the garage menu
        GlobalZIndex(4),
        Node { position_type: PositionType::Absolute, top: percent(22.0), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(
            HudBanner { left: 0.0 },
            Text::new(""),
            TextFont::from_font_size(56.0),
            TextColor(Color::WHITE),
            TextLayout::justify(Justify::Center),
            Node { padding: UiRect::axes(px(20.0), px(6.0)), ..default() },
            BackgroundColor(PANEL),
            Visibility::Hidden,
            children![(TextSpan::new(""), TextFont::from_font_size(28.0), TextColor(Color::WHITE))],
        )],
    ));
}

fn objective(guidance: Res<Guidance>, mut q: Query<(&mut Text, &mut Visibility), With<HudObjective>>) {
    for (mut t, mut v) in &mut q {
        *v = if guidance.objective.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
        if t.0 != guidance.objective {
            t.0.clone_from(&guidance.objective);
        }
    }
}

/// Where the arrow goes on a window of `size` for a target at viewport point `p`: its top left
/// corner, and its turn (radians clockwise from pointing up). On screen: just above the target,
/// pointing down; off it: at the edge, pointing at it.
pub fn arrow_spot(size: Vec2, p: Vec2) -> (Vec2, f32) {
    let half = ARROW / 2.0;
    let inner = Rect::from_corners(Vec2::splat(EDGE), size - EDGE);
    if inner.contains(p) {
        return (p - Vec2::new(half, ARROW + 12.0), std::f32::consts::PI);
    }
    let centre = size / 2.0;
    let d = p - centre;
    // along the line from the centre, onto the inner rectangle
    let scale = ((centre.x - EDGE) / d.x.abs().max(1e-3)).min((centre.y - EDGE) / d.y.abs().max(1e-3));
    (centre + d * scale - Vec2::splat(half), d.x.atan2(-d.y))
}

fn arrow(
    guidance: Res<Guidance>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    arrow: Single<(&mut Node, &mut UiTransform, &mut ImageNode, &mut Visibility), With<HudArrow>>,
    label: Single<(&mut Text, &mut Node, &mut Visibility), (With<HudArrowLabel>, Without<HudArrow>)>,
) {
    let (mut node, mut turn, mut image, mut vis) = arrow.into_inner();
    let (mut label, mut label_node, mut label_vis) = label.into_inner();
    let (cam, at) = *camera;
    let Some(p) = guidance.target.or(guidance.calls.first().map(|c| c.at)).and_then(|t| cam.world_to_viewport(at, t).ok()) else {
        *vis = Visibility::Hidden;
        *label_vis = Visibility::Hidden;
        return;
    };
    let (corner, angle) = arrow_spot(window.size(), p);
    (node.left, node.top) = (px(corner.x), px(corner.y));
    turn.rotation = Rot2::radians(angle);
    let phone = guidance.target.is_none();
    image.color = if phone { PHONE_COLOR } else { TARGET_COLOR };
    label.0 = if phone { "phone".into() } else { String::new() };
    // under the arrow, or over it when that's the screen's bottom edge
    let below = if corner.y + ARROW + 20.0 < window.height() { ARROW } else { -18.0 };
    (label_node.left, label_node.top) = (px(corner.x - 2.0), px(corner.y + below));
    *vis = Visibility::Inherited;
    *label_vis = Visibility::Inherited;
}

fn banner(
    time: Res<Time<Real>>,
    mut guidance: ResMut<Guidance>,
    banner: Single<(&mut HudBanner, &mut Text, &mut TextColor, &mut Visibility, &Children)>,
    mut spans: Query<&mut TextSpan>,
) {
    let (mut b, mut text, mut colour, mut vis, children) = banner.into_inner();
    if let Some((passed, line)) = guidance.banner.take() {
        b.left = BANNER_SECS;
        text.0 = if passed { "MISSION PASSED\n" } else { "MISSION FAILED\n" }.into();
        colour.0 = if passed { Color::srgb(1.0, 0.85, 0.2) } else { Color::srgb(0.95, 0.2, 0.15) };
        if let Some(mut span) = children.first().and_then(|&c| spans.get_mut(c).ok()) {
            span.0 = line;
        }
    }
    b.left -= time.delta_secs();
    *vis = if b.left > 0.0 { Visibility::Inherited } else { Visibility::Hidden };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_points_at_the_target() {
        let size = Vec2::new(800.0, 600.0);
        // on screen: above it, pointing down
        let (corner, angle) = arrow_spot(size, Vec2::new(400.0, 300.0));
        assert_eq!(corner, Vec2::new(400.0 - ARROW / 2.0, 300.0 - ARROW - 12.0));
        assert!((angle - std::f32::consts::PI).abs() < 1e-5);
        // far to the right: on the right edge, pointing right
        let (corner, angle) = arrow_spot(size, Vec2::new(5000.0, 300.0));
        assert!((corner.x + ARROW / 2.0 - (800.0 - EDGE)).abs() < 1e-3 && (corner.y + ARROW / 2.0 - 300.0).abs() < 1e-3, "{corner}");
        assert!((angle - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        // above the screen and a bit left: top edge, pointing up-left
        let (corner, angle) = arrow_spot(size, Vec2::new(300.0, -2000.0));
        assert!((corner.y + ARROW / 2.0 - EDGE).abs() < 1e-3, "{corner}");
        assert!(angle < 0.0 && angle > -0.2, "{angle}");
    }
}
