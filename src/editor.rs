//! In-game level editor: place boxes and ramps, paint faces, rotate/flip tiles, save/load.

use crate::map::{ATLAS_TILES, Block, Dir, Map, Shape, TOP, Tile, build_mesh};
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
enum Tool {
    Place,
    Paint,
    ClearFace,
    Pick,
    Erase,
}

#[derive(PartialEq, Clone, Copy)]
enum ShapeKind {
    Cube,
    SolidRamp,
    SurfaceRamp,
}

#[derive(PartialEq, Clone, Copy)]
enum Target {
    Top,
    Side(Dir),
    AllSides,
    All,
}

impl Target {
    fn faces(self) -> Vec<usize> {
        match self {
            Target::Top => vec![TOP],
            Target::Side(d) => vec![d.face()],
            Target::AllSides => Dir::ALL.iter().map(|d| d.face()).collect(),
            Target::All => (0..5).collect(),
        }
    }
}

#[derive(Resource)]
struct Editor {
    level: i32,
    tool: Tool,
    shape: ShapeKind,
    ramp_dir: Dir,
    tile: Tile,
    target: Target,
    collides: bool,
    hide_above: bool,
    focus: Vec3,
    distance: f32,
    /// Camera turn around the vertical axis, radians (0 = north up).
    yaw: f32,
    /// Camera tilt from straight down, radians.
    pitch: f32,
    cursor: Option<IVec3>,
    status: String,
    atlas: Handle<Image>,
    atlas_tex: Option<egui::TextureId>,
}

impl Editor {
    fn new_block(&self) -> Block {
        let t = Some(self.tile);
        let (shape, faces) = match self.shape {
            ShapeKind::Cube => (Shape::Cube, [t; 5]),
            ShapeKind::SolidRamp => (Shape::Ramp { dir: self.ramp_dir, solid: true }, [t; 5]),
            ShapeKind::SurfaceRamp => {
                (Shape::Ramp { dir: self.ramp_dir, solid: false }, [t, None, None, None, None])
            }
        };
        Block { shape, faces, collides: self.collides }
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
        level: 0,
        tool: Tool::Place,
        shape: ShapeKind::Cube,
        ramp_dir: Dir::North,
        tile: Tile::default(),
        target: Target::Top,
        collides: true,
        hide_above: false,
        focus,
        distance: 25.0,
        yaw: 0.0,
        pitch: 0.0,
        cursor: None,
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
        Transform::from_xyz(4.0, 10.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight { brightness: 600.0, ..default() });
}

fn keys(input: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut ed: ResMut<Editor>) {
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
    if input.just_pressed(KeyCode::KeyR) {
        ed.tile.rot = (ed.tile.rot + 1) % 4;
    }
    if input.just_pressed(KeyCode::KeyF) {
        ed.tile.flip = !ed.tile.flip;
    }
    if input.just_pressed(KeyCode::KeyT) {
        ed.ramp_dir = ed.ramp_dir.rotated(1);
    }
    for (k, tool) in [
        (KeyCode::Digit1, Tool::Place),
        (KeyCode::Digit2, Tool::Paint),
        (KeyCode::Digit3, Tool::ClearFace),
        (KeyCode::Digit4, Tool::Pick),
        (KeyCode::Digit5, Tool::Erase),
    ] {
        if input.just_pressed(k) {
            ed.tool = tool;
        }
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

/// Cell under the mouse at the current edit level (ray hits the floor of that level).
fn cursor_cell(
    window: &Window,
    cam: (&Camera, &GlobalTransform),
    level: i32,
) -> Option<IVec3> {
    let ray = cam.0.viewport_to_world(cam.1, window.cursor_position()?).ok()?;
    let t = (level as f32 - ray.origin.y) / ray.direction.y;
    if !t.is_finite() || t < 0.0 {
        return None;
    }
    let p = ray.origin + *ray.direction * t;
    Some(IVec3::new(p.x.floor() as i32, level, p.z.floor() as i32))
}

fn click(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<(&Camera, &GlobalTransform)>,
    mut ed: ResMut<Editor>,
    mut map: ResMut<MapRes>,
) {
    let cell = cursor_cell(&window, *cam, ed.level);
    ed.cursor = cell;
    let Some(c) = cell else { return };
    let key = c.to_array();
    if rotating(&mouse, &keys) {
        return;
    }

    let erase = mouse.pressed(MouseButton::Right) || (ed.tool == Tool::Erase && mouse.pressed(MouseButton::Left));
    if erase {
        if map.map.blocks.remove(&key).is_some() {
            map.generation += 1;
        }
        return;
    }
    if !mouse.pressed(MouseButton::Left) {
        return;
    }

    let faces = ed.target.faces();
    let changed = match ed.tool {
        Tool::Place => {
            let b = ed.new_block();
            map.map.blocks.insert(key, b) != Some(b)
        }
        Tool::Paint | Tool::ClearFace => {
            let tile = (ed.tool == Tool::Paint).then_some(ed.tile);
            map.map.blocks.get_mut(&key).is_some_and(|b| {
                let before = *b;
                for f in faces {
                    b.faces[f] = tile;
                }
                *b != before
            })
        }
        Tool::Pick => {
            if let Some(t) = map.map.blocks.get(&key).and_then(|b| faces.iter().find_map(|&f| b.faces[f])) {
                ed.tile = t;
            }
            false
        }
        Tool::Erase => false,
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
    if let Some(c) = ed.cursor {
        let colour = if ed.tool == Tool::Erase { Color::srgb(1.0, 0.3, 0.3) } else { Color::srgb(1.0, 0.9, 0.2) };
        gizmos.cube(Transform::from_translation(c.as_vec3() + Vec3::splat(0.5)).with_scale(Vec3::splat(1.02)), colour);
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
            for (t, name) in [
                (Tool::Place, "1 Place"),
                (Tool::Paint, "2 Paint"),
                (Tool::ClearFace, "3 Clear face"),
                (Tool::Pick, "4 Pick"),
                (Tool::Erase, "5 Erase"),
            ] {
                ui.selectable_value(&mut ed.tool, t, name);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Level (Q/E):");
            ui.add(egui::DragValue::new(&mut ed.level));
            ui.checkbox(&mut ed.hide_above, "hide above");
        });

        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Shape:");
            ui.selectable_value(&mut ed.shape, ShapeKind::Cube, "Box");
            ui.selectable_value(&mut ed.shape, ShapeKind::SolidRamp, "Solid ramp");
            ui.selectable_value(&mut ed.shape, ShapeKind::SurfaceRamp, "Surface ramp");
        });
        ui.horizontal(|ui| {
            ui.label("Ramp rises to (T):");
            for d in Dir::ALL {
                ui.selectable_value(&mut ed.ramp_dir, d, format!("{d:?}"));
            }
        });
        ui.checkbox(&mut ed.collides, "Collides");

        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Faces:");
            ui.selectable_value(&mut ed.target, Target::Top, "Top");
            for d in Dir::ALL {
                ui.selectable_value(&mut ed.target, Target::Side(d), format!("{d:?}"));
            }
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut ed.target, Target::AllSides, "All sides");
            ui.selectable_value(&mut ed.target, Target::All, "All");
        });

        ui.separator();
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
            if ui.button("Rotate (R)").clicked() {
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
        ui.small("WASD pan · scroll zoom · left click use tool · right click erase");
    });
    Ok(())
}

fn tile_rect(index: u16) -> egui::Rect {
    let n = ATLAS_TILES as f32;
    let (c, r) = ((index as u32 % ATLAS_TILES) as f32, (index as u32 / ATLAS_TILES) as f32);
    egui::Rect::from_min_max(egui::pos2(c / n, r / n), egui::pos2((c + 1.0) / n, (r + 1.0) / n))
}
