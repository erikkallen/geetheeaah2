//! The title screen (`AppState::Title`, where the game starts) and the pause menu (Escape in
//! play), and F5 between play and the map editor. Both are a `Menu`: Up/Down (or W/S) or the
//! mouse choose, Enter or a click picks; Escape closes the pause menu.
//!
//! Paused is not a state of its own: like the dialog box and the character screen, the menu
//! stops virtual time and takes the keys away before the game sees them, so leaving
//! `AppState::Play` (which clears the game away) really means leaving the game.
//! Behind the title the camera circles over the map, in a sunset.

use crate::AppState;
use crate::character::{CharacterScreen, CharacterSelect};
use crate::dialog::Dialog;
use crate::editor::{Editor, MapRes, MeshView};
use crate::levels::Edited;
use crate::levels::Levels;
use crate::save::{SLOTS, SaveFile, latest};
use crate::style::{self, Kit, Look, Style};
use bevy::input::InputSystems;
use bevy::input::keyboard::keyboard_input_system;
use bevy::input::mouse::{AccumulatedMouseScroll, accumulate_mouse_scroll_system, mouse_button_input_system};
use bevy::prelude::*;

/// A line of a menu, and the message sent when it's picked.
#[derive(Message, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Play,
    /// Shows the saves to go on from.
    Load,
    /// Go on from this save, or write it (save.rs).
    LoadSlot(usize),
    SaveSlot(usize),
    /// Out of the saves, without doing anything.
    Back,
    Continue,
    Player,
    Title,
    Editor,
    Quit,
}

const TITLE: &[Item] = quit_last(&[Item::Play, Item::Load, Item::Player, Item::Editor, Item::Quit]);
const LOADS: &[Item] = &[Item::LoadSlot(0), Item::LoadSlot(1), Item::LoadSlot(2), Item::LoadSlot(3), Item::Back];
const SAVES: &[Item] = &[Item::SaveSlot(0), Item::SaveSlot(1), Item::SaveSlot(2), Item::SaveSlot(3), Item::Back];
const _: () = assert!(LOADS.len() == SLOTS + 1 && SAVES.len() == SLOTS + 1);
const PAUSE: &[Item] = quit_last(&[Item::Continue, Item::Title, Item::Editor, Item::Quit]);

/// Without the Quit at the end in a browser: you close the page.
const fn quit_last(items: &'static [Item]) -> &'static [Item] {
    if cfg!(target_arch = "wasm32") { items.split_at(items.len() - 1).0 } else { items }
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Item::Play => "Play",
            Item::Load => "Load game",
            Item::LoadSlot(n) | Item::SaveSlot(n) => ["Save 1", "Save 2", "Save 3", "Save 4"][n],
            Item::Back => "Back",
            Item::Continue => "Continue",
            Item::Player => "Choose player",
            Item::Title => "Title screen",
            Item::Editor => "Map editor",
            Item::Quit => "Quit",
        }
    }
}

/// The menu on screen (its root node).
#[derive(Component)]
pub struct Menu {
    items: &'static [Item],
    pub selected: usize,
    /// Quit was picked with unsaved map edits: it says so, the next time it quits.
    warned: bool,
    style: Style,
}

/// Line `n` of the menu.
#[derive(Component)]
pub struct Line(pub usize);

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CharacterSelect>()
            .add_message::<Item>()
            .add_systems(OnEnter(AppState::Title), spawn_title)
            .add_systems(OnExit(AppState::Play), |mut time: ResMut<Time<Virtual>>| time.unpause())
            // in InputSystems: before the dialog, the shops and the garages (all after it) look
            .add_systems(
                PreUpdate,
                menu_keys.in_set(InputSystems).after(keyboard_input_system).after(mouse_button_input_system).after(accumulate_mouse_scroll_system),
            )
            .add_systems(Update, (toggle_play, act, paint, step_aside).chain())
            .add_systems(Update, circle.run_if(in_state(AppState::Title)));
    }
}

/// F5: play from the editor, the editor from anywhere else. Escape in play: the pause menu
/// (a shop, garage or dialog that is open has taken the key by now).
fn toggle_play(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut time: ResMut<Time<Virtual>>,
    look: Look,
    menus: Query<(), With<Menu>>,
) {
    if keys.just_pressed(KeyCode::F5) {
        next.set(if *state.get() == AppState::Editor { AppState::Play } else { AppState::Editor });
    } else if keys.just_pressed(KeyCode::Escape) && *state.get() == AppState::Play && menus.is_empty() {
        time.pause();
        spawn_pause(&mut commands, &look.kit());
    }
}

/// Moves and picks; in play every key but F5 stays here, so the game behind doesn't see it.
fn menu_keys(
    state: Res<State<AppState>>,
    mut menus: Query<&mut Menu>,
    screen: Query<(), With<CharacterScreen>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
    mut picked: MessageWriter<Item>,
) {
    let Ok(mut menu) = menus.single_mut() else { return };
    if !screen.is_empty() {
        return; // choosing the player, in front of the title
    }
    let n = menu.items.len();
    if keys.any_just_pressed([KeyCode::ArrowUp, KeyCode::KeyW]) {
        menu.selected = (menu.selected + n - 1) % n;
    }
    if keys.any_just_pressed([KeyCode::ArrowDown, KeyCode::KeyS]) {
        menu.selected = (menu.selected + 1) % n;
    }
    if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        picked.write(menu.items[menu.selected]);
    }
    let back = menu.items.contains(&Item::Back);
    if keys.just_pressed(KeyCode::Escape) && (back || *state.get() == AppState::Play) {
        picked.write(if back { Item::Back } else { Item::Continue });
    }
    if *state.get() == AppState::Play {
        // Escape stays held: forgotten, its key repeat would count as pressing it again
        swallow(&mut keys, &mut mouse, &mut scroll, &[KeyCode::Escape]);
    }
}

/// Hides the keys and the mouse from the game this frame, but for F5. The `own` keys are only no
/// longer just pressed: they stay held.
pub fn swallow(keys: &mut ButtonInput<KeyCode>, mouse: &mut ButtonInput<MouseButton>, scroll: &mut AccumulatedMouseScroll, own: &[KeyCode]) {
    own.iter().for_each(|&k| _ = keys.clear_just_pressed(k));
    let rest: Vec<KeyCode> = keys.get_pressed().copied().filter(|k| *k != KeyCode::F5 && !own.contains(k)).collect();
    rest.into_iter().for_each(|k| keys.reset(k));
    mouse.reset_all();
    *scroll = default();
}

#[allow(clippy::too_many_arguments)]
fn act(
    mut commands: Commands,
    mut picked: MessageReader<Item>,
    mut menus: Query<(Entity, &mut Menu)>,
    (lines, mut texts): (Query<(&Line, &Children)>, Query<&mut Text>),
    (map, ed, edited): (Option<Res<MapRes>>, Option<Res<Editor>>, Option<Res<Edited>>),
    (state, mut next): (Res<State<AppState>>, ResMut<NextState<AppState>>),
    (look, file, levels): (Look, Option<Res<SaveFile>>, Option<Res<Levels>>),
    mut time: ResMut<Time<Virtual>>,
    mut select: ResMut<CharacterSelect>,
    dialog: Option<Res<Dialog>>,
    mut exit: MessageWriter<AppExit>,
) {
    for item in picked.read() {
        match item {
            Item::Play => next.set(AppState::Play),
            Item::Title => next.set(AppState::Title),
            Item::Editor => next.set(AppState::Editor),
            Item::LoadSlot(_) => {} // save.rs
            Item::Load | Item::Back if *state.get() == AppState::Title => {
                menus.iter().for_each(|(e, _)| commands.entity(e).despawn());
                spawn_sky(&mut commands, &look.of(Style::Neon), if *item == Item::Load { LOADS } else { TITLE }, file.as_deref(), levels.as_deref());
            }
            Item::Load => {}
            Item::Player => select.pending = true,
            Item::Quit => {
                let unsaved = map.as_ref().zip(ed.as_ref()).is_some_and(|(m, e)| m.generation != e.saved) || edited.as_ref().is_some_and(|e| !e.0.is_empty());
                if unsaved
                    && let Ok((_, mut menu)) = menus.single_mut()
                    && !menu.warned
                {
                    menu.warned = true;
                    let quit = menu.items.iter().position(|i| *i == Item::Quit);
                    for (_, text) in lines.iter().filter(|(l, _)| Some(l.0) == quit) {
                        if let Ok(mut t) = texts.get_mut(text[0]) {
                            t.0 = "Quit, lose map edits".into();
                        }
                    }
                    continue;
                }
                exit.write(AppExit::Success);
            }
            // out of the pause menu, or done in the church
            Item::Continue | Item::SaveSlot(_) | Item::Back => {
                menus.iter().for_each(|(e, _)| commands.entity(e).despawn());
                // a dialog that opened just as you paused goes on waiting
                if !dialog.as_ref().is_some_and(|d| d.is_open()) {
                    time.unpause();
                }
            }
        }
    }
}

/// The chosen line is lit.
fn paint(menus: Query<&Menu, Changed<Menu>>, mut lines: Query<(&Line, &mut BackgroundColor, &mut BorderColor, &mut BoxShadow)>) {
    for menu in &menus {
        let (light, back) = if menu.style == Style::Neon { (style::PINK, style::HOT_PINK) } else { (style::AMBER, Color::srgb_u8(120, 66, 10)) };
        for (line, mut colour, mut edge, mut glow) in &mut lines {
            let chosen = line.0 == menu.selected;
            colour.0 = if chosen { back.with_alpha(0.75) } else { NIGHT.with_alpha(if menu.style == Style::Neon { 0.8 } else { 0.35 }) };
            *edge = BorderColor::all(light.with_alpha(if chosen { 1.0 } else { 0.25 }));
            *glow = BoxShadow::new(light.with_alpha(if chosen { 0.6 } else { 0.0 }), px(0), px(0), px(0), px(10));
        }
    }
}

/// The title's name and lines make way for the character screen, the sky stays.
fn step_aside(menus: Query<&Children, With<Menu>>, screen: Query<(), With<CharacterScreen>>, mut nodes: Query<&mut Visibility>) {
    let show = if screen.is_empty() { Visibility::Inherited } else { Visibility::Hidden };
    for &e in menus.iter().flatten() {
        if let Ok(mut v) = nodes.get_mut(e) {
            v.set_if_neq(show);
        }
    }
}

/// The title's camera: a slow circle round where the game will start, looking north and down.
fn circle(time: Res<Time>, ed: Res<Editor>, mut cam: Single<&mut Transform, With<Camera3d>>) {
    let turn = time.elapsed_secs() * 0.06;
    let at = ed.focus + Vec3::new(turn.sin(), 0.0, turn.cos()) * 14.0;
    **cam = Transform::from_translation(at + Vec3::new(0.0, 14.0, 9.0)).looking_at(at, Vec3::Y);
}

// from tools/textures/_palette.py
const NIGHT: Color = Color::srgb_u8(46, 40, 64);
const PLUM: Color = Color::srgb_u8(112, 28, 84);
const NEON_PINK: Color = Color::srgb_u8(255, 88, 168);
const ORANGE: Color = Color::srgb_u8(240, 148, 56);
const LEMON: Color = Color::srgb_u8(255, 234, 152);
const CREAM: Color = Color::srgb_u8(250, 236, 212);
const VIOLET: Color = Color::srgb_u8(88, 48, 144);

/// The whole window, its content in a column in the middle.
fn screen(items: &'static [Item], selected: usize, z: i32, style: Style) -> impl Bundle {
    (
        Menu { items, selected, warned: false, style },
        GlobalZIndex(z),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.0),
            height: percent(100.0),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: px(10.0),
            ..default()
        },
    )
}

/// `below`: smaller text under a line.
fn lines(parent: &mut ChildSpawnerCommands, kit: &Kit, items: &'static [Item], below: impl Fn(Item) -> Option<String>) {
    let width = if items.contains(&Item::Back) { 420.0 } else { 300.0 };
    for (i, &item) in items.iter().enumerate() {
        let below = below(item);
        parent
            .spawn((
                Line(i),
                Node { width: px(width), padding: UiRect::axes(px(12.0), px(8.0)), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, border: UiRect::all(px(2.0)), border_radius: BorderRadius::all(px(if kit.neon() { 14.0 } else { 3.0 })), ..default() },
                BackgroundColor::default(),
                BorderColor::default(),
                BoxShadow::default(),
                children![(Text::new(item.label()), kit.label(25.0))],
            ))
            .with_children(|line| {
                if let Some(text) = below {
                    line.spawn((Text::new(text), TextLayout::justify(Justify::Center), kit.body(15.0), TextColor(CREAM)));
                }
            })
            // moving, not just being there: a mouse lying still doesn't fight the keys
            .observe(move |_: On<PointerMove>, mut menus: Query<&mut Menu>| {
                for mut m in &mut menus {
                    if m.selected != i {
                        m.selected = i;
                    }
                }
            })
            .observe(move |_: On<PointerClick>, mut picked: MessageWriter<Item>| {
                picked.write(item);
            });
    }
    parent.spawn((Text::new("Up / Down and Enter, or the mouse"), kit.body(15.0), TextColor(CREAM)));
}

fn spawn_title(mut commands: Commands, mut view: ResMut<MeshView>, file: Option<Res<SaveFile>>, levels: Option<Res<Levels>>, look: Look) {
    // coming from play indoors: the building is whole again
    view.set_if_neq(MeshView::default());
    spawn_sky(&mut commands, &look.of(Style::Neon), TITLE, file.as_deref(), levels.as_deref());
}

/// The title with `items`: its own, or the saves.
fn spawn_sky(commands: &mut Commands, kit: &Kit, items: &'static [Item], file: Option<&SaveFile>, levels: Option<&Levels>) {
    let slots = file.map(|f| f.slots());
    let last = slots.as_ref().and_then(|s| latest(s));
    let text = |n: usize| Some(slots.as_ref()?[n].text(levels?));
    // a save: that's where most will want to go on, from the last one
    let selected = if items == LOADS { last.unwrap_or(0) } else if last.is_some() { 1 } else { 0 };
    // the setting sun, with stripes of sky through its lower half
    let mut sun = vec![ColorStop::percent(LEMON, 0.0), ColorStop::percent(ORANGE, 45.0)];
    for (from, to) in [(52.0, 54.0), (62.0, 65.0), (72.0, 76.0), (82.0, 87.0), (93.0, 99.0)] {
        sun.extend([ColorStop::percent(NEON_PINK, from), ColorStop::percent(Color::NONE, from), ColorStop::percent(Color::NONE, to), ColorStop::percent(NEON_PINK, to)]);
    }
    let sky = vec![
        ColorStop::percent(VIOLET.with_alpha(0.9), 0.0),
        ColorStop::percent(PLUM.with_alpha(0.75), 40.0),
        ColorStop::percent(NEON_PINK.with_alpha(0.45), 70.0),
        ColorStop::percent(ORANGE.with_alpha(0.35), 100.0),
    ];
    commands
        .spawn((DespawnOnExit(AppState::Title), screen(items, selected, 0, kit.style), BackgroundGradient::from(LinearGradient::to_bottom(sky))))
        .with_children(|root| {
            // the sun behind the name: a row of no height, so the name is drawn over it
            root.spawn(Node { height: px(0.0), justify_content: JustifyContent::Center, ..default() }).with_child((
                Node { position_type: PositionType::Absolute, top: px(-90.0), width: px(320.0), height: px(320.0), border_radius: BorderRadius::MAX, ..default() },
                BackgroundGradient::from(LinearGradient::to_bottom(sun)),
            ));
            root.spawn((Text::new("Geetheeaah 2"), kit.title(150.0), Node { margin: UiRect::bottom(px(110.0)), ..default() }));
            lines(root, kit, items, |item| match item {
                Item::Load => Some(last.and_then(text).unwrap_or("save your game in a church".into())),
                Item::LoadSlot(n) => text(n),
                _ => None,
            });
        });
}

/// In play, over the game (its time already stopped): which save to write. `texts`: what's in them.
pub fn spawn_saves(commands: &mut Commands, kit: &Kit, texts: [String; SLOTS], selected: usize) {
    commands
        .spawn((DespawnOnExit(AppState::Play), screen(SAVES, selected, 20, kit.style), BackgroundColor(shade(kit))))
        .with_children(|root| {
            root.spawn((Text::new(kit.words("save game")), kit.title(72.0), Node { margin: UiRect::bottom(px(20.0)), ..default() }));
            lines(root, kit, SAVES, |item| if let Item::SaveSlot(n) = item { Some(texts[n].clone()) } else { None });
        });
}

/// What the game is seen through behind a menu.
fn shade(kit: &Kit) -> Color {
    (if kit.neon() { NIGHT } else { Color::srgb_u8(12, 10, 16) }).with_alpha(0.75)
}

fn spawn_pause(commands: &mut Commands, kit: &Kit) {
    commands
        .spawn((DespawnOnExit(AppState::Play), screen(PAUSE, 0, 20, kit.style), BackgroundColor(shade(kit))))
        .with_children(|root| {
            root.spawn((Text::new(kit.words("paused")), kit.title(88.0), Node { margin: UiRect::bottom(px(20.0)), ..default() }));
            lines(root, kit, PAUSE, |_| None);
        });
}
