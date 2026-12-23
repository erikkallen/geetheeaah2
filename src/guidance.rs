//! Mission guidance on the HUD (from `missions::Guidance`): the objective line (bottom centre),
//! an arrow to the mission's target or to each ringing phone, and MISSION PASSED / MISSION FAILED
//! with a second line (the money, or why).
//!
//! An arrow stands beside the player, pointing towards its target; once the target is close it
//! moves over to it and hovers above, pointing down. It has the colour of who gave the mission
//! (`missions::Callers`), and a phone's arrow their name; a side job's is green. Arrows that point
//! the same way queue up behind each other, the nearest target's closest to the player.

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Player, focus};
use crate::hud::PANEL;
use crate::missions::{Callers, Guidance, Missions};
use crate::schedule::Stage;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;

/// Everything here is in logical pixels of the window. The camera looks straight down on the
/// player, so directions on screen are directions on the map.
const ARROW: f32 = 36.0;
/// An arrow beside the player is this far from them...
const BESIDE: f32 = 80.0;
/// ...or as many times this further out as it takes to be this far from the ones before it.
const GAP: f32 = 76.0;
/// The middle of an arrow hovers this far above its target, and bobs up and down this much.
const HOVER: f32 = 44.0;
const BOB: f32 = 5.0;
/// A target is close within this share of the window's height from the player (about 1.7 cells
/// on foot; more in a fast car, where the camera is higher), so it's always on screen; and it
/// stays close until `STAY` times that, so an arrow at the border doesn't dither.
const CLOSE: f32 = 0.33;
const STAY: f32 = 1.15;
/// Seconds an arrow takes from the player to its target, or back.
const MOVE_SECS: f32 = 0.5;
/// The arrow of a side job (nobody gave it).
pub const TARGET_COLOR: Color = Color::srgb(0.3, 1.0, 0.4);
const BANNER_SECS: f32 = 4.0;

#[derive(Component)]
pub struct HudObjective;

/// Which arrow it is, and how it looks: the ringing phone it leads to (`None`: the mission's
/// target), its colour, and the name with it.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrowLook {
    phone: Option<usize>,
    colour: Color,
    label: String,
}

/// An arrow; its children are the image, which turns, and the label.
#[derive(Component)]
pub struct HudArrow {
    look: ArrowLook,
    way: Way,
}

/// Where an arrow is between the player and its target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Way {
    close: bool,
    /// 0: beside the player, 1: over the target.
    over: f32,
    /// How far from the player it stands beside them.
    out: f32,
}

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
            .add_systems(Update, (objective, arrows, banner).after(Stage::Presentation).run_if(in_state(AppState::Play)));
    }
}

/// A white arrow pointing up, tinted by the node's colour, with a dark edge that shows it on any
/// ground.
fn arrow_image() -> Image {
    let n = 32u32;
    let mut px = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5 - n as f32 / 2.0, y as f32 + 0.5);
            // a triangle, tip at the top, with a notch at the bottom
            let inside = |fx: f32, fy: f32| fy > 2.0 && fx.abs() < (fy - 2.0) * 0.5 && fy < 23.0 + fx.abs() * 0.55;
            let within = [(-2.0, 0.0), (2.0, 0.0), (0.0, -4.0), (0.0, 2.0)].iter().all(|&(dx, dy)| inside(fx + dx, fy + dy));
            if inside(fx, fy) {
                let v = if within { 255 } else { 20 };
                px[((y * n + x) * 4) as usize..][..4].copy_from_slice(&[v, v, v, 255]);
            }
        }
    }
    Image::new(Extent3d { width: n, height: n, depth_or_array_layers: 1 }, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default())
}

fn spawn(mut commands: Commands) {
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

/// The next `dt` seconds of an arrow from the player at `from` to a target at `to`, on a window
/// `height` high: its middle and its turn (from pointing up). `beside`: where the arrows placed
/// before it this frame are going, from the player; this one's place is added.
fn step(way: &mut Way, from: Vec2, to: Vec2, height: f32, dt: f32, beside: &mut Vec<Vec2>) -> (Vec2, Rot2) {
    let d = to - from;
    let dir = d.normalize_or(Vec2::NEG_Y);
    way.close = d.length() < CLOSE * height * if way.close { STAY } else { 1.0 };
    way.over = (way.over + if way.close { dt } else { -dt } / MOVE_SECS).clamp(0.0, 1.0);
    // out of the way of the others
    let mut out = BESIDE;
    if way.close {
        beside.push(d - Vec2::Y * HOVER);
    } else {
        while beside.iter().any(|b| b.distance(dir * out) < GAP - 0.5) {
            out += GAP / 4.0;
        }
        beside.push(dir * out);
    }
    way.out = if way.out == 0.0 { out } else { way.out + (out - way.out) * (10.0 * dt).min(1.0) };
    let t = way.over * way.over * (3.0 - 2.0 * way.over);
    let at = (from + dir * way.out).lerp(to - Vec2::Y * HOVER, t);
    (at, Rot2::radians(dir.x.atan2(-dir.y)).slerp(Rot2::PI, t))
}

/// One arrow per target: spawns and despawns them, and moves them along.
#[allow(clippy::too_many_arguments)]
fn arrows(
    mut commands: Commands,
    time: Res<Time<Real>>,
    guidance: Res<Guidance>,
    missions: Res<Missions>,
    callers: Res<Callers>,
    driving: Res<Driving>,
    player: Single<&Player>,
    cars: Query<&Car>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut arrows: Query<(Entity, &mut HudArrow, &mut Node, &mut Visibility, &Children)>,
    mut images: Query<&mut UiTransform>,
    mut labels: Query<&mut Node, (With<Text>, Without<HudArrow>)>,
    mut assets: ResMut<Assets<Image>>,
    mut image: Local<Option<Handle<Image>>>,
) {
    let caller = |chain: usize| callers.get(&missions.chains[chain].name);
    let target = guidance.target.map(|at| {
        let colour = missions.run.as_ref().and_then(|r| r.chain).map_or(TARGET_COLOR, |c| caller(c).1);
        (at, ArrowLook { phone: None, colour, label: String::new() })
    });
    let phones = guidance.calls.iter().map(|c| {
        let (name, colour) = caller(c.chain);
        (c.at, ArrowLook { phone: Some(c.phone), colour, label: name.into() })
    });
    let me = focus(&player, &driving, &cars);
    let mut wanted: Vec<(Vec3, ArrowLook)> = target.into_iter().chain(phones).collect();
    // the nearest first: it gets the place closest to the player
    wanted.sort_by(|a, b| a.0.distance_squared(me).total_cmp(&b.0.distance_squared(me)));

    for (e, a, ..) in &arrows {
        if !wanted.iter().any(|w| w.1 == a.look) {
            commands.entity(e).despawn();
        }
    }
    let (cam, eye) = *camera;
    let Ok(from) = cam.world_to_viewport(eye, me) else { return };
    let mut beside = Vec::new();
    for (at, look) in wanted {
        let Some((_, mut arrow, mut node, mut vis, children)) = arrows.iter_mut().find(|a| a.1.look == look) else {
            let image = image.get_or_insert_with(|| assets.add(arrow_image())).clone();
            spawn_arrow(&mut commands, look, image);
            continue;
        };
        let Ok(to) = cam.world_to_viewport(eye, at) else {
            *vis = Visibility::Hidden;
            continue;
        };
        let (mut p, turn) = step(&mut arrow.way, from, to, window.height(), time.delta_secs(), &mut beside);
        p.y -= arrow.way.over * BOB * (time.elapsed_secs() * 5.0).sin();
        (node.left, node.top) = (px(p.x - ARROW / 2.0), px(p.y - ARROW / 2.0));
        if let Ok(mut t) = images.get_mut(children[0]) {
            t.rotation = turn;
        }
        // the name behind the arrow's tail, so it never covers what the arrow points at
        if let Ok(mut n) = labels.get_mut(children[1]) {
            let tail = turn * Vec2::Y;
            (n.left, n.top) = (px(ARROW / 2.0 - LABEL / 2.0 + tail.x * 36.0), px(ARROW / 2.0 - 9.0 + tail.y * 26.0));
        }
        *vis = Visibility::Inherited;
    }
}

/// Width of a label's box; the name is in its middle.
const LABEL: f32 = 120.0;

/// An arrow, hidden until `arrows` places it.
fn spawn_arrow(commands: &mut Commands, look: ArrowLook, image: Handle<Image>) {
    commands.spawn((
        InPlay,
        Node { position_type: PositionType::Absolute, width: px(ARROW), height: px(ARROW), ..default() },
        Visibility::Hidden,
        children![
            (Node { width: percent(100.0), height: percent(100.0), ..default() }, ImageNode::new(image).with_color(look.colour), UiTransform::IDENTITY),
            (
                Text::new(look.label.clone()),
                TextFont::from_font_size(15.0),
                TextColor(look.colour),
                TextShadow { offset: Vec2::splat(1.5), color: Color::BLACK },
                TextLayout::justify(Justify::Center),
                Node { position_type: PositionType::Absolute, width: px(LABEL), ..default() },
            ),
        ],
        HudArrow { look, way: Way::default() },
    ));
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

    const H: f32 = 720.0;
    const ME: Vec2 = Vec2::new(640.0, 360.0);

    /// Which way an arrow points on screen.
    fn points(turn: Rot2) -> Vec2 {
        turn * Vec2::NEG_Y
    }

    #[test]
    fn an_arrow_goes_from_the_player_to_a_close_target_and_back() {
        let mut way = Way::default();
        let mut go = |to: Vec2, dt: f32| step(&mut way, ME, to, H, dt, &mut Vec::new());
        // far off to the right: beside the player, pointing right, and it stays there
        let far = ME + Vec2::X * 5000.0;
        for _ in 0..60 {
            let (at, turn) = go(far, 1.0 / 60.0);
            assert!(at.distance(ME + Vec2::X * BESIDE) < 0.1 && points(turn).distance(Vec2::X) < 1e-3, "{at} {turn:?}");
        }
        // close: over to it in small steps, then above it pointing down
        let near = ME + Vec2::new(200.0, 60.0);
        let mut last = go(far, 0.0).0;
        for i in 0..40 {
            let (at, _) = go(near, 1.0 / 60.0);
            // (the first step also turns to where the target is now)
            assert!(i == 0 || at.distance(last) < 20.0, "a jump from {last} to {at}");
            last = at;
        }
        let (at, turn) = go(near, 1.0 / 60.0);
        assert!(at.distance(near - Vec2::Y * HOVER) < 0.1 && points(turn).distance(Vec2::Y) < 1e-3, "{at} {turn:?}");
        // a bit outside the border it stays; further and it comes back
        let border = CLOSE * H;
        assert_eq!(go(ME + Vec2::X * border * 1.1, 1.0).0, ME + Vec2::new(border * 1.1, -HOVER));
        let (at, _) = go(ME + Vec2::X * border * 1.2, 1.0);
        assert!(at.distance(ME + Vec2::X * BESIDE) < 0.1, "{at}");
    }

    #[test]
    fn arrows_the_same_way_keep_apart() {
        let mut beside = Vec::new();
        // one close by, three nearly the same way further on, one the other way
        let targets = [(200.0, 60.0), (900.0, 0.0), (1500.0, 40.0), (3000.0, -90.0), (-2000.0, 0.0)].map(|(x, y)| ME + Vec2::new(x, y));
        let at: Vec<Vec2> = targets.iter().map(|&to| step(&mut Way::default(), ME, to, H, 0.0, &mut beside).0).collect();
        assert_eq!(beside[0], Vec2::new(200.0, 60.0 - HOVER), "over its target");
        for (i, a) in beside.iter().enumerate() {
            assert!(beside[..i].iter().all(|b| a.distance(*b) > GAP - 1.0), "{beside:?}");
        }
        assert!(at[1].distance(ME) < at[2].distance(ME) && at[2].distance(ME) < at[3].distance(ME), "the nearest closest: {at:?}");
        assert!((at[4].distance(ME) - BESIDE).abs() < 0.1, "nobody in its way");
    }
}
