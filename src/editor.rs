//! In-game level editor. Build mode: stack and remove boxes and ramps. Paint mode: paint the face
//! under the mouse, with rotate/flip. Save/load to RON.

use crate::map::{ATLAS_TILES, Block, Dir, FULL, Hit, Map, Tile, build_mesh, raycast};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::input::{egui_wants_any_keyboard_input, egui_wants_any_pointer_input};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, EguiTextureHandle, egui};

pub const MAP_FILE: &str = "assets/map.ron";

pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(EguiPrimaryContextPass, ui)
            .add_systems(
                Update,
                (
                    keys.run_if(not(egui_wants_any_keyboard_input)),
                    (view, click).run_if(not(egui_wants_any_pointer_input)),
                    camera_follow,
                    draw_cursor,
                    rebuild_mesh,
                    show_textures,
                )
                    .chain(),
            );
    }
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
struct Editor {
    mode: Mode,
    /// Floor used when clicking empty space, and the cut-off for `hide_above`.
    level: i32,
    tool: BuildTool,
    shape: ShapeKind,
    ramp_dir: Dir,
    /// New blocks get side walls; off = surface only (top face).
    walls: bool,
    /// Corner tool moves the matching corners of neighbouring blocks too.
    shared: bool,
    /// Corner tool: the grid point under the mouse, for the marker.
    corner_marker: Option<Vec3>,
    tile: Tile,
    apply: Apply,
    /// Paint mode: clear faces instead of painting them.
    clear: bool,
    collides: bool,
    hide_above: bool,
    textures: bool,
    focus: Vec3,
    distance: f32,
    /// Camera turn around the vertical axis, radians (0 = north up).
    yaw: f32,
    /// Camera tilt from straight down, radians.
    pitch: f32,
    /// Block and face under the mouse.
    hover: Option<Hit>,
    /// Where a build click would add a block.
    place: Option<IVec3>,
    status: String,
    atlas: Handle<Image>,
    atlas_tex: Option<egui::TextureId>,
}

impl Editor {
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
        Block { corners, faces, collides: self.collides }
    }
}

#[derive(Component)]
struct MapMesh;

fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let atlas = assets.load("tiles.png");
    let (map, status) = match Map::load(MAP_FILE) {
        Ok(m) => (m, format!("loaded {MAP_FILE}")),
        Err(_) => (Map::default(), "new map".into()),
    };
    // start over the middle of the map
    let n = map.blocks.len().max(1) as f32;
    let focus = map.blocks.keys().fold(Vec3::ZERO, |s, &[x, _, z]| s + Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5)) / n;
    commands.insert_resource(MapRes { map, generation: 1 });
    commands.insert_resource(Editor {
        mode: Mode::Build,
        level: 0,
        tool: BuildTool::Place,
        shape: ShapeKind::Box,
        ramp_dir: Dir::North,
        walls: true,
        shared: true,
        corner_marker: None,
        tile: Tile::default(),
        apply: Apply::Face,
        clear: false,
        collides: true,
        hide_above: false,
        textures: true,
        focus,
        distance: 25.0,
        yaw: 0.0,
        pitch: 0.0,
        hover: None,
        place: None,
        status,
        atlas: atlas.clone(),
        atlas_tex: None,
    });

    commands.spawn((
        MapMesh,
        Mesh3d(meshes.add(build_mesh(&Map::default(), None))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(atlas),
            // pixels are either drawn or not: cheap, and no sorting problems for lamps/fences
            alpha_mode: AlphaMode::Mask(0.5),
            // see the far side of see-through boxes
            cull_mode: None,
            double_sided: true,
            perceptual_roughness: 1.0,
            ..default()
        })),
    ));
    commands.spawn(Camera3d::default());
    commands.spawn((
        DirectionalLight { shadow_maps_enabled: true, illuminance: 6000.0, ..default() },
        Transform::from_xyz(6.0, 6.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight { brightness: 300.0, ..default() });
}

fn keys(input: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut ed: ResMut<Editor>, mut map: ResMut<MapRes>) {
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
            (Mode::Paint, _) => ed.tile.rot = (ed.tile.rot + if shift { 3 } else { 1 }) % 4,
        }
    }
    if input.just_pressed(KeyCode::KeyF) {
        ed.tile.flip = !ed.tile.flip;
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
    if input.just_pressed(KeyCode::Tab) {
        ed.mode = if ed.mode == Mode::Build { Mode::Paint } else { Mode::Build };
    }
    if input.just_pressed(KeyCode::KeyX) {
        ed.textures = !ed.textures;
    }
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

fn click(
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

fn draw_cursor(ed: Res<Editor>, mut gizmos: Gizmos) {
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
            }
        }
    }
}

/// Textures on/off: off shows plain shaded blocks, handy to read the shapes.
fn show_textures(
    ed: Res<Editor>,
    mut shown: Local<Option<bool>>,
    mat: Single<&MeshMaterial3d<StandardMaterial>, With<MapMesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if *shown == Some(ed.textures) {
        return;
    }
    *shown = Some(ed.textures);
    if let Some(mut m) = materials.get_mut(&mat.0) {
        m.base_color_texture = ed.textures.then(|| ed.atlas.clone());
    }
}

fn rebuild_mesh(
    map: Res<MapRes>,
    ed: Res<Editor>,
    mut built: Local<Option<(u64, Option<i32>)>>,
    mesh: Single<&Mesh3d, With<MapMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let max_level = ed.hide_above.then_some(ed.level);
    let key = (map.generation, max_level);
    if *built == Some(key) {
        return;
    }
    *built = Some(key);
    if let Some(mut m) = meshes.get_mut(&mesh.0) {
        *m = build_mesh(&map.map, max_level);
    }
}

fn ui(mut contexts: EguiContexts, mut ed: ResMut<Editor>, mut map: ResMut<MapRes>) -> Result {
    if ed.atlas_tex.is_none() {
        let handle = ed.atlas.clone();
        ed.atlas_tex = Some(contexts.add_image(EguiTextureHandle::Strong(handle)));
    }
    let atlas = ed.atlas_tex.unwrap();
    let ctx = contexts.ctx_mut()?;
    let ed = &mut *ed;

    egui::Window::new("Editor").default_pos([10.0, 10.0]).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut ed.mode, Mode::Build, "Build");
            ui.selectable_value(&mut ed.mode, Mode::Paint, "Paint");
            ui.small("(Tab)");
        });
        ui.horizontal(|ui| {
            ui.label("Level (Q/E):");
            ui.add(egui::DragValue::new(&mut ed.level));
            ui.checkbox(&mut ed.hide_above, "hide above");
            ui.checkbox(&mut ed.textures, "textures (X)");
        });
        ui.separator();

        match ed.mode {
            Mode::Build => {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut ed.tool, BuildTool::Place, "1 Place");
                    ui.selectable_value(&mut ed.tool, BuildTool::Corners, "2 Corners");
                });
                match ed.tool {
                    BuildTool::Place => {
                        ui.horizontal(|ui| {
                            ui.label("Shape:");
                            ui.selectable_value(&mut ed.shape, ShapeKind::Box, "Box");
                            ui.selectable_value(&mut ed.shape, ShapeKind::Ramp, "Ramp");
                            ui.checkbox(&mut ed.walls, "walls");
                            ui.checkbox(&mut ed.collides, "collides");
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
                        ui.small(format!(
                            "New blocks copy the clicked block's textures; missing faces get paint tile {}.",
                            ed.tile.index
                        ));
                    }
                    BuildTool::Corners => {
                        ui.checkbox(&mut ed.shared, "move joined neighbours too");
                        ui.small(format!("Left/right click: raise/lower the nearest corner by 1/{FULL} level."));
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
                egui::Grid::new("tiles").spacing([2.0, 2.0]).show(ui, |ui| {
                    for i in 0..(ATLAS_TILES * ATLAS_TILES) as u16 {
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
            }
        }

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                ed.status = match map.map.save(MAP_FILE) {
                    Ok(()) => format!("saved {MAP_FILE}"),
                    Err(e) => format!("save failed: {e}"),
                };
            }
            if ui.button("Load").clicked() {
                ed.status = match Map::load(MAP_FILE) {
                    Ok(m) => {
                        map.map = m;
                        map.generation += 1;
                        format!("loaded {MAP_FILE}")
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

fn tile_rect(index: u16) -> egui::Rect {
    let n = ATLAS_TILES as f32;
    let (c, r) = ((index as u32 % ATLAS_TILES) as f32, (index as u32 / ATLAS_TILES) as f32);
    egui::Rect::from_min_max(egui::pos2(c / n, r / n), egui::pos2((c + 1.0) / n, (r + 1.0) / n))
}
