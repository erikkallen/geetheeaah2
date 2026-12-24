//! Shops on foot: a hospital (health, armour), a gun shop (guns and ammo into the weapon bar)
//! and a clothes shop (a new shirt or cap, which also takes a wanted star off). Each is a floor
//! sign (map object, tools/gen_map.py puts one in the room of a city building); standing on it
//! opens its menu. Keys like the garage's: Up/Down choose, Enter buys, Esc closes (until you
//! step off and on again). Clothes first ask for the colour (the character screen's lists):
//! Enter on "New shirt" lists the shirts, Enter buys the one chosen, Esc goes back. What each
//! shop sells and for how much: assets/defs/shops.json.
//!
//! Better guns are only on sale once their `unlock` is in `Missions::unlocked`. After WASTED the
//! player wakes up at the shop with a `respawn_fee` (the hospital) and pays it, as far as their
//! money goes. After BUSTED they are let go outside the police station's door, for free
//! (`police::station`; at the hospital on a map without one); police.rs takes the weapon and the
//! stars. The station's front desk is a shop too: it takes money to drop a wanted star, but the
//! officer at the desk sees whoever walks in (police.rs).

use crate::AppState;
use crate::character::{CAPS, PlayerLook, Rgb, SHIRTS};
use crate::common::{Armor, Driving, Health, InPlay, Money, Player, Wanted};
use crate::defs::Defs;
use crate::editor::MapRes;
use crate::events::{Busted, Died};
use crate::hud::money_text;
use crate::missions::Missions;
use crate::pickups::ARMOR_MAX;
use crate::schedule::Stage;
use crate::weapons::WeaponBar;
use bevy::input::InputSystems;
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub const SHOPS_FILE: &str = "assets/defs/shops.json";
/// Stand this close to a sign (centre to centre) for its menu.
const REACH: f32 = 0.25;
/// Signs more than this far above or below the player (another level) don't count.
const LEVEL_REACH: f32 = 0.6;

pub struct ShopsPlugin;

impl Plugin for ShopsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ShopDefs::load(SHOPS_FILE).unwrap_or_else(|e| panic!("{e}")))
            .init_resource::<ShopMenu>()
            .add_systems(OnEnter(AppState::Play), spawn_menu)
            // before toggle_play (Update) sees Esc, so closing the menu doesn't leave play mode
            .add_systems(PreUpdate, shop.after(InputSystems).run_if(in_state(AppState::Play)))
            // after player.rs / police.rs have put the player at the start spot (Stage::Deaths)
            .add_systems(Update, wake_up.in_set(Stage::Effects))
            .add_systems(Update, show_menu.in_set(Stage::Presentation));
    }
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Health,
    Armour,
    /// The gun `weapon` (assets/defs weapons) with its usual ammo.
    Gun,
    /// `amount` more ammo for gun `weapon`, if carried.
    Ammo,
    /// A shirt or cap in the colour picked (`PlayerLook`).
    Shirt,
    Cap,
    /// `wanted` stars fewer (the police desk); not sold while not wanted.
    Pardon,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ShopItem {
    pub name: String,
    pub kind: Kind,
    pub price: u32,
    #[serde(default)]
    pub amount: f32,
    #[serde(default)]
    pub weapon: String,
    /// Wanted stars it takes off (clothes).
    #[serde(default)]
    pub wanted: u32,
    /// Only on sale once this is in `Missions::unlocked`.
    #[serde(default)]
    pub unlock: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ShopDef {
    /// The map object (floor sign) that is this shop.
    pub sprite: String,
    pub title: String,
    /// After WASTED the player wakes up here and pays this.
    #[serde(default)]
    pub respawn_fee: Option<u32>,
    pub items: Vec<ShopItem>,
}

impl ShopDef {
    /// What's on sale with these unlocks.
    pub fn on_sale(&self, unlocked: &BTreeSet<String>) -> Vec<&ShopItem> {
        self.items.iter().filter(|i| i.unlock.as_ref().is_none_or(|u| unlocked.contains(u))).collect()
    }
}

#[derive(Resource, Debug)]
pub struct ShopDefs(pub BTreeMap<String, ShopDef>);

impl ShopDefs {
    pub fn load(file: &str) -> Result<ShopDefs, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_value(doc["shops"].clone()).map(ShopDefs).map_err(|e| format!("{file}: shops: {e}"))
    }

    /// The hospital's sign on `map` nearest `near` (the shop with a `respawn_fee`) and that fee.
    pub fn hospital(&self, map: &crate::map::Map, near: Vec3) -> Option<(Vec3, u32)> {
        let all = map.objects.iter().filter_map(|o| Some((Vec3::from(o.pos), self.by_sprite(&o.sprite)?.respawn_fee?)));
        all.min_by(|a, b| a.0.distance_squared(near).total_cmp(&b.0.distance_squared(near)))
    }

    fn by_sprite(&self, sprite: &str) -> Option<&ShopDef> {
        self.0.values().find(|s| s.sprite == sprite)
    }
}

/// What a purchase can change.
#[derive(Clone, Debug)]
pub struct Buyer {
    pub money: u32,
    pub health: Health,
    pub armor: Armor,
    pub bar: WeaponBar,
    pub look: PlayerLook,
    pub wanted: u32,
    /// The colour picked for clothes: an index into `colours(kind)`.
    pub colour: usize,
}

/// The colours clothes of `kind` come in (the character screen's), name and colour; None: no cap.
pub fn colours(kind: Kind) -> Vec<(&'static str, Option<Rgb>)> {
    match kind {
        Kind::Shirt => SHIRTS.iter().map(|&(n, c)| (n, Some(c))).collect(),
        Kind::Cap => CAPS.to_vec(),
        _ => Vec::new(),
    }
}

/// Buys `item` for `b`: pays and gets it, or changes nothing and says why not.
pub fn buy(item: &ShopItem, defs: &Defs, b: &mut Buyer) -> Result<(), &'static str> {
    if item.price > b.money {
        return Err("Not enough money");
    }
    let carried = b.bar.guns.iter().any(|g| g.kind == item.weapon);
    match item.kind {
        Kind::Health if b.health.hp >= b.health.max => return Err("You're fine"),
        Kind::Health => b.health.hp = (b.health.hp + item.amount).min(b.health.max),
        Kind::Armour if b.armor.points >= b.armor.max => return Err("Armour is full"),
        Kind::Armour => b.armor.points = (b.armor.points + item.amount).min(b.armor.max),
        Kind::Gun if carried => return Err("You have one: buy ammo"),
        Kind::Gun => {
            let w = defs.weapons.get(&item.weapon).ok_or("Not sold here")?;
            b.bar.add(&item.weapon, w.ammo);
        }
        Kind::Ammo if !carried => return Err("No gun for it"),
        Kind::Ammo => _ = b.bar.add(&item.weapon, item.amount as u32),
        Kind::Shirt | Kind::Cap if b.colour >= colours(item.kind).len() => return Err("No such colour"),
        Kind::Shirt | Kind::Cap => {
            *(if item.kind == Kind::Shirt { &mut b.look.shirt } else { &mut b.look.cap }) = b.colour;
            b.wanted = b.wanted.saturating_sub(item.wanted);
        }
        Kind::Pardon if b.wanted == 0 => return Err("You're not wanted"),
        Kind::Pardon => b.wanted = b.wanted.saturating_sub(item.wanted),
    }
    b.money -= item.price;
    Ok(())
}

/// What waking up in hospital costs with `money`: the fee, or all of it if that's less.
pub fn respawn_fee(money: u32, fee: u32) -> u32 {
    money.min(fee)
}

/// The open menu: the sign (index into `Map::objects`), the chosen line, the last message.
#[derive(Resource, Default)]
pub struct ShopMenu {
    pub sign: Option<usize>,
    pub selected: usize,
    /// Choosing the colour of clothes item `n` (of `on_sale`); `selected` is the colour.
    pub picking: Option<usize>,
    /// Closed with Esc (or woke up here): stays closed until the player steps off the sign.
    dismissed: bool,
    pub message: String,
}

pub(crate) const MENU_KEYS: [KeyCode; 4] = [KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::Enter, KeyCode::Escape];

/// The sign the player at `p` stands on, and its shop.
fn sign_at<'a>(map: &MapRes, shops: &'a ShopDefs, p: Vec3) -> Option<(usize, &'a ShopDef)> {
    map.map.objects.iter().enumerate().find_map(|(i, o)| {
        let at = Vec3::from(o.pos);
        let near = at.xz().distance(p.xz()) <= REACH && (at.y - p.y).abs() <= LEVEL_REACH;
        near.then(|| shops.by_sprite(&o.sprite).map(|s| (i, s))).flatten()
    })
}

/// Opens the menu when the player stands on a sign, takes the keys and sells things.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn shop(
    mut commands: Commands,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut held: Local<Vec<KeyCode>>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    (defs, shops, missions): (Res<Defs>, Res<ShopDefs>, Res<Missions>),
    mut menu: ResMut<ShopMenu>,
    (mut money, mut wanted, mut look): (ResMut<Money>, ResMut<Wanted>, ResMut<PlayerLook>),
    mut player: Query<(Entity, &Player, &mut Health, Option<&Armor>, Option<&WeaponBar>)>,
) {
    let fresh: Vec<KeyCode> = MENU_KEYS.into_iter().filter(|&k| keys.pressed(k) && !held.contains(&k)).collect();
    *held = MENU_KEYS.into_iter().filter(|&k| keys.pressed(k)).collect();
    let Ok((e, p, mut health, armor, bar)) = player.single_mut() else { return };
    let here = if driving.0.is_none() { sign_at(&map, &shops, p.pos) } else { None };
    let Some((sign, def)) = here else {
        *menu = ShopMenu::default();
        return;
    };
    if menu.sign != Some(sign) {
        if !menu.dismissed {
            *menu = ShopMenu { sign: Some(sign), ..default() };
        }
        return;
    }
    // Up/Down choose here, they don't walk
    for k in [KeyCode::ArrowUp, KeyCode::ArrowDown] {
        keys.reset(k);
        held.retain(|&h| h != k);
    }
    let items = def.on_sale(&missions.unlocked);
    let n = items.len().max(1);
    let n = match menu.picking.and_then(|i| items.get(i)) {
        Some(i) => colours(i.kind).len(),
        None => n,
    };
    if fresh.contains(&KeyCode::Escape) {
        keys.clear_just_pressed(KeyCode::Escape);
        match menu.picking.take() {
            Some(i) => menu.selected = i,
            None => *menu = ShopMenu { dismissed: true, ..default() },
        }
    } else if fresh.contains(&KeyCode::ArrowUp) {
        menu.selected = (menu.selected + n - 1) % n;
    } else if fresh.contains(&KeyCode::ArrowDown) {
        menu.selected = (menu.selected + 1) % n;
    } else if fresh.contains(&KeyCode::Enter) {
        let Some(&item) = items.get(menu.picking.unwrap_or(menu.selected)) else { return };
        if menu.picking.is_none() && matches!(item.kind, Kind::Shirt | Kind::Cap) {
            // clothes: first the colour, starting at the one worn
            menu.picking = Some(menu.selected);
            menu.selected = if item.kind == Kind::Shirt { look.shirt } else { look.cap };
            return;
        }
        let colour = menu.selected;
        if let Some(i) = menu.picking.take() {
            menu.selected = i;
        }
        let mut b = Buyer {
            money: money.0,
            health: *health,
            armor: armor.copied().unwrap_or(Armor { points: 0.0, max: ARMOR_MAX }),
            bar: bar.cloned().unwrap_or_default(),
            look: look.clone(),
            wanted: wanted.level,
            colour,
        };
        match buy(item, &defs, &mut b) {
            Err(why) => menu.message = why.into(),
            Ok(()) => {
                money.0 = b.money;
                *health = b.health;
                wanted.level = b.wanted;
                if *look != b.look {
                    *look = b.look;
                }
                match item.kind {
                    Kind::Armour => _ = commands.entity(e).insert(b.armor),
                    Kind::Gun | Kind::Ammo => _ = commands.entity(e).insert(b.bar),
                    _ => {}
                }
                menu.message = format!("{} bought", item.name);
            }
        }
    }
}

/// WASTED: wake up at the hospital (the shop with a `respawn_fee`) and pay for it. BUSTED: let go
/// outside the police station, free (at the hospital on a map without a station).
fn wake_up(
    mut died: MessageReader<Died>,
    mut busted: MessageReader<Busted>,
    map: Res<MapRes>,
    shops: Res<ShopDefs>,
    mut money: ResMut<Money>,
    mut menu: ResMut<ShopMenu>,
    mut player: Query<(Entity, &mut Player)>,
) {
    let Ok((e, mut p)) = player.single_mut() else { return };
    let wasted = died.read().any(|d| d.entity == e);
    let busted = busted.read().any(|b| b.player == e);
    if !wasted && !busted {
        return;
    }
    let station = crate::police::station(&map.map, p.pos).filter(|_| !wasted).map(|(desk, out)| desk + out * 2.0);
    let hospital = shops.hospital(&map.map, p.pos);
    let Some(at) = station.or(hospital.map(|h| h.0)) else { return };
    p.pos = at;
    p.vy = 0.0;
    if let (true, Some((_, fee))) = (wasted, hospital) {
        money.0 -= respawn_fee(money.0, fee);
    }
    // no menu popping up on waking on the hospital's sign: step off and on again for it
    *menu = ShopMenu { dismissed: station.is_none(), ..default() };
}

const MENU_TEXT: f32 = 24.0;
const SELECTED: Color = Color::srgb(1.0, 0.85, 0.1);
/// Grid rows: the most items a shop has.
const ROWS: usize = 8;

#[derive(Component)]
pub struct ShopMenuPanel;

/// A text of the menu: the title line, a cell of the item grid (row, column) or the footer.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum MenuText {
    Title,
    Cell(usize, usize),
    Footer,
}

fn spawn_menu(mut commands: Commands, look: crate::style::Look, mut menu: ResMut<ShopMenu>) {
    let kit = look.kit();
    *menu = ShopMenu::default();
    let text = |t: MenuText| (t, Text::new(""), kit.body(MENU_TEXT), TextColor(Color::WHITE));
    let centre = commands
        .spawn((InPlay, Node { position_type: PositionType::Absolute, height: percent(100.0), left: px(12.0), padding: UiRect::top(px(crate::hud::STATUS_BOTTOM)), align_items: AlignItems::Center, ..default() }))
        .id();
    let panel = commands
        .spawn((
            ShopMenuPanel,
            kit.panel(Node { flex_direction: FlexDirection::Column, row_gap: px(10.0), padding: UiRect::all(px(20.0)), ..default() }, crate::style::PINK),
            Visibility::Hidden,
            ChildOf(centre),
        ))
        .id();
    commands.spawn((MenuText::Title, Text::new(""), kit.label(MENU_TEXT), ChildOf(panel)));
    commands.spawn((kit.checkers(false), ChildOf(panel)));
    let grid = commands
        .spawn((Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::auto(2), column_gap: px(24.0), row_gap: px(2.0), ..default() }, ChildOf(panel)))
        .id();
    for row in 0..ROWS {
        for col in 0..2 {
            commands.spawn((text(MenuText::Cell(row, col)), ChildOf(grid)));
        }
    }
    commands.spawn((text(MenuText::Footer), ChildOf(panel)));
}

/// Fills in the menu: the shop and the money, a line per item with its price, the chosen one lit;
/// while picking a colour, a line per colour (in that colour) with the item's price.
fn show_menu(
    menu: Res<ShopMenu>,
    money: Res<Money>,
    map: Res<MapRes>,
    shops: Res<ShopDefs>,
    missions: Res<Missions>,
    mut panel: Query<&mut Visibility, With<ShopMenuPanel>>,
    mut texts: Query<(&mut Text, &mut TextColor, &MenuText)>,
) {
    let Ok(mut vis) = panel.single_mut() else { return };
    let Some(def) = menu.sign.and_then(|i| map.map.objects.get(i)).and_then(|o| shops.by_sprite(&o.sprite)) else {
        *vis = Visibility::Hidden;
        return;
    };
    *vis = Visibility::Inherited;
    let items = def.on_sale(&missions.unlocked);
    let picking = menu.picking.and_then(|i| items.get(i));
    // (name, price, colour) per line
    let lines: Vec<(&str, u32, Option<Color>)> = match picking {
        Some(item) => colours(item.kind).into_iter().map(|(n, c)| (n, item.price, c.map(|[r, g, b]| Color::srgb_u8(r, g, b)))).collect(),
        None => items.iter().map(|i| (i.name.as_str(), i.price, None)).collect(),
    };
    for (mut text, mut colour, &which) in &mut texts {
        let new = match which {
            MenuText::Title => match picking {
                Some(item) => format!("{}: {}   {}", def.title, item.name, money_text(money.0)),
                None => format!("{}   {}", def.title, money_text(money.0)),
            },
            MenuText::Footer if picking.is_some() => format!("{}\nUp/Down colour   Enter buy   Esc back", menu.message),
            MenuText::Footer => format!("{}\nUp/Down choose   Enter buy   Esc close", menu.message),
            MenuText::Cell(row, col) => {
                let line = lines.get(row);
                colour.0 = match line {
                    Some((_, _, Some(c))) if col == 0 => *c,
                    _ if row == menu.selected => SELECTED,
                    _ => Color::WHITE,
                };
                match (line, col) {
                    (None, _) => String::new(),
                    (Some((name, ..)), 0) => format!("{} {}", if row == menu.selected { ">" } else { " " }, name),
                    (Some((_, price, _)), _) => money_text(*price),
                }
            }
        };
        if text.0 != new {
            text.0 = new;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::DEFS_DIR;

    fn buyer(money: u32) -> Buyer {
        Buyer {
            money,
            health: Health { hp: 40.0, max: 100.0 },
            armor: Armor { points: 0.0, max: ARMOR_MAX },
            bar: WeaponBar::default(),
            look: PlayerLook::default(),
            wanted: 3,
            colour: 0,
        }
    }

    fn item<'a>(shops: &'a ShopDefs, shop: &str, name: &str) -> &'a ShopItem {
        shops.0[shop].items.iter().find(|i| i.name == name).unwrap()
    }

    #[test]
    fn every_shop_loads_with_a_preset_and_real_guns() {
        let (shops, defs) = (ShopDefs::load(SHOPS_FILE).unwrap(), Defs::load(DEFS_DIR).unwrap());
        for (name, s) in &shops.0 {
            assert!(defs.object(&s.sprite).is_some(), "{name}: no editor preset for {}", s.sprite);
            assert!(!s.items.is_empty() && s.items.len() <= ROWS, "{name}: {} items", s.items.len());
            for i in s.items.iter().filter(|i| matches!(i.kind, Kind::Gun | Kind::Ammo)) {
                assert!(defs.weapons.contains_key(&i.weapon), "{name}: {} sells unknown {}", i.name, i.weapon);
            }
        }
        assert_eq!(shops.0.values().filter(|s| s.respawn_fee.is_some()).count(), 1, "one hospital");
    }

    #[test]
    fn health_and_armour_cost_money_up_to_full() {
        let (shops, defs) = (ShopDefs::load(SHOPS_FILE).unwrap(), Defs::load(DEFS_DIR).unwrap());
        let health = item(&shops, "hospital", "Health");
        let mut b = buyer(health.price);
        assert_eq!(buy(health, &defs, &mut b), Ok(()));
        assert_eq!((b.money, b.health.hp), (0, 100.0));
        b.money = 10_000;
        assert_eq!(buy(health, &defs, &mut b), Err("You're fine"), "full health: nothing to buy");
        assert_eq!(b.money, 10_000, "and nothing paid");
        let armour = item(&shops, "hospital", "Armour");
        assert_eq!(buy(armour, &defs, &mut buyer(armour.price - 1)), Err("Not enough money"));
        assert_eq!(buy(armour, &defs, &mut b), Ok(()));
        assert_eq!((b.armor.points, b.money), (ARMOR_MAX, 10_000 - armour.price));
        assert_eq!(buy(armour, &defs, &mut b), Err("Armour is full"));
    }

    #[test]
    fn guns_then_ammo_into_the_bar() {
        let (shops, defs) = (ShopDefs::load(SHOPS_FILE).unwrap(), Defs::load(DEFS_DIR).unwrap());
        let (pistol, ammo) = (item(&shops, "guns", "Pistol"), item(&shops, "guns", "Pistol ammo"));
        let mut b = buyer(10_000);
        assert_eq!(buy(ammo, &defs, &mut b), Err("No gun for it"));
        assert_eq!(buy(pistol, &defs, &mut b), Ok(()));
        assert_eq!(b.bar.held().map(|w| (w.kind.as_str(), w.ammo)), Some(("pistol", defs.weapons["pistol"].ammo)), "in hand");
        assert_eq!(buy(pistol, &defs, &mut b), Err("You have one: buy ammo"));
        assert_eq!(buy(ammo, &defs, &mut b), Ok(()));
        assert_eq!(b.bar.guns[0].ammo, defs.weapons["pistol"].ammo + ammo.amount as u32);
        assert_eq!(b.money, 10_000 - pistol.price - ammo.price);
    }

    #[test]
    fn the_shotgun_is_on_sale_after_jakes_mission() {
        let shops = ShopDefs::load(SHOPS_FILE).unwrap();
        let names = |unlocked: &BTreeSet<String>| shops.0["guns"].on_sale(unlocked).iter().map(|i| i.name.clone()).collect::<Vec<_>>();
        let before = names(&BTreeSet::new());
        assert!(before.contains(&"Pistol".to_string()) && !before.iter().any(|n| n.starts_with("Shotgun")), "{before:?}");
        let after = names(&BTreeSet::from(["gunshop:shotgun".to_string()]));
        assert!(after.contains(&"Shotgun".to_string()) && after.len() == before.len() + 2, "{after:?}");
    }

    #[test]
    fn new_clothes_change_the_look_and_lose_a_star() {
        let (shops, defs) = (ShopDefs::load(SHOPS_FILE).unwrap(), Defs::load(DEFS_DIR).unwrap());
        let shirt = item(&shops, "clothes", "New shirt");
        let mut b = buyer(shirt.price);
        b.wanted = 1;
        b.colour = 3;
        assert_eq!(buy(shirt, &defs, &mut b), Ok(()));
        assert_eq!(b.look.shirt, 3, "the colour picked");
        assert_eq!((b.wanted, b.money), (0, 0));
        assert_eq!(buy(shirt, &defs, &mut b), Err("Not enough money"));
        let mut b = buyer(1000);
        b.wanted = 0;
        assert_eq!(buy(item(&shops, "clothes", "New cap"), &defs, &mut b), Ok(()), "not wanted: still a new cap");
        assert_eq!(b.wanted, 0);
        b.colour = CAPS.len();
        assert_eq!(buy(item(&shops, "clothes", "New cap"), &defs, &mut b), Err("No such colour"));
        assert_eq!(colours(Kind::Shirt).len(), SHIRTS.len());
        assert_eq!(colours(Kind::Cap)[0], ("none", None));
    }

    #[test]
    fn the_hospital_bill_takes_what_there_is() {
        assert_eq!(respawn_fee(1000, 250), 250);
        assert_eq!(respawn_fee(100, 250), 100);
        assert_eq!(respawn_fee(0, 250), 0);
    }
}

/// Headless: the shops and core plugins in a `MinimalPlugins` app on a tiny map with a hospital
/// and a gun shop sign; walking onto a sign and buying with the keys, waking up in hospital.
#[cfg(test)]
mod app_tests {
    use super::*;
    use crate::map::{Block, FULL, Object, Surface, Tile};
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    const HOSPITAL: Vec3 = Vec3::new(2.5, 1.0, 2.5);
    const GUNS: Vec3 = Vec3::new(6.5, 1.0, 2.5);
    const AWAY: Vec3 = Vec3::new(4.5, 1.0, 6.5);
    const CLOTHES: Vec3 = Vec3::new(6.5, 1.0, 6.5);
    /// The police desk, in a room open to the south (walls on the other three sides).
    const DESK: Vec3 = Vec3::new(4.5, 1.0, 4.5);

    fn sign(at: Vec3, sprite: &str) -> Object {
        Object { pos: at.to_array(), angle: 0.0, sprite: sprite.into(), size: [0.4, 0.4], lift: 0.02, radius: 0.0, trunk: 0.0 }
    }

    fn app() -> (App, Entity) {
        let mut map = crate::map::Map::default();
        for x in 0..9 {
            for z in 0..9 {
                map.blocks.insert([x, 0, z], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Ground, flow: 0 });
            }
        }
        for [x, z] in [[4, 3], [3, 4], [5, 4]] {
            map.blocks.insert([x, 1, z], Block { corners: [FULL; 4], faces: [Some(Tile::default()); 5], collides: true, surface: Surface::Ground, flow: 0 });
        }
        map.objects = vec![sign(HOSPITAL, "shop_hospital"), sign(GUNS, "shop_guns"), sign(CLOTHES, "shop_clothes"), sign(DESK, crate::police::STATION_SIGN)];
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_state::<AppState>()
            .insert_resource(Defs::load(crate::defs::DEFS_DIR).unwrap())
            .insert_resource(MapRes { map, generation: 0 })
            .init_resource::<PlayerLook>()
            .init_resource::<Missions>()
            .add_plugins((crate::schedule::CorePlugin, ShopsPlugin));
        app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Play);
        let player = app.world_mut().spawn((Player { pos: AWAY, heading: 0.0, vy: 0.0 }, Health { hp: 30.0, max: 100.0 })).id();
        app.update();
        app.update();
        (app, player)
    }

    fn walk_to(app: &mut App, player: Entity, at: Vec3) {
        app.world_mut().get_mut::<Player>(player).unwrap().pos = at;
        app.update();
    }

    /// Presses `key` for a frame and lets go.
    fn tap(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
        app.update();
    }

    fn money(app: &App) -> u32 {
        app.world().resource::<Money>().0
    }

    #[test]
    fn walk_in_and_buy() {
        let (mut app, player) = app();
        app.world_mut().resource_mut::<Money>().0 = 5000;
        assert_eq!(app.world().resource::<ShopMenu>().sign, None);
        walk_to(&mut app, player, HOSPITAL + Vec3::X * 0.1);
        assert_eq!(app.world().resource::<ShopMenu>().sign, Some(0), "on the hospital sign: its menu");
        tap(&mut app, KeyCode::Enter); // the first line: health
        let price = app.world().resource::<ShopDefs>().0["hospital"].items[0].price;
        assert_eq!(money(&app), 5000 - price);
        assert_eq!(app.world().get::<Health>(player).unwrap().hp, 100.0);
        tap(&mut app, KeyCode::Enter);
        assert_eq!(money(&app), 5000 - price, "healthy: nothing more to pay");
        assert_eq!(app.world().resource::<ShopMenu>().message, "You're fine");

        // the gun shop: down to the SMG (the third line), Enter
        walk_to(&mut app, player, GUNS);
        tap(&mut app, KeyCode::ArrowDown);
        tap(&mut app, KeyCode::ArrowDown);
        assert!(!app.world().resource::<ButtonInput<KeyCode>>().pressed(KeyCode::ArrowDown), "the menu takes the arrows from walking");
        tap(&mut app, KeyCode::Enter);
        let bar = app.world().get::<WeaponBar>(player).expect("a weapon bar");
        assert_eq!(bar.held().map(|w| w.kind.as_str()), Some("smg"));
        let smg = app.world().resource::<ShopDefs>().0["guns"].items[2].price;
        assert_eq!(money(&app), 5000 - price - smg);

        // Esc closes it until you step off and on
        tap(&mut app, KeyCode::Escape);
        assert_eq!(app.world().resource::<ShopMenu>().sign, None);
        walk_to(&mut app, player, AWAY);
        walk_to(&mut app, player, GUNS);
        assert_eq!(app.world().resource::<ShopMenu>().sign, Some(1));
    }

    #[test]
    fn pick_a_shirt_colour_and_lose_a_star() {
        let (mut app, player) = app();
        app.world_mut().resource_mut::<Money>().0 = 1000;
        app.world_mut().resource_mut::<Wanted>().level = 2;
        walk_to(&mut app, player, CLOTHES);
        tap(&mut app, KeyCode::Enter); // "New shirt": the colours, at the one worn
        assert_eq!(app.world().resource::<ShopMenu>().picking, Some(0));
        assert_eq!(app.world().resource::<ShopMenu>().selected, PlayerLook::default().shirt);
        for _ in 0..3 {
            tap(&mut app, KeyCode::ArrowDown);
        }
        tap(&mut app, KeyCode::Enter);
        let price = app.world().resource::<ShopDefs>().0["clothes"].items[0].price;
        assert_eq!(app.world().resource::<PlayerLook>().shirt, PlayerLook::default().shirt + 3);
        assert_eq!((money(&app), app.world().resource::<Wanted>().level), (1000 - price, 1));
        assert_eq!(app.world().resource::<ShopMenu>().picking, None, "back to the list");
        // Esc while picking goes back to the list, not out of the shop
        tap(&mut app, KeyCode::Enter);
        tap(&mut app, KeyCode::Escape);
        let menu = app.world().resource::<ShopMenu>();
        assert_eq!((menu.sign, menu.picking), (Some(2), None));
    }

    #[test]
    fn busted_lets_you_go_outside_the_police_station_for_free() {
        let (mut app, player) = app();
        app.world_mut().resource_mut::<Money>().0 = 1000;
        app.world_mut().write_message(Busted { player });
        app.update();
        assert_eq!(app.world().get::<Player>(player).unwrap().pos, DESK + Vec3::Z * 2.0, "outside its door, on the open side");
        assert_eq!(money(&app), 1000, "no hospital bill");
        assert_eq!(app.world().resource::<ShopMenu>().sign, None, "no menu either");
        // the desk: a star off for money, nothing to pay off when not wanted
        app.world_mut().resource_mut::<Wanted>().level = 2;
        walk_to(&mut app, player, DESK);
        tap(&mut app, KeyCode::Enter);
        let price = app.world().resource::<ShopDefs>().0["police"].items[0].price;
        assert_eq!((money(&app), app.world().resource::<Wanted>().level), (1000 - price, 1));
        app.world_mut().resource_mut::<Wanted>().level = 0;
        tap(&mut app, KeyCode::Enter);
        assert_eq!(app.world().resource::<ShopMenu>().message, "You're not wanted");
    }

    #[test]
    fn wasted_wakes_up_in_hospital_and_pays() {
        let (mut app, player) = app();
        app.world_mut().resource_mut::<Money>().0 = 1000;
        app.world_mut().write_message(Died { entity: player, source: None, at: Vec3::ZERO });
        app.update();
        app.update();
        assert_eq!(app.world().get::<Player>(player).unwrap().pos, HOSPITAL);
        let fee = app.world().resource::<ShopDefs>().0["hospital"].respawn_fee.unwrap();
        assert_eq!(money(&app), 1000 - fee);
        assert_eq!(app.world().resource::<ShopMenu>().sign, None, "no menu on waking up");
    }
}
