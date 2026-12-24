//! In-game level editor. Build mode: stack and remove boxes and ramps. Paint mode: paint the face
//! under the mouse, with rotate/flip. Save/load to RON: the map of the level picked in the panel.

use crate::AppState;
use crate::map::{ATLAS_GUTTER, ATLAS_TILE_PX, ATLAS_TILES, Block, Dir, FULL, Hit, MAX_LEVELS, Map, Object, ParkingSpace, Surface, Tile, build_mesh, changed_cells, chunk_cells, chunk_of, chunks_touched, raycast};
use crate::daynight::{EditorClock, TimeOfDay, clock_text};
use crate::levels::{Edited, GoTo, Level, Levels};
use crate::sprite;
use bevy::light::NotShadowCaster;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::input::{egui_wants_any_keyboard_input, egui_wants_any_pointer_input};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, EguiTextureHandle, egui};

/// The map file to load at startup instead of the level's (scenarios pick a test map with it).
// ponytail: only setup reads it; the editor's Save/Load buttons stay on the level's
#[derive(Resource)]
pub struct MapFile(pub String);

pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MeshView>()
            .add_systems(Startup, setup)
            .add_systems(First, reindex_objects)
            .add_systems(EguiPrimaryContextPass, ui.run_if(in_state(AppState::Editor)))
            .add_systems(
                Update,
                (
                    (
                        keys.run_if(not(egui_wants_any_keyboard_input)),
                        (view, click).run_if(not(egui_wants_any_pointer_input)),
                        camera_follow,
                        draw_cursor,
                        editor_view,
                    )
                        .run_if(in_state(AppState::Editor)),
                    rebuild_mesh,
                    sync_objects,
                    show_textures,
                )
                    .chain(),
            );
    }
}

/// What of the map is drawn how.
#[derive(Resource, Default, PartialEq, Clone)]
pub struct MeshView {
    /// Levels above this are not drawn (the editor's "hide above").
    pub hide_above: Option<i32>,
    /// Drawn see-through: the building the player is in (the game).
    pub see_through: BTreeSet<[i32; 3]>,
}

/// The map being edited. Bump `generation` on every change so the mesh gets rebuilt.
#[derive(Resource, Default)]
pub struct MapRes {
    pub map: Map,
    pub generation: u64,
}

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    /// Left click: add a block on the face under the mouse. Right click: remove the block.
    Build,
    /// Left click/drag: paint (or clear) faces. Right click: pick the tile.
    Paint,
}

#[derive(PartialEq, Clone, Copy)]
enum ShapeKind {
    Box,
    Ramp,
}

#[derive(PartialEq, Clone, Copy)]
enum BuildTool {
    /// Left: add a block against the face under the mouse. Right: remove it.
    Place,
    /// Left/right: raise/lower the top corner nearest the mouse. Shift: all four.
    Corners,
    /// Left: put the chosen sprite where the mouse is. Right: remove the nearest one.
    Objects,
    /// Road traffic directions. Left near a cell's edge: allow/forbid leaving that way.
    /// Right: back to automatic.
    Traffic,
    /// Parking bays. Left: paint one where the mouse is (R turns it). Right: remove the one under the mouse.
    Parking,
}

/// The side of a cell nearest to (fx, fz) within it.
fn nearest_side(fx: f32, fz: f32) -> Dir {
    let (dx, dz) = (fx - 0.5, fz - 0.5);
    match (dx.abs() > dz.abs(), dx > 0.0, dz > 0.0) {
        (true, true, _) => Dir::East,
        (true, false, _) => Dir::West,
        (false, _, true) => Dir::South,
        (false, _, false) => Dir::North,
    }
}

/// Settings for new objects.
struct ObjectBrush {
    sprite: String,
    size: f32,
    lift: f32,
    radius: f32,
    trunk: f32,
    angle: f32,
    random_turn: bool,
}

/// Which faces of the clicked block a paint click changes.
#[derive(PartialEq, Clone, Copy)]
enum Apply {
    Face,
    AllSides,
    All,
}

impl Apply {
    fn faces(self, hit: &Hit) -> Vec<usize> {
        match self {
            Apply::Face => hit.face().into_iter().collect(),
            Apply::AllSides => (1..5).collect(),
            Apply::All => (0..5).collect(),
        }
    }
}

#[derive(Resource)]
pub struct Editor {
    /// `MapRes::generation` as last saved or loaded: another one is unsaved edits.
    pub saved: u64,
    mode: Mode,
    /// Floor used when clicking empty space, and the cut-off for `hide_above`. The game starts on it.
    pub level: i32,
    tool: BuildTool,
    shape: ShapeKind,
    ramp_dir: Dir,
    /// New blocks get side walls; off = surface only (top face).
    walls: bool,
    /// Corner tool moves the matching corners of neighbouring blocks too.
    shared: bool,
    /// Corner tool: the grid point under the mouse, for the marker.
    corner_marker: Option<Vec3>,
    brush: ObjectBrush,
    /// Every image in assets/textures (except walk sheets), for the object palette.
    sprites: Vec<(String, Handle<Image>)>,
    sprite_tex: Vec<egui::TextureId>,
    /// Objects mode: only presets whose name contains this.
    search: String,
    tile: Tile,
    apply: Apply,
    /// Paint mode: clear faces instead of painting them.
    clear: bool,
    collides: bool,
    /// Surface of new blocks.
    surface: Surface,
    hide_above: bool,
    textures: bool,
    /// Where the camera looks; the game starts here.
    pub focus: Vec3,
    distance: f32,
    /// Camera turn around the vertical axis, radians (0 = north up).
    yaw: f32,
    /// Camera tilt from straight down, radians.
    pitch: f32,
    /// Block and face under the mouse.
    hover: Option<Hit>,
    /// Where a build click would add a block.
    place: Option<IVec3>,
    pub status: String,
    /// Another level was picked with unsaved edits (at this generation): it said so, the next time it goes.
    warned: Option<(String, u64)>,
    atlas: Handle<Image>,
    atlas_tex: Option<egui::TextureId>,
}

impl Editor {
    /// Another level is picked, the map now at `generation`: with unsaved edits it warns first.
    fn pick(&mut self, level: &Level, generation: u64, edited: &mut Edited) -> Option<GoTo> {
        let ask = Some((level.name.clone(), generation));
        if generation != self.saved && self.warned != ask {
            self.status = format!("unsaved edits: Save first, or click {} again to lose them", level.title);
            self.warned = ask;
            return None;
        }
        match GoTo::new(level, edited) {
            Ok(go) => Some(GoTo { lose_edits: true, ..go }),
            Err(e) => {
                self.status = format!("load failed: {e}");
                None
            }
        }
    }

    /// New block in the current shape. Copies the textures of `like` (the block it was built
    /// against, so stacking a building keeps its walls); faces it lacks get the paint tile.
    fn new_block(&self, like: Option<&Block>) -> Block {
        let mut faces = [Some(self.tile); 5];
        if let Some(b) = like {
            for (f, src) in faces.iter_mut().zip(b.faces) {
                *f = src.or(*f);
            }
        }
        let corners = match self.shape {
            ShapeKind::Box => [FULL; 4],
            ShapeKind::Ramp => Block::ramp(self.ramp_dir),
        };
        if !self.walls {
            faces = [faces[0], None, None, None, None];
        }
        Block { corners, faces, collides: self.collides, surface: self.surface, flow: 0 }
    }
}

/// One chunk of the map's mesh (`map::CHUNK`).
#[derive(Component)]
struct MapMesh;

/// The material of the map's chunks.
#[derive(Resource)]
pub struct MapMaterial(pub Handle<StandardMaterial>);

/// The see-through building's mesh.
#[derive(Component)]
pub struct MapGlass;

fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (file, level): (Option<Res<MapFile>>, Res<Level>),
) {
    let atlas = assets.load(&level.atlas);
    let mut names: Vec<String> = std::fs::read_dir("assets/textures")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".png").map(String::from))
        .filter(|n| !n.ends_with("_walk"))
        .collect();
    names.sort();
    let sprites = names.into_iter().map(|n| (n.clone(), assets.load(format!("textures/{n}.png")))).collect();
    let path = file.map_or(level.map.clone(), |f| f.0.clone());
    let (map, status) = match Map::load(&path) {
        Ok(m) => (m, format!("loaded {path}")),
        Err(_) => (Map::default(), "new map".into()),
    };
    // start over the middle of the map
    let focus = map.middle();
    commands.insert_resource(MapRes { map, generation: 1 });
    commands.insert_resource(Editor {
        saved: 1,
        mode: Mode::Build,
        level: 0,
        tool: BuildTool::Place,
        shape: ShapeKind::Box,
        ramp_dir: Dir::North,
        walls: true,
        shared: true,
        corner_marker: None,
        brush: ObjectBrush {
            sprite: "tree_top".into(),
            size: 0.55,
            lift: 0.5,
            radius: 0.07,
            trunk: 0.03,
            angle: 0.0,
            random_turn: true,
        },
        sprites,
        sprite_tex: Vec::new(),
        search: String::new(),
        tile: Tile::default(),
        apply: Apply::Face,
        clear: false,
        collides: true,
        surface: Surface::Ground,
        hide_above: false,
        textures: true,
        focus,
        distance: 25.0,
        yaw: 0.0,
        pitch: 0.0,
        hover: None,
        place: None,
        status,
        warned: None,
        atlas: atlas.clone(),
        atlas_tex: None,
    });

    // the building the player is in, drawn faint; no shadow so the room stays lit
    commands.spawn((
        MapGlass,
        NotShadowCaster,
        Mesh3d(meshes.add(build_mesh(&Map::default(), [], |_| false))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 1.0, 1.0, 0.2),
            base_color_texture: Some(atlas.clone()),
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            double_sided: true,
            perceptual_roughness: 1.0,
            ..default()
        })),
    ));
    commands.insert_resource(MapMaterial(materials.add(StandardMaterial {
            base_color_texture: Some(atlas),
            // pixels are either drawn or not: cheap, and no sorting problems for lamps/fences
            alpha_mode: AlphaMode::Mask(0.5),
            // see the far side of see-through boxes
            cull_mode: None,
            double_sided: true,
            perceptual_roughness: 1.0,
            ..default()
    })));
    commands.spawn(Camera3d::default());
    commands.spawn((
        DirectionalLight { shadow_maps_enabled: true, illuminance: 6000.0, ..default() },
        Transform::from_xyz(6.0, 6.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight { brightness: 300.0, ..default() });
}

fn keys(input: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut ed: ResMut<Editor>, mut map: ResMut<MapRes>, mut tod: ResMut<TimeOfDay>) {
    tod.jump(&input);
    let mut pan = Vec3::ZERO;
    for (k, d) in [
        (KeyCode::KeyW, Vec3::NEG_Z),
        (KeyCode::KeyS, Vec3::Z),
        (KeyCode::KeyA, Vec3::NEG_X),
        (KeyCode::KeyD, Vec3::X),
    ] {
        if input.pressed(k) {
            pan += d;
        }
    }
    if pan != Vec3::ZERO {
        let speed = ed.distance * time.delta_secs();
        // pan relative to the view, so W is always "up the screen"
        let step = Quat::from_rotation_y(ed.yaw) * pan * speed;
        ed.focus += step;
    }
    if input.just_pressed(KeyCode::KeyE) {
        ed.level += 1;
    }
    if input.just_pressed(KeyCode::KeyQ) {
        ed.level -= 1;
    }
    let shift = input.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if input.just_pressed(KeyCode::KeyR) {
        match (ed.mode, ed.hover) {
            // objects: turn the next object by 45 degrees
            (Mode::Build, _) if matches!(ed.tool, BuildTool::Objects | BuildTool::Parking) => {
                let turn = std::f32::consts::FRAC_PI_4 * if shift { -1.0 } else { 1.0 };
                ed.brush.angle = (ed.brush.angle + turn).rem_euclid(std::f32::consts::TAU);
                ed.brush.random_turn = false;
            }
            // build: turn the block under the mouse (Shift: the other way)
            (Mode::Build, Some(h)) => {
                if let Some(b) = map.map.blocks.get_mut(&h.cell.to_array()) {
                    for _ in 0..if shift { 3 } else { 1 } {
                        *b = b.rotated();
                    }
                    map.generation += 1;
                }
            }
            (Mode::Build, None) => {}
            // paint: turn the brush and the texture on the face(s) under the mouse
            (Mode::Paint, hover) => {
                let turns = if shift { 3 } else { 1 };
                ed.tile.rot = (ed.tile.rot + turns) % 4;
                edit_hovered_tiles(&mut map, hover, ed.apply, |t| t.rot = (t.rot + turns) % 4);
            }
        }
    }
    if input.just_pressed(KeyCode::KeyF) {
        ed.tile.flip = !ed.tile.flip;
        if ed.mode == Mode::Paint {
            edit_hovered_tiles(&mut map, ed.hover, ed.apply, |t| t.flip = !t.flip);
        }
    }
    if input.just_pressed(KeyCode::KeyT) {
        ed.ramp_dir = ed.ramp_dir.rotated(if shift { 3 } else { 1 });
    }
    if input.just_pressed(KeyCode::Digit1) {
        ed.tool = BuildTool::Place;
    }
    if input.just_pressed(KeyCode::Digit2) {
        ed.tool = BuildTool::Corners;
    }
    if input.just_pressed(KeyCode::Digit3) {
        (ed.mode, ed.tool) = (Mode::Build, BuildTool::Objects);
    }
    if input.just_pressed(KeyCode::Digit4) {
        ed.tool = BuildTool::Traffic;
    }
    if input.just_pressed(KeyCode::Digit5) {
        ed.tool = BuildTool::Parking;
    }
    // Tab: Build, Objects, Paint. Objects is the object tool of Build mode, shown as its own mode.
    if input.just_pressed(KeyCode::Tab) {
        (ed.mode, ed.tool) = match (ed.mode, ed.tool) {
            (Mode::Build, BuildTool::Objects) => (Mode::Paint, BuildTool::Place),
            (Mode::Build, _) => (Mode::Build, BuildTool::Objects),
            (Mode::Paint, _) => (Mode::Build, BuildTool::Place),
        };
    }
    // G: next surface for the block under the mouse (ground, road, crossing, garage, water)
    if input.just_pressed(KeyCode::KeyG)
        && ed.mode == Mode::Build
        && let Some(b) = ed.hover.and_then(|h| map.map.blocks.get_mut(&h.cell.to_array()))
    {
        b.surface = b.surface.next();
        ed.status = format!("block surface: {:?}", b.surface);
        map.generation += 1;
    }
    if input.just_pressed(KeyCode::KeyX) {
        ed.textures = !ed.textures;
    }
}

/// Change the tiles on the painted faces of the hovered block (per `apply`).
fn edit_hovered_tiles(map: &mut MapRes, hover: Option<Hit>, apply: Apply, f: impl Fn(&mut Tile)) {
    let Some(h) = hover else { return };
    let Some(b) = map.map.blocks.get_mut(&h.cell.to_array()) else { return };
    for i in apply.faces(&h) {
        if let Some(t) = &mut b.faces[i] {
            f(t);
        }
    }
    map.generation += 1;
}

/// Scroll zooms; middle-drag or Alt + left-drag turns and tilts the view.
fn view(
    scroll: Res<AccumulatedMouseScroll>,
    motion: Res<AccumulatedMouseMotion>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut ed: ResMut<Editor>,
) {
    if scroll.delta.y != 0.0 {
        ed.distance = (ed.distance * (1.0 - scroll.delta.y * 0.1)).clamp(4.0, 120.0);
    }
    if rotating(&mouse, &keys) && motion.delta != Vec2::ZERO {
        ed.yaw -= motion.delta.x * 0.005;
        // ponytail: max tilt ~70 degrees; more shows the sky, which nothing draws yet
        ed.pitch = (ed.pitch - motion.delta.y * 0.005).clamp(0.0, 1.2);
    }
}

fn rotating(mouse: &ButtonInput<MouseButton>, keys: &ButtonInput<KeyCode>) -> bool {
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    mouse.pressed(MouseButton::Middle) || (alt && mouse.pressed(MouseButton::Left))
}

fn camera_follow(ed: Res<Editor>, mut cam: Single<&mut Transform, With<Camera3d>>) {
    // yaw 0 + pitch 0 = straight down with north at the top of the screen
    let rot = Quat::from_rotation_y(ed.yaw) * Quat::from_rotation_x(ed.pitch);
    let eye = ed.focus + rot * Vec3::Y * ed.distance;
    **cam = Transform::from_translation(eye).looking_at(ed.focus, rot * Vec3::NEG_Z);
}

/// The exact ground point under a top-face hit (sloped tops included).
fn ground_point(map: &Map, h: &Hit) -> Vec3 {
    let b = map.blocks.get(&h.cell.to_array());
    let (fx, fz) = (h.point.x - h.cell.x as f32, h.point.z - h.cell.z as f32);
    h.point.with_y(h.cell.y as f32 + b.map_or(1.0, |b| b.top_height(fx.clamp(0.0, 1.0), fz.clamp(0.0, 1.0))))
}

fn click(
    images: Res<Assets<Image>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<(&Camera, &GlobalTransform)>,
    mut ed: ResMut<Editor>,
    mut map: ResMut<MapRes>,
) {
    let ray = window.cursor_position().and_then(|p| cam.0.viewport_to_world(cam.1, p).ok());
    let Some(ray) = ray else {
        (ed.hover, ed.place) = (None, None);
        return;
    };
    let max_level = ed.hide_above.then_some(ed.level);
    let hover = raycast(&map.map, ray.origin, *ray.direction, max_level);
    // build against the face under the mouse; over empty space, on the floor of the edit level
    let place = match hover {
        // on top of a tall block: the first free level above it
        Some(h) if h.normal == IVec3::Y => {
            let height = map.map.blocks.get(&h.cell.to_array()).map_or(1.0, |b| b.max_height());
            Some(h.cell + IVec3::Y * (height.ceil() as i32).max(1))
        }
        Some(h) if h.normal != IVec3::ZERO => Some(h.cell + h.normal),
        Some(_) => None,
        None => {
            let t = (ed.level as f32 - ray.origin.y) / ray.direction.y;
            (t.is_finite() && t > 0.0).then(|| {
                let p = ray.origin + *ray.direction * t;
                IVec3::new(p.x.floor() as i32, ed.level, p.z.floor() as i32)
            })
        }
    };
    (ed.hover, ed.place) = (hover, place);
    // corner tool: the grid point nearest the mouse on the hovered block
    let vertex = hover.map(|h| (h.point.x.round() as i32, h.point.z.round() as i32));
    ed.corner_marker = hover.zip(vertex).and_then(|(h, (vx, vz))| {
        let b = map.map.blocks.get(&h.cell.to_array())?;
        let i = (0..4).find(|&i| Map::vertex(h.cell, i) == (vx, vz))?;
        Some(Vec3::new(vx as f32, h.cell.y as f32 + b.height(i), vz as f32))
    });
    if rotating(&mouse, &keys) {
        return;
    }

    let changed = match ed.mode {
        Mode::Build if ed.tool == BuildTool::Traffic => match hover {
            Some(h) if map.map.is_road(h.cell) => {
                let (fx, fz) = (h.point.x - h.cell.x as f32, h.point.z - h.cell.z as f32);
                let side = nearest_side(fx, fz);
                let auto: u8 = map.map.exits(h.cell).iter().map(|d| d.bit()).sum();
                let b = map.map.blocks.get_mut(&h.cell.to_array()).unwrap();
                if mouse.just_pressed(MouseButton::Left) {
                    // the first change starts from what was automatic
                    // ponytail: removing the last exit makes it automatic again (0 means automatic)
                    b.flow = if b.flow == 0 { auto } else { b.flow } ^ side.bit();
                    true
                } else if mouse.just_pressed(MouseButton::Right) && b.flow != 0 {
                    b.flow = 0;
                    true
                } else {
                    false
                }
            }
            _ => false,
        },
        Mode::Build if ed.tool == BuildTool::Parking => match hover {
            Some(h) if h.face() == Some(crate::map::TOP) => {
                let at = ground_point(&map.map, &h);
                if mouse.just_pressed(MouseButton::Left) {
                    map.map.parking.push(ParkingSpace { pos: at.to_array(), angle: ed.brush.angle, size: crate::parking::BAY_SIZE });
                    true
                } else if mouse.just_pressed(MouseButton::Right) {
                    let hit = map.map.parking.iter().position(|b| b.covers(at.xz()));
                    hit.map(|i| map.map.parking.remove(i)).is_some()
                } else {
                    false
                }
            }
            _ => false,
        },
        Mode::Build if ed.tool == BuildTool::Objects => match hover {
            Some(h) if h.face() == Some(crate::map::TOP) => {
                let at = ground_point(&map.map, &h);
                if mouse.just_pressed(MouseButton::Left) {
                    let b = &ed.brush;
                    // cheap scatter: a turn derived from the spot, so trees don't all line up
                    let angle = if b.random_turn { ((at.x * 12.9898 + at.z * 78.233).sin() * 43758.545).fract().abs() * std::f32::consts::TAU } else { b.angle };
                    let aspect = ed.sprites.iter().find(|(n, _)| *n == b.sprite).and_then(|(_, img)| images.get(img)).map_or(1.0, |i| i.height() as f32 / i.width() as f32);
                    map.map.objects.push(Object {
                        pos: at.to_array(),
                        angle,
                        sprite: b.sprite.clone(),
                        size: [b.size, b.size * aspect],
                        lift: b.lift,
                        radius: b.radius,
                        trunk: b.trunk,
                    });
                    true
                } else if mouse.just_pressed(MouseButton::Right) {
                    let near = map.map.objects.iter().enumerate()
                        .map(|(i, o)| (i, Vec3::from(o.pos).distance(at), o.size[0].max(o.size[1]) / 2.0))
                        .filter(|&(_, d, reach)| d < reach.max(0.2))
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    near.map(|(i, _, _)| map.map.objects.remove(i)).is_some()
                } else {
                    false
                }
            }
            _ => false,
        },
        Mode::Build if ed.tool == BuildTool::Corners => {
            let delta = if mouse.just_pressed(MouseButton::Left) {
                1
            } else if mouse.just_pressed(MouseButton::Right) {
                -1
            } else {
                0
            };
            match (hover, vertex) {
                (Some(h), Some(v)) if delta != 0 => {
                    if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
                        (0..4).fold(false, |any, i| map.map.move_corner(h.cell, Map::vertex(h.cell, i), delta, ed.shared) | any)
                    } else {
                        map.map.move_corner(h.cell, v, delta, ed.shared)
                    }
                }
                _ => false,
            }
        }
        Mode::Build => {
            // single clicks: holding the button would keep stacking towards the camera
            if mouse.just_pressed(MouseButton::Left) && let Some(p) = place {
                let like = hover.and_then(|h| map.map.blocks.get(&h.cell.to_array()));
                let b = ed.new_block(like);
                map.map.blocks.insert(p.to_array(), b) != Some(b)
            } else if mouse.just_pressed(MouseButton::Right) && let Some(h) = hover {
                map.map.blocks.remove(&h.cell.to_array()).is_some()
            } else {
                false
            }
        }
        Mode::Paint => {
            let Some(h) = hover else { return };
            if mouse.just_pressed(MouseButton::Right) {
                let b = map.map.blocks.get(&h.cell.to_array());
                if let Some(t) = b.and_then(|b| ed.apply.faces(&h).iter().find_map(|&f| b.faces[f])) {
                    ed.tile = t;
                }
                false
            } else if mouse.pressed(MouseButton::Left) {
                let tile = (!ed.clear).then_some(ed.tile);
                let faces = ed.apply.faces(&h);
                map.map.blocks.get_mut(&h.cell.to_array()).is_some_and(|b| {
                    let before = *b;
                    for f in faces {
                        b.faces[f] = tile;
                    }
                    *b != before
                })
            } else {
                false
            }
        }
    };
    // only touch the resource mutably on a real change
    if changed {
        map.generation += 1;
    }
}

fn draw_cursor(ed: Res<Editor>, map: Res<MapRes>, mut gizmos: Gizmos) {
    let size = 40;
    let centre = Vec3::new(ed.focus.x.round(), ed.level as f32 + 0.01, ed.focus.z.round());
    gizmos.grid(
        Isometry3d::new(centre, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        UVec2::splat(size),
        Vec2::ONE,
        Color::srgba(1.0, 1.0, 1.0, 0.15),
    );
    let cell = |c: IVec3| Transform::from_translation(c.as_vec3() + Vec3::splat(0.5));
    match ed.mode {
        Mode::Build if ed.tool == BuildTool::Traffic => {
            // where traffic may go from each road cell near the camera; cyan = set by hand
            let near = |k: &[i32; 3]| (k[0] as f32 - ed.focus.x).abs() < 25.0 && (k[2] as f32 - ed.focus.z).abs() < 25.0;
            for (&k, b) in map.map.blocks.iter().filter(|(k, b)| b.surface.drivable() && near(k)) {
                let cell = IVec3::from_array(k);
                let centre = cell.as_vec3() + Vec3::new(0.5, b.max_height() + 0.03, 0.5);
                let colour = if b.flow == 0 { Color::srgba(1.0, 1.0, 1.0, 0.5) } else { Color::srgb(0.2, 0.9, 1.0) };
                for d in map.map.exits(cell) {
                    gizmos.arrow(centre, centre + d.normal() * 0.42, colour);
                }
            }
            if let Some(h) = ed.hover.filter(|h| map.map.is_road(h.cell)) {
                let side = nearest_side(h.point.x - h.cell.x as f32, h.point.z - h.cell.z as f32);
                let centre = h.cell.as_vec3() + Vec3::new(0.5, h.point.y - h.cell.y as f32 + 0.05, 0.5);
                gizmos.line(centre + side.normal() * 0.5 - Vec3::new(side.normal().z, 0.0, side.normal().x) * 0.5,
                            centre + side.normal() * 0.5 + Vec3::new(side.normal().z, 0.0, side.normal().x) * 0.5,
                            Color::srgb(1.0, 0.9, 0.2));
            }
        }
        Mode::Build if ed.tool == BuildTool::Objects => {
            if let Some(h) = ed.hover.filter(|h| h.face() == Some(crate::map::TOP)) {
                let p = h.point + Vec3::Y * 0.02;
                let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
                gizmos.circle(Isometry3d::new(p, flat), ed.brush.size / 2.0, Color::srgb(0.4, 1.0, 0.4));
                if ed.brush.radius > 0.0 {
                    gizmos.circle(Isometry3d::new(p, flat), ed.brush.radius, Color::srgb(1.0, 0.4, 0.3));
                }
                if !ed.brush.random_turn {
                    let up = Vec3::new(ed.brush.angle.sin(), 0.0, -ed.brush.angle.cos()) * ed.brush.size / 2.0;
                    gizmos.arrow(p, p + up, Color::srgb(0.4, 1.0, 0.4));
                }
            }
        }
        Mode::Build if ed.tool == BuildTool::Parking => {
            if let Some(h) = ed.hover.filter(|h| h.face() == Some(crate::map::TOP)) {
                let bay = ParkingSpace { pos: h.point.to_array(), angle: ed.brush.angle, size: crate::parking::BAY_SIZE };
                let c = bay.corners().map(|c| Vec3::new(c.x, h.point.y + 0.02, c.y));
                gizmos.linestrip([c[0], c[1], c[2], c[3], c[0]], Color::srgb(1.0, 0.9, 0.2));
            }
        }
        Mode::Build if ed.tool == BuildTool::Corners => {
            if let Some(p) = ed.corner_marker {
                gizmos.sphere(Isometry3d::from_translation(p), 0.12, Color::srgb(1.0, 0.6, 0.1));
            }
        }
        Mode::Build => {
            if let Some(h) = ed.hover {
                gizmos.cube(cell(h.cell).with_scale(Vec3::splat(1.01)), Color::srgba(1.0, 0.3, 0.3, 0.6));
            }
            if let Some(p) = ed.place {
                gizmos.cube(cell(p).with_scale(Vec3::splat(0.98)), Color::srgb(1.0, 0.9, 0.2));
                if ed.shape == ShapeKind::Ramp {
                    // uphill arrow, so the ramp direction is clear however the view is turned
                    let c = cell(p).translation;
                    let up = ed.ramp_dir.normal() * 0.4;
                    gizmos.arrow(c - up, c + up + Vec3::Y * 0.3, Color::srgb(1.0, 0.9, 0.2));
                }
            }
        }
        Mode::Paint => {
            if let Some(h) = ed.hover {
                // a flat box just outside the face under the mouse
                let n = h.normal.as_vec3();
                let t = cell(h.cell);
                gizmos.cube(
                    t.with_translation(t.translation + n * 0.51).with_scale(Vec3::ONE - n.abs() * 0.99),
                    Color::srgb(0.3, 0.9, 1.0),
                );
                // which way "up" the brush texture will point on this face
                if let Some(face) = h.face() {
                    let (right, up) = Block::face_axes(face);
                    let up = [up, right, -up, -right][ed.tile.rot as usize % 4] * 0.35;
                    let c = h.point + n * 0.03;
                    gizmos.arrow(c - up, c + up, Color::srgb(0.3, 0.9, 1.0));
                }
            }
        }
    }
}

/// A drawn map object; the index into `Map::objects` (pickups.rs hides picked-up items).
#[derive(Component)]
pub struct ObjectSprite(pub usize);

/// Draw the map's objects as sprites, in the editor and the game alike. Rebuilt when the map
/// or the visible levels change.
// ponytail: respawns every object when any object changes; update in place if that gets slow
#[allow(clippy::too_many_arguments)]
fn sync_objects(
    mut commands: Commands,
    map: Res<MapRes>,
    view: Res<MeshView>,
    assets: Res<AssetServer>,
    existing: Query<Entity, With<ObjectSprite>>,
    mut built: Local<Option<(u64, Option<i32>)>>,
    mut drawn: Local<Vec<Object>>,
    mut mats: Local<HashMap<String, Handle<StandardMaterial>>>,
    // one mesh per kind and size, shared, so the renderer draws objects alike in one batch
    mut shapes: Local<HashMap<(String, [u32; 3]), Handle<Mesh>>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let key = (map.generation, view.hide_above);
    if *built == Some(key) {
        return;
    }
    // block edits leave the objects alone
    let same = built.is_some_and(|(_, h)| h == view.hide_above) && *drawn == map.map.objects;
    *built = Some(key);
    if same {
        return;
    }
    drawn.clone_from(&map.map.objects);
    let mut shape = |kind: &str, dims: [f32; 3], make: &dyn Fn() -> Mesh| shapes.entry((kind.into(), dims.map(f32::to_bits))).or_insert_with(|| meshes.add(make())).clone();
    for e in &existing {
        commands.entity(e).despawn();
    }
    for (i, o) in map.map.objects.iter().enumerate() {
        // size 0: a barrier post (gen_map.py), only its circle counts, nothing to draw
        if view.hide_above.is_some_and(|max| (o.pos[1] - 0.01).floor() as i32 > max) || o.size == [0.0, 0.0] {
            continue;
        }
        let mat = mats
            .entry(o.sprite.clone())
            .or_insert_with(|| materials.add(sprite::material(assets.load(format!("textures/{}.png", o.sprite)))))
            .clone();
        commands.spawn((
            ObjectSprite(i),
            Mesh3d(shape(&o.sprite, [o.size[0], o.size[1], o.lift], &|| crate::shapes::object(&o.sprite, o.size, o.lift + crate::shapes::OBJECT_LIFT))),
            MeshMaterial3d(mat),
            sprite::transform(Vec3::from(o.pos), o.angle, o.lift + crate::shapes::OBJECT_LIFT),
        ));
        if o.trunk > 0.0 && o.lift > 0.0 {
            let bark = mats
                .entry("<trunk>".into())
                .or_insert_with(|| materials.add(Color::srgb(0.36, 0.25, 0.16)))
                .clone();
            commands.spawn((
                ObjectSprite(i),
                Mesh3d(shape("<trunk>", [o.trunk, o.lift, 0.0], &|| Cylinder::new(o.trunk, o.lift).into())),
                MeshMaterial3d(bark),
                Transform::from_translation(Vec3::from(o.pos) + Vec3::Y * o.lift / 2.0),
            ));
        }
    }
}

/// The level's atlas on the map. Textures off shows plain shaded blocks, handy to read the shapes.
fn show_textures(
    (level, assets): (Res<Level>, Res<AssetServer>),
    mut ed: ResMut<Editor>,
    mut shown: Local<Option<(bool, AssetId<Image>)>>,
    mat: Res<MapMaterial>,
    glass: Query<&MeshMaterial3d<StandardMaterial>, With<MapGlass>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if level.is_changed() {
        let atlas = assets.load(&level.atlas);
        if ed.atlas != atlas {
            (ed.atlas, ed.atlas_tex) = (atlas, None);
        }
    }
    let now = (ed.textures, ed.atlas.id());
    if *shown == Some(now) {
        return;
    }
    *shown = Some(now);
    for m in &glass {
        if let Some(mut m) = materials.get_mut(&m.0) {
            m.base_color_texture = Some(ed.atlas.clone());
        }
    }
    if let Some(mut m) = materials.get_mut(&mat.0) {
        m.base_color_texture = ed.textures.then(|| ed.atlas.clone());
    }
}

fn editor_view(ed: Res<Editor>, mut view: ResMut<MeshView>) {
    view.set_if_neq(MeshView { hide_above: ed.hide_above.then_some(ed.level), see_through: BTreeSet::new() });
}

/// What the map's chunk meshes were built from.
#[derive(Default)]
struct BuiltMesh {
    generation: u64,
    view: MeshView,
    blocks: BTreeMap<[i32; 3], Block>,
    /// The chunks with something to draw.
    chunks: HashMap<(i32, i32), Entity>,
}

/// Rebuild the chunks an edit or a see-through change touched (all of them when the visible
/// levels change), and the see-through mesh.
#[allow(clippy::too_many_arguments)]
fn rebuild_mesh(
    mut commands: Commands,
    map: Res<MapRes>,
    view: Res<MeshView>,
    material: Res<MapMaterial>,
    mut built: Local<Option<BuiltMesh>>,
    chunk_meshes: Query<&Mesh3d, With<MapMesh>>,
    glass: Single<&Mesh3d, With<MapGlass>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if built.as_ref().is_some_and(|b| b.generation == map.generation && b.view == *view) {
        return;
    }
    let b = built.get_or_insert_with(|| BuiltMesh { generation: map.generation.wrapping_sub(1), view: MeshView { hide_above: Some(i32::MIN), ..default() }, ..default() });
    let dirty = if b.view.hide_above == view.hide_above {
        let edited = if b.generation == map.generation { Vec::new() } else { changed_cells(&b.blocks, &map.map.blocks) };
        chunks_touched(edited.into_iter().chain(b.view.see_through.symmetric_difference(&view.see_through).copied()))
    } else {
        b.chunks.keys().copied().chain(map.map.blocks.keys().map(|k| chunk_of(k[0], k[2]))).collect()
    };
    if b.generation != map.generation {
        b.blocks.clone_from(&map.map.blocks);
    }
    (b.generation, b.view) = (map.generation, view.clone());
    let shown = |k: &[i32; 3]| view.hide_above.is_none_or(|max| k[1] <= max);
    for c in dirty {
        let mesh = build_mesh(&map.map, chunk_cells(&map.map, c), |k| shown(k) && !view.see_through.contains(k));
        let empty = mesh.indices().is_none_or(|i| i.is_empty());
        match (b.chunks.get(&c).copied(), empty) {
            (Some(e), true) => {
                commands.entity(e).despawn();
                b.chunks.remove(&c);
            }
            (Some(e), false) => {
                if let Ok(handle) = chunk_meshes.get(e)
                    && let Some(mut m) = meshes.get_mut(&handle.0)
                {
                    *m = mesh;
                }
            }
            (None, false) => {
                b.chunks.insert(c, commands.spawn((MapMesh, Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.0.clone()))).id());
            }
            (None, true) => {}
        }
    }
    if let Some(mut m) = meshes.get_mut(&glass.0) {
        *m = build_mesh(&map.map, &view.see_through, |k| shown(k) && view.see_through.contains(k));
    }
}

/// Objects changed in place (anything that changes the map marks it changed): renew the
/// object index `ground_at` uses.
fn reindex_objects(mut map: ResMut<MapRes>) {
    if map.is_changed() {
        map.bypass_change_detection().map.objects_changed();
    }
}

fn ui(
    mut contexts: EguiContexts,
    mut ed: ResMut<Editor>,
    mut map: ResMut<MapRes>,
    mut next: ResMut<NextState<AppState>>,
    defs: Res<crate::defs::Defs>,
    mut graphics: ResMut<crate::graphics::Graphics>,
    (mut tod, mut clock): (ResMut<TimeOfDay>, ResMut<EditorClock>),
    images: Res<Assets<Image>>,
    (mut commands, levels, level, mut edited): (Commands, Res<Levels>, Res<Level>, ResMut<Edited>),
) -> Result {
    if ed.atlas_tex.is_none() {
        // weak: the atlas of a level you left is dropped
        ed.atlas_tex = Some(contexts.add_image(EguiTextureHandle::Weak(ed.atlas.id())));
    }
    let atlas = ed.atlas_tex.unwrap();
    if ed.sprite_tex.is_empty() {
        let handles: Vec<_> = ed.sprites.iter().map(|(_, h)| h.clone()).collect();
        ed.sprite_tex = handles.into_iter().map(|h| contexts.add_image(EguiTextureHandle::Strong(h))).collect();
    }
    let ctx = contexts.ctx_mut()?;
    let ed = &mut *ed;

    egui::Window::new("Editor").default_pos([10.0, 10.0]).show(ctx, |ui| {
        if ui.button("▶ Play (F5)").on_hover_text("Starts where the camera is looking").clicked() {
            next.set(AppState::Play);
        }
        if ui.button("Title screen").clicked() {
            next.set(AppState::Title);
        }
        ui.horizontal(|ui| {
            ui.label("Map:");
            for l in &levels.0 {
                if ui.selectable_label(l.name == level.name, &l.title).clicked()
                    && l.name != level.name
                    && let Some(go) = ed.pick(l, map.generation, &mut edited)
                {
                    commands.insert_resource(go);
                }
            }
        });
        ui.horizontal(|ui| {
            let objects = ed.mode == Mode::Build && ed.tool == BuildTool::Objects;
            if ui.selectable_label(ed.mode == Mode::Build && !objects, "Build").clicked() {
                (ed.mode, ed.tool) = (Mode::Build, if objects { BuildTool::Place } else { ed.tool });
            }
            if ui.selectable_label(objects, "Objects (3)").clicked() {
                (ed.mode, ed.tool) = (Mode::Build, BuildTool::Objects);
            }
            if ui.selectable_label(ed.mode == Mode::Paint, "Paint").clicked() {
                ed.mode = Mode::Paint;
            }
            ui.small("(Tab)");
        });
        ui.horizontal(|ui| {
            ui.label("Level (Q/E):");
            ui.add(egui::DragValue::new(&mut ed.level));
            ui.checkbox(&mut ed.hide_above, "hide above");
            ui.checkbox(&mut ed.textures, "textures (X)");
            ui.checkbox(&mut graphics.eight_bit, "8-bit (F8)");
        });
        ui.horizontal(|ui| {
            ui.label("Time:");
            let mut h = tod.hours;
            if ui.add(egui::Slider::new(&mut h, 0.0..=24.0).custom_formatter(|v, _| clock_text(v as f32))).changed() {
                tod.hours = h.rem_euclid(24.0);
            }
            let label = if clock.running { "⏸" } else { "▶" };
            if ui.button(label).on_hover_text("Run or stop the clock in the editor (N: an hour on)").clicked() {
                clock.running = !clock.running;
            }
        });
        ui.horizontal(|ui| {
            for (name, h) in [("dawn", 6.5), ("noon", 12.0), ("dusk", 19.5), ("midnight", 0.0)] {
                if ui.button(name).clicked() {
                    tod.hours = h;
                }
            }
        });
        ui.separator();

        match ed.mode {
            Mode::Build => {
                // Objects shows as its own mode, without the build tools
                if ed.tool != BuildTool::Objects {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut ed.tool, BuildTool::Place, "1 Place");
                    ui.selectable_value(&mut ed.tool, BuildTool::Corners, "2 Corners");
                    ui.selectable_value(&mut ed.tool, BuildTool::Traffic, "4 Traffic");
                    ui.selectable_value(&mut ed.tool, BuildTool::Parking, "5 Parking");
                });
                }
                match ed.tool {
                    BuildTool::Place => {
                        ui.horizontal(|ui| {
                            ui.label("Shape:");
                            ui.selectable_value(&mut ed.shape, ShapeKind::Box, "Box");
                            ui.selectable_value(&mut ed.shape, ShapeKind::Ramp, "Ramp");
                            ui.checkbox(&mut ed.walls, "walls");
                            ui.checkbox(&mut ed.collides, "collides");
                            egui::ComboBox::from_id_salt("surface")
                                .selected_text(format!("{:?}", ed.surface))
                                .show_ui(ui, |ui| {
                                    for s in Surface::ALL {
                                        ui.selectable_value(&mut ed.surface, s, format!("{s:?}"));
                                    }
                                });
                        });
                        ui.add_enabled_ui(ed.shape == ShapeKind::Ramp, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Ramp rises to (T):");
                                for d in Dir::ALL {
                                    ui.selectable_value(&mut ed.ramp_dir, d, format!("{d:?}"));
                                }
                            });
                        });
                        ui.small("Left click a top face to stack on it, a side face to build next to it.");
                        ui.small("R / Shift+R: turn the block under the mouse. T / Shift+T: turn new ramps.");
                        ui.small("Empty space: builds on the edit level. Right click: remove block.");
                        ui.small("G: change the surface of the block under the mouse: ground, road (traffic), crossing, garage (repairs and upgrades: paint it with the garage floor tile, a shutter tile for the walls), water (drown).");
                        ui.small(format!(
                            "New blocks copy the clicked block's textures; missing faces get paint tile {}.",
                            ed.tile.index
                        ));
                    }
                    BuildTool::Parking => {
                        ui.label(format!("bay angle {:.0}° (R / Shift+R)", ed.brush.angle.to_degrees()));
                        ui.small("Left click: paint a parking bay. Right click: remove the bay under the mouse.");
                        ui.small("Keep bays off the road: AI traffic doesn't know about them yet.");
                    }
                    BuildTool::Traffic => {
                        ui.small("Arrows: where traffic may go from each road cell (white automatic, cyan set by hand).");
                        ui.small("Left click near a road cell's edge: allow or forbid leaving that way (one-way streets, no turns).");
                        ui.small("Right click: back to automatic. G sets a block's surface (road, crossing...).");
                    }
                    BuildTool::Objects => {
                        let b = &mut ed.brush;
                        ui.add(egui::Slider::new(&mut b.size, 0.05..=2.0).text("size (cells)"));
                        ui.add(egui::Slider::new(&mut b.lift, 0.0..=1.5).text("lift (draw above ground)"));
                        ui.add(egui::Slider::new(&mut b.radius, 0.0..=0.5).text("blocking radius"));
                        ui.add(egui::Slider::new(&mut b.trunk, 0.0..=0.15).text("trunk / post radius"));
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut b.random_turn, "random turn");
                            ui.add_enabled(!b.random_turn, egui::Label::new(format!("angle {:.0}° (R)", b.angle.to_degrees())));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Search:");
                            ui.text_edit_singleline(&mut ed.search);
                        });
                        let texture = |ed: &Editor, sprite: &str| {
                            ed.sprites.iter().position(|(n, _)| n == sprite).and_then(|i| ed.sprite_tex.get(i).copied())
                        };
                        let mut picked: Option<String> = None;
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            // presets from assets/defs, grouped by the file they come from
                            let mut groups: Vec<&str> = defs.objects.values().map(|o| o.group.as_str()).collect();
                            groups.sort();
                            groups.dedup();
                            let search = ed.search.to_lowercase();
                            for group in groups {
                                let presets: Vec<(&String, &crate::defs::ObjectDef)> = defs
                                    .objects
                                    .iter()
                                    .filter(|(name, o)| o.group == group && name.to_lowercase().contains(&search))
                                    .collect();
                                if presets.is_empty() {
                                    continue;
                                }
                                egui::CollapsingHeader::new(format!("{group} ({})", presets.len())).default_open(true).show(ui, |ui| {
                                    egui::Grid::new(format!("presets-{group}")).spacing([4.0, 2.0]).show(ui, |ui| {
                                        for (i, (name, o)) in presets.iter().enumerate() {
                                            let label = name.replace('_', " ");
                                            let selected = ed.brush.sprite == o.sprite;
                                            let button = match texture(ed, &o.sprite) {
                                                Some(tex) => egui::Button::image_and_text(egui::Image::new(egui::load::SizedTexture::new(tex, [28.0, 28.0])), label),
                                                None => egui::Button::new(label),
                                            };
                                            if ui.add(button.selected(selected)).clicked() {
                                                picked = Some(o.sprite.clone());
                                            }
                                            if i % 2 == 1 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                                });
                            }
                            // every image, for things without a preset
                            egui::CollapsingHeader::new("All images").default_open(false).show(ui, |ui| {
                                egui::Grid::new("sprites").spacing([2.0, 2.0]).show(ui, |ui| {
                                    for (i, (name, _)) in ed.sprites.iter().enumerate() {
                                        let Some(&tex) = ed.sprite_tex.get(i) else { continue };
                                        if !name.to_lowercase().contains(&search) {
                                            continue;
                                        }
                                        let img = egui::Image::new(egui::load::SizedTexture::new(tex, [40.0, 40.0]));
                                        let button = egui::Button::image(img).selected(ed.brush.sprite == *name);
                                        if ui.add(button).on_hover_text(name).clicked() {
                                            picked = Some(name.clone());
                                        }
                                        if (i + 1) % 6 == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            });
                        });
                        if let Some(sprite) = picked {
                            // a preset fills the brush with its size, lift and blocking
                            if let Some(o) = defs.object(&sprite) {
                                (ed.brush.size, ed.brush.lift, ed.brush.radius, ed.brush.trunk) = (o.size, o.lift, o.radius, o.trunk);
                            }
                            ed.brush.sprite = sprite;
                        }
                        ui.small("Left click: place. Right click: remove the nearest. Any number per block.");
                    }
                    BuildTool::Corners => {
                        ui.checkbox(&mut ed.shared, "move joined neighbours too");
                        ui.small(format!(
                            "Left/right click: raise/lower the nearest corner by 1/{FULL} level, up to {MAX_LEVELS} levels."
                        ));
                        ui.small("Shift+click: the whole top of the block.");
                    }
                }
            }
            Mode::Paint => {
                ui.horizontal(|ui| {
                    ui.label("Apply to:");
                    ui.selectable_value(&mut ed.apply, Apply::Face, "Face");
                    ui.selectable_value(&mut ed.apply, Apply::AllSides, "All sides");
                    ui.selectable_value(&mut ed.apply, Apply::All, "Whole block");
                    ui.checkbox(&mut ed.clear, "clear instead");
                });
                ui.horizontal(|ui| {
                    ui.label(format!("Tile {}", ed.tile.index));
                    // preview with the current rotation/flip
                    let r = tile_rect(ed.tile.index);
                    let uv = if ed.tile.flip {
                        egui::Rect::from_min_max(egui::pos2(r.max.x, r.min.y), egui::pos2(r.min.x, r.max.y))
                    } else {
                        r
                    };
                    ui.add(
                        egui::Image::new(egui::load::SizedTexture::new(atlas, [48.0, 48.0]))
                            .uv(uv)
                            .rotate(ed.tile.rot as f32 * std::f32::consts::FRAC_PI_2, egui::Vec2::splat(0.5)),
                    );
                    if ui.button("Rotate (R, Shift+R)").clicked() {
                        ed.tile.rot = (ed.tile.rot + 1) % 4;
                    }
                    ui.checkbox(&mut ed.tile.flip, "Flip (F)");
                });
                let pixels = images.get(&ed.atlas).and_then(|i| i.data.as_deref()).unwrap_or_default();
                egui::Grid::new("tiles").spacing([2.0, 2.0]).show(ui, |ui| {
                    for i in (0..(ATLAS_TILES * ATLAS_TILES) as u16).filter(|&i| slot_used(pixels, i as u32)) {
                        let img = egui::Image::new(egui::load::SizedTexture::new(atlas, [28.0, 28.0])).uv(tile_rect(i));
                        if ui.add(egui::Button::image(img).selected(ed.tile.index == i)).clicked() {
                            ed.tile.index = i;
                        }
                        if (i as u32 + 1) % ATLAS_TILES == 0 {
                            ui.end_row();
                        }
                    }
                });
                ui.small("Left click/drag: paint the face under the mouse. Right click: pick its tile.");
                ui.small("R / Shift+R, F: turn or flip the brush and the texture under the mouse.");
                ui.small("The arrow shows which way up the texture will point.");
            }
        }

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                ed.status = match map.map.save(&level.map) {
                    Ok(()) => {
                        ed.saved = map.generation;
                        format!("saved {}", level.map)
                    }
                    Err(e) => format!("save failed: {e}"),
                };
            }
            if ui.button("Load").clicked() {
                ed.status = match Map::load(&level.map) {
                    Ok(m) => {
                        map.map = m;
                        map.generation += 1;
                        ed.saved = map.generation;
                        format!("loaded {}", level.map)
                    }
                    Err(e) => format!("load failed: {e}"),
                };
            }
            ui.label(format!("{} blocks · {}", map.map.blocks.len(), ed.status));
        });
        ui.horizontal(|ui| {
            if ui.button("Reset view").clicked() {
                (ed.yaw, ed.pitch) = (0.0, 0.0);
            }
            ui.small("middle-drag or Alt+drag: turn/tilt");
        });
        ui.small("WASD pan · scroll zoom");
    });
    Ok(())
}

/// Whether slot `i` of the atlas has a tile: tools/gen_map.py leaves the others magenta.
/// `rgba`: the atlas's pixels (or its first rows).
pub fn slot_used(rgba: &[u8], i: u32) -> bool {
    let slot = (ATLAS_TILE_PX + 2 * ATLAS_GUTTER) as usize;
    let (x, y) = ((i % ATLAS_TILES) as usize * slot, (i / ATLAS_TILES) as usize * slot);
    let k = (y * slot * ATLAS_TILES as usize + x) * 4;
    rgba.get(k..k + 3).is_some_and(|p| p != [255, 0, 255])
}

fn tile_rect(index: u16) -> egui::Rect {
    let n = ATLAS_TILES as f32;
    let (c, r) = ((index as u32 % ATLAS_TILES) as f32, (index as u32 / ATLAS_TILES) as f32);
    egui::Rect::from_min_max(egui::pos2(c / n, r / n), egui::pos2((c + 1.0) / n, (r + 1.0) / n))
}

/// For headless tests (src/checks): an editor looking at `focus` on level 0, so play starts there.
#[cfg(test)]
pub fn test_editor(focus: Vec3) -> Editor {
    Editor {
        saved: 1,
        mode: Mode::Build,
        level: 0,
        tool: BuildTool::Place,
        shape: ShapeKind::Box,
        ramp_dir: Dir::North,
        walls: true,
        shared: true,
        corner_marker: None,
        brush: ObjectBrush { sprite: String::new(), size: 0.0, lift: 0.0, radius: 0.0, trunk: 0.0, angle: 0.0, random_turn: false },
        sprites: Vec::new(),
        sprite_tex: Vec::new(),
        search: String::new(),
        tile: Tile::default(),
        apply: Apply::Face,
        clear: false,
        collides: true,
        surface: Surface::Ground,
        hide_above: false,
        textures: true,
        focus,
        distance: 25.0,
        yaw: 0.0,
        pitch: 0.0,
        hover: None,
        place: None,
        status: String::new(),
        warned: None,
        atlas: Handle::default(),
        atlas_tex: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_another_map_warns_about_unsaved_edits() {
        let (mut ed, mut edited) = (test_editor(Vec3::ZERO), Edited::default());
        // (a level with edits kept in memory: no map file to read)
        let there = |edited: &mut Edited| edited.0.insert("newyork".into(), Map::default());
        let ny = Level { name: "newyork".into(), title: "New York".into(), ..default() };
        there(&mut edited);
        assert!(ed.pick(&ny, 1, &mut edited).is_some(), "nothing to lose");
        there(&mut edited);
        assert!(ed.pick(&ny, 2, &mut edited).is_none() && ed.status.contains("unsaved"));
        assert!(ed.pick(&ny, 3, &mut edited).is_none(), "edited since");
        let go = ed.pick(&ny, 3, &mut edited).expect("warned");
        assert!(go.lose_edits && !go.saved);
        assert!(ed.pick(&Level { map: "nowhere.ron".into(), ..ny }, 3, &mut edited).is_none() && ed.status.contains("load failed"));
    }
}
