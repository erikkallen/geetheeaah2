//! Hidden packages: a number of them in each level, out of sight of the streets
//! (assets/defs/packages.json). Walk over one for some money, and a bigger reward for every few.
//!
//! The ones found are in `Missions::unlocked` ("package:<level>:<place in the list>"), so they're
//! saved like the rest of that: add new ones at the end of a level's list.

use crate::AppState;
use crate::common::{Driving, Health, InPlay, Money, Player, Sinking};
use crate::defs::Defs;
use crate::hud::money_text;
use crate::levels::Level;
use crate::missions::Missions;
use crate::pickups::{GlowLook, in_reach, make_glow};
use crate::schedule::Stage;
use crate::sprite;
use crate::weapons::WeaponBar;
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Its size (cells) and how high above the ground it is drawn.
const SIZE: f32 = 0.3;
const LIFT: f32 = 0.03;
/// How long the message shows (seconds).
const SHOWN: f32 = 4.0;

pub struct PackagesPlugin;

impl Plugin for PackagesPlugin {
    fn build(&self, app: &mut App) {
        let defs: PackageDefs = crate::defs::settings(crate::defs::DEFS_DIR, "packages.json", "packages").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .init_resource::<GlowLook>()
            .add_systems(OnEnter(AppState::Play), spawn)
            .add_systems(Update, (find, clear_found, fade).chain().in_set(Stage::Effects));
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Reward {
    /// For this many found in one level.
    pub found: usize,
    pub money: u32,
    /// A weapon in weapons.json.
    pub gun: String,
}

#[derive(Resource, Deserialize, Clone, Debug)]
pub struct PackageDefs {
    /// For each.
    pub money: u32,
    pub rewards: Vec<Reward>,
    /// By level.
    pub places: BTreeMap<String, Vec<Vec3>>,
}

impl PackageDefs {
    pub fn of(&self, level: &str) -> &[Vec3] {
        self.places.get(level).map_or(&[], |p| p)
    }

    pub fn found(&self, level: &str, missions: &Missions) -> usize {
        (0..self.of(level).len()).filter(|&n| missions.unlocked.contains(&key(level, n))).count()
    }
}

fn key(level: &str, n: usize) -> String {
    format!("package:{level}:{n}")
}

/// The level's nth.
#[derive(Component)]
pub struct Package(usize);

/// What finding one says, and the seconds left.
#[derive(Component)]
pub struct PackageText(f32);

impl PackageText {
    /// One was found just now.
    pub fn is_new(&self) -> bool {
        self.0 > 0.0
    }
}

fn spawn(
    mut commands: Commands,
    (defs, level, assets, glow): (Res<PackageDefs>, Res<Level>, Res<AssetServer>, Res<GlowLook>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    look: crate::style::Look,
) {
    let mesh = meshes.add(sprite::quad(SIZE, SIZE, 0.0, 1.0));
    let material = materials.add(sprite::material(assets.load("textures/package.png")));
    for (n, &pos) in defs.of(&level.name).iter().enumerate() {
        let at = sprite::transform(pos, 0.0, LIFT);
        let e = commands.spawn((InPlay, Package(n), Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), at)).id();
        make_glow(&mut commands, &glow, e, at.translation.y, pos, LIFT - 0.01);
    }
    commands.spawn((
        InPlay,
        DespawnOnExit(AppState::Play),
        GlobalZIndex(4),
        Node { position_type: PositionType::Absolute, top: percent(26.0), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(PackageText(0.0), Text::new(""), look.kit().label(28.0), look.kit().sign(), Visibility::Hidden)],
    ));
}

/// On foot, like the other items.
#[allow(clippy::type_complexity)]
fn find(
    mut commands: Commands,
    (defs, level, weapons, driving): (Res<PackageDefs>, Res<Level>, Res<Defs>, Res<Driving>),
    (mut money, mut missions): (ResMut<Money>, ResMut<Missions>),
    player: Single<(Entity, &Player, &Health, Option<&mut WeaponBar>), Without<Sinking>>,
    packages: Query<&Package>,
    mut text: Single<(&mut Text, &mut PackageText)>,
) {
    let (e, p, health, bar) = player.into_inner();
    if driving.0.is_some() || health.hp <= 0.0 {
        return;
    }
    let places = defs.of(&level.name);
    let Some(n) = packages.iter().map(|k| k.0).find(|&n| places.get(n).is_some_and(|&at| in_reach(p.pos, at)) && !missions.unlocked.contains(&key(&level.name, n))) else { return };
    missions.unlocked.insert(key(&level.name, n));
    let found = defs.found(&level.name, &missions);
    let mut sum = defs.money;
    let mut line = format!("Package {found} of {}", places.len());
    if let Some(r) = defs.rewards.iter().find(|r| r.found == found) {
        sum += r.money;
        line += &format!(", {}", r.gun);
        let ammo = weapons.weapons[&r.gun].ammo;
        match bar {
            Some(mut bar) => _ = bar.add(&r.gun, ammo),
            None => {
                let mut bar = WeaponBar::default();
                bar.add(&r.gun, ammo);
                commands.entity(e).insert(bar);
            }
        }
    }
    money.0 = money.0.saturating_add(sum);
    line += &format!(", {}", money_text(sum).replace(' ', ""));
    let (t, left) = &mut *text;
    (t.0, left.0) = (line, SHOWN);
}

/// The found ones go, also those of a game just loaded.
fn clear_found(mut commands: Commands, (level, missions): (Res<Level>, Res<Missions>), packages: Query<(Entity, &Package)>) {
    for (e, p) in &packages {
        if missions.unlocked.contains(&key(&level.name, p.0)) {
            commands.entity(e).despawn();
        }
    }
}

fn fade(time: Res<Time>, mut text: Single<(&mut PackageText, &mut Visibility)>) {
    let (left, vis) = &mut *text;
    left.0 -= time.delta_secs();
    vis.set_if_neq(if left.0 > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
}
