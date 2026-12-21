//! The heads-up display in play mode: health bar and wanted stars (top left), the weapon and its
//! ammo (top right), speed while driving (bottom right) and a big "WASTED" when the player dies.
//!
//! Plain bevy_ui, not egui (that's the editor's), spawned with `InPlay` so world.rs removes it
//! when going back to the editor. Panels are dark and translucent so they read on the bright map,
//! and absolutely positioned against the window corners so any window size works.

use crate::AppState;
use crate::common::{Car, Driving, Health, InPlay, Player, Wanted, Weapon};
use crate::events::{Busted, Died};
use crate::schedule::Stage;
use bevy::prelude::*;

const PANEL: Color = Color::srgba(0.0, 0.0, 0.0, 0.6);
const MARGIN: f32 = 12.0;
const PAD: f32 = 8.0;
const TEXT_SIZE: f32 = 22.0;
const BAR_WIDTH: f32 = 200.0;
const BAR_HEIGHT: f32 = 14.0;
const BAR_EMPTY: Color = Color::srgb(0.25, 0.05, 0.05);
const BAR_FULL: Color = Color::srgb(0.85, 0.15, 0.15);
const MAX_STARS: u32 = 5;
/// Asterisks are small glyphs: bigger than the other text so the stars read at a glance.
const STAR_SIZE: f32 = 34.0;
const STAR_ON: Color = Color::srgb(1.0, 0.85, 0.1);
const STAR_OFF: Color = Color::srgba(1.0, 1.0, 1.0, 0.25);
/// Map units per second to the km/h on the speedometer. Not physics: a car is half a cell long
/// (~4.5 m), which would make an ordinary car's 7 units/s over 200 km/h; 15 makes it ~105 km/h
/// and a sports car ~165, which feels right for a city.
const KMH_PER_UNIT: f32 = 15.0;
/// How long "WASTED" stays on screen, seconds.
const MESSAGE_SECS: f32 = 3.0;
const MESSAGE_SIZE: f32 = 96.0;

/// The red part of the health bar; its width is the share of health left.
#[derive(Component)]
pub struct HudHealth;

/// Wanted stars: the text holds the lit stars, its one child span the unlit ones.
#[derive(Component)]
pub struct HudStars;

#[derive(Component)]
pub struct HudWeapon;

#[derive(Component)]
pub struct HudSpeed;

/// The big centred message, and how many seconds it has left.
#[derive(Component)]
pub struct HudMessage {
    pub left: f32,
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Play), spawn_hud)
            .add_systems(Update, (health, stars, weapon, speed, message).in_set(Stage::Presentation));
    }
}

/// A text label in a dark panel, pinned to the window by `pos` (e.g. top + right).
fn panel_text(pos: Node) -> impl Bundle {
    (
        InPlay,
        Text::new(""),
        TextFont::from_font_size(TEXT_SIZE),
        TextColor(Color::WHITE),
        Node { position_type: PositionType::Absolute, padding: UiRect::all(px(PAD)), ..pos },
        BackgroundColor(PANEL),
        Visibility::Hidden,
    )
}

fn spawn_hud(mut commands: Commands) {
    // top left: health bar with the wanted stars under it
    commands.spawn((
        InPlay,
        Node {
            position_type: PositionType::Absolute,
            top: px(MARGIN),
            left: px(MARGIN),
            padding: UiRect::all(px(PAD)),
            flex_direction: FlexDirection::Column,
            row_gap: px(4.0),
            ..default()
        },
        BackgroundColor(PANEL),
        children![
            (
                Node { width: px(BAR_WIDTH), height: px(BAR_HEIGHT), ..default() },
                BackgroundColor(BAR_EMPTY),
                children![(HudHealth, Node { width: percent(100.0), height: percent(100.0), ..default() }, BackgroundColor(BAR_FULL))],
            ),
            (
                HudStars,
                Text::new(""),
                TextFont::from_font_size(STAR_SIZE),
                TextColor(STAR_ON),
                children![(TextSpan::new(""), TextFont::from_font_size(STAR_SIZE), TextColor(STAR_OFF))],
            ),
        ],
    ));
    commands.spawn((HudWeapon, panel_text(Node { top: px(MARGIN), right: px(MARGIN), ..default() })));
    commands.spawn((HudSpeed, panel_text(Node { bottom: px(MARGIN), right: px(MARGIN), ..default() })));
    // centre: a full-window box that centres its text
    commands.spawn((
        InPlay,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.0),
            height: percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        children![(
            HudMessage { left: 0.0 },
            Text::new(""),
            TextFont::from_font_size(MESSAGE_SIZE),
            TextColor(Color::srgb(0.9, 0.1, 0.1)),
            Node { padding: UiRect::axes(px(24.0), px(4.0)), ..default() },
            BackgroundColor(PANEL),
            Visibility::Hidden,
        )],
    ));
}

/// Lit and unlit stars for a wanted level, e.g. 3 → ("***", "**").
// ponytail: ASCII stars, the default font has no ★; add a star font or icon when there are assets
pub fn star_text(level: u32) -> (String, String) {
    let on = level.min(MAX_STARS) as usize;
    ("*".repeat(on), "*".repeat(MAX_STARS as usize - on))
}

/// Speedometer reading for a car speed in units/s; reversing reads positive too.
pub fn kmh(speed: f32) -> u32 {
    (speed.abs() * KMH_PER_UNIT).round() as u32
}

pub fn weapon_text(w: &Weapon) -> String {
    format!("{} {}", w.kind.to_uppercase(), w.ammo)
}

fn health(player: Query<&Health, With<Player>>, mut bar: Query<&mut Node, With<HudHealth>>) {
    let (Ok(h), Ok(mut bar)) = (player.single(), bar.single_mut()) else { return };
    bar.width = percent(100.0 * (h.hp / h.max).clamp(0.0, 1.0));
}

fn stars(wanted: Res<Wanted>, mut q: Query<(&mut Text, &Children), With<HudStars>>, mut spans: Query<&mut TextSpan>) {
    let Ok((mut text, children)) = q.single_mut() else { return };
    let (on, off) = star_text(wanted.level);
    text.0 = on;
    if let Some(mut span) = children.first().and_then(|&c| spans.get_mut(c).ok()) {
        span.0 = off;
    }
}

fn weapon(player: Query<Option<&Weapon>, With<Player>>, mut q: Query<(&mut Text, &mut Visibility), With<HudWeapon>>) {
    let (Ok(w), Ok((mut text, mut vis))) = (player.single(), q.single_mut()) else { return };
    *vis = if w.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    text.0 = w.map(weapon_text).unwrap_or_default();
}

fn speed(driving: Res<Driving>, cars: Query<&Car>, mut q: Query<(&mut Text, &mut Visibility), With<HudSpeed>>) {
    let Ok((mut text, mut vis)) = q.single_mut() else { return };
    let car = driving.0.and_then(|e| cars.get(e).ok());
    *vis = if car.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    text.0 = car.map(|c| format!("{} km/h", kmh(c.speed()))).unwrap_or_default();
}

fn message(
    time: Res<Time>,
    mut died: MessageReader<Died>,
    mut busted: MessageReader<Busted>,
    player: Query<Entity, With<Player>>,
    mut q: Query<(&mut HudMessage, &mut Text, &mut Visibility)>,
) {
    let Ok((mut m, mut text, mut vis)) = q.single_mut() else { return };
    if died.read().any(|d| player.single().is_ok_and(|p| p == d.entity)) {
        m.left = MESSAGE_SECS;
        text.0 = "WASTED".into();
    }
    if busted.read().count() > 0 {
        m.left = MESSAGE_SECS;
        text.0 = "BUSTED".into();
    }
    m.left -= time.delta_secs();
    *vis = if m.left > 0.0 { Visibility::Inherited } else { Visibility::Hidden };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_cap_at_five() {
        assert_eq!(star_text(0), (String::new(), "*****".into()));
        assert_eq!(star_text(3), ("***".into(), "**".into()));
        assert_eq!(star_text(9), ("*****".into(), String::new()));
    }

    #[test]
    fn speedometer() {
        assert_eq!(kmh(7.0), 105);
        assert_eq!(kmh(-2.0), 30, "reversing reads positive");
        assert_eq!(weapon_text(&Weapon { kind: "pistol".into(), ammo: 12 }), "PISTOL 12");
    }
}
