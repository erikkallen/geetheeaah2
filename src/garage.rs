//! Garages: stop the car you drive on a garage cell (`Surface::Garage`: the generator puts a few
//! on the island, the editor's G key or surface list marks more) and a menu opens to repair it
//! and buy upgrades with `Money`. Prices and what each level adds: assets/defs/garage.json.
//!
//! Keys: Up/Down choose, Enter buys, Esc closes (until you drive out and back in); driving out
//! closes it too.
//!
//! Runtime car properties: `CarUpgrades` (levels and paint) stays on the car entity as long as
//! it exists. The car's own numbers from assets/defs are kept in `StockCar` the first time it
//! visits a garage; `effective` is the one place that adds the upgrades to them, and
//! `apply_upgrades` writes the result into `Car::handling`, `VehicleDamage` and `Health`, so
//! driving and damage never need to know about upgrades.

use crate::AppState;
use crate::common::{Car, Driving, Health, InPlay, Money, Wanted};
use crate::damage::{Burning, VehicleDamage, Wreck};
use crate::defs::{Damage as DamageDef, Defs, GarageItem, Handling};
use crate::editor::MapRes;
use crate::hud::money_text;
use crate::map::Surface;
use crate::missions::Missions;
use crate::schedule::Stage;
use bevy::input::InputSystems;
use crate::style::{Kit, Look};
use bevy::prelude::*;
use std::collections::BTreeMap;

pub struct GaragePlugin;

impl Plugin for GaragePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GarageMenu>()
            .add_systems(OnEnter(AppState::Play), spawn_menu)
            // before toggle_play (Update) sees Esc, so closing the menu doesn't leave play mode
            .add_systems(PreUpdate, garage.after(InputSystems).run_if(in_state(AppState::Play)))
            .add_systems(Update, apply_upgrades.in_set(Stage::Input))
            .add_systems(Update, show_menu.in_set(Stage::Presentation));
    }
}

/// What a car has had done to it at a garage: upgrade levels and the paint (an index into the
/// respray colours, 0 = as it came). Stays on the car entity while it exists.
#[derive(Component, serde::Serialize, serde::Deserialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(default)]
pub struct CarUpgrades {
    pub engine: u8,
    pub brakes: u8,
    pub grip: u8,
    pub armour: u8,
    pub paint: u8,
}

/// The car's own numbers (from assets/defs), kept when it first gets `CarUpgrades`.
#[derive(Component, Clone, Copy, Debug)]
pub struct StockCar {
    pub handling: Handling,
    pub damage: DamageDef,
}

/// The menu's lines, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Repair,
    Engine,
    Brakes,
    Grip,
    Armour,
    Respray,
}

impl Item {
    pub const ALL: [Item; 6] = [Item::Repair, Item::Engine, Item::Brakes, Item::Grip, Item::Armour, Item::Respray];

    /// Its entry in assets/defs/garage.json.
    fn key(self) -> &'static str {
        ["repair", "engine", "brakes", "grip", "armour", "respray"][self as usize]
    }

    fn label(self) -> &'static str {
        ["Repair", "Engine", "Brakes", "Grip", "Armour", "Respray"][self as usize]
    }

    /// The upgrade level a car has; `None` for repair and respray, which have no levels.
    fn level(self, up: &mut CarUpgrades) -> Option<&mut u8> {
        match self {
            Item::Engine => Some(&mut up.engine),
            Item::Brakes => Some(&mut up.brakes),
            Item::Grip => Some(&mut up.grip),
            Item::Armour => Some(&mut up.armour),
            Item::Repair | Item::Respray => None,
        }
    }
}

/// In `Missions::unlocked` once Lola's friend at the garage knows you: half price.
const FRIEND: &str = "garage:lola";

fn friend(missions: &Option<Res<Missions>>) -> bool {
    missions.as_ref().is_some_and(|m| m.unlocked.contains(FRIEND))
}

/// Price of the next `item` for a car at upgrade `level` (`None`: no levels), half of it for a
/// `friend`, or why it can't be bought.
pub fn price(item: &GarageItem, level: Option<u8>, friend: bool) -> Result<u32, &'static str> {
    let full = match level {
        None => item.prices.first().copied().ok_or("not for sale"),
        Some(l) => item.prices.get(l as usize).copied().ok_or("top level"),
    };
    full.map(|p| if friend { p / 2 } else { p })
}

/// The one place a car's numbers are worked out: its own plus, per upgrade, the garage.json
/// numbers times its level.
pub fn effective(stock: &StockCar, up: &CarUpgrades, garage: &BTreeMap<String, GarageItem>) -> (Handling, DamageDef) {
    let (mut h, mut d) = (stock.handling, stock.damage);
    let mut up = *up;
    for item in Item::ALL {
        let (Some(&mut level), Some(g)) = (item.level(&mut up), garage.get(item.key())) else { continue };
        let n = level as f32;
        h.max_speed += g.max_speed * n;
        h.accel += g.accel * n;
        h.brake += g.brake * n;
        h.grip += g.grip * n;
        d.health += g.health * n;
    }
    (h, d)
}

/// The open menu: for which car, the chosen line and the last thing that happened.
#[derive(Resource, Default)]
pub struct GarageMenu {
    pub car: Option<Entity>,
    pub selected: usize,
    /// Closed with Esc: stays closed until the car leaves the garage.
    dismissed: bool,
    message: String,
}

#[derive(Component)]
pub struct GarageMenuPanel;

/// The menu's title line with the money.
#[derive(Component)]
pub struct GarageMenuText;

const MENU_KEYS: [KeyCode; 4] = [KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::Enter, KeyCode::Escape];

/// Opens the menu when the player's car is in a garage, takes the keys and sells things.
#[allow(clippy::too_many_arguments)]
fn garage(
    mut commands: Commands,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut held: Local<Vec<KeyCode>>,
    map: Res<MapRes>,
    driving: Res<Driving>,
    defs: Res<Defs>,
    mut menu: ResMut<GarageMenu>,
    mut money: ResMut<Money>,
    mut wanted: ResMut<Wanted>,
    missions: Option<Res<Missions>>,
    mut cars: Query<(&mut Car, &mut Health, &mut VehicleDamage, Option<&mut CarUpgrades>, Has<Burning>), Without<Wreck>>,
) {
    // keys that went down since last frame; not just_pressed, which misses keys a scenario
    // presses later in the frame
    let fresh: Vec<KeyCode> = MENU_KEYS.into_iter().filter(|&k| keys.pressed(k) && !held.contains(&k)).collect();
    *held = MENU_KEYS.into_iter().filter(|&k| keys.pressed(k)).collect();

    let Some((e, (mut car, mut health, mut vd, upgrades, burning))) = driving.0.and_then(|e| cars.get_mut(e).ok().map(|c| (e, c))) else {
        *menu = GarageMenu::default();
        return;
    };
    let h = car.handling;
    if map.map.surface_at(car.pos.x, car.pos.y, car.pos.z, h.height, h.step) != Some(Surface::Garage) {
        *menu = GarageMenu::default();
        return;
    }
    if menu.car != Some(e) {
        if !menu.dismissed {
            // driving in stops the car
            car.vel = Vec2::ZERO;
            *menu = GarageMenu { car: Some(e), ..default() };
            if upgrades.is_none() {
                commands.entity(e).insert((CarUpgrades::default(), StockCar { handling: car.handling, damage: vd.def() }));
            }
        }
        return;
    }
    let n = Item::ALL.len();
    // the menu has Up/Down: they choose, they don't drive (W/S still drive out). Taken away
    // from the car here, and forgotten as held, so pressing the same arrow again counts.
    for k in [KeyCode::ArrowUp, KeyCode::ArrowDown] {
        keys.reset(k);
        held.retain(|&h| h != k);
    }
    if fresh.contains(&KeyCode::Escape) {
        keys.clear_just_pressed(KeyCode::Escape);
        *menu = GarageMenu { dismissed: true, ..default() };
    } else if fresh.contains(&KeyCode::ArrowUp) {
        menu.selected = (menu.selected + n - 1) % n;
    } else if fresh.contains(&KeyCode::ArrowDown) {
        menu.selected = (menu.selected + 1) % n;
    } else if fresh.contains(&KeyCode::Enter) {
        let Some(mut up) = upgrades else { return };
        let item = Item::ALL[menu.selected];
        let Some(g) = defs.garage.get(item.key()) else {
            menu.message = format!("{} is not sold here", item.label());
            return;
        };
        let cost = match price(g, item.level(&mut up.to_owned()).copied(), friend(&missions)) {
            Ok(cost) if cost > money.0 => {
                menu.message = "Not enough money".into();
                return;
            }
            Ok(cost) => cost,
            Err(why) => {
                menu.message = format!("{}: {why}", item.label());
                return;
            }
        };
        match item {
            Item::Repair if health.hp >= health.max && !burning && vd.hits() == 0 => {
                menu.message = "Nothing to repair".into();
                return;
            }
            Item::Repair => {
                health.hp = health.max;
                vd.repair(&mut commands);
                commands.entity(e).remove::<Burning>();
            }
            Item::Respray => {
                up.paint = ((up.paint as usize + 1) % g.colours.len().max(1)) as u8;
                wanted.level = wanted.level.saturating_sub(g.wanted);
            }
            _ => *item.level(&mut up).unwrap() += 1,
        }
        money.0 -= cost;
        menu.message = format!("{} done", item.label());
    }
}

/// Upgrades changed: the car's numbers from its stock ones plus the upgrades, and its paint.
fn apply_upgrades(
    defs: Res<Defs>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cars: Query<(&CarUpgrades, &StockCar, &mut Car, &mut Health, &mut VehicleDamage, &MeshMaterial3d<StandardMaterial>), (Changed<CarUpgrades>, Without<Wreck>)>,
) {
    for (up, stock, mut car, mut health, mut vd, mat) in &mut cars {
        let (handling, damage) = effective(stock, up, &defs.garage);
        car.handling = handling;
        // more maximum health comes with as much more health
        health.hp = (health.hp + damage.health - health.max).max(1.0);
        health.max = damage.health;
        vd.set_def(damage);
        let colours = defs.garage.get("respray").map_or(&[][..], |g| &g.colours[..]);
        let tint = colours.get(up.paint as usize).map_or(Color::WHITE, |&[r, g, b]| Color::srgb(r, g, b));
        if let Some(mut m) = materials.get_mut(&mat.0) {
            m.base_color = tint;
        }
    }
}

const MENU_TEXT: f32 = 24.0;
const SELECTED: Color = Color::srgb(1.0, 0.85, 0.1);

fn label(kit: &Kit, marker: impl Bundle) -> impl Bundle {
    (marker, Text::new(""), kit.body(MENU_TEXT), TextColor(Color::WHITE))
}

fn spawn_menu(mut commands: Commands, look: Look, mut menu: ResMut<GarageMenu>) {
    let kit = look.kit();
    *menu = GarageMenu::default();
    let centre = commands
        .spawn((
            InPlay,
            // left of the middle, so the car (in the middle of the screen) stays in sight
            Node { position_type: PositionType::Absolute, height: percent(100.0), left: px(12.0), padding: UiRect::top(px(crate::hud::STATUS_BOTTOM)), align_items: AlignItems::Center, ..default() },
        ))
        .id();
    let panel = commands
        .spawn((
            GarageMenuPanel,
            kit.panel(Node { flex_direction: FlexDirection::Column, row_gap: px(10.0), padding: UiRect::all(px(20.0)), ..default() }, crate::style::PINK),
            Visibility::Hidden,
            ChildOf(centre),
        ))
        .id();
    commands.spawn((GarageMenuText, Text::new(""), kit.label(MENU_TEXT), ChildOf(panel)));
    commands.spawn((kit.checkers(false), ChildOf(panel)));
    // a line per item: name, level or state, price; a grid keeps the columns lined up
    let grid = commands
        .spawn((Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::auto(3), column_gap: px(24.0), row_gap: px(2.0), ..default() }, ChildOf(panel)))
        .id();
    for row in 0..Item::ALL.len() {
        for col in 0..3 {
            commands.spawn((label(&kit, MenuCell(row, col)), ChildOf(grid)));
        }
    }
    commands.spawn((label(&kit, MenuFooter), ChildOf(panel)));
}

/// A cell of the item grid: (row = item, column).
#[derive(Component)]
pub struct MenuCell(usize, usize);

/// The last message and the keys, under the grid.
#[derive(Component)]
pub struct MenuFooter;

/// Fills in the menu: money, a line per item with its level and price, the chosen one lit.
#[allow(clippy::type_complexity)]
fn show_menu(
    menu: Res<GarageMenu>,
    money: Res<Money>,
    defs: Res<Defs>,
    missions: Option<Res<Missions>>,
    cars: Query<(&Health, Option<&CarUpgrades>)>,
    mut panel: Query<&mut Visibility, With<GarageMenuPanel>>,
    mut texts: Query<(&mut Text, &mut TextColor, Option<&MenuCell>, Has<GarageMenuText>), Or<(With<MenuCell>, With<GarageMenuText>, With<MenuFooter>)>>,
) {
    let Ok(mut vis) = panel.single_mut() else { return };
    let Some((health, up)) = menu.car.and_then(|e| cars.get(e).ok()) else {
        *vis = Visibility::Hidden;
        return;
    };
    *vis = Visibility::Inherited;
    let mut up = up.copied().unwrap_or_default();
    for (mut text, mut colour, cell, header) in &mut texts {
        let new = match cell {
            Some(&MenuCell(row, col)) => {
                let item = Item::ALL[row];
                let g = defs.garage.get(item.key());
                let level = item.level(&mut up).copied();
                colour.0 = if row == menu.selected { SELECTED } else { Color::WHITE };
                match (col, item, level) {
                    (0, ..) => format!("{} {}", if row == menu.selected { ">" } else { " " }, item.label()),
                    (1, Item::Repair, _) => format!("health {:.0}/{:.0}", health.hp.max(0.0), health.max),
                    (1, Item::Respray, _) => format!("wanted -{}", g.map_or(0, |g| g.wanted)),
                    (1, _, Some(l)) => format!("level {l}/{}", g.map_or(0, |g| g.prices.len())),
                    _ => g.map_or("not sold here".into(), |g| price(g, level, friend(&missions)).map_or_else(|why| why.to_string(), money_text)),
                }
            }
            None if header => format!("GARAGE   {}{}", money_text(money.0), if friend(&missions) { "   half price for Lola's friends" } else { "" }),
            None => format!("{}\nUp/Down choose   Enter buy   Esc close", menu.message),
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

    fn stock(defs: &Defs) -> StockCar {
        let car = defs.vehicle("car_red");
        StockCar { handling: car.handling, damage: car.damage }
    }

    #[test]
    fn upgrades_add_to_the_stock_numbers() {
        let defs = Defs::load(DEFS_DIR).unwrap();
        let s = stock(&defs);
        let (h, d) = effective(&s, &CarUpgrades::default(), &defs.garage);
        assert_eq!((h.max_speed, h.accel, d.health), (s.handling.max_speed, s.handling.accel, s.damage.health), "no upgrades: stock");
        let up = CarUpgrades { engine: 2, armour: 1, paint: 3, ..default() };
        let (h, d) = effective(&s, &up, &defs.garage);
        let (engine, armour) = (&defs.garage["engine"], &defs.garage["armour"]);
        assert_eq!(h.max_speed, s.handling.max_speed + 2.0 * engine.max_speed);
        assert_eq!(h.accel, s.handling.accel + 2.0 * engine.accel);
        assert_eq!(h.brake, s.handling.brake, "brakes not upgraded");
        assert_eq!(d.health, s.damage.health + armour.health);
    }

    #[test]
    fn prices_per_level_up_to_the_top() {
        let defs = Defs::load(DEFS_DIR).unwrap();
        let engine = &defs.garage["engine"];
        assert_eq!(price(engine, Some(0), false), Ok(engine.prices[0]));
        assert_eq!(price(engine, Some(1), false), Ok(engine.prices[1]));
        assert_eq!(price(engine, Some(1), true), Ok(engine.prices[1] / 2), "Lola's friends pay half");
        assert_eq!(price(engine, Some(engine.prices.len() as u8), true), Err("top level"));
        let repair = &defs.garage["repair"];
        assert_eq!(price(repair, None, false), Ok(repair.prices[0]), "repairs never run out");
        assert!(defs.garage["respray"].wanted > 0 && defs.garage["respray"].colours.len() > 1);
    }
}
