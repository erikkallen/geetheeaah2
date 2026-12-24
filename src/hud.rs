//! The heads-up display in play mode, in the style of the level (style.rs): the player's name
//! (`PlayerLook.name`), the time of day, health bar, armor bar (while wearing any), stamina bar and
//! money (top left), wanted stars (top middle, while wanted; blinking while the police are losing
//! track), the weapon bar (top right: fists and the guns carried, the one in hand lit, with its
//! ammo), the speedometer while driving (bottom right: an arc of light in neon, a needle on a cab's
//! dial) and a big "WASTED" when the player dies.
//!
//! Plain bevy_ui, not egui (that's the editor's), spawned with `InPlay` so world.rs removes it
//! when going back to the editor. Absolutely positioned against the window's edges so any window
//! size works.
//!
//! Icons are textures from tools/textures/hud_icons.py (`textures/icon_<name>.png`).

use crate::AppState;
use crate::character::PlayerLook;
use crate::common::{Armor, Car, Driving, Health, InPlay, Money, Player, Wanted};
use crate::defs::{Defs, PickupKind};
use crate::events::{Busted, Died};
use crate::player::{Stamina, StaminaDefs};
use crate::schedule::Stage;
use crate::style::{self, Glow, Kit, Look};
use crate::weapons::WeaponBar;
use bevy::prelude::*;

const MARGIN: f32 = 16.0;
/// Where the box with your name, bars and money ends, with armour on.
pub const STATUS_BOTTOM: f32 = 220.0;
const BAR_WIDTH: f32 = 200.0;
/// On-screen size of an icon (the textures are 64x64), and of the ones in front of the bars.
const ICON: f32 = 32.0;
const SMALL_ICON: f32 = 26.0;
/// How clear the icon of a weapon is that isn't in hand.
const NOT_IN_HAND: f32 = 0.6;
const MAX_STARS: u32 = 5;
/// The star's texture with the light around it, and how much of that neighbours share.
const STAR: f32 = 64.0;
const STAR_OVERLAP: f32 = 11.0;
/// Unlit stars: seen on snow and by night.
const STAR_OFF: Color = Color::srgba(0.36, 0.32, 0.42, 0.6);
/// Blinking stars: lit and unlit this many times a second.
const BLINK_RATE: f32 = 2.0;
/// Map units per second to the km/h on the speedometer. A car is half a cell long (~4.5 m), so a
/// cell is ~8 m and 1 unit/s ~30 km/h: an ordinary car's 2 units/s reads 60 km/h, a sports
/// car's 3.2 about 95.
const KMH_PER_UNIT: f32 = 30.0;
/// The end of the speedometer's scale: a sports car with every engine upgrade gets to 117.
const DIAL_KMH: f32 = 120.0;
/// The speedometer's size, and where its scale starts and how far it goes, degrees from the top.
const DIAL: f32 = 164.0;
const DIAL_START: f32 = -135.0;
const DIAL_SWEEP: f32 = 270.0;
/// How long "WASTED" stays on screen, seconds.
const MESSAGE_SECS: f32 = 3.0;
const MESSAGE_SIZE: f32 = 116.0;

/// The player's name, over the health bar.
#[derive(Component)]
pub struct HudName;

/// The lit part of the health bar; its width is the share of health left.
#[derive(Component)]
pub struct HudHealth;

/// Wanted star `n` (0 to 4); its image is one of these.
#[derive(Component)]
pub struct HudStar {
    pub n: u32,
    on: Handle<Image>,
    off: Handle<Image>,
    light: Color,
}

impl HudStar {
    #[cfg(test)]
    pub fn lit(&self, image: &ImageNode) -> bool {
        image.image == self.on
    }
}

/// The row of stars: `Display::None` while the police don't want the player.
#[derive(Component)]
pub struct HudStars;

/// The health icon in front of the bar.
#[derive(Component)]
pub struct HudHealthIcon;

/// The armor row (icon and bar): `Display::None` while the player wears no armor.
#[derive(Component)]
pub struct HudArmorRow;

/// The lit part of the armor bar; its width is the share of armor left.
#[derive(Component)]
pub struct HudArmor;

/// The lit part of the stamina bar; its width is the share left, in another colour while run dry.
#[derive(Component)]
pub struct HudStamina {
    full: BackgroundGradient,
    spent: BackgroundGradient,
}

/// The money, "$1,250"; `bare`: "1250", for digits that know no more (a "$" stands before it).
#[derive(Component)]
pub struct HudMoney {
    bare: bool,
}

/// The weapon bar (top right).
#[derive(Component)]
pub struct HudWeapon;

/// Weapon bar slot `n` (0: the fists), with a `HudSlotIcon` and a `HudSlotAmmo` child:
/// `Display::None` while the player carries fewer weapons.
#[derive(Component)]
pub struct HudSlot(pub usize);

/// Whether the slot's weapon is in hand.
#[derive(Component, Default, PartialEq)]
pub struct HudInHand(pub bool);

#[derive(Component)]
pub struct HudSlotIcon;

/// The ammo with a slot's icon: only on the gun in hand.
#[derive(Component)]
pub struct HudSlotAmmo;

/// The speedometer, and on it the number, the arc of light and the needle (each style has one of
/// those two).
#[derive(Component)]
pub struct HudSpeed;
#[derive(Component)]
pub struct HudKmh;
#[derive(Component)]
struct HudArc;
#[derive(Component)]
struct HudNeedle;

/// The time of day, "21:30", beside the name.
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

/// The texture of HUD icon `name`, e.g. "icon_health".
pub fn icon_path(name: &str) -> String {
    format!("textures/{name}.png")
}

fn icon_node(image: Handle<Image>, size: f32) -> impl Bundle {
    (Node { width: px(size), height: px(size), ..default() }, ImageNode::new(image))
}

/// An icon followed by a bar, vertically centred in a row.
fn icon_row(icon: impl Bundle, bar: impl Bundle) -> impl Bundle {
    (Node { align_items: AlignItems::Center, column_gap: px(9.0), ..default() }, children![icon, bar])
}

/// What fills a bar: a tube of light from `from` to `to`, or on a meter lamps in `to`.
fn light(kit: &Kit, from: Color, to: Color) -> BackgroundGradient {
    if kit.neon() {
        let shine = [ColorStop::auto(Color::WHITE.with_alpha(0.55)), ColorStop::percent(Color::WHITE.with_alpha(0.0), 50.0), ColorStop::auto(Color::WHITE.with_alpha(0.0))];
        return BackgroundGradient(vec![
            LinearGradient::to_right(vec![from.into(), to.into()]).into(),
            LinearGradient::to_bottom(shine.to_vec()).into(),
        ]);
    }
    const LAMPS: usize = 20;
    let step = BAR_WIDTH / LAMPS as f32;
    let lamps = (0..LAMPS).flat_map(|i| {
        let (at, end) = (i as f32 * step, (i as f32 + 0.7) * step);
        [ColorStop::px(to, at), ColorStop::px(to, end), ColorStop::px(Color::NONE, end), ColorStop::px(Color::NONE, at + step)]
    });
    LinearGradient::to_right(lamps.collect()).into()
}

/// A bar: `marker` on the lit part, which starts full.
fn bar(kit: &Kit, marker: impl Component, from: Color, to: Color) -> impl Bundle {
    let (height, radius, edge, glow) = if kit.neon() { (14.0, 7.0, 1.0, 0.7) } else { (11.0, 0.0, 0.0, 0.0) };
    let unlit = if kit.neon() { BackgroundGradient::default() } else { light(kit, Color::NONE, Color::WHITE.with_alpha(0.13)) };
    (
        Node { width: px(BAR_WIDTH), height: px(height), border: UiRect::all(px(edge)), border_radius: BorderRadius::all(px(radius)), ..default() },
        BackgroundColor(Color::BLACK.with_alpha(if kit.neon() { 0.5 } else { 0.0 })),
        unlit,
        BorderColor::all(to.with_alpha(0.45)),
        children![(
            marker,
            Node { width: percent(100.0), height: percent(100.0), border_radius: BorderRadius::all(px(radius)), ..default() },
            light(kit, from, to),
            BoxShadow::new(to.with_alpha(glow), px(0), px(0), px(0), px(7)),
        )],
    )
}

/// The HUD icon of the pickups of `kind` (pickups.json), else `fallback`.
fn kind_icon(defs: &Defs, kind: PickupKind, fallback: &str) -> String {
    let icon = defs.pickups.values().find(|p| p.kind == kind).and_then(|p| p.icon.as_deref());
    icon_path(icon.unwrap_or(fallback))
}

fn spawn_hud(mut commands: Commands, look: Look, assets: Res<AssetServer>, defs: Res<Defs>, pill: Res<StaminaDefs>) {
    let kit = look.kit();
    let neon = kit.neon();
    let rgb = Color::srgb_u8;
    // top left: the name and time, the health, armor and stamina bars and the money
    commands.spawn((InPlay, kit.corner_shade(480.0, 330.0, false, false)));
    let (red, blue, yellow, spent) = if neon {
        ((style::HOT_PINK, style::PINK), (rgb(20, 170, 184), style::CYAN), (rgb(240, 148, 56), style::LEMON), (rgb(150, 40, 30), rgb(255, 90, 60)))
    } else {
        ((Color::NONE, rgb(255, 74, 48)), (Color::NONE, rgb(90, 160, 240)), (Color::NONE, style::AMBER), (Color::NONE, rgb(200, 60, 30)))
    };
    let stamina = HudStamina { full: light(&kit, yellow.0, yellow.1), spent: light(&kit, spent.0, spent.1) };
    let place = Node {
        position_type: PositionType::Absolute,
        top: px(if neon { MARGIN } else { MARGIN - 4.0 }),
        left: px(if neon { MARGIN } else { MARGIN + 6.0 }),
        padding: if neon { UiRect::new(px(14), px(14), px(4), px(10)) } else { UiRect::ZERO },
        flex_direction: FlexDirection::Column,
        row_gap: px(5.0),
        ..default()
    };
    let corner = commands.spawn(InPlay).id();
    if neon {
        commands.entity(corner).insert(kit.panel(place, style::PINK));
    } else {
        commands.entity(corner).insert(place);
    }
    commands.entity(corner).with_children(|c| {
        c.spawn((
            Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() },
            children![(HudName, Text::new(""), kit.title(if neon { 38.0 } else { 34.0 })), (HudClock, Text::new(""), kit.digits(18.0))],
        ));
        c.spawn(kit.checkers(false));
        c.spawn(icon_row((HudHealthIcon, icon_node(assets.load(icon_path("icon_health")), SMALL_ICON)), bar(&kit, HudHealth, red.0, red.1)));
        c.spawn((
            HudArmorRow,
            Node { display: Display::None, ..default() },
            children![icon_row(icon_node(assets.load(kind_icon(&defs, PickupKind::Armor, "icon_armor")), SMALL_ICON), bar(&kit, HudArmor, blue.0, blue.1))],
        ));
        c.spawn(icon_row(icon_node(assets.load(icon_path(&pill.pill.sprite)), SMALL_ICON), bar(&kit, stamina, yellow.0, yellow.1)));
        c.spawn(Node { align_items: AlignItems::Center, column_gap: px(8.0), margin: UiRect::top(px(4)), ..default() }).with_children(|row| {
            if !neon {
                row.spawn((Text::new("$"), kit.label(30.0)));
            }
            let (font, mut colour, mut glow) = kit.digits(27.0);
            if neon {
                (colour.0, glow.colour) = (rgb(198, 255, 230), rgb(62, 190, 120));
            }
            row.spawn((HudMoney { bare: !neon }, Text::new(""), font, colour, glow));
        });
    });
    // top middle: the wanted stars
    let row = commands
        .spawn((
            InPlay,
            HudStars,
            Node { position_type: PositionType::Absolute, top: px(4), width: percent(100.0), justify_content: JustifyContent::Center, display: Display::None, ..default() },
        ))
        .id();
    for n in 0..MAX_STARS {
        let star = HudStar { n, light: kit.heading(), on: assets.load("textures/hud_star.png"), off: assets.load("textures/hud_star_off.png") };
        let image = ImageNode::new(star.off.clone()).with_color(STAR_OFF);
        commands.spawn((ChildOf(row), star, image, Node { width: px(STAR), height: px(STAR), margin: UiRect::horizontal(px(-STAR_OVERLAP)), ..default() }));
    }
    // top right: the weapon bar, a slot for the fists and one for each kind of gun
    commands.spawn((InPlay, kit.corner_shade(520.0, 190.0, true, false)));
    let corner = commands
        .spawn((InPlay, Node { position_type: PositionType::Absolute, top: px(MARGIN), right: px(MARGIN), flex_direction: FlexDirection::Column, align_items: AlignItems::End, ..default() }))
        .id();
    let bar = Node { padding: UiRect::all(px(if neon { 7.0 } else { 0.0 })), column_gap: px(6.0), align_items: AlignItems::Center, ..default() };
    let bar = if neon { commands.spawn((HudWeapon, kit.panel(bar, style::CYAN))).id() } else { commands.spawn((HudWeapon, bar)).id() };
    let line = commands.spawn(kit.checkers(true)).id();
    commands.entity(corner).add_children(&[bar, line]);
    for n in 0..=defs.weapons.len() {
        commands.spawn((
            ChildOf(bar),
            HudSlot(n),
            HudInHand::default(),
            Node {
                flex_direction: if neon { FlexDirection::Column } else { FlexDirection::Row },
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(5.0), px(4.0)),
                border: UiRect::all(px(if neon { 2.0 } else { 0.0 })),
                border_radius: BorderRadius::all(px(9)),
                column_gap: px(8.0),
                ..default()
            },
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
            BoxShadow::default(),
            children![(HudSlotIcon, icon_node(Handle::default(), ICON)), (HudSlotAmmo, Text::new(""), kit.digits(if neon { 16.0 } else { 26.0 }))],
        ));
    }
    spawn_dial(&mut commands, &kit);
    // centre: a full-window box that centres its text
    let middle = Node {
        position_type: PositionType::Absolute,
        width: percent(100.0),
        height: percent(100.0),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let row = commands.spawn((InPlay, middle)).id();
    let text = kit.banner(&mut commands, row, HudMessage { left: 0.0 }, MESSAGE_SIZE);
    let (colour, glow) = kit.verdict(false);
    commands.queue(move |world: &mut World| {
        let mut text = world.entity_mut(text);
        text.insert(TextColor(colour));
        if let Some(mut g) = text.get_mut::<Glow>() {
            g.colour = glow;
        }
    });
}

/// All over the dial, turned by `degrees` from the top: what is in it goes round the middle.
fn turned(degrees: f32) -> impl Bundle {
    (
        Node { position_type: PositionType::Absolute, left: px(0), top: px(0), width: percent(100.0), height: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        UiTransform::from_rotation(Rot2::degrees(degrees)),
    )
}

fn spawn_dial(commands: &mut Commands, kit: &Kit) {
    commands.spawn((InPlay, HudSpeed, Visibility::Hidden, Node { position_type: PositionType::Absolute, width: px(DIAL), height: px(DIAL), right: px(MARGIN), bottom: px(MARGIN - 4.0), ..default() })).with_children(|dial| {
        let round = |inset: f32, border: f32| Node {
            position_type: PositionType::Absolute,
            left: px(inset),
            top: px(inset),
            right: px(inset),
            bottom: px(inset),
            border: UiRect::all(px(border)),
            border_radius: BorderRadius::MAX,
            ..default()
        };
        // a line of text across the dial, `top` from its edge
        let line = |top: f32| Node { position_type: PositionType::Absolute, top: px(top), width: percent(100.0), justify_content: JustifyContent::Center, ..default() };
        if kit.neon() {
            dial.spawn((round(0.0, 0.0), BackgroundColor(Color::srgba_u8(26, 16, 40, 225)), BoxShadow::new(style::CYAN.with_alpha(0.3), px(0), px(0), px(0), px(10))));
            dial.spawn((round(11.0, 9.0), arc(0.0), HudArc));
            dial.spawn((line(54.0), children![(HudKmh, Text::new(""), kit.digits(40.0))]));
            dial.spawn((line(102.0), children![(Text::new("km/h"), kit.label(14.0))]));
            return;
        }
        let amber = style::AMBER;
        dial.spawn((
            round(0.0, 2.0),
            BackgroundGradient::from(RadialGradient::new(
                UiPosition::CENTER,
                RadialGradientShape::ClosestSide,
                vec![ColorStop::percent(Color::srgba_u8(44, 26, 14, 240), 0.0), ColorStop::percent(Color::srgba_u8(14, 11, 14, 240), 85.0)],
            )),
            BorderColor::all(amber.with_alpha(0.8)),
            BoxShadow::new(Color::srgba_u8(255, 130, 16, 110), px(0), px(0), px(0), px(12)),
        ));
        for tick in 0..=(DIAL_KMH as u32 / 10) {
            let kmh = tick as f32 * 10.0;
            let (long, turn) = (tick % 2 == 0, dial_turn(kmh));
            let colour = if kmh >= 100.0 { Color::srgb_u8(255, 74, 48) } else { amber };
            dial.spawn((
                turned(turn),
                children![(Node { width: px(if long { 3.0 } else { 2.0 }), height: px(if long { 12.0 } else { 7.0 }), margin: UiRect::top(px(8)), ..default() }, BackgroundColor(colour))],
            ));
            if long {
                // upright, on a circle inside the ticks
                let at = Rot2::degrees(turn) * Vec2::new(0.0, 32.0 - DIAL / 2.0) + DIAL / 2.0;
                let (font, _, _) = kit.label(13.0);
                dial.spawn((
                    Node { position_type: PositionType::Absolute, left: px(at.x - 20.0), top: px(at.y - 9.0), width: px(40), justify_content: JustifyContent::Center, ..default() },
                    children![(Text::new(format!("{kmh:.0}")), font, TextColor(colour))],
                ));
            }
        }
        dial.spawn((line(106.0), children![(HudKmh, Text::new(""), kit.digits(25.0))]));
        dial.spawn((line(135.0), children![(Text::new("KM/H"), kit.label(12.0))]));
        let red = Color::srgb_u8(255, 90, 40);
        dial.spawn((
            HudNeedle,
            turned(DIAL_START),
            children![(
                Node { width: px(4), height: px(DIAL / 2.0 - 8.0), margin: UiRect::top(px(20)), border_radius: BorderRadius::all(px(2)), ..default() },
                BackgroundColor(red),
                BoxShadow::new(red.with_alpha(0.8), px(0), px(0), px(0), px(6)),
            )],
        ));
        dial.spawn((round(DIAL / 2.0 - 9.0, 2.0), BackgroundColor(Color::srgb_u8(30, 24, 26)), BorderColor::all(amber)));
    });
}

/// Where `kmh` is on the dial, degrees from the top.
fn dial_turn(kmh: f32) -> f32 {
    DIAL_START + DIAL_SWEEP * (kmh / DIAL_KMH).clamp(0.0, 1.0)
}

/// The neon speedometer's ring, lit from its start to `kmh`.
fn arc(kmh: f32) -> BorderGradient {
    let at = |degrees: f32, colour: Color| AngularColorStop::new(colour, degrees.to_radians());
    let to = (dial_turn(kmh) - DIAL_START).max(0.01);
    let unlit = Color::srgb_u8(74, 60, 100);
    // cyan at the start, over violet to pink at the end
    let violet = Color::srgb_u8(140, 130, 255);
    let half = DIAL_SWEEP / 2.0;
    let (mid, tip) = if to < half { (to, style::CYAN.mix(&violet, to / half)) } else { (half, violet.mix(&style::PINK, to / half - 1.0)) };
    let stops = vec![at(0.0, style::CYAN), at(mid, if to < half { tip } else { violet }), at(to, tip), at(to, unlit), at(DIAL_SWEEP, unlit), at(DIAL_SWEEP, Color::NONE), at(360.0, Color::NONE)];
    ConicGradient::new(UiPosition::CENTER, stops).with_start(DIAL_START.to_radians()).into()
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

fn stamina(player: Query<&Stamina, With<Player>>, mut bar: Query<(&HudStamina, &mut Node, &mut BackgroundGradient)>) {
    let (Ok(s), Ok((colours, mut bar, mut light))) = (player.single(), bar.single_mut()) else { return };
    bar.width = percent(100.0 * (s.left / s.max).clamp(0.0, 1.0));
    let want = if s.spent { &colours.spent } else { &colours.full };
    if *light != *want {
        *light = want.clone();
    }
}

fn money(money: Res<Money>, mut text: Query<(&mut Text, &HudMoney)>) {
    if let Ok((mut text, show)) = text.single_mut() {
        let new = if show.bare { money.0.to_string() } else { money_text(money.0).replace(' ', "") };
        if text.0 != new {
            text.0 = new;
        }
    }
}

/// Whether blinking stars are lit `secs` into play: the first half of every blink.
pub fn stars_lit(blinking: bool, secs: f32) -> bool {
    !blinking || (secs * BLINK_RATE).fract() < 0.5
}

/// The wanted stars, the lit ones blinking while `Wanted::blinking`; the row is gone while the
/// police don't want the player.
fn stars(time: Res<Time>, wanted: Res<Wanted>, mut row: Single<&mut Node, With<HudStars>>, mut stars: Query<(&HudStar, &mut ImageNode)>) {
    let display = if wanted.level > 0 { Display::Flex } else { Display::None };
    if row.display != display {
        row.display = display;
    }
    let lit = if stars_lit(wanted.blinking, time.elapsed_secs()) { wanted.level } else { 0 };
    for (star, mut image) in &mut stars {
        let (want, colour) = if star.n < lit { (&star.on, star.light) } else { (&star.off, STAR_OFF) };
        if image.image != *want {
            (image.image, image.color) = (want.clone(), colour);
        }
    }
}

/// The weapon bar: a slot per weapon carried, the one in hand lit, with its ammo.
#[allow(clippy::type_complexity)]
fn weapon(
    assets: Res<AssetServer>,
    defs: Res<Defs>,
    player: Query<Option<&WeaponBar>, With<Player>>,
    look: Look,
    mut slots: Query<(&HudSlot, &mut HudInHand, &mut Node, &mut BackgroundColor, &mut BorderColor, &mut BoxShadow, &Children)>,
    mut icons: Query<&mut ImageNode, With<HudSlotIcon>>,
    mut ammo: Query<&mut Text, With<HudSlotAmmo>>,
) {
    let Ok(bar) = player.single() else { return };
    let fists = WeaponBar::default();
    let bar = bar.unwrap_or(&fists);
    let neon = look.style() == style::Style::Neon;
    for (slot, mut in_hand, mut node, mut back, mut edge, mut glow, children) in &mut slots {
        // slot 0: the fists; past the guns carried: hidden
        let gun = slot.0.checked_sub(1).map(|i| bar.guns.get(i));
        let display = if gun.is_some_and(|g| g.is_none()) { Display::None } else { Display::Flex };
        if node.display != display {
            node.display = display;
        }
        let selected = slot.0 == bar.selected;
        if in_hand.set_if_neq(HudInHand(selected)) && neon {
            let alpha = |a: f32| style::PINK.with_alpha(if selected { a } else { 0.0 });
            back.0 = alpha(0.22);
            *edge = BorderColor::all(alpha(1.0));
            *glow = BoxShadow::new(alpha(0.6), px(0), px(0), px(0), px(8));
        }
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
                let tint = Color::WHITE.with_alpha(if selected { 1.0 } else { NOT_IN_HAND });
                if image.color != tint {
                    image.color = tint;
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

#[allow(clippy::type_complexity)]
fn speed(
    driving: Res<Driving>,
    cars: Query<&Car>,
    mut dial: Single<&mut Visibility, With<HudSpeed>>,
    mut number: Single<&mut Text, With<HudKmh>>,
    mut arcs: Query<&mut BorderGradient, With<HudArc>>,
    mut needles: Query<&mut UiTransform, With<HudNeedle>>,
) {
    let car = driving.0.and_then(|e| cars.get(e).ok());
    dial.set_if_neq(if car.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some(car) = car else { return };
    let kmh = car.speed().abs() * KMH_PER_UNIT;
    let shown = self::kmh(car.speed()).to_string();
    if number.0 != shown {
        number.0 = shown;
    }
    for mut a in &mut arcs {
        a.set_if_neq(arc(kmh));
    }
    for mut n in &mut needles {
        n.set_if_neq(UiTransform::from_rotation(Rot2::degrees(dial_turn(kmh))));
    }
}

fn message(
    time: Res<Time>,
    look: Look,
    mut died: MessageReader<Died>,
    mut busted: MessageReader<Busted>,
    player: Query<Entity, With<Player>>,
    mut q: Query<(&mut HudMessage, &mut Text, &mut Visibility)>,
) {
    let Ok((mut m, mut text, mut vis)) = q.single_mut() else { return };
    if died.read().any(|d| player.single().is_ok_and(|p| p == d.entity)) {
        m.left = MESSAGE_SECS;
        text.0 = look.kit().words("wasted");
    }
    if busted.read().count() > 0 {
        m.left = MESSAGE_SECS;
        text.0 = look.kit().words("busted");
    }
    m.left -= time.delta_secs();
    vis.set_if_neq(if m.left > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_blink() {
        assert!(stars_lit(false, 0.3));
        assert!(stars_lit(true, 0.1) && !stars_lit(true, 0.3) && stars_lit(true, 0.6), "on, off, on again");
    }

    #[test]
    fn speedometer() {
        assert_eq!((dial_turn(0.0), dial_turn(DIAL_KMH / 2.0), dial_turn(500.0)), (-135.0, 0.0, 135.0));
        // no car goes off the scale
        let defs = Defs::load(crate::defs::DEFS_DIR).unwrap();
        let engine = &defs.garage["engine"];
        let top = defs.vehicles.keys().map(|v| defs.vehicles[v].handling.max_speed).fold(0.0, f32::max) + engine.prices.len() as f32 * engine.max_speed;
        assert!(top * KMH_PER_UNIT <= DIAL_KMH, "{} km/h", top * KMH_PER_UNIT);
        assert_eq!(kmh(3.5), 105);
        assert_eq!(kmh(-1.0), 30, "reversing reads positive");
        assert_eq!(money_text(0), "$ 0");
        assert_eq!(money_text(950), "$ 950");
        assert_eq!(money_text(1250), "$ 1,250");
        assert_eq!(money_text(1234567), "$ 1,234,567");
    }
}
