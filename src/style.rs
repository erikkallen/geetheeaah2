//! What everything on screen looks like, per level (`hud` in levels.json): `neon` signs in the
//! city, the glowing orange digits of a taxi `meter` in New York. The HUD, boxes and menus ask
//! `Look` for the `Kit` of the level they are spawned in; play is spawned anew in every level, so
//! that is all it takes to change style. The title screen is neon everywhere.
//!
//! A `Kit` gives fonts (`title` for big words, `label`, `digits`, `body` for sentences) and boxes
//! (`panel`, `sign`, `banner`). `Glow` is light around a text, like a neon tube's.

use bevy::ecs::system::SystemParam;
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::sync_world::MainEntity;
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy::text::{FontSource, TextLayoutInfo};
use bevy::ui::{CalculatedClip, ComputedNode, ComputedStackIndex, ComputedUiTargetCamera, UiGlobalTransform};
use bevy::ui_render::{ExtractedGlyph, ExtractedUiItem, ExtractedUiNode, ExtractedUiNodes, RenderUiSystems, UiCameraMap, stack_z_offsets};
use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Neon,
    Meter,
}

// the first ones from tools/textures/_palette.py
pub const PINK: Color = Color::srgb_u8(255, 88, 168);
pub const HOT_PINK: Color = Color::srgb_u8(212, 36, 120);
pub const CYAN: Color = Color::srgb_u8(72, 232, 232);
pub const LEMON: Color = Color::srgb_u8(255, 232, 84);
const PINK_WHITE: Color = Color::srgb_u8(255, 240, 248);
pub const AMBER: Color = Color::srgb_u8(255, 176, 64);
const EMBER: Color = Color::srgb_u8(255, 130, 16);
const LAMP: Color = Color::srgb_u8(255, 226, 160);
const DARK: Color = Color::srgb_u8(12, 10, 16);
const FAILED: Color = Color::srgb_u8(255, 60, 44);

/// Kept loaded: the text engine starts over whenever a font goes.
#[derive(Resource, Clone, Default)]
struct Fonts {
    script: Handle<Font>,
    wide: Handle<Font>,
    poster: Handle<Font>,
    segments: Handle<Font>,
    body: Handle<Font>,
}

/// The kit of the level that's loaded.
#[derive(SystemParam)]
pub struct Look<'w> {
    level: Option<Res<'w, crate::levels::Level>>,
    // neither in every headless check: Bevy's own font then
    fonts: Option<Res<'w, Fonts>>,
    assets: Option<Res<'w, AssetServer>>,
}

impl Look<'_> {
    pub fn style(&self) -> Style {
        self.level.as_ref().map_or(Style::Neon, |l| l.hud)
    }

    pub fn kit(&self) -> Kit {
        self.of(self.style())
    }

    pub fn of(&self, style: Style) -> Kit {
        Kit { style, fonts: self.fonts.as_deref().cloned().unwrap_or_default(), checker: self.assets.as_ref().map(|a| a.load("textures/hud_checker.png")).unwrap_or_default() }
    }
}

#[derive(Clone)]
pub struct Kit {
    pub style: Style,
    fonts: Fonts,
    checker: Handle<Image>,
}

fn text(font: &Handle<Font>, size: f32, colour: Color, glow: Color, radius: f32) -> (TextFont, TextColor, Glow) {
    (TextFont { font: FontSource::Handle(font.clone()), ..TextFont::from_font_size(size) }, TextColor(colour), Glow { colour: glow, radius })
}

impl Kit {
    pub fn neon(&self) -> bool {
        self.style == Style::Neon
    }

    /// A few big words: handwriting in neon, tall capitals on a cab. See `words`.
    pub fn title(&self, size: f32) -> impl Bundle + use<> {
        match self.style {
            Style::Neon => text(&self.fonts.script, size, PINK_WHITE, PINK, 3.0 + size * 0.05),
            Style::Meter => text(&self.fonts.poster, size * 0.95, LAMP, EMBER, 3.0 + size * 0.05),
        }
    }

    /// Big words ("mission passed", "New York") as the title font wants them: handwriting with one
    /// capital to start with, or all capitals.
    pub fn words(&self, words: &str) -> String {
        match self.style {
            Style::Neon => words.char_indices().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c }).collect(),
            Style::Meter => words.to_uppercase(),
        }
    }

    /// Names, headings, lines of a menu.
    pub fn label(&self, size: f32) -> (TextFont, TextColor, Glow) {
        match self.style {
            Style::Neon => text(&self.fonts.wide, size * 0.9, Color::srgb_u8(224, 250, 255), CYAN.with_alpha(0.7), 5.0),
            Style::Meter => text(&self.fonts.poster, size * 1.1, LAMP, EMBER.with_alpha(0.7), 5.0),
        }
    }

    /// Numbers; the meter's has only digits and a colon.
    pub fn digits(&self, size: f32) -> (TextFont, TextColor, Glow) {
        match self.style {
            Style::Neon => text(&self.fonts.wide, size, Color::WHITE, CYAN, 5.0),
            Style::Meter => text(&self.fonts.segments, size * 0.95, AMBER, EMBER, 6.0),
        }
    }

    /// Sentences.
    pub fn body(&self, size: f32) -> TextFont {
        TextFont { font: FontSource::Handle(self.fonts.body.clone()), ..TextFont::from_font_size(size * 1.15) }
    }

    /// A heading in a box of sentences.
    pub fn heading(&self) -> Color {
        if self.neon() { LEMON } else { AMBER }
    }

    /// The keys to press, under a box of sentences.
    pub fn keys(&self) -> Color {
        if self.neon() { Color::srgb_u8(172, 240, 255) } else { Color::srgb_u8(214, 190, 150) }
    }

    /// The colour of a big message, and of its glow.
    pub fn verdict(&self, good: bool) -> (Color, Color) {
        match (good, self.style) {
            (true, Style::Neon) => (PINK_WHITE, PINK),
            (true, Style::Meter) => (LAMP, EMBER),
            (false, _) => (Color::srgb_u8(255, 222, 214), FAILED),
        }
    }

    /// A box with `node`'s layout, edged with a tube of `tube` light in neon.
    pub fn panel(&self, node: Node, tube: Color) -> impl Bundle + use<> {
        let (border, radius, back, edge, shadow) = match self.style {
            Style::Neon => (
                2.0,
                14.0,
                vec![Color::srgba_u8(46, 20, 70, 246), Color::srgba_u8(20, 14, 40, 246)],
                tube,
                BoxShadow::new(tube.with_alpha(0.55), px(0), px(0), px(1), px(10)),
            ),
            Style::Meter => (1.0, 4.0, vec![DARK.with_alpha(0.97)], AMBER.with_alpha(0.35), BoxShadow::new(Color::BLACK.with_alpha(0.6), px(0), px(3), px(0), px(12))),
        };
        let back = if back.len() == 1 { [back[0], back[0]] } else { [back[0], back[1]] };
        (
            Node { border: UiRect::all(px(border)), border_radius: BorderRadius::all(px(radius)), ..node },
            BackgroundGradient::from(LinearGradient::to_bottom_right(back.map(ColorStop::auto).to_vec())),
            BorderColor::all(edge),
            shadow,
        )
    }

    /// A line of text on a sign: a neon lozenge, or on a dark that fades out to both sides.
    pub fn sign(&self) -> impl Bundle + use<> {
        let (pad, border, back, edge, shadow) = match self.style {
            Style::Neon => (26.0, 2.0, vec![ColorStop::auto(Color::srgba_u8(46, 20, 70, 246)), ColorStop::auto(Color::srgba_u8(20, 14, 40, 246))], CYAN, CYAN.with_alpha(0.55)),
            Style::Meter => (80.0, 0.0, fade(0.97, 22.0), Color::NONE, Color::NONE),
        };
        (
            Node { padding: UiRect::axes(px(pad), px(8.0)), border: UiRect::all(px(border)), border_radius: BorderRadius::all(px(if border > 0.0 { 24.0 } else { 0.0 })), ..default() },
            BackgroundGradient::from(LinearGradient::to_right(back)),
            BorderColor::all(edge),
            BoxShadow::new(shadow, px(0), px(0), px(1), px(10)),
        )
    }

    /// A big message in the middle of `row` (a full-width column), hidden until `marker`'s system
    /// shows it: glowing handwriting, or capitals between two checkered lines.
    pub fn banner(&self, commands: &mut Commands, row: Entity, marker: impl Bundle, size: f32) -> Entity {
        let neon = self.neon();
        let text = commands
            .spawn((
                marker,
                Text::new(""),
                self.title(size),
                TextLayout::justify(Justify::Center),
                Node { padding: UiRect::axes(px(if neon { 24.0 } else { 260.0 }), px(8.0)), ..default() },
                BackgroundGradient::from(LinearGradient::to_right(fade(if neon { 0.0 } else { 0.98 }, 28.0))),
                UiTransform::from_rotation(Rot2::degrees(if neon { -4.0 } else { 0.0 })),
                Visibility::Hidden,
            ))
            .id();
        let mut line = || {
            let half = |left: bool| (Node { width: px(512), height: px(16), ..default() }, ImageNode { flip_x: left, flip_y: left, ..ImageNode::new(self.checker.clone()).with_color(AMBER) });
            commands.spawn((Follow(text), Visibility::Hidden, Node::default(), children![half(true), half(false)])).id()
        };
        let all = if neon { vec![text] } else { vec![line(), text, line()] };
        commands.entity(row).add_children(&all);
        text
    }

    /// The meter's thin checkered line, 256 px long, brightest at the left (or right); nothing in neon.
    pub fn checkers(&self, brightest_right: bool) -> impl Bundle + use<> {
        let display = if self.neon() { Display::None } else { Display::Flex };
        (
            Node { width: px(256), height: px(8), margin: UiRect::vertical(px(3)), display, ..default() },
            ImageNode { flip_x: brightest_right, ..ImageNode::new(self.checker.clone()).with_color(AMBER) },
        )
    }

    /// Dark in a corner of the screen, behind what stands there without a box of its own.
    pub fn corner_shade(&self, width: f32, height: f32, right: bool, bottom: bool) -> impl Bundle + use<> {
        let at = |far: bool| if far { Val::Auto } else { px(0) };
        let centre = UiPosition::new(Vec2::new(if right { 0.5 } else { -0.5 }, if bottom { 0.5 } else { -0.5 }), px(0), px(0));
        let dark = if self.neon() { 0.0 } else { 0.985 };
        (
            GlobalZIndex(-1),
            Node { position_type: PositionType::Absolute, width: px(width), height: px(height), left: at(right), right: at(!right), top: at(bottom), bottom: at(!bottom), ..default() },
            BackgroundGradient::from(RadialGradient::new(
                centre,
                RadialGradientShape::Ellipse(px(width), px(height)),
                vec![ColorStop::percent(DARK.with_alpha(dark), 0.0), ColorStop::percent(DARK.with_alpha(dark * 0.97), 45.0), ColorStop::percent(DARK.with_alpha(dark * 0.7), 72.0), ColorStop::percent(DARK.with_alpha(0.0), 100.0)],
            )),
        )
    }
}

/// Dark, but for `side` percent at either end where it fades away.
fn fade(alpha: f32, side: f32) -> Vec<ColorStop> {
    let at = |a, p| ColorStop::percent(DARK.with_alpha(a), p);
    let (soft, near) = (alpha * 0.7, side * 0.6);
    vec![at(0.0, 0.0), at(soft, near), at(alpha, side), at(alpha, 100.0 - side), at(soft, 100.0 - near), at(0.0, 100.0)]
}

/// Shown and hidden with that node.
#[derive(Component)]
struct Follow(Entity);

fn follow(leaders: Query<&Visibility, Without<Follow>>, mut followers: Query<(&Follow, &mut Visibility)>) {
    for (f, mut v) in &mut followers {
        if let Ok(leader) = leaders.get(f.0) {
            v.set_if_neq(*leader);
        }
    }
}

/// Light around a `Text`, this many logical pixels far.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(TextShadow { offset: Vec2::new(0.0, 2.0), color: Color::BLACK.with_alpha(0.7) })]
pub struct Glow {
    pub colour: Color,
    pub radius: f32,
}

pub struct StylePlugin;

impl Plugin for StylePlugin {
    fn build(&self, app: &mut App) {
        let assets = app.world().resource::<AssetServer>();
        let font = |name: &str| assets.load(format!("fonts/{name}.ttf"));
        let fonts = Fonts {
            script: font("Yellowtail-Regular"),
            wide: font("Audiowide-Regular"),
            poster: font("Staatliches-Regular"),
            segments: font("DSEG7Classic-Bold"),
            body: font("BarlowCondensed-SemiBold"),
        };
        // after everything that shows or hides something, before the visibility goes down the tree
        app.insert_resource(fonts).add_systems(PostUpdate, follow.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(ExtractSchedule, extract_glow.after(RenderUiSystems::ExtractImages).before(RenderUiSystems::ExtractTextShadows));
        }
    }
}

/// How many copies of the text make its glow, on each of the rings.
const RAYS: usize = 10;
/// The rings: how far out (of the radius) and how bright a copy is.
const RINGS: [(f32, f32); 3] = [(0.3, 0.16), (0.62, 0.09), (1.0, 0.05)];

/// Bevy's `extract_text_shadows`, with rings of faint shadows instead of one.
#[allow(clippy::type_complexity)]
fn extract_glow(
    mut commands: Commands,
    nodes: ResMut<ExtractedUiNodes>,
    texts: Extract<
        Query<(
            Entity,
            &ComputedNode,
            &ComputedStackIndex,
            &UiGlobalTransform,
            &ComputedUiTargetCamera,
            &InheritedVisibility,
            Option<&CalculatedClip>,
            &TextLayoutInfo,
            &Glow,
        )>,
    >,
    cameras: Extract<UiCameraMap>,
) {
    let nodes = nodes.into_inner();
    let mut cameras = cameras.get_mapper();
    for (entity, node, stack, transform, target, visible, clip, layout, glow) in nodes.changed.iter().flat_map(|e: &MainEntity| texts.get(e.entity()).ok()) {
        if !visible.get() || node.is_empty() {
            continue;
        }
        let Some(camera) = cameras.map(target) else { continue };
        let scale = 1.0 / node.inverse_scale_factor();
        for (out, bright) in RINGS {
            let colour: LinearRgba = glow.colour.with_alpha(glow.colour.alpha() * bright).into();
            for ray in 0..RAYS {
                let offset = Rot2::turn_fraction(ray as f32 / RAYS as f32) * Vec2::X * glow.radius * out * scale;
                let transform = Affine2::from(*transform) * Affine2::from_translation(node.content_box().min + offset);
                for run in layout.glyphs.chunk_by(|a, b| a.atlas_info.texture == b.atlas_info.texture) {
                    let glyphs = run.iter().map(|g| ExtractedGlyph { color: colour, translation: g.position, rect: g.atlas_info.rect }).collect();
                    nodes.uinodes.entry(entity.into()).or_insert_with(|| (camera, default())).1.insert(
                        commands.spawn_empty().id(),
                        ExtractedUiNode {
                            // under the text and its shadow
                            z_order: stack.0 as f32 + (stack_z_offsets::MATERIAL + stack_z_offsets::TEXT) / 2.0,
                            image: run[0].atlas_info.texture,
                            clip: clip.cloned(),
                            transform,
                            item: ExtractedUiItem::Glyphs { glyphs },
                        },
                    );
                }
            }
        }
    }
}
