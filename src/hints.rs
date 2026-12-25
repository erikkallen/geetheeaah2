//! Tutorial hints: the first time something happens (play starts, the first car, the first
//! wanted star...), a small box at the bottom of the screen explains its keys and rules, then
//! never again. Texts are in `assets/defs/hints.json` with `{fire}`-style placeholders filled
//! from the code's own key constants (`placeholders`), so a hint can't name the wrong key.
//!
//! Which hints were seen is kept in `$XDG_DATA_HOME/geetheeaah2/hints_seen.json` (or
//! `~/.local/share/...`); `HINTS_RESET=1` deletes it at startup. Off in scenarios and tests
//! unless they insert `HintSettings` with `enabled`. Hints never pause play or take input; the
//! box goes after a few seconds or with `CLOSE_KEY`.

use crate::AppState;
use crate::common::{Driving, InPlay, KEYS_BACK, KEYS_FORWARD, KEYS_LEFT, KEYS_RIGHT, Player, Wanted};
use crate::events::{Busted, Died};
use crate::schedule::Stage;
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

/// Closes the hint on screen (unused by anything else).
pub const CLOSE_KEY: KeyCode = KeyCode::KeyH;
/// A hint stays this long (game seconds) unless closed.
const SHOW_FOR: f32 = 8.0;
/// Above the mission objective line (guidance.rs, 16 px up, about 30 px high).
const BOTTOM: f32 = 64.0;

pub struct HintsPlugin;

impl Plugin for HintsPlugin {
    fn build(&self, app: &mut App) {
        let texts = crate::defs::settings(crate::defs::DEFS_DIR, "hints.json", "hints").unwrap_or_else(|e| panic!("{e}"));
        app.init_resource::<HintSettings>()
            .insert_resource(Hints { texts, ..default() })
            .add_systems(OnEnter(AppState::Play), (start, spawn_box))
            .add_systems(Update, (watch, watch_player, show).chain().in_set(Stage::Presentation));
    }
}

/// Whether hints show and where the seen list lives (`None`: nowhere, nothing kept).
#[derive(Resource, Clone, Debug)]
pub struct HintSettings {
    pub enabled: bool,
    pub file: Option<PathBuf>,
}

impl Default for HintSettings {
    /// The game: on, in the user's data folder; scenarios and tests: off, no file.
    fn default() -> Self {
        if cfg!(test) || std::env::var("SCENARIO").is_ok() {
            return HintSettings { enabled: false, file: None };
        }
        let file = seen_file(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"));
        if std::env::var("HINTS_RESET").is_ok_and(|v| v == "1")
            && let Some(f) = &file
        {
            let _ = std::fs::remove_file(f);
        }
        HintSettings { enabled: true, file }
    }
}

/// `$XDG_DATA_HOME/geetheeaah2/hints_seen.json`, else `$HOME/.local/share/...`.
fn seen_file(xdg: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<PathBuf> {
    data_file(xdg, home, "hints_seen.json")
}

/// `name` in `$XDG_DATA_HOME/geetheeaah2/`, else in `$HOME/.local/share/geetheeaah2/` (also the
/// sound settings, audio.rs). In a browser: its key in the page's storage (files.rs).
pub fn data_file(xdg: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>, name: &str) -> Option<PathBuf> {
    if cfg!(target_arch = "wasm32") {
        return Some(PathBuf::from("geetheeaah2").join(name));
    }
    let base = xdg.filter(|x| !x.is_empty()).map(PathBuf::from).or_else(|| Some(PathBuf::from(home?).join(".local/share")))?;
    Some(base.join("geetheeaah2").join(name))
}

/// One entry of the "hints" section: the box's title, its text and its keys line.
#[derive(Deserialize, Clone, Debug)]
pub struct HintDef {
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub keys: String,
}

#[derive(Resource, Default)]
pub struct Hints {
    pub texts: BTreeMap<String, HintDef>,
    pub seen: BTreeSet<String>,
    pub queue: VecDeque<String>,
    /// On screen now, and its seconds left.
    pub showing: Option<(String, f32)>,
}

impl Hints {
    /// `id` happened: queue its hint unless seen, queued or on screen already.
    pub fn first(&mut self, id: &str) {
        let on = self.showing.as_ref().is_some_and(|(s, _)| s == id);
        if self.texts.contains_key(id) && !self.seen.contains(id) && !on && !self.queue.iter().any(|q| q == id) {
            self.queue.push_back(id.into());
        }
    }

    /// `first`, for a danger that can't wait: straight on screen, instead of the hint there now.
    pub fn now(&mut self, id: &str) {
        if self.texts.contains_key(id) && !self.seen.contains(id) {
            self.queue.retain(|q| q != id);
            self.queue.push_front(id.into());
            self.showing = None;
        }
    }
}

/// A key's name as the box shows it: "W", "Up", "1", "Shift", "Ctrl".
pub fn key_name(k: KeyCode) -> String {
    let s = format!("{k:?}");
    match k {
        KeyCode::ShiftLeft | KeyCode::ShiftRight => "Shift".into(),
        KeyCode::ControlLeft | KeyCode::ControlRight => "Ctrl".into(),
        KeyCode::Escape => "Esc".into(),
        KeyCode::Minus => "-".into(),
        KeyCode::Equal => "=".into(),
        _ => ["Key", "Digit", "Arrow"].iter().find_map(|p| s.strip_prefix(p)).unwrap_or(&s).into(),
    }
}

/// `{name}` -> text, from the key constants (and the hospital fee).
pub fn placeholders(fee: Option<u32>) -> Vec<(&'static str, String)> {
    use crate::weapons::{FIRE_KEY, NEXT_KEY, PREV_KEY, SLOT_KEYS};
    let names = |ks: &[KeyCode]| ks.iter().map(|&k| key_name(k)).collect::<Vec<_>>().join("/");
    let [up, down, ok, back] = crate::shops::MENU_KEYS;
    vec![
        // WASD: the letter of each direction
        ("walk", [KEYS_FORWARD[1], KEYS_LEFT[1], KEYS_BACK[1], KEYS_RIGHT[1]].map(key_name).concat()),
        ("forward", names(&KEYS_FORWARD)),
        ("back", names(&KEYS_BACK)),
        ("run", key_name(crate::player::RUN_KEYS[0])),
        ("jump", key_name(crate::player::JUMP_KEY)),
        ("enter", key_name(crate::player::ENTER_KEY)),
        ("handbrake", key_name(crate::vehicles::HANDBRAKE_KEY)),
        ("duty", key_name(crate::taxis::DUTY_KEY)),
        ("fire", key_name(FIRE_KEY)),
        ("slots", format!("{}-{}", key_name(SLOT_KEYS[0]), key_name(SLOT_KEYS[8]))),
        ("prev", key_name(PREV_KEY)),
        ("next", key_name(NEXT_KEY)),
        ("menu_up", key_name(up)),
        ("menu_down", key_name(down)),
        ("menu_ok", key_name(ok)),
        ("menu_back", key_name(back)),
        ("close", key_name(CLOSE_KEY)),
        ("map", key_name(crate::map_screen::MAP_KEY)),
        ("time", key_name(crate::daynight::TIME_KEY)),
        ("horn", key_name(crate::audio::HORN_KEY)),
        ("start_job", key_name(crate::street_jobs::START_KEY)),
        ("give_up", key_name(crate::street_jobs::GIVE_UP_KEY)),
        ("mute", key_name(crate::audio::MUTE_KEY)),
        ("volume", crate::audio::VOLUME_KEYS.map(key_name).join("/")),
        ("fee", fee.map_or("a".into(), |f| format!("${f}"))),
    ]
}

pub fn fill(text: &str, with: &[(&str, String)]) -> String {
    with.iter().fold(text.to_string(), |t, (k, v)| t.replace(&format!("{{{k}}}"), v))
}

fn load_seen(file: &Option<PathBuf>) -> BTreeSet<String> {
    let text = file.as_ref().and_then(|f| crate::files::kept(f).ok());
    text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_seen(file: &Option<PathBuf>, seen: &BTreeSet<String>) {
    let Some(f) = file else { return };
    if let Err(e) = crate::files::keep(f, &serde_json::to_string(seen).unwrap()) {
        warn!("{}: {e}", f.display());
    }
}

fn start(settings: Res<HintSettings>, mut hints: ResMut<Hints>) {
    hints.seen = load_seen(&settings.file);
    hints.queue.clear();
    hints.showing = None;
    if settings.enabled {
        hints.first("start");
        hints.first("map");
    }
}

#[derive(Component)]
struct HintBox;

#[derive(Component)]
enum HintText {
    Title,
    Text,
    Keys,
}

fn spawn_box(mut commands: Commands, look: crate::style::Look) {
    let kit = look.kit();
    let line = |which, size, color| (which, Text::new(""), kit.body(size), TextColor(color));
    let (font, _, glow) = kit.label(18.0);
    commands.spawn((
        InPlay,
        Node { position_type: PositionType::Absolute, bottom: px(BOTTOM), width: percent(100.0), justify_content: JustifyContent::Center, ..default() },
        children![(
            HintBox,
            kit.panel(
                Node { flex_direction: FlexDirection::Column, max_width: px(560.0), padding: UiRect::axes(px(16.0), px(9.0)), row_gap: px(3.0), ..default() },
                crate::style::CYAN,
            ),
            Visibility::Hidden,
            children![
                (HintText::Title, Text::new(""), font, TextColor(kit.heading()), glow),
                line(HintText::Text, 17.0, Color::WHITE),
                line(HintText::Keys, 15.0, kit.keys()),
            ],
        )],
    ));
}

/// First times read from resources and messages.
#[allow(clippy::too_many_arguments)]
fn watch(
    settings: Res<HintSettings>,
    mut hints: ResMut<Hints>,
    driving: Res<Driving>,
    wanted: Res<Wanted>,
    mut busted: MessageReader<Busted>,
    mut died: MessageReader<Died>,
    taxis: Query<(), With<crate::taxis::Taxi>>,
    ambulances: Query<(), With<crate::ambulance::Ambulance>>,
    alarms: Query<(), With<crate::alarms::Alarm>>,
    player: Query<Entity, With<Player>>,
    guidance: Option<Res<crate::missions::Guidance>>,
    shop: Option<Res<crate::shops::ShopMenu>>,
    garage: Option<Res<crate::garage::GarageMenu>>,
    marks: Query<(), With<crate::missions::Mark>>,
) {
    let (busted, died) = (busted.read().count() > 0, died.read().any(|d| player.contains(d.entity)));
    if !settings.enabled {
        return;
    }
    let menu = shop.is_some_and(|s| s.sign.is_some()) || garage.is_some_and(|g| g.car.is_some());
    for (id, now) in [
        ("car", driving.0.is_some()),
        ("taxi", driving.0.is_some_and(|c| taxis.contains(c))),
        ("ambulance", driving.0.is_some_and(|c| ambulances.contains(c))),
        ("wanted", wanted.level > 0),
        ("busted", busted),
        ("wasted", died),
        ("phone", guidance.is_some_and(|g| !g.calls.is_empty())),
        ("menu", menu),
        ("alarm", !alarms.is_empty()),
        ("mark", !marks.is_empty()),
    ] {
        if now {
            hints.first(id);
        }
    }
}

/// First times read from the player.
fn watch_player(settings: Res<HintSettings>, mut hints: ResMut<Hints>, player: Query<(Option<&crate::player::Stamina>, Option<&crate::weapons::WeaponBar>), With<Player>>) {
    if !settings.enabled {
        return;
    }
    for (stamina, bar) in &player {
        if stamina.is_some_and(|s| s.spent) {
            hints.first("stamina");
        }
        if bar.is_some_and(|b| !b.guns.is_empty()) {
            hints.first("gun");
        }
    }
}

/// The box: the hint on screen counts down (or closes with `CLOSE_KEY`), then the next in line.
#[allow(clippy::type_complexity)]
fn show(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<HintSettings>,
    mut hints: ResMut<Hints>,
    shops: Option<Res<crate::shops::ShopDefs>>,
    mut boxes: Query<&mut Visibility, With<HintBox>>,
    mut lines: Query<(&HintText, &mut Text)>,
) {
    let hints = &mut *hints;
    if let Some((_, left)) = &mut hints.showing {
        *left -= time.delta_secs();
        if *left <= 0.0 || keys.just_pressed(CLOSE_KEY) {
            hints.showing = None;
        }
    }
    let changed = hints.showing.is_none() && !hints.queue.is_empty();
    if changed {
        let id = hints.queue.pop_front().unwrap();
        hints.seen.insert(id.clone());
        save_seen(&settings.file, &hints.seen);
        let d = &hints.texts[&id];
        let with = placeholders(shops.and_then(|s| s.0.values().find_map(|s| s.respawn_fee)));
        for (which, mut t) in &mut lines {
            t.0 = match which {
                HintText::Title => fill(&d.title, &with),
                HintText::Text => fill(&d.text, &with),
                HintText::Keys => fill(&format!("{}   [{{close}}] close", d.keys), &with),
            };
        }
        hints.showing = Some((id, SHOW_FOR));
    }
    let vis = if hints.showing.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut boxes {
        v.set_if_neq(vis);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seen_file_from_env() {
        let f = |x: Option<&str>, h: Option<&str>| seen_file(x.map(Into::into), h.map(Into::into));
        assert_eq!(f(Some("/x"), Some("/h")), Some(PathBuf::from("/x/geetheeaah2/hints_seen.json")));
        assert_eq!(f(Some(""), Some("/h")), Some(PathBuf::from("/h/.local/share/geetheeaah2/hints_seen.json")));
        assert_eq!(f(None, None), None);
    }

    #[test]
    fn placeholders_name_the_code_keys() {
        let with = placeholders(Some(250));
        let t = fill("{fire} {slots} {prev}/{next} {walk} {run} {jump} {enter} {duty} {menu_up} {menu_back} {fee}", &with);
        assert_eq!(t, "F 1-9 Z/X WASD Shift Space E C Up Esc $250");
        // every placeholder in the data file is filled
        let texts: BTreeMap<String, HintDef> = crate::defs::settings(crate::defs::DEFS_DIR, "hints.json", "hints").unwrap();
        for (id, d) in &texts {
            for s in [&d.title, &d.text, &d.keys] {
                assert!(!fill(s, &with).contains('{'), "{id}: unknown placeholder in {s:?}");
            }
        }
    }
}
