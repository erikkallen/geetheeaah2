//! The heads-up display in play mode: the player's name (`PlayerLook.name`), the time of day, health bar, armor bar (while wearing any), stamina bar, wanted stars
//! (while wanted; blinking while the police are losing track) and money (top left), the weapon bar (top right: fists and the guns
//! carried, the one in hand highlighted with its ammo under it), speed while driving
//! (bottom right) and a big "WASTED" when the player dies.
//!
//! Plain bevy_ui, not egui (that's the editor's), spawned with `InPlay` so world.rs removes it
//! when going back to the editor. Panels are dark and translucent so they read on the bright map,
//! and absolutely positioned against the window corners so any window size works.
//!
//! Icons are textures from tools/textures/hud_icons.py (`textures/icon_<name>.png`). A row is
//! `icon_row(icon_node(..), <bar or text>)`.

use crate::AppState;
use crate::character::PlayerLook;
use crate::common::{Armor, Car, Driving, Health, InPlay, Money, Player, Wanted};
use crate::defs::{Defs, PickupKind};
use crate::events::{Busted, Died};
use crate::player::{Stamina, StaminaDefs};
use crate::schedule::Stage;
use crate::weapons::WeaponBar;
use bevy::prelude::*;

pub const PANEL: Color = Color::srgba(0.0, 0.0, 0.0, 0.6);
const MARGIN: f32 = 12.0;
const PAD: f32 = 8.0;
const TEXT_SIZE: f32 = 22.0;
const BAR_WIDTH: f32 = 200.0;
const BAR_HEIGHT: f32 = 14.0;
const BAR_EMPTY: Color = Color::srgb(0.25, 0.05, 0.05);
const BAR_FULL: Color = Color::srgb(0.85, 0.15, 0.15);
const ARMOR_EMPTY: Color = Color::srgb(0.08, 0.12, 0.25);
const ARMOR_FULL: Color = Color::srgb(0.35, 0.55, 0.95);
const STAMINA_EMPTY: Color = Color::srgb(0.15, 0.2, 0.05);
const STAMINA_FULL: Color = Color::srgb(0.75, 0.9, 0.2);
/// Run dry and not yet back to running.
const STAMINA_SPENT: Color = Color::srgb(0.9, 0.45, 0.1);
const MONEY_COLOR: Color = Color::srgb(0.55, 0.9, 0.5);
/// On-screen size of an icon (the textures are 64x64).
const ICON: f32 = 32.0;
const MAX_STARS: u32 = 5;
/// Asterisks are small glyphs: bigger than the other text so the stars read at a glance.
const STAR_SIZE: f32 = 34.0;
const STAR_ON: Color = Color::srgb(1.0, 0.85, 0.1);
const STAR_OFF: Color = Color::srgba(1.0, 1.0, 1.0, 0.25);
/// Blinking stars: lit and unlit this many times a second.
const BLINK_RATE: f32 = 2.0;
/// Map units per second to the km/h on the speedometer. A car is half a cell long (~4.5 m), so a
/// cell is ~8 m and 1 unit/s ~30 km/h: an ordinary car's 3.5 units/s reads 105 km/h, a sports
/// car's 5.5 about 165.
const KMH_PER_UNIT: f32 = 30.0;
/// How long "WASTED" stays on screen, seconds.
const MESSAGE_SECS: f32 = 3.0;
const MESSAGE_SIZE: f32 = 96.0;
/// The weapon bar slot in hand.
pub const SLOT_SELECTED: Color = Color::srgba(1.0, 1.0, 1.0, 0.3);
const AMMO_SIZE: f32 = 16.0;
const CLOCK_SIZE: f32 = 16.0;
const CLOCK_COLOR: Color = Color::srgb(0.75, 0.8, 0.9);

/// The player's name, over the health bar.
#[derive(Component)]
pub struct HudName;

/// The red part of the health bar; its width is the share of health left.
#[derive(Component)]
pub struct HudHealth;

/// Wanted stars: the text holds the lit stars, its one child span the unlit ones.
#[derive(Component)]
pub struct HudStars;

/// The health icon in front of the bar.
#[derive(Component)]
pub struct HudHealthIcon;

/// The armor row (icon and bar): `Display::None` while the player wears no armor.
#[derive(Component)]
pub struct HudArmorRow;

/// The blue part of the armor bar; its width is the share of armor left.
#[derive(Component)]
pub struct HudArmor;

/// The stamina part of its bar; its width is the share left, orange while run dry.
#[derive(Component)]
pub struct HudStamina;

/// The money text, e.g. "$ 1,250".
#[derive(Component)]
pub struct HudMoney;

/// The weapon bar (top right).
#[derive(Component)]
pub struct HudWeapon;

/// Weapon bar slot `n` (0: the fists), with a `HudSlotIcon` and a `HudSlotAmmo` child:
/// `Display::None` while the player carries fewer weapons, `SLOT_SELECTED` while in hand.
#[derive(Component)]
pub struct HudSlot(pub usize);

#[derive(Component)]
pub struct HudSlotIcon;

/// The ammo under a slot's icon: only on the gun in hand.
#[derive(Component)]
pub struct HudSlotAmmo;

#[derive(Component)]
pub struct HudSpeed;

/// The time of day, "21:30", under the name.
#[derive(Component)]
pub struct HudClock;

/// The big centred message, and how many seconds it has left.
#[derive(Component)]
pub struct HudMessage {
    pub left: f32,
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerLook>()
            .add_systems(OnEnter(AppState::Play), spawn_hud)
            .add_systems(Update, (name, clock, health, armor, stamina, money, stars, weapon, speed, message).in_set(Stage::Presentation));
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

/// The texture of HUD icon `name`, e.g. "icon_health".
pub fn icon_path(name: &str) -> String {
    format!("textures/{name}.png")
}

/// An ICON-sized image node.
fn icon_node(image: Handle<Image>) -> impl Bundle {
    (Node { width: px(ICON), height: px(ICON), ..default() }, ImageNode::new(image))
}

/// An icon followed by `content` (a bar, a text), vertically centred in a row.
fn icon_row(icon: impl Bundle, content: impl Bundle) -> impl Bundle {
    (Node { align_items: AlignItems::Center, column_gap: px(6.0), ..default() }, children![icon, content])
}

/// A `BAR_WIDTH` bar: `marker` on the coloured part, which starts full.
fn bar(marker: impl Component, empty: Color, full: Color) -> impl Bundle {
    (
        Node { width: px(BAR_WIDTH), height: px(BAR_HEIGHT), ..default() },
        BackgroundColor(empty),
        children![(marker, Node { width: percent(100.0), height: percent(100.0), ..default() }, BackgroundColor(full))],
    )
}

/// The HUD icon of the pickups of `kind` (pickups.json), else `fallback`.
fn kind_icon(defs: &Defs, kind: PickupKind, fallback: &str) -> String {
    let icon = defs.pickups.values().find(|p| p.kind == kind).and_then(|p| p.icon.as_deref());
    icon_path(icon.unwrap_or(fallback))
}

fn spawn_hud(mut commands: Commands, assets: Res<AssetServer>, defs: Res<Defs>, pill: Res<StaminaDefs>) {
    // top left: the name, health bar, armor bar, stamina bar, the wanted stars and money under it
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
            (HudName, Text::new(""), TextFont::from_font_size(TEXT_SIZE), TextColor(Color::WHITE)),
            (HudClock, Text::new(""), TextFont::from_font_size(CLOCK_SIZE), TextColor(CLOCK_COLOR)),
            icon_row((HudHealthIcon, icon_node(assets.load(icon_path("icon_health")))), bar(HudHealth, BAR_EMPTY, BAR_FULL)),
            (
                HudArmorRow,
                Node { display: Display::None, ..default() },
                children![icon_row(icon_node(assets.load(kind_icon(&defs, PickupKind::Armor, "icon_armor"))), bar(HudArmor, ARMOR_EMPTY, ARMOR_FULL))],
            ),
            icon_row(icon_node(assets.load(icon_path(&pill.pill.sprite))), bar(HudStamina, STAMINA_EMPTY, STAMINA_FULL)),
            (
                HudStars,
                Text::new(""),
                TextFont::from_font_size(STAR_SIZE),
                TextColor(STAR_ON),
                children![(TextSpan::new(""), TextFont::from_font_size(STAR_SIZE), TextColor(STAR_OFF))],
            ),
            icon_row(
                icon_node(assets.load(kind_icon(&defs, PickupKind::Money, "icon_money"))),
                (HudMoney, Text::new(""), TextFont::from_font_size(TEXT_SIZE), TextColor(MONEY_COLOR)),
            ),
        ],
    ));
    // top right: the weapon bar, a slot for the fists and one for each kind of gun
    let bar = commands
        .spawn((
            InPlay,
            HudWeapon,
            Node { position_type: PositionType::Absolute, top: px(MARGIN), right: px(MARGIN), padding: UiRect::all(px(PAD)), column_gap: px(4.0), ..default() },
            BackgroundColor(PANEL),
        ))
        .id();
    for n in 0..=defs.weapons.len() {
        commands.spawn((
            ChildOf(bar),
            HudSlot(n),
            Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::all(px(3.0)), min_width: px(ICON + 6.0), ..default() },
            BackgroundColor(Color::NONE),
            children![
                (HudSlotIcon, icon_node(Handle::default())),
                (HudSlotAmmo, Text::new(""), TextFont::from_font_size(AMMO_SIZE), TextColor(Color::WHITE)),
            ],
        ));
    }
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

/// Money as the HUD shows it: "$ 1,250".
pub fn money_text(amount: u32) -> String {
    let digits = amount.to_string();
    let mut out = String::from("$ ");
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn name(look: Res<PlayerLook>, mut text: Query<&mut Text, With<HudName>>) {
    for mut text in &mut text {
        if text.0 != look.name {
            text.0.clone_from(&look.name);
        }
    }
}

fn clock(tod: Option<Res<crate::daynight::TimeOfDay>>, mut text: Query<&mut Text, With<HudClock>>) {
    let now = tod.map(|t| crate::daynight::clock_text(t.hours)).unwrap_or_default();
    for mut text in &mut text {
        if text.0 != now {
            text.0.clone_from(&now);
        }
    }
}

fn health(player: Query<&Health, With<Player>>, mut bar: Query<&mut Node, With<HudHealth>>) {
    let (Ok(h), Ok(mut bar)) = (player.single(), bar.single_mut()) else { return };
    bar.width = percent(100.0 * (h.hp / h.max).clamp(0.0, 1.0));
}

/// The armor bar shows only while there is armor left.
fn armor(player: Query<Option<&Armor>, With<Player>>, mut row: Query<&mut Node, (With<HudArmorRow>, Without<HudArmor>)>, mut bar: Query<&mut Node, With<HudArmor>>) {
    let (Ok(a), Ok(mut row), Ok(mut bar)) = (player.single(), row.single_mut(), bar.single_mut()) else { return };
    let share = a.map_or(0.0, |a| (a.points / a.max).clamp(0.0, 1.0));
    row.display = if share > 0.0 { Display::Flex } else { Display::None };
    bar.width = percent(100.0 * share);
}

fn stamina(player: Query<&Stamina, With<Player>>, mut bar: Query<(&mut Node, &mut BackgroundColor), With<HudStamina>>) {
    let (Ok(s), Ok((mut bar, mut colour))) = (player.single(), bar.single_mut()) else { return };
    bar.width = percent(100.0 * (s.left / s.max).clamp(0.0, 1.0));
    colour.0 = if s.spent { STAMINA_SPENT } else { STAMINA_FULL };
}

fn money(money: Res<Money>, mut text: Query<&mut Text, With<HudMoney>>) {
    if let Ok(mut text) = text.single_mut() {
        text.0 = money_text(money.0);
    }
}

/// Whether blinking stars are lit `secs` into play: the first half of every blink.
pub fn stars_lit(blinking: bool, secs: f32) -> bool {
    !blinking || (secs * BLINK_RATE).fract() < 0.5
}

/// Wanted stars, lit and unlit (the lit ones blinking while `Wanted::blinking`); the row is gone
/// while the police don't want the player.
fn stars(
    time: Res<Time>,
    wanted: Res<Wanted>,
    mut q: Query<(&mut Text, &mut TextColor, &mut Node, &Children), With<HudStars>>,
    mut spans: Query<&mut TextSpan>,
) {
    let Ok((mut text, mut color, mut node, children)) = q.single_mut() else { return };
    color.0 = if stars_lit(wanted.blinking, time.elapsed_secs()) { STAR_ON } else { STAR_OFF };
    node.display = if wanted.level > 0 { Display::Flex } else { Display::None };
    let (on, off) = star_text(wanted.level);
    text.0 = on;
    if let Some(mut span) = children.first().and_then(|&c| spans.get_mut(c).ok()) {
        span.0 = off;
    }
}

/// The weapon bar: a slot per weapon carried, the one in hand highlighted with its ammo.
#[allow(clippy::type_complexity)]
fn weapon(
    assets: Res<AssetServer>,
    defs: Res<Defs>,
    player: Query<Option<&WeaponBar>, With<Player>>,
    mut slots: Query<(&HudSlot, &mut Node, &mut BackgroundColor, &Children)>,
    mut icons: Query<&mut ImageNode, With<HudSlotIcon>>,
    mut ammo: Query<&mut Text, With<HudSlotAmmo>>,
) {
    let Ok(bar) = player.single() else { return };
    let fists = WeaponBar::default();
    let bar = bar.unwrap_or(&fists);
    for (slot, mut node, mut bg, children) in &mut slots {
        // slot 0: the fists; past the guns carried: hidden
        let gun = slot.0.checked_sub(1).map(|i| bar.guns.get(i));
        node.display = if gun.is_some_and(|g| g.is_none()) { Display::None } else { Display::Flex };
        let selected = slot.0 == bar.selected;
        bg.set_if_neq(BackgroundColor(if selected { SLOT_SELECTED } else { Color::NONE }));
        let gun = gun.flatten();
        let icon = match gun {
            Some(g) => defs.weapons.get(&g.kind).and_then(|d| d.icon.as_deref()).unwrap_or("icon_ammo"),
            None => "icon_fist",
        };
        for &c in children {
            if let Ok(mut image) = icons.get_mut(c) {
                // ponytail: a path lookup every frame; cache per weapon kind if it ever shows in a profile
                let handle = assets.load(icon_path(icon));
                if image.image != handle {
                    image.image = handle;
                }
            }
            if let Ok(mut text) = ammo.get_mut(c) {
                let shown = gun.filter(|_| selected).map(|g| g.ammo.to_string()).unwrap_or_default();
                if text.0 != shown {
                    text.0 = shown;
                }
            }
        }
    }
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
        assert!(stars_lit(false, 0.3));
        assert!(stars_lit(true, 0.1) && !stars_lit(true, 0.3) && stars_lit(true, 0.6), "on, off, on again");
    }

    #[test]
    fn speedometer() {
        assert_eq!(kmh(3.5), 105);
        assert_eq!(kmh(-1.0), 30, "reversing reads positive");
        assert_eq!(money_text(0), "$ 0");
        assert_eq!(money_text(950), "$ 950");
        assert_eq!(money_text(1250), "$ 1,250");
        assert_eq!(money_text(1234567), "$ 1,234,567");
    }
}
