//! The map screen: Tab in play shows the whole level from above, pausing play; Tab or Escape goes
//! back. The picture is drawn afresh from the loaded map (`draw`) every time it opens, so it's
//! right for any level and for edited maps: each cell in the average colour of its top tile, roads
//! in one colour of their own, also where they run under something. On it: the shops, churches,
//! garages, street races and rampages, the ringing phones with whose they are, the mission's target, and you (`marks`), each
//! with its own shape, and a legend of what's there beside it.
//!
//! Like the pause menu (menu.rs) it is no state: it stops virtual time and takes the keys before the
//! game sees them. It doesn't open over anything that has the keys: a menu, a dialog, a shop.

use crate::AppState;
use crate::common::{Car, Driving, InPlay, Player};
use crate::dialog::Dialog;
use crate::editor::MapRes;
use crate::garage::GarageMenu;
use crate::guidance::{TARGET_COLOR, arrow_image};
use crate::hints::key_name;
use crate::homes::{Home, HomeDefs};
use crate::jumps::JumpDefs;
use crate::packages::PackageDefs;
use crate::levels::Level;
use crate::map::{ATLAS_GUTTER, ATLAS_TILE_PX, ATLAS_TILES, Map, Surface, TOP};
use crate::menu::swallow;
use crate::missions::{Callers, Guidance, Missions};
use crate::schedule::Stage;
use crate::shops::{ShopDefs, ShopMenu};
use crate::street_jobs::StreetJobs;
use crate::style::{self, Kit, Look};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::InputSystems;
use bevy::input::keyboard::keyboard_input_system;
use bevy::input::mouse::{AccumulatedMouseScroll, accumulate_mouse_scroll_system, mouse_button_input_system};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;

pub const MAP_KEY: KeyCode = KeyCode::Tab;

/// Pixels of the picture per cell.
const CELL: usize = 6;
/// Cells of sea around the land.
const MARGIN: i32 = 3;
/// Logical pixels: the legend's width, and the space around it and the map.
const SIDE: f32 = 250.0;
const PAD: f32 = 16.0;
/// Garage cells this close together (cells) are one garage.
const GARAGE: f32 = 5.0;

/// The map on screen (its root node).
#[derive(Component)]
pub struct MapScreen;

/// The picture, this many cells wide and high; it fills what the window has for it.
#[derive(Component)]
struct Sheet(Vec2);

pub struct MapScreenPlugin;

impl Plugin for MapScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            // in InputSystems: before the dialog, the shops and the garages (all after it) look
            keys.in_set(InputSystems)
                .after(keyboard_input_system)
                .after(mouse_button_input_system)
                .after(accumulate_mouse_scroll_system)
                .run_if(in_state(AppState::Play)),
        )
        .add_systems(Update, (fill, fit).chain().after(Stage::Presentation).run_if(in_state(AppState::Play)));
    }
}

/// Opens and closes it; while it's open every key but F5 stays here.
#[allow(clippy::too_many_arguments)]
fn keys(
    mut commands: Commands,
    screen: Query<Entity, With<MapScreen>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
    mut time: ResMut<Time<Virtual>>,
    dialog: Res<Dialog>,
    (shop, garage): (Res<ShopMenu>, Res<GarageMenu>),
) {
    if let Ok(e) = screen.single() {
        if keys.any_just_pressed([MAP_KEY, KeyCode::Escape]) {
            commands.entity(e).despawn();
            // a dialog that opened just as the map did goes on waiting
            if !dialog.is_open() {
                time.unpause();
            }
        }
    } else if keys.just_pressed(MAP_KEY) && !time.is_paused() && !dialog.is_open() && shop.sign.is_none() && garage.car.is_none() {
        time.pause();
        commands.spawn((InPlay, MapScreen));
    } else {
        return;
    }
    swallow(&mut keys, &mut mouse, &mut scroll, &[MAP_KEY, KeyCode::Escape]);
}

/// The part of the world on the picture: its north-west corner and its size, in cells (x, z).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    lo: IVec2,
    size: IVec2,
}

impl Area {
    /// All the land of `map`, and a bit of sea.
    fn of(map: &Map) -> Area {
        let land = map.blocks.iter().filter(|(_, b)| b.surface != Surface::Water).map(|(&[x, _, z], _)| IVec2::new(x, z));
        let (lo, hi) = land.fold((IVec2::MAX, IVec2::MIN), |(lo, hi), c| (lo.min(c), hi.max(c)));
        if lo.x > hi.x {
            return Area { lo: IVec2::ZERO, size: IVec2::ONE }; // no land at all
        }
        Area { lo: lo - MARGIN, size: hi - lo + 1 + 2 * MARGIN }
    }

    /// Where `p` is on the picture: 0..1 from the left and from the top, at the edge if it's off it.
    fn place(&self, p: Vec3) -> Vec2 {
        ((p.xz() - self.lo.as_vec2()) / self.size.as_vec2()).clamp(Vec2::ZERO, Vec2::ONE)
    }
}

/// The average colour of every tile of an atlas (its pixels), and how much of it is there (alpha).
fn averages(rgba: &[u8]) -> Vec<[u8; 4]> {
    let (n, tile, gutter) = (ATLAS_TILES as usize, ATLAS_TILE_PX as usize, ATLAS_GUTTER as usize);
    let slot = tile + 2 * gutter;
    // every 4th pixel both ways will do
    let average = |i: usize| {
        let mut sum = [0u32; 4];
        for (y, x) in (0..tile).step_by(4).flat_map(|y| (0..tile).step_by(4).map(move |x| (y, x))) {
            let at = ((i / n * slot + gutter + y) * n * slot + i % n * slot + gutter + x) * 4;
            for (s, c) in sum.iter_mut().zip(rgba.get(at..at + 4).unwrap_or(&[128, 128, 128, 255])) {
                *s += *c as u32;
            }
        }
        sum.map(|s| (s / (tile / 4).pow(2) as u32) as u8)
    };
    (0..n * n).map(average).collect()
}

/// The picture of `area`, `CELL` pixels a cell (RGBA). `tiles`: their colours (`averages`).
fn draw(map: &Map, area: Area, tiles: &[[u8; 4]], road: [u8; 3]) -> Vec<u8> {
    #[derive(Clone, Copy)]
    struct Cell {
        top: f32,
        colour: [u8; 3],
        surface: Surface,
    }
    let colour = |b: &crate::map::Block| b.faces[TOP].and_then(|t| tiles.get(t.index as usize)).filter(|c| c[3] > 127).map(|c| [c[0], c[1], c[2]]);
    // beyond the map's ring of water: more of the same
    let sea = map.blocks.values().find(|b| b.surface == Surface::Water).and_then(colour).unwrap_or([78, 170, 183]);
    let (w, h) = (area.size.x as usize, area.size.y as usize);
    let mut cells = vec![Cell { top: 0.0, colour: sea, surface: Surface::Water }; w * h];
    // from the bottom up
    for (&[x, y, z], b) in &map.blocks {
        let at = IVec2::new(x, z) - area.lo;
        if at.cmplt(IVec2::ZERO).any() || at.cmpge(area.size).any() {
            continue;
        }
        let cell = &mut cells[at.y as usize * w + at.x as usize];
        if let Some(colour) = colour(b)
            && !cell.surface.drivable()
        {
            let colour = if b.surface.drivable() { road } else { colour };
            *cell = Cell { top: y as f32 + b.max_height(), colour, surface: b.surface };
        }
    }
    let mut px = vec![255; w * h * CELL * CELL * 4];
    for (i, c) in cells.iter().enumerate() {
        let (x, y) = (i % w, i / w);
        // an edge where it goes down: the walls of buildings, the coast, bridges
        let drops = |dx: i32, dy: i32| {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            c.surface != Surface::Water && nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 && {
                let n = &cells[ny as usize * w + nx as usize];
                n.surface == Surface::Water || n.top + 0.9 < c.top
            }
        };
        let edge = [drops(-1, 0), drops(1, 0), drops(0, -1), drops(0, 1)];
        // higher is lighter, so the skyline shows
        let light = if c.surface.drivable() { 0.0 } else { ((c.top - 2.0) * 0.03).clamp(0.0, 0.3) };
        let plain = c.colour.map(|v| (v as f32 + (255.0 - v as f32) * light) as u8);
        for (u, v) in (0..CELL).flat_map(|v| (0..CELL).map(move |u| (u, v))) {
            let line = edge[0] && u == 0 || edge[1] && u == CELL - 1 || edge[2] && v == 0 || edge[3] && v == CELL - 1;
            let at = ((y * CELL + v) * w * CELL + x * CELL + u) * 4;
            px[at..at + 3].copy_from_slice(&if line { plain.map(|v| v / 2) } else { plain });
        }
    }
    px
}

/// How a mark looks: each its own shape, not just its own colour.
#[derive(Clone, Debug, PartialEq)]
enum Icon {
    /// The floor sign of a shop or a church.
    Sign(String),
    Garage,
    /// A phone in a disc of the caller's colour.
    Phone(Color),
    /// A square on its corner.
    Target(Color),
    /// The arrow, turned the way you face.
    You(f32),
}

#[derive(Clone, Debug, PartialEq)]
struct Mark {
    icon: Icon,
    at: Vec3,
    /// In the legend.
    name: String,
    /// Beside it on the map.
    label: String,
}

/// Everything marked on the map, what matters most last: that's drawn over the rest.
fn marks(map: &Map, homes: &[Home], shops: &ShopDefs, guidance: &Guidance, missions: &Missions, callers: &Callers, signs: &[(&str, &str, Vec3)], (at, heading): (Vec3, f32)) -> Vec<Mark> {
    let mark = |icon, at, name: &str| Mark { icon, at, name: name.into(), label: String::new() };
    let mut all = Vec::new();
    let title = |sprite: &str| if sprite == crate::save::MAT { Some("CHURCH") } else { shops.0.values().find(|s| s.sprite == sprite).map(|s| s.title.as_str()) };
    for o in &map.objects {
        if let Some(t) = title(&o.sprite) {
            // "GUN SHOP" as "Gun shop"
            all.push(mark(Icon::Sign(o.sprite.clone()), o.pos.into(), &(t[..1].to_uppercase() + &t[1..].to_lowercase())));
        }
    }
    for h in homes {
        let (sprite, name) = if h.owned(missions) { ("home", "Your safehouse") } else { ("home_sale", "House for sale") };
        all.push(mark(Icon::Sign(sprite.into()), h.mat(), name));
    }
    all.sort_by(|a, b| a.name.cmp(&b.name));
    let mut garages: Vec<Vec3> = Vec::new();
    for (&[x, y, z], _) in map.blocks.iter().filter(|(_, b)| b.surface == Surface::Garage) {
        let p = Vec3::new(x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5);
        if garages.iter().all(|g| g.distance(p) > GARAGE) {
            garages.push(p);
        }
    }
    all.extend(garages.into_iter().map(|p| mark(Icon::Garage, p, "Garage")));
    all.extend(signs.iter().map(|&(sprite, name, at)| mark(Icon::Sign(sprite.into()), at, name)));
    let caller = |chain: usize| callers.get(&missions.chains[chain].name);
    for c in &guidance.calls {
        let (name, colour) = caller(c.chain);
        all.push(Mark { icon: Icon::Phone(colour), at: c.at, name: format!("{name} is calling"), label: name.into() });
    }
    if let Some(at) = guidance.target {
        let colour = missions.run.as_ref().and_then(|r| r.chain).map_or(TARGET_COLOR, |c| caller(c).1);
        all.push(mark(Icon::Target(colour), at, "Mission target"));
    }
    all.push(mark(Icon::You(heading), at, "You"));
    all
}

const DARK: Color = Color::srgb_u8(20, 16, 28);

fn spawn_icon(parent: &mut ChildSpawnerCommands, icon: &Icon, kit: &Kit, assets: &AssetServer, arrow: &Handle<Image>) {
    let node = |size: f32, round: Val| Node {
        width: px(size),
        height: px(size),
        flex_shrink: 0.0,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border: UiRect::all(px(2)),
        border_radius: BorderRadius::all(round),
        ..default()
    };
    let bare = |size: f32| Node { width: px(size), height: px(size), flex_shrink: 0.0, ..default() };
    let edge = BorderColor::all(DARK);
    match icon {
        Icon::Sign(sprite) => _ = parent.spawn((bare(24.0), ImageNode::new(assets.load(format!("textures/{sprite}.png"))))),
        Icon::Garage => _ = parent.spawn((node(21.0, px(3)), BackgroundColor(style::LEMON), edge, children![(Text::new("G"), kit.body(16.0), TextColor(DARK))])),
        Icon::Phone(colour) => _ = parent.spawn((node(26.0, percent(50)), BackgroundColor(*colour), edge, children![(bare(20.0), ImageNode::new(assets.load("textures/phone_booth.png")))])),
        Icon::Target(colour) => {
            _ = parent.spawn((
                node(23.0, px(0)),
                UiTransform::from_rotation(Rot2::FRAC_PI_4),
                BackgroundColor(*colour),
                edge,
                children![(bare(9.0), BackgroundColor(DARK))],
            ))
        }
        Icon::You(heading) => _ = parent.spawn((bare(28.0), ImageNode::new(arrow.clone()), UiTransform::from_rotation(Rot2::radians(*heading)))),
    }
}

/// Puts the map and its legend on a screen that just opened.
#[allow(clippy::too_many_arguments)]
fn fill(
    mut commands: Commands,
    screen: Query<Entity, Added<MapScreen>>,
    (map, level, shops, homes, packages, jumps): (Res<MapRes>, Res<Level>, Res<ShopDefs>, Res<HomeDefs>, Option<Res<PackageDefs>>, Option<Res<JumpDefs>>),
    (guidance, missions, callers): (Res<Guidance>, Res<Missions>, Res<Callers>),
    (assets, mut images): (Res<AssetServer>, ResMut<Assets<Image>>),
    look: Look,
    (driving, jobs): (Res<Driving>, Option<Res<StreetJobs>>),
    player: Single<&Player>,
    cars: Query<&Car>,
) {
    let Ok(screen) = screen.single() else { return };
    let kit = look.kit();
    let me = driving.0.and_then(|e| cars.get(e).ok()).map_or((player.pos, player.heading), |c| (c.pos, c.heading));
    let signs = jobs.map(|j| j.signs(&level.name, &missions.unlocked)).unwrap_or_default();
    let marks = marks(&map.map, homes.of(&level), &shops, &guidance, &missions, &callers, &signs, me);

    let area = Area::of(&map.map);
    let atlas = images.get(&assets.load::<Image>(&level.atlas)).and_then(|i| i.data.as_deref()).unwrap_or_default();
    let road = if kit.neon() { [58, 44, 80] } else { [226, 190, 120] };
    let size = area.size.as_uvec2() * CELL as u32;
    let mut picture = Image::new(
        Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
        TextureDimension::D2,
        draw(&map.map, area, &averages(atlas), road),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    picture.sampler = ImageSampler::linear();
    let (picture, arrow) = (images.add(picture), images.add(arrow_image()));

    let back = if kit.neon() { Color::srgb_u8(28, 18, 46) } else { Color::srgb_u8(12, 10, 16) };
    let root = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), padding: UiRect::all(px(PAD)), column_gap: px(PAD), ..default() };
    // over the HUD and the ferry's dark
    commands.entity(screen).insert((GlobalZIndex(15), root, BackgroundColor(back))).with_children(|root| {
        root.spawn(kit.panel(
            Node { width: px(SIDE), flex_shrink: 0.0, flex_direction: FlexDirection::Column, row_gap: px(6), padding: UiRect::axes(px(16), px(12)), ..default() },
            style::PINK,
        ))
        .with_children(|side| {
            side.spawn((Text::new(kit.words(&level.title)), kit.title(52.0)));
            side.spawn(Node { overflow: Overflow::clip(), ..default() }).with_child(kit.checkers(false));
            let mut named: Vec<&str> = Vec::new();
            for m in marks.iter().rev() {
                if named.contains(&m.name.as_str()) {
                    continue;
                }
                named.push(&m.name);
                side.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), height: px(34), ..default() }).with_children(|row| {
                    row.spawn(Node { width: px(34), flex_shrink: 0.0, justify_content: JustifyContent::Center, ..default() })
                        // facing north, whichever way you do
                        .with_children(|p| spawn_icon(p, if let Icon::You(_) = m.icon { &Icon::You(0.0) } else { &m.icon }, &kit, &assets, &arrow));
                    row.spawn((Text::new(&m.name), kit.body(18.0), TextColor(Color::WHITE)));
                });
            }
            if !guidance.objective.is_empty() {
                side.spawn((Text::new(&guidance.objective), kit.body(18.0), TextColor(kit.heading()), Node { margin: UiRect::top(px(10)), ..default() }));
            }
            let found = packages.map(|p| format!("Hidden packages: {} of {}", p.found(&level.name, &missions), p.of(&level.name).len()));
            let jumped = jumps.map(|j| format!("Stunt jumps: {} of {}", j.done(&level.name, &missions), j.of(&level.name).len()));
            for line in found.into_iter().chain(jumped) {
                side.spawn((Text::new(line), kit.body(18.0), TextColor(Color::WHITE), Node { margin: UiRect::top(px(10)), ..default() }));
            }
            let keys = format!("{} or {}: back to the game", key_name(MAP_KEY), key_name(KeyCode::Escape));
            side.spawn((Text::new(keys), kit.body(15.0), TextColor(kit.keys()), Node { margin: UiRect::top(auto()), ..default() }));
        });
        root.spawn(Node { flex_grow: 1.0, justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }).with_children(|middle| {
            middle.spawn((Sheet(area.size.as_vec2()), Node { flex_shrink: 0.0, ..default() }, ImageNode::new(picture))).with_children(|sheet| {
                // no size of its own: what's in it is around the spot
                let spot = |m: &Mark| {
                    let at = area.place(m.at) * 100.0;
                    Node { position_type: PositionType::Absolute, left: percent(at.x), top: percent(at.y), width: px(0), height: px(0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }
                };
                for m in &marks {
                    sheet.spawn(spot(m)).with_children(|spot| spawn_icon(spot, &m.icon, &kit, &assets, &arrow));
                }
                // the names over all of them
                for m in marks.iter().filter(|m| !m.label.is_empty()) {
                    sheet.spawn(spot(m)).with_child((
                        Text::new(&m.label),
                        kit.body(14.0),
                        TextColor(Color::WHITE),
                        BackgroundColor(DARK.with_alpha(0.8)),
                        Node { position_type: PositionType::Absolute, left: px(14), padding: UiRect::horizontal(px(4)), border_radius: BorderRadius::all(px(4)), ..default() },
                    ));
                }
            });
        });
    });
}

/// The picture as big as the window has room for beside the legend.
fn fit(mut sheet: Query<(&Sheet, &mut Node)>, window: Query<&Window, With<PrimaryWindow>>) {
    let (Ok((sheet, mut node)), Ok(window)) = (sheet.single_mut(), window.single()) else { return };
    let room = window.size() - Vec2::new(SIDE + 3.0 * PAD, 2.0 * PAD);
    let size = sheet.0 * (room / sheet.0).min_element().max(0.0);
    let (w, h) = (px(size.x), px(size.y));
    if (node.width, node.height) != (w, h) {
        (node.width, node.height) = (w, h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::maps;
    use crate::map::{Object, Tile};
    use crate::missions::{Call, Chain, Run};

    /// Sea with land at x 10..20, z 30..35, a road at z 32 with something over it at x 12, and a
    /// two-storey building at (15, 30).
    fn island() -> Map {
        let mut map = Map::default();
        let tile = |i| [Some(Tile { index: i, ..default() }); 5];
        for (x, z) in (0..40).flat_map(|x| (0..40).map(move |z| (x, z))) {
            let land = (10..20).contains(&x) && (30..35).contains(&z);
            let (surface, i) = if !land { (Surface::Water, 0) } else if z == 32 { (Surface::Road, 1) } else { (Surface::Ground, 2) };
            map.blocks.insert([x, 0, z], crate::map::Block { faces: tile(i), ..maps::block(surface) });
        }
        for at in [[12, 2, 32], [15, 1, 30], [15, 2, 30]] {
            map.blocks.insert(at, crate::map::Block { faces: tile(3), ..maps::block(Surface::Ground) });
        }
        map
    }

    #[test]
    fn a_place_in_the_world_is_there_on_the_map() {
        let area = Area::of(&island());
        assert_eq!(area, Area { lo: IVec2::new(7, 27), size: IVec2::new(16, 11) }, "the land and three cells of sea");
        assert_eq!(area.place(Vec3::new(15.0, 1.0, 32.5)), Vec2::splat(0.5));
        assert_eq!(area.place(Vec3::new(7.0, 5.0, 38.0)), Vec2::new(0.0, 1.0), "west is left, south is down");
        assert_eq!(area.place(Vec3::new(-50.0, 1.0, 32.5)), Vec2::new(0.0, 0.5), "far out at sea: at the edge");
        assert_eq!(Area::of(&Map::default()).size, IVec2::ONE);

        // the middle of a cell on the picture
        let px = draw(&island(), area, &[[0, 0, 200, 255], [9, 9, 9, 255], [0, 100, 0, 255], [100, 0, 0, 255]], [250, 250, 250]);
        let at = |x: i32, z: i32, u: usize, v: usize| {
            let (x, y) = ((x - area.lo.x) as usize * CELL + u, (z - area.lo.y) as usize * CELL + v);
            let i = (y * area.size.x as usize * CELL + x) * 4;
            [px[i], px[i + 1], px[i + 2]]
        };
        assert_eq!(at(8, 28, 3, 3), [0, 0, 200], "sea");
        assert_eq!(at(17, 33, 3, 3), [0, 100, 0], "land");
        assert_eq!([at(17, 32, 3, 3), at(12, 32, 3, 3)], [[250; 3]; 2], "the road, also under something");
        assert!(at(15, 30, 3, 3)[0] > 100 && at(15, 30, 0, 3)[0] < 60, "a building, lighter, with an edge");
        assert_eq!(at(10, 33, 0, 3), [0, 50, 0], "the coast");
    }

    #[test]
    fn what_is_marked() {
        let mut map = island();
        maps::paint(&mut map, 11..13, 34..35, Surface::Garage);
        maps::paint(&mut map, 19..20, 34..35, Surface::Garage);
        let object = |sprite: &str| Object { pos: [16.0, 1.0, 33.0], angle: 0.0, sprite: sprite.into(), size: [0.4; 2], lift: 0.0, radius: 0.0, trunk: 0.0 };
        map.objects = ["tree_top", "shop_police", "phone_booth", "shop_guns", "shop_hospital", "shop_clothes", "church"].map(object).to_vec();
        let shops = ShopDefs::load(crate::shops::SHOPS_FILE).unwrap();
        let callers = Callers([("Jake".to_string(), [1, 2, 3])].into());
        let mut missions = Missions::new(vec![Chain { name: "jake".into(), missions: vec!["jake_1_intro".into()] }]);
        let signs = [("race_start", "Street race", Vec3::Y)];
        let names = |g: &Guidance, m: &Missions| marks(&map, &[], &shops, g, m, &callers, &signs, (Vec3::ZERO, 1.0)).into_iter().map(|m| m.name).collect::<Vec<_>>();
        let places = ["Church", "Clothes", "Gun shop", "Hospital", "Police", "Garage", "Garage", "Street race"];
        assert_eq!(names(&default(), &missions), [&places[..], &["You"]].concat(), "no trees, no phone that doesn't ring");

        let mut guidance = Guidance { calls: vec![Call { chain: 0, phone: 0, at: Vec3::X }], ..default() };
        assert_eq!(names(&guidance, &missions), [&places[..], &["Jake is calling", "You"]].concat());
        guidance = Guidance { target: Some(Vec3::Z), ..default() };
        missions.run = Some(Run::new("jake_1_intro", Some(0)));
        let all = marks(&map, &[], &shops, &guidance, &missions, &callers, &signs, (Vec3::ZERO, 1.0));
        let target = Mark { icon: Icon::Target(Color::srgb_u8(1, 2, 3)), at: Vec3::Z, name: "Mission target".into(), label: String::new() };
        let you = Mark { icon: Icon::You(1.0), at: Vec3::ZERO, name: "You".into(), label: String::new() };
        assert_eq!(all[places.len()..], [target, you], "in the caller's colour; you on top");
    }
}
