//! Safehouses: front doors with a mat, for sale (assets/defs/homes.json, per level). Stand on the
//! mat and Enter buys it; from then on you save there (save.rs `visit_church`), and a car left in
//! its parking bay is there again after loading or coming back with the ferry, repaired.
//!
//! What you own is in `Missions::unlocked` ("home:<name>"), so it's saved like the rest of that;
//! the cars in the bays are in `Stored`, kept up to date while you play.

use crate::AppState;
use crate::alarms::Stolen;
use crate::common::{Car, Driver, Driving, Health, InPlay, Money, Player, Sinking};
use crate::damage::{VehicleDamage, Wreck};
use crate::editor::MapRes;
use crate::garage::{CarUpgrades, StockCar};
use crate::hud::money_text;
use crate::levels::Level;
use crate::map::CarSpawn;
use crate::missions::Missions;
use crate::parking::bay_at;
use crate::schedule::Stage;
use crate::sprite;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stand this close to the middle of the mat, on its level.
pub const REACH: f32 = 0.35;
const LEVEL_REACH: f32 = 0.6;
/// The mats' size (cells), and how far they are from the middle of the door's cell, to the door.
const MAT_SIZE: f32 = 0.42;
const TO_DOOR: f32 = 0.2;

pub struct HomesPlugin;

impl Plugin for HomesPlugin {
    fn build(&self, app: &mut App) {
        let defs: HomeDefs = crate::defs::settings(crate::defs::DEFS_DIR, "homes.json", "homes").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .init_resource::<Stored>()
            .add_systems(OnEnter(AppState::Play), spawn)
            // after save.rs has said what is stored
            .add_systems(Update, park.after(crate::save::restore).before(Stage::Input).run_if(in_state(AppState::Play)))
            .add_systems(Update, (buy, keep, mats).chain().in_set(Stage::Effects));
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Home {
    /// No two the same, in all levels together.
    pub name: String,
    pub price: u32,
    /// The middle of the cell in front of the door (x, z), and the way out of the door.
    door: [f32; 2],
    out: [f32; 2],
    /// In its parking bay, one of the map's.
    pub bay: [f32; 2],
}

impl Home {
    fn out(&self) -> Vec3 {
        Vec3::new(self.out[0], 0.0, self.out[1])
    }

    /// Where you stand after loading: off the mat, still on the sidewalk.
    pub fn outside(&self) -> Vec3 {
        self.mat() + self.out() * 0.6
    }

    pub fn mat(&self) -> Vec3 {
        Vec3::new(self.door[0], 1.0, self.door[1]) - self.out() * TO_DOOR
    }

    pub fn has(&self, at: Vec3) -> bool {
        at.xz().distance(self.mat().xz()) <= REACH && (at.y - self.mat().y).abs() <= LEVEL_REACH
    }

    pub fn owned(&self, missions: &Missions) -> bool {
        missions.unlocked.contains(&self.key())
    }

    pub fn key(&self) -> String {
        format!("home:{}", self.name)
    }
}

/// By level.
#[derive(Resource, Deserialize, Clone, Debug)]
pub struct HomeDefs(BTreeMap<String, Vec<Home>>);

impl HomeDefs {
    pub fn of(&self, level: &Level) -> &[Home] {
        self.0.get(&level.name).map_or(&[], |h| h)
    }
}

#[cfg(test)]
impl HomeDefs {
    /// Only this one, in the city.
    pub fn one(name: &str, price: u32, door: [f32; 2], out: [f32; 2], bay: [f32; 2]) -> HomeDefs {
        HomeDefs([("city".to_string(), vec![Home { name: name.into(), price, door, out, bay }])].into())
    }
}

/// A car in a safehouse's bay.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StoredCar {
    pub sprite: String,
    pub upgrades: CarUpgrades,
}

/// The cars in your safehouses, by the safehouse's name.
#[derive(Resource, Default, Clone, Debug)]
pub struct Stored(pub BTreeMap<String, StoredCar>);

/// The mat of the level's nth safehouse, and whether it shows that it's yours.
#[derive(Component)]
struct Mat {
    home: usize,
    owned: bool,
}

/// What a mat for sale says.
#[derive(Component)]
pub struct HomeText;

fn spawn(
    mut commands: Commands,
    (defs, level, assets): (Res<HomeDefs>, Res<Level>, Res<AssetServer>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    look: crate::style::Look,
) {
    for (home, h) in defs.of(&level).iter().enumerate() {
        commands.spawn((
            InPlay,
            Mat { home, owned: false },
            Mesh3d(meshes.add(sprite::quad(MAT_SIZE, MAT_SIZE, 0.0, 1.0))),
            MeshMaterial3d(materials.add(sprite::material(assets.load("textures/home_sale.png")))),
            sprite::transform(h.mat(), 0.0, 0.012),
        ));
    }
    commands.spawn((
        InPlay,
        DespawnOnExit(AppState::Play),
        GlobalZIndex(4),
        Node { position_type: PositionType::Absolute, top: percent(36.0), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(HomeText, Text::new(""), look.kit().label(28.0), look.kit().sign(), Visibility::Hidden)],
    ));
}

/// The stored cars back in their bays, once per game.
fn park(mut commands: Commands, new: Query<(), Added<Mat>>, (defs, level, map): (Res<HomeDefs>, Res<Level>, Res<MapRes>), stored: Res<Stored>, missions: Res<Missions>) {
    if new.is_empty() {
        return;
    }
    for h in defs.of(&level).iter().filter(|h| h.owned(&missions)) {
        let (Some(car), Some(bay)) = (stored.0.get(&h.name), bay_at(&map.map, h.bay.into())) else { continue };
        let e = crate::vehicles::spawn_car(&mut commands, CarSpawn { pos: bay.pos, angle: bay.angle, sprite: car.sprite.clone(), parked: true, driver: false });
        let upgrades = car.upgrades;
        commands.queue(move |world: &mut World| {
            let (car, damage) = (world.get::<Car>(e).unwrap(), world.get::<VehicleDamage>(e).unwrap());
            let stock = StockCar { handling: car.handling, damage: damage.def() };
            world.entity_mut(e).insert((Stolen, upgrades, stock));
        });
    }
}

/// On the mat of one for sale: what it costs, and Enter buys it.
fn buy(
    keys: Res<ButtonInput<KeyCode>>,
    (defs, level, driving): (Res<HomeDefs>, Res<Level>, Res<Driving>),
    player: Single<(&Player, &Health)>,
    (mut money, mut missions): (ResMut<Money>, ResMut<Missions>),
    mut text: Single<(&mut Text, &mut Visibility), With<HomeText>>,
) {
    let (p, health) = *player;
    let (text, vis) = &mut *text;
    let here = defs.of(&level).iter().find(|h| h.has(p.pos) && !h.owned(&missions)).filter(|_| driving.0.is_none() && health.hp > 0.0);
    vis.set_if_neq(if here.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some(home) = here else { return };
    let poor = money.0 < home.price;
    if keys.just_pressed(KeyCode::Enter) && !poor {
        money.0 -= home.price;
        missions.unlocked.insert(home.key());
        return;
    }
    let price = money_text(home.price).replace(' ', "");
    let line = format!("{}, {price}{}", home.name, if poor { ": you can't afford it" } else { ": Enter buys it" });
    if text.0 != line {
        text.0 = line;
    }
}

/// What stands in the bays of the ones you own.
#[allow(clippy::type_complexity)]
fn keep(
    (defs, level, map): (Res<HomeDefs>, Res<Level>, Res<MapRes>),
    (missions, driving): (Res<Missions>, Res<Driving>),
    mut stored: ResMut<Stored>,
    materials: Res<Assets<StandardMaterial>>,
    cars: Query<(Entity, &Car, &MeshMaterial3d<StandardMaterial>, Option<&CarUpgrades>), (Without<Wreck>, Without<Sinking>, Without<Driver>, Without<crate::police::Police>)>,
) {
    for h in defs.of(&level).iter().filter(|h| h.owned(&missions)) {
        let Some(bay) = bay_at(&map.map, h.bay.into()) else { continue };
        let car = cars.iter().find(|(e, c, ..)| driving.0 != Some(*e) && bay.covers(c.pos.xz())).and_then(|(_, _, m, up)| {
            // spawn_car names the texture after the sprite
            let path = materials.get(&m.0)?.base_color_texture.as_ref()?.path()?.path().file_stem()?.to_str()?.to_string();
            Some(StoredCar { sprite: path, upgrades: up.copied().unwrap_or_default() })
        });
        if stored.0.get(&h.name) != car.as_ref() {
            match car {
                Some(car) => stored.0.insert(h.name.clone(), car),
                None => stored.0.remove(&h.name),
            };
        }
    }
}

/// The mats of the ones you own look different.
fn mats(
    (defs, level, missions, assets): (Res<HomeDefs>, Res<Level>, Res<Missions>, Res<AssetServer>),
    mut mats: Query<(&mut Mat, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (mut mat, m) in &mut mats {
        let owned = defs.of(&level).get(mat.home).is_some_and(|h| h.owned(&missions));
        if owned != mat.owned
            && let Some(mut m) = materials.get_mut(&m.0)
        {
            mat.owned = owned;
            m.base_color_texture = Some(assets.load(if owned { "textures/home.png" } else { "textures/home_sale.png" }));
        }
    }
}
