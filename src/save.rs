//! Saving and loading. Standing on the mat in a church (the `church` object, tools/gen_map.py)
//! saves the game, unless a mission or side job is on or the police want you; what is in the way
//! is said on screen, and it saves by itself once that's over. One save, in
//! `$XDG_DATA_HOME/geetheeaah2/save.json`; "Load game" on the title screen (menu.rs) goes on from
//! it, outside that church's door. "Play" starts over, and leaves the save alone until the next
//! time in a church. Kept: the missions passed and what they unlocked, money, health, armour, guns, the
//! player's look and the time of day. Not kept: cars, and what was picked up from the map.
//!
//! A save knows its level (levels.rs). Each has its own guns, armour and missions (`Kept`), the
//! other's in `others`; the rest is shared. The ferry (ferry.rs) goes on in the other level from
//! such a save too (`Save::cross`), one that never sees the disk.

use crate::AppState;
use crate::character::PlayerLook;
use crate::common::{Armor, Driving, Ferried, Health, InPlay, Money, Player, Wanted, Weapon};
use crate::daynight::TimeOfDay;
use crate::defs::Defs;
use crate::editor::MapRes;
use crate::ferry::{self, Ferry};
use crate::hud::PANEL;
use crate::levels::{CITY, Edited, GoTo, Level, Levels};
use crate::map::Map;
use crate::menu::Item;
use crate::missions::Missions;
use crate::pickups::ARMOR_MAX;
use crate::schedule::Stage;
use crate::taxis::Duty;
use crate::weapons::WeaponBar;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The mat's sprite.
const MAT: &str = "church";
/// Stand this close to its middle, on its level.
const REACH: f32 = 0.35;
const LEVEL_REACH: f32 = 0.6;
/// How long the message shows (seconds).
const SHOWN: f32 = 3.5;

/// Where the save is; `None` (tests, scenarios): nowhere.
#[derive(Resource)]
pub struct SaveFile(pub Option<PathBuf>);

impl Default for SaveFile {
    fn default() -> Self {
        let real = !cfg!(test) && std::env::var("SCENARIO").is_err();
        SaveFile(real.then(|| crate::hints::data_file(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"), "save.json")).flatten())
    }
}

/// What stays behind in a level when you leave it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Kept {
    /// Per chain, by name: how many missions are passed.
    pub missions: BTreeMap<String, usize>,
    armor: f32,
    /// Kind and ammo.
    guns: Vec<(String, u32)>,
    /// The weapon bar's slot in hand.
    selected: usize,
}

/// What you have in the levels you're not in, by name.
#[derive(Resource, Default)]
pub struct Elsewhere(pub BTreeMap<String, Kept>);

/// A saved game. A field that an older save doesn't have gets its default: one from before there
/// were levels is in the first city, its guns and missions that city's.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Save {
    /// Empty: the first city.
    pub level: String,
    /// The church's mat.
    at: [f32; 3],
    /// This level's.
    #[serde(flatten)]
    pub here: Kept,
    pub others: BTreeMap<String, Kept>,
    unlocked: BTreeSet<String>,
    pub money: u32,
    health: f32,
    look: PlayerLook,
    hours: f32,
}

impl Save {
    /// Written next to the old save and then put in its place, so a crash halfway keeps the old.
    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let new = file.with_extension("json.new");
        std::fs::write(&new, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(new, file)
    }

    /// `None`: no save, or one that can't be read (said in the log).
    pub fn read(file: &Path) -> Option<Save> {
        let text = std::fs::read_to_string(file).ok()?;
        serde_json::from_str(&text).inspect_err(|e| warn!("{}: {e}", file.display())).ok()
    }

    /// For the title screen: "Sam, $1,250, 3 missions".
    pub fn summary(&self) -> String {
        let n: usize = self.others.values().chain([&self.here]).flat_map(|k| k.missions.values()).sum();
        let money = crate::hud::money_text(self.money).replace(' ', "");
        format!("{}, {money}, {n} mission{}", self.look.name, if n == 1 { "" } else { "s" })
    }

    /// The same game in level `to`: what you had there, and what you have here stays here.
    pub fn cross(mut self, to: &str) -> Save {
        let there = self.others.remove(to).unwrap_or_default();
        let left = std::mem::replace(&mut self.here, there);
        self.others.insert(std::mem::replace(&mut self.level, to.into()), left);
        self
    }
}

/// The game as it is now.
#[derive(SystemParam)]
pub struct Now<'w, 's> {
    level: Res<'w, Level>,
    pub missions: Res<'w, Missions>,
    elsewhere: Res<'w, Elsewhere>,
    money: Res<'w, Money>,
    look: Res<'w, PlayerLook>,
    hours: Res<'w, TimeOfDay>,
    player: Single<'w, 's, (&'static Player, &'static Health, Option<&'static Armor>, Option<&'static WeaponBar>)>,
}

impl Now<'_, '_> {
    pub fn save(&self, at: Vec3) -> Save {
        let (_, health, armor, bar) = *self.player;
        let mut others = self.elsewhere.0.clone();
        others.remove(&self.level.name);
        Save {
            level: self.level.name.clone(),
            at: at.into(),
            here: Kept {
                missions: self.missions.passed(),
                armor: armor.map_or(0.0, |a| a.points),
                guns: bar.iter().flat_map(|b| &b.guns).map(|Weapon { kind, ammo }| (kind.clone(), *ammo)).collect(),
                selected: bar.map_or(0, |b| b.selected),
            },
            others,
            unlocked: self.missions.unlocked.clone(),
            money: self.money.0,
            health: health.hp,
            look: self.look.clone(),
            hours: self.hours.hours,
        }
    }
}

/// The game to go on with, once play has started.
#[derive(Resource)]
pub struct Loading(pub Save);

/// The visit to a church's mat so far.
#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Visit {
    #[default]
    Away,
    /// Can't save, for this reason.
    Waiting(&'static str),
    Done,
}

/// The message on screen and the seconds left.
#[derive(Component)]
pub struct SaveText(f32);

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveFile>()
            .init_resource::<Elsewhere>()
            .add_message::<Item>()
            .add_systems(OnEnter(AppState::Play), spawn_text)
            .add_systems(Update, start_game)
            // before anything runs in the new game
            .add_systems(Update, restore.before(Stage::Input).run_if(in_state(AppState::Play).and_then(resource_exists::<Loading>)))
            // after the missions, which start and end in Effects
            .add_systems(Update, visit_church.in_set(Stage::Presentation));
    }
}

/// The title screen's "Play" (from the start) and "Load game".
fn start_game(
    mut commands: Commands,
    mut picked: MessageReader<Item>,
    file: Res<SaveFile>,
    (mut missions, mut elsewhere): (ResMut<Missions>, ResMut<Elsewhere>),
    (levels, level, mut edited): (Res<Levels>, Res<Level>, ResMut<Edited>),
    mut next: ResMut<NextState<AppState>>,
) {
    let mut go = |commands: &mut Commands, to: &str| {
        let to = levels.get(to);
        if to.name == level.name {
            return true;
        }
        let map = GoTo::new(to, &mut edited).inspect_err(|e| error!("{e}"));
        map.map(|map| commands.insert_resource(map)).is_ok()
    };
    for item in picked.read() {
        match item {
            Item::Play => {
                missions.done.fill(0);
                missions.unlocked.clear();
                elsewhere.0.clear();
                go(&mut commands, CITY);
            }
            Item::Load => {
                if let Some(save) = file.0.as_deref().and_then(Save::read)
                    && go(&mut commands, &save.level)
                {
                    commands.insert_resource(Loading(save));
                    next.set(AppState::Play);
                }
            }
            _ => {}
        }
    }
}

fn mats(map: &Map) -> impl Iterator<Item = Vec3> {
    map.objects.iter().filter(|o| o.sprite == MAT).map(|o| Vec3::from(o.pos))
}

/// Puts the saved game into the new one. What the game no longer has (a gun, a chain, a church
/// that moved) is left out or replaced by the nearest. Off the ferry you stand on its pier.
fn restore(
    mut commands: Commands,
    loading: Res<Loading>,
    (map, defs, ferry): (Res<MapRes>, Res<Defs>, Option<Res<Ferry>>),
    mut elsewhere: ResMut<Elsewhere>,
    (mut missions, mut money, mut look, mut time): (ResMut<Missions>, ResMut<Money>, ResMut<PlayerLook>, ResMut<TimeOfDay>),
    player: Single<(Entity, &mut Player, &mut Health)>,
) {
    let s = &loading.0;
    let (e, mut p, mut health) = player.into_inner();
    missions.set_passed(&s.here.missions);
    missions.unlocked = s.unlocked.clone();
    elsewhere.0 = s.others.clone();
    money.0 = s.money;
    *look = s.look.clone().valid();
    time.hours = s.hours.rem_euclid(24.0);
    health.hp = s.health.clamp(1.0, health.max);
    let mut bar = WeaponBar::default();
    for (kind, ammo) in s.here.guns.iter().filter(|(k, _)| defs.weapons.contains_key(k)) {
        bar.add(kind, *ammo);
    }
    bar.select(s.here.selected);
    commands.entity(e).insert(bar);
    if s.here.armor > 0.0 {
        commands.entity(e).insert(Armor { points: s.here.armor.min(ARMOR_MAX), max: ARMOR_MAX });
    }
    let at = Vec3::from(s.at);
    if ferry.is_some_and(|f| f.landing.is_some()) {
        if let Some(dock) = ferry::dock(&map.map) {
            (p.pos, p.heading) = dock.ashore();
            commands.entity(e).insert(Ferried); // until it's light (ferry.rs)
        }
    } else if let Some((mat, out)) = mats(&map.map).min_by(|a, b| a.distance_squared(at).total_cmp(&b.distance_squared(at))).and_then(|m| Some((m, map.map.way_out(m)?))) {
        p.pos = mat + out * 2.0;
        p.heading = out.x.atan2(-out.z);
    }
    commands.remove_resource::<Loading>();
}

/// On the mat: saves, or says why not. Once per visit.
fn visit_church(
    time: Res<Time<Real>>,
    (map, file, driving): (Res<MapRes>, Res<SaveFile>, Res<Driving>),
    (now, duty, wanted): (Now, Res<Duty>, Res<Wanted>),
    mut visit: Local<Visit>,
    mut text: Single<(&mut SaveText, &mut Text, &mut Visibility)>,
) {
    let (p, health, ..) = *now.player;
    let missions = &now.missions;
    let (left, line, vis) = &mut *text;
    left.0 -= time.delta_secs();
    vis.set_if_neq(if left.0 > 0.0 { Visibility::Inherited } else { Visibility::Hidden });

    let on = |m: &Vec3| m.xz().distance(p.pos.xz()) <= REACH && (m.y - p.pos.y).abs() <= LEVEL_REACH;
    let Some(mat) = mats(&map.map).find(on).filter(|_| driving.0.is_none() && health.hp > 0.0) else {
        *visit = Visit::Away;
        return;
    };
    let in_the_way = if duty.on || missions.side_job().is_some() {
        Some("You can't save during a job")
    } else if missions.run.is_some() {
        Some("You can't save during a mission")
    } else if wanted.level > 0 {
        Some("You can't save while the police want you")
    } else {
        None
    };
    let next = in_the_way.map_or(Visit::Done, Visit::Waiting);
    if *visit == Visit::Done || *visit == next {
        return;
    }
    *visit = next;
    let message = in_the_way.unwrap_or_else(|| {
        match file.0.as_deref().map(|f| now.save(mat).write(f)) {
            None | Some(Ok(())) => "Game saved",
            Some(Err(e)) => {
                error!("saving the game: {e}");
                "The game could not be saved"
            }
        }
    });
    line.0 = message.into();
    left.0 = SHOWN;
}

fn spawn_text(mut commands: Commands) {
    commands.spawn((
        InPlay,
        DespawnOnExit(AppState::Play),
        GlobalZIndex(4),
        Node { position_type: PositionType::Absolute, top: percent(36.0), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(
            SaveText(0.0),
            Text::new(""),
            TextFont::from_font_size(30.0),
            TextColor(Color::WHITE),
            Node { padding: UiRect::axes(px(16.0), px(8.0)), ..default() },
            BackgroundColor(PANEL),
            Visibility::Hidden,
        )],
    ));
}
