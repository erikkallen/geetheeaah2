//! The character screen, opened from the title screen (menu.rs) with `CharacterSelect`: you pick
//! the player's body, skin, hair, shirt and cap and type a name (default "Sam"), then Done (or
//! Enter, Esc); Default goes back to the default look. It works in play too (the "character"
//! scenario): the game waits behind it (virtual time is paused).
//!
//! The look (`PlayerLook`) is applied by tinting: textures/player_parts_<body>.png
//! (tools/textures/character.py) holds the walk cycle once per part, in grey; `compose`
//! multiplies each part by its colour and lays them over each other into `PlayerSprite::sheet`,
//! the texture of the player's material. The 8-bit look (graphics.rs) swaps the parts' pixels,
//! which composes the sheet again.
//!
//! The look is kept between runs in `$XDG_DATA_HOME/geetheeaah2/player.json` (next to the seen
//! hints; not in scenarios and tests).
//!
//! Only the walk sheet: the player has no lying sprites (on death they respawn at once).

use crate::AppState;
use crate::common::{InPlay, Player, Walk, walk_frames};
use crate::style::{self, Kit, Look, Style};
use bevy::asset::RenderAssetUsages;
use bevy::input::{ButtonState, InputSystems};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub type Rgb = [u8; 3];

pub const BODIES: [&str; 3] = ["slim", "regular", "broad"];
/// Half their width in sprite px (tools/textures/character.py).
pub const BODY_HALVES: [f32; 3] = [6.0, 8.0, 10.0];
pub const SKINS: [(&str, Rgb); 5] =
    [("light", [230, 190, 150]), ("pale", [245, 210, 180]), ("tan", [200, 150, 110]), ("brown", [150, 100, 70]), ("dark", [95, 60, 40])];
pub const HAIRS: [(&str, Rgb); 6] =
    [("black", [20, 20, 20]), ("dark brown", [40, 30, 20]), ("brown", [110, 60, 30]), ("blond", [230, 200, 90]), ("red", [170, 60, 20]), ("grey", [200, 200, 200])];
pub const SHIRTS: [(&str, Rgb); 8] = [
    ("green", [30, 160, 90]),
    ("blue", [60, 90, 200]),
    ("red", [190, 40, 40]),
    ("yellow", [240, 200, 40]),
    ("white", [235, 235, 235]),
    ("black", [40, 40, 45]),
    ("purple", [130, 60, 170]),
    ("orange", [240, 130, 30]),
];
pub const CAPS: [(&str, Option<Rgb>); 5] = [("none", None), ("red", Some([220, 60, 40])), ("blue", Some([40, 70, 180])), ("black", Some([30, 30, 30])), ("yellow", Some([240, 200, 40]))];
const SHOES: Rgb = [35, 30, 30];
pub const DEFAULT_NAME: &str = "Sam";
const MAX_NAME: usize = 12;

/// The rows of player_parts_<body>.png, in drawing order (tools/textures/character.py).
const PARTS: usize = 8;

/// What you can change, one row on the screen each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Body,
    Skin,
    Hair,
    Shirt,
    Cap,
}

const FIELDS: [Field; 5] = [Field::Body, Field::Skin, Field::Hair, Field::Shirt, Field::Cap];

/// The player's look and name: indices into the lists above. The default is the old player.
#[derive(Resource, Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct PlayerLook {
    pub body: usize,
    pub skin: usize,
    pub hair: usize,
    pub shirt: usize,
    pub cap: usize,
    pub name: String,
}

impl Default for PlayerLook {
    fn default() -> Self {
        PlayerLook { body: 1, skin: 0, hair: 1, shirt: 0, cap: 1, name: DEFAULT_NAME.into() }
    }
}

/// Where the look is kept (`None`: nowhere).
#[derive(Resource)]
struct LookFile(Option<PathBuf>);

impl Default for LookFile {
    fn default() -> Self {
        let off = cfg!(test) || std::env::var("SCENARIO").is_ok();
        LookFile(if off { None } else { crate::hints::data_file(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"), "player.json") })
    }
}

/// Writes the look when it changed and nobody is still choosing.
fn keep(file: Res<LookFile>, look: Res<PlayerLook>, screen: Query<(), With<CharacterScreen>>, mut kept: Local<Option<PlayerLook>>) {
    let first = kept.is_none();
    if !screen.is_empty() || kept.as_ref() == Some(&*look) {
        return;
    }
    *kept = Some(look.clone());
    let Some(f) = file.0.as_ref().filter(|_| !first) else { return };
    let _ = f.parent().map(std::fs::create_dir_all);
    if let Err(e) = std::fs::write(f, serde_json::to_string(&*look).unwrap()) {
        warn!("{}: {e}", f.display());
    }
}

impl PlayerLook {
    /// The look kept as `text`; the default if it can't be read or isn't `valid`.
    fn read(text: &str) -> PlayerLook {
        serde_json::from_str::<PlayerLook>(text).unwrap_or_default().valid()
    }

    /// This look read from a file (also the save, save.rs): the default if it names choices there
    /// aren't or has no name.
    pub fn valid(mut self) -> PlayerLook {
        if FIELDS.into_iter().any(|f| { let (i, n) = self.slot(f); *i >= n }) || self.name.trim().is_empty() {
            return PlayerLook::default();
        }
        self.name = self.name.chars().take(MAX_NAME).collect();
        self
    }

    fn slot(&mut self, f: Field) -> (&mut usize, usize) {
        match f {
            Field::Body => (&mut self.body, BODIES.len()),
            Field::Skin => (&mut self.skin, SKINS.len()),
            Field::Hair => (&mut self.hair, HAIRS.len()),
            Field::Shirt => (&mut self.shirt, SHIRTS.len()),
            Field::Cap => (&mut self.cap, CAPS.len()),
        }
    }

    /// The next (`by` 1) or previous (-1) choice of `f`, wrapping around.
    pub fn step(&mut self, f: Field, by: i32) {
        let (i, n) = self.slot(f);
        *i = (*i as i32 + by).rem_euclid(n as i32) as usize;
    }

    /// The name of the choice of `f`, and its colour.
    fn label(&self, f: Field) -> (&'static str, Option<Rgb>) {
        match f {
            Field::Body => (BODIES[self.body], None),
            Field::Skin => (SKINS[self.skin].0, Some(SKINS[self.skin].1)),
            Field::Hair => (HAIRS[self.hair].0, Some(HAIRS[self.hair].1)),
            Field::Shirt => (SHIRTS[self.shirt].0, Some(SHIRTS[self.shirt].1)),
            Field::Cap => CAPS[self.cap],
        }
    }

    /// The colour of each part row, None: not drawn (no cap).
    pub fn tints(&self) -> [Option<Rgb>; PARTS] {
        let (skin, hair, shirt, cap) = (SKINS[self.skin].1, HAIRS[self.hair].1, SHIRTS[self.shirt].1, CAPS[self.cap].1);
        // shoes, sleeves, hands, body, head, hair, cap, visor
        [Some(SHOES), Some(shirt), Some(skin), Some(shirt), Some(skin), Some(hair), cap, cap]
    }
}

/// RGBA8 pixels of a sheet: the rows of `parts` (RGBA8, one equal-height row per tint) each
/// multiplied by its tint (by brightness, so a grey that the 8-bit palette turned a little blue
/// still gives the tint) and laid over each other in order.
pub fn compose(parts: &[u8], tints: &[Option<Rgb>]) -> Vec<u8> {
    let row = parts.len() / tints.len();
    let mut out = vec![0u8; row];
    for (r, tint) in tints.iter().enumerate() {
        let Some(tint) = tint else { continue };
        for (o, p) in out.chunks_exact_mut(4).zip(parts[r * row..(r + 1) * row].chunks_exact(4)) {
            let a = p[3] as f32 / 255.0;
            if a == 0.0 {
                continue;
            }
            let shade = (0.3 * p[0] as f32 + 0.6 * p[1] as f32 + 0.1 * p[2] as f32) / 255.0;
            let below = o[3] as f32 / 255.0 * (1.0 - a);
            let alpha = a + below;
            for c in 0..3 {
                o[c] = ((tint[c] as f32 * shade * a + o[c] as f32 * below) / alpha).round() as u8;
            }
            o[3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

/// Set `pending` to open the screen (from the editor: once out of it).
#[derive(Resource, Default)]
pub struct CharacterSelect {
    pub pending: bool,
}

/// The player's walk sheet made from the look, and the parts per body.
#[derive(Resource)]
pub struct PlayerSprite {
    pub sheet: Handle<Image>,
    parts: Vec<Handle<Image>>,
}

impl FromWorld for PlayerSprite {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let parts = BODIES.iter().map(|b| assets.load(format!("textures/player_parts_{b}.png"))).collect();
        let size = Extent3d { width: 128, height: 32, depth_or_array_layers: 1 };
        let blank = Image::new_fill(size, TextureDimension::D2, &[0; 4], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        PlayerSprite { sheet: world.resource_mut::<Assets<Image>>().add(blank), parts }
    }
}

/// What the screen's buttons (and Enter) do; scenarios send them too.
#[derive(Message, Clone, Copy, Debug)]
pub enum Action {
    Change(Field, i32),
    /// Done: keep the look.
    Play,
    /// Back to the default look, and done.
    Skip,
}

#[derive(Component)]
pub struct CharacterScreen;

#[derive(Component)]
struct ValueText(Field);

#[derive(Component)]
struct NameText;

pub struct CharacterPlugin;

impl Plugin for CharacterPlugin {
    fn build(&self, app: &mut App) {
        let file = LookFile::default();
        let kept = file.0.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        app.insert_resource(kept.map_or_else(PlayerLook::default, |t| PlayerLook::read(&t)))
            .insert_resource(file)
            .add_systems(Last, keep)
            .init_resource::<CharacterSelect>()
            .init_resource::<PlayerSprite>()
            .add_message::<Action>()
            .add_systems(OnExit(AppState::Play), |mut time: ResMut<Time<Virtual>>| time.unpause())
            // before anything in Update reads the keys
            .add_systems(PreUpdate, swallow_keys.after(InputSystems))
            // open last: the Enter that opened it (in the title menu) doesn't also close it
            .add_systems(Update, (type_name, act, show, open.run_if(|s: Res<CharacterSelect>, state: Res<State<AppState>>| s.pending && *state.get() != AppState::Editor)).chain())
            .add_systems(Update, (compose_sheet, wear_sheet).chain());
    }
}

const TEXT: f32 = 22.0;

fn text(kit: &Kit, s: impl Into<String>) -> impl Bundle {
    (Text::new(s), kit.body(TEXT), TextColor(Color::WHITE))
}

fn button(parent: &mut ChildSpawnerCommands, kit: &Kit, label: &str, action: Action) {
    parent
        .spawn((
            Node { padding: UiRect::axes(px(14.0), px(3.0)), border: UiRect::all(px(1.0)), border_radius: BorderRadius::all(px(if kit.neon() { 9.0 } else { 3.0 })), ..default() },
            BackgroundColor(kit.keys().with_alpha(0.12)),
            BorderColor::all(kit.keys().with_alpha(0.6)),
            children![text(kit, label)],
        ))
        .observe(move |_: On<PointerClick>, mut actions: MessageWriter<Action>| {
            actions.write(action);
        });
}

fn open(mut commands: Commands, mut select: ResMut<CharacterSelect>, mut time: ResMut<Time<Virtual>>, sprite: Res<PlayerSprite>, look: Look, state: Res<State<AppState>>) {
    // the title is neon everywhere
    let kit = &if *state.get() == AppState::Play { look.kit() } else { look.of(Style::Neon) };
    select.pending = false;
    time.pause();
    let row = || Node { align_items: AlignItems::Center, column_gap: px(8.0), ..default() };
    commands
        .spawn((
            InPlay,
            CharacterScreen,
            GlobalZIndex(10),
            Node { position_type: PositionType::Absolute, width: percent(100.0), height: percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
        ))
        .with_children(|root| {
            root.spawn(kit.panel(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(10.0), padding: UiRect::axes(px(28.0), px(18.0)), ..default() }, style::PINK))
                .with_children(|panel| {
                    panel.spawn((Text::new(kit.words("your character")), kit.title(44.0)));
                    // the first (standing) frame of the sheet, 4x
                    panel.spawn((Node { width: px(128.0), height: px(128.0), ..default() }, ImageNode { rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)), ..ImageNode::new(sprite.sheet.clone()) }));
                    for f in FIELDS {
                        panel.spawn(row()).with_children(|r| {
                            r.spawn((text(kit, format!("{f:?}")), Node { width: px(70.0), ..default() }));
                            button(r, kit, "<", Action::Change(f, -1));
                            r.spawn((ValueText(f), text(kit, ""), Node { width: px(140.0), justify_content: JustifyContent::Center, ..default() }));
                            button(r, kit, ">", Action::Change(f, 1));
                        });
                    }
                    panel.spawn(row()).with_children(|r| {
                        r.spawn((text(kit, "Name"), Node { width: px(70.0), ..default() }));
                        r.spawn((NameText, text(kit, ""), Node { width: px(200.0), ..default() }));
                    });
                    panel.spawn((Text::new("type a name, Enter when done"), kit.body(16.0), TextColor(kit.keys())));
                    panel.spawn(row()).with_children(|r| {
                        button(r, kit, "Done", Action::Play);
                        button(r, kit, "Default", Action::Skip);
                    });
                });
        });
}

/// While the screen is up the keys and buttons are taken away before the game sees them, like
/// dialog.rs does: typing the name (`KeyboardInput`, read by `type_name`) doesn't walk, jump or
/// shoot, then or after the screen closes (a key still held stays up until pressed again). On
/// the title nothing reads held keys, and they stay down: the key repeat of an Enter forgotten
/// here would press it again in the menu behind.
fn swallow_keys(screen: Query<(), With<CharacterScreen>>, state: Res<State<AppState>>, mut keys: ResMut<ButtonInput<KeyCode>>, mut mouse: ResMut<ButtonInput<MouseButton>>) {
    if !screen.is_empty() {
        if *state.get() == AppState::Play {
            keys.reset_all();
        } else {
            keys.clear();
        }
        mouse.reset_all();
    }
}

/// Typing edits the name (letters, digits, spaces, dashes); Enter or Escape: done.
fn type_name(mut keys: MessageReader<KeyboardInput>, screen: Query<(), With<CharacterScreen>>, mut look: ResMut<PlayerLook>, mut actions: MessageWriter<Action>) {
    if screen.is_empty() {
        keys.clear();
        return;
    }
    for k in keys.read().filter(|k| k.state == ButtonState::Pressed) {
        match &k.logical_key {
            // (not the repeat of the Enter that opened the screen)
            Key::Enter | Key::Escape if !k.repeat => {
                actions.write(Action::Play);
            }
            Key::Backspace => {
                look.name.pop();
            }
            _ => {
                let typed = k.text.iter().flat_map(|t| t.chars()).filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-');
                for c in typed {
                    if look.name.chars().count() < MAX_NAME {
                        look.name.push(c);
                    }
                }
            }
        }
    }
}

fn act(mut commands: Commands, mut actions: MessageReader<Action>, mut look: ResMut<PlayerLook>, mut time: ResMut<Time<Virtual>>, screen: Query<Entity, With<CharacterScreen>>) {
    for action in actions.read() {
        match *action {
            Action::Change(f, by) => look.step(f, by),
            Action::Play | Action::Skip => {
                if matches!(action, Action::Skip) {
                    *look = PlayerLook::default();
                } else if look.name.trim().is_empty() {
                    look.name = DEFAULT_NAME.into();
                }
                screen.iter().for_each(|e| commands.entity(e).despawn());
                time.unpause();
            }
        }
    }
}

/// The screen's texts follow the look.
fn show(look: Res<PlayerLook>, mut values: Query<(&ValueText, &mut Text, &mut TextColor)>, mut name: Query<&mut Text, (With<NameText>, Without<ValueText>)>) {
    for (v, mut t, mut colour) in &mut values {
        let (label, rgb) = look.label(v.0);
        t.0 = label.into();
        // black hair or a black cap still has to be readable on the dark panel
        colour.0 = rgb.map_or(Color::WHITE, |[r, g, b]| Color::srgb_u8(r, g, b).mix(&Color::WHITE, if r.max(g).max(b) < 100 { 0.5 } else { 0.0 }));
    }
    for mut t in &mut name {
        t.0 = format!("{}_", look.name);
    }
}

/// Composes the sheet when the look changes, or the body's parts (re)load or switch look.
fn compose_sheet(look: Res<PlayerLook>, sprite: Res<PlayerSprite>, mut events: MessageReader<AssetEvent<Image>>, mut images: ResMut<Assets<Image>>) {
    let parts = &sprite.parts[look.body];
    let touched = events.read().any(|e| matches!(e, AssetEvent::Added { id } | AssetEvent::Modified { id } if *id == parts.id()));
    if !touched && !look.is_changed() {
        return;
    }
    let Some(data) = images.get(parts).and_then(|i| i.data.clone()) else { return };
    let pixels = compose(&data, &look.tints());
    if let Some(mut sheet) = images.get_mut(&sprite.sheet) {
        sheet.data = Some(pixels);
    }
}

/// The player (player.rs loads the old player_walk.png) wears the sheet instead,
/// and has the body's build.
fn wear_sheet(
    look: Res<PlayerLook>,
    sprite: Res<PlayerSprite>,
    mut players: Query<(Ref<Player>, &mut Walk, &MeshMaterial3d<StandardMaterial>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (p, mut walk, m) in &mut players {
        if !p.is_added() && !look.is_changed() {
            continue;
        }
        walk.frames = walk_frames(&mut meshes, BODY_HALVES[look.body]);
        if let Some(mut mat) = materials.get_mut(m) {
            mat.base_color_texture = Some(sprite.sheet.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(path: &str) -> Vec<u8> {
        let bytes = std::fs::read(path).unwrap();
        let img = Image::from_buffer(&bytes, bevy::image::ImageType::Extension("png"), default(), true, default(), RenderAssetUsages::default()).unwrap();
        img.data.unwrap()
    }

    #[test]
    fn the_default_look_is_the_old_player() {
        let parts = png("assets/textures/player_parts_regular.png");
        let old = png("assets/textures/player_walk.png");
        let new = compose(&parts, &PlayerLook::default().tints());
        assert_eq!(new.len(), old.len());
        // the same but for the antialiasing where parts meet
        let mut off: Vec<_> = new.chunks(4).zip(old.chunks(4)).filter(|(a, b)| a[3] > 200 && b[3] > 200).map(|(a, b)| (0..3).map(|c| a[c].abs_diff(b[c]) as u32).max().unwrap()).collect();
        off.sort();
        let (median, p90) = (off[off.len() / 2], off[off.len() * 9 / 10]);
        assert!(median <= 5 && p90 <= 25, "colour difference: median {median}, 90% {p90}");
        let alpha = new.chunks(4).zip(old.chunks(4)).filter(|(a, b)| (a[3] >= 128) != (b[3] >= 128)).count();
        assert!(alpha < 8, "{alpha} pixels differ in shape");
    }

    #[test]
    fn parts_are_tinted_and_laid_over_each_other() {
        // 1 pixel, 3 rows: white, mid grey half see-through, nothing
        let parts = [255, 255, 255, 255, 128, 128, 128, 128, 0, 0, 0, 0];
        let red = Some([200, 0, 0]);
        assert_eq!(compose(&parts, &[red, None, red]), vec![200, 0, 0, 255]);
        let out = compose(&parts, &[Some([0, 0, 200]), Some([200, 200, 200]), None]);
        assert_eq!(out[3], 255);
        assert!((out[0] as i32 - 50).abs() <= 1 && (out[2] as i32 - 150).abs() <= 1, "{out:?}");
        assert_eq!(compose(&parts, &[None, None, None]), vec![0; 4]);
    }

    #[test]
    fn choices_wrap_around() {
        let mut look = PlayerLook::default();
        look.step(Field::Cap, -1);
        assert_eq!(look.cap, 0);
        look.step(Field::Cap, -1);
        assert_eq!(look.cap, CAPS.len() - 1);
        look.step(Field::Body, 2);
        assert_eq!(look.body, 0);
        assert_eq!(look.tints()[6], CAPS[CAPS.len() - 1].1);
        // kept between runs
        look.name = "Alex".into();
        assert_eq!(PlayerLook::read(&serde_json::to_string(&look).unwrap()), look);
        for broken in ["", r#"{"cap": 99}"#, r#"{"name": " "}"#] {
            assert_eq!(PlayerLook::read(broken), PlayerLook::default(), "{broken}");
        }
    }
}
