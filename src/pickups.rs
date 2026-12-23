//! Pickups: items lying on the map that the player takes by walking over them on foot: guns,
//! ammo, health, armor, money and stamina pills. assets/defs/pickups.json says which map sprite
//! is which item, how much it gives and how long it takes to come back (the pill:
//! assets/defs/stamina.json, see player.rs). A picked-up map item is only hidden
//! and shows again after its respawn time; the map itself never changes in play mode.
//!
//! Dead pedestrians drop money where they lie (a `MoneyDrop`, not a map object), which stays
//! for `DROP_SECS`. The player's armor goes when they die.
//!
//! Every item, map pickup or dropped money, turns slowly and bobs gently over a soft pulsing glow
//! (a `Glow` child: an unlit additive disc on the ground, no texture), in play and the editor.

use crate::AppState;
use crate::common::{Armor, Driving, Health, InPlay, Money, Pedestrian, Player, Rng, Sinking};
use crate::defs::{Defs, PickupDef, PickupKind};
use crate::editor::{MapRes, ObjectSprite};
use crate::events::Died;
use crate::player::{Stamina, StaminaDefs};
use crate::schedule::Stage;
use crate::sprite;
use crate::weapons::WeaponBar;
use crate::world::Faded;
use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

pub struct PickupsPlugin;

impl Plugin for PickupsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PickedUp>()
            .init_resource::<GlowLook>()
            .add_systems(OnEnter(AppState::Play), |mut money: ResMut<Money>| money.0 = 0)
            .add_systems(Update, (pick_up, pick_up_money).in_set(Stage::Combat))
            .add_systems(Update, (drop_money, lose_armor, expire_drops).in_set(Stage::Effects))
            // in the editor too: shows the picked-up items again after playing
            .add_systems(Update, (hide_picked, glow_pickups, bob).chain())
            .add_systems(OnExit(AppState::Play), |mut picked: ResMut<PickedUp>| picked.0.clear());
    }
}

/// Walk this close to an item (centre to centre) to pick it up.
const PICKUP_RANGE: f32 = 0.2;
/// Items more than this far above or below the player (another level) are out of reach.
const LEVEL_REACH: f32 = 0.6;
/// Armor points a full vest holds.
pub const ARMOR_MAX: f32 = 100.0;
/// Money a dead pedestrian drops (random in between, inclusive) and how long it lies there.
const DROP_MONEY: (u32, u32) = (5, 50);
const DROP_SECS: f32 = 60.0;
/// The sprite of dropped money, its width in cells and how high above the body it is drawn.
const DROP_SPRITE: &str = "cash";
const DROP_SIZE: f32 = 0.2;
const DROP_LIFT: f32 = 0.03;
/// Items bob this high (cells) above where they lie, this fast (radians per second).
const BOB_HEIGHT: f32 = 0.05;
const BOB_SPEED: f32 = 3.0;
/// Items turn clockwise this fast (radians per second).
const TURN_SPEED: f32 = 1.5;
/// The glow under an item: radius (cells), colour in the middle (fading out to the rim), and
/// how much it grows and shrinks with the bob.
const GLOW_RADIUS: f32 = 0.24;
const GLOW_COLOR: [f32; 4] = [1.0, 0.85, 0.35, 0.8];
const GLOW_PULSE: f32 = 0.25;

/// Map objects (index into `Map::objects`) picked up this session, and the play time (seconds
/// since startup) when each comes back. Cleared when going back to the editor.
#[derive(Resource, Default)]
pub struct PickedUp(pub Vec<(usize, f32)>);

/// Money lying on the ground (a dead pedestrian's), gone after `left` seconds.
#[derive(Component)]
pub struct MoneyDrop {
    pub pos: Vec3,
    pub amount: u32,
    pub left: f32,
}

/// An item sprite bobbing up and down: its resting height and where in the cycle it is at 0 s.
#[derive(Component)]
pub struct Bob {
    rest: f32,
    phase: f32,
}

/// The soft light on the ground under an item, a child of its sprite: it stays on the ground
/// (`depth` below the sprite's rest) and pulses with the bob.
#[derive(Component)]
pub struct Glow {
    depth: f32,
    phase: f32,
}

/// How high above its rest an item is at time `t`: 0 to `BOB_HEIGHT`.
fn bob_at(t: f32, phase: f32) -> f32 {
    BOB_HEIGHT * (0.5 + 0.5 * (t * BOB_SPEED + phase).sin())
}

/// The glow's disc and material, shared by every item.
#[derive(Resource)]
pub(crate) struct GlowLook(Handle<Mesh>, Handle<StandardMaterial>);

impl FromWorld for GlowLook {
    fn from_world(world: &mut World) -> Self {
        // a fan of triangles: full colour in the middle, clear at the rim
        const N: u32 = 24;
        let mut pos = vec![[0.0, 0.0, 0.0]];
        let mut col = vec![GLOW_COLOR];
        for k in 0..N {
            let a = k as f32 / N as f32 * std::f32::consts::TAU;
            pos.push([GLOW_RADIUS * a.cos(), 0.0, GLOW_RADIUS * a.sin()]);
            col.push([GLOW_COLOR[0], GLOW_COLOR[1], GLOW_COLOR[2], 0.0]);
        }
        let idx = (0..N).flat_map(|k| [0, 1 + (k + 1) % N, 1 + k]).collect();
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; N as usize + 1])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx));
        let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let mat = StandardMaterial { unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, ..default() };
        GlowLook(mesh, world.resource_mut::<Assets<StandardMaterial>>().add(mat))
    }
}

/// Makes the item drawn by `e` (resting at height `rest`, at `pos`) bob over a glow `depth` below it.
pub(crate) fn make_glow(commands: &mut Commands, look: &GlowLook, e: Entity, rest: f32, pos: Vec3, depth: f32) {
    let phase = pos.x * 1.7 + pos.z * 2.3; // not all in step
    let (mesh, mat) = (look.0.clone(), look.1.clone());
    // silenced: the editor may respawn the sprites in the same frame
    commands.entity(e).queue_silenced(move |mut item: EntityWorldMut| {
        item.insert(Bob { rest, phase }).with_child((
            Glow { depth, phase },
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            Transform::from_xyz(0.0, -depth, 0.0),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    });
}

/// Map pickups (sprites the editor just drew) get their bob and glow.
fn glow_pickups(
    mut commands: Commands,
    map: Res<MapRes>,
    defs: Res<Defs>,
    stamina: Res<StaminaDefs>,
    look: Res<GlowLook>,
    added: Query<(Entity, &ObjectSprite, &Transform), Added<ObjectSprite>>,
) {
    for (e, o, t) in &added {
        let Some(obj) = map.map.objects.get(o.0) else { continue };
        if (defs.pickup(&obj.sprite).is_some() || obj.sprite == stamina.pill.sprite) && obj.trunk == 0.0 {
            // the glow lies just above the ground, under the sprite
            make_glow(&mut commands, &look, e, t.translation.y, t.translation, t.translation.y - obj.pos[1] - 0.01);
        }
    }
}

/// Items turn and move up and down (only the sprite: the map keeps its angle); their glow
/// stays on the ground, grows and shrinks with them, and goes when the item is drawn faint (on a see-through building, world.rs).
fn bob(time: Res<Time>, mut items: Query<(&Bob, &mut Transform, Has<Faded>)>, mut glows: Query<(&Glow, &ChildOf, &mut Transform, &mut Visibility), Without<Bob>>) {
    let t = time.elapsed_secs();
    for (b, mut tr, _) in &mut items {
        tr.translation.y = b.rest + bob_at(t, b.phase);
        // from the clock, not step by step: the editor respawns the sprites on every edit
        tr.rotation = Quat::from_rotation_y(-(t * TURN_SPEED + b.phase));
    }
    for (g, parent, mut tr, mut vis) in &mut glows {
        let up = bob_at(t, g.phase);
        tr.translation.y = -g.depth - up;
        tr.scale = Vec3::splat(1.0 - GLOW_PULSE / 2.0 + GLOW_PULSE * up / BOB_HEIGHT);
        let faded = items.get(parent.parent()).is_ok_and(|(_, _, f)| f);
        vis.set_if_neq(if faded { Visibility::Hidden } else { Visibility::Inherited });
    }
}

/// What the player carries, for `take`.
#[derive(Clone, Debug)]
pub struct Carried {
    pub weapons: WeaponBar,
    pub health: Health,
    pub armor: Armor,
    pub money: u32,
}

/// Puts gun or ammo `def` in `bar`; false if it gives nothing (ammo without a gun to load it
/// into). A new gun joins the bar, the same gun again or ammo adds that gun's ammo (ammo goes to
/// the gun in hand, else to the last one picked up; it has no rockets, grenades or bottles).
fn arm(bar: &mut WeaponBar, def: &PickupDef, defs: &Defs) -> bool {
    let gun = if def.kind == PickupKind::Ammo {
        let guns = bar.held().into_iter().chain(bar.guns.iter().rev());
        guns.filter_map(|g| defs.weapons.get_key_value(&g.kind)).find(|(_, w)| w.projectile.is_none())
    } else {
        defs.weapons.iter().find(|(_, w)| w.sprite == def.sprite)
    };
    let Some((kind, w)) = gun else { return false };
    bar.add(kind, w.ammo);
    true
}

/// Takes item `def` into `c` and returns true; or returns false and changes nothing when it
/// would give nothing (full health, full armor, ammo without a gun): then it stays lying there.
pub fn take(c: &mut Carried, def: &PickupDef, defs: &Defs) -> bool {
    match def.kind {
        PickupKind::Weapon | PickupKind::Ammo => return arm(&mut c.weapons, def, defs),
        PickupKind::Health if c.health.hp < c.health.max => c.health.hp = (c.health.hp + def.amount).min(c.health.max),
        PickupKind::Armor if c.armor.points < c.armor.max => c.armor.points = (c.armor.points + def.amount).min(c.armor.max),
        PickupKind::Money => c.money = c.money.saturating_add(def.amount as u32),
        PickupKind::Health | PickupKind::Armor => return false,
    }
    true
}

/// Whether the player at `player` is close enough to take an item at `at`.
pub(crate) fn in_reach(player: Vec3, at: Vec3) -> bool {
    at.xz().distance(player.xz()) <= PICKUP_RANGE && (at.y - player.y).abs() <= LEVEL_REACH
}

/// Walking over a map item picks it up (one per frame); items come back after their respawn time.
#[allow(clippy::type_complexity)]
fn pick_up(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    defs: Res<Defs>,
    pill: Res<StaminaDefs>,
    driving: Res<Driving>,
    mut money: ResMut<Money>,
    mut picked: ResMut<PickedUp>,
    player: Single<(Entity, &Player, Option<&mut WeaponBar>, &mut Health, Option<&mut Armor>, Option<&mut Stamina>), Without<Sinking>>,
) {
    let now = time.elapsed_secs();
    picked.0.retain(|&(_, back)| back > now);
    let (e, p, mut bar, mut health, armor, mut stamina) = player.into_inner();
    let pill = &pill.pill;
    // ponytail: on foot only; driving over items could pick them up too (GTA does)
    if driving.0.is_some() {
        return;
    }
    for (i, o) in map.map.objects.iter().enumerate() {
        let is_pill = o.sprite == pill.sprite;
        let def = defs.pickup(&o.sprite);
        if (def.is_none() && !is_pill) || picked.0.iter().any(|&(j, _)| j == i) || !in_reach(p.pos, Vec3::from(o.pos)) {
            continue;
        }
        if is_pill {
            if stamina.as_mut().is_some_and(|s| s.take(pill.amount)) {
                picked.0.push((i, now + pill.respawn));
                return;
            }
            continue;
        }
        let Some(def) = def else { continue };
        let mut c = Carried {
            weapons: bar.as_deref().cloned().unwrap_or_default(),
            health: *health,
            armor: armor.as_deref().copied().unwrap_or(Armor { points: 0.0, max: ARMOR_MAX }),
            money: money.0,
        };
        if !take(&mut c, def, &defs) {
            continue;
        }
        match bar.as_mut() {
            Some(b) => **b = c.weapons,
            None => {
                commands.entity(e).insert(c.weapons);
            }
        }
        *health = c.health;
        match armor {
            Some(mut a) => *a = c.armor,
            None if c.armor.points > 0.0 => {
                commands.entity(e).insert(c.armor);
            }
            None => {}
        }
        money.0 = c.money;
        picked.0.push((i, now + def.respawn));
        return;
    }
}

/// Walking over dropped money adds it to the player's.
fn pick_up_money(mut commands: Commands, driving: Res<Driving>, mut money: ResMut<Money>, player: Single<&Player, Without<Sinking>>, drops: Query<(Entity, &MoneyDrop)>) {
    if driving.0.is_some() {
        return;
    }
    for (e, d) in &drops {
        if in_reach(player.pos, d.pos) {
            money.0 = money.0.saturating_add(d.amount);
            commands.entity(e).despawn();
        }
    }
}

/// A pedestrian died: some money on the ground where they lie.
#[allow(clippy::too_many_arguments)]
fn drop_money(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut rng: ResMut<Rng>,
    mut died: MessageReader<Died>,
    bodies: Query<&Pedestrian>,
    mut look: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    glow: Res<GlowLook>,
) {
    for d in died.read() {
        let Ok(p) = bodies.get(d.entity) else { continue };
        let (mesh, mat) = look
            .get_or_insert_with(|| {
                let tex = assets.load(format!("textures/{DROP_SPRITE}.png"));
                (meshes.add(sprite::quad(DROP_SIZE, DROP_SIZE, 0.0, 1.0)), materials.add(sprite::material(tex)))
            })
            .clone();
        let amount = DROP_MONEY.0 + rng.pick((DROP_MONEY.1 - DROP_MONEY.0 + 1) as usize) as u32;
        let at = sprite::transform(p.pos, 0.0, DROP_LIFT);
        let e = commands.spawn((InPlay, MoneyDrop { pos: p.pos, amount, left: DROP_SECS }, Mesh3d(mesh), MeshMaterial3d(mat), at)).id();
        make_glow(&mut commands, &glow, e, at.translation.y, p.pos, DROP_LIFT - 0.01);
    }
}

fn expire_drops(mut commands: Commands, time: Res<Time>, mut drops: Query<(Entity, &mut MoneyDrop)>) {
    for (e, mut d) in &mut drops {
        d.left -= time.delta_secs();
        if d.left <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Dying costs the player their armor.
fn lose_armor(mut died: MessageReader<Died>, mut player: Query<(Entity, &mut Armor), With<Player>>) {
    let Ok((e, mut armor)) = player.single_mut() else { return };
    if died.read().any(|d| d.entity == e) {
        armor.points = 0.0;
    }
}

/// Picked-up items are hidden; everything else shows (sync_objects may respawn the sprites).
fn hide_picked(picked: Res<PickedUp>, mut sprites: Query<(&ObjectSprite, &mut Visibility)>) {
    for (o, mut vis) in &mut sprites {
        vis.set_if_neq(if picked.0.iter().any(|&(i, _)| i == o.0) { Visibility::Hidden } else { Visibility::Inherited });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::DEFS_DIR;

    fn carried() -> Carried {
        Carried { weapons: WeaponBar::default(), health: Health::new(100.0), armor: Armor { points: 0.0, max: ARMOR_MAX }, money: 0 }
    }

    fn held(c: &Carried) -> Option<(String, u32)> {
        c.weapons.held().map(|w| (w.kind.clone(), w.ammo))
    }

    #[test]
    fn guns_join_the_bar_and_refill() {
        let defs = Defs::load(DEFS_DIR).unwrap();
        let item = |s: &str| defs.pickup(s).unwrap();
        let ammo_of = |k: &str| defs.weapons[k].ammo;
        let mut c = carried();
        assert!(!take(&mut c, item("ammo"), &defs), "ammo without a gun stays");
        assert!(defs.pickup("tree_top").is_none());
        assert!(take(&mut c, item("gun_pistol"), &defs));
        assert_eq!(held(&c), Some(("pistol".into(), ammo_of("pistol"))));
        assert!(take(&mut c, item("ammo"), &defs));
        assert!(take(&mut c, item("gun_pistol"), &defs));
        assert_eq!(held(&c), Some(("pistol".into(), 3 * ammo_of("pistol"))));
        assert!(take(&mut c, item("gun_smg"), &defs));
        assert_eq!(held(&c), Some(("pistol".into(), 3 * ammo_of("pistol"))), "another gun doesn't replace it");
        assert_eq!(c.weapons.guns.len(), 2, "it joins the bar");
        c.weapons.select(0);
        assert!(take(&mut c, item("ammo"), &defs));
        assert_eq!(c.weapons.guns[1].ammo, 2 * ammo_of("smg"), "fists in hand: ammo for the last gun");
        let mut c = carried();
        assert!(take(&mut c, item("gun_grenade"), &defs));
        assert!(!take(&mut c, item("ammo"), &defs), "an ammo box has no grenades");
    }

    #[test]
    fn health_armor_and_money_up_to_their_max() {
        let defs = Defs::load(DEFS_DIR).unwrap();
        let (health, armor, cash) = (defs.pickup("health_pack").unwrap(), defs.pickup("armor_vest").unwrap(), defs.pickup("cash").unwrap());
        let mut c = carried();
        assert!(!take(&mut c, health, &defs), "full health: it stays");
        c.health.hp = 90.0;
        assert!(take(&mut c, health, &defs));
        assert_eq!(c.health.hp, 100.0, "not above the max");
        assert!(take(&mut c, armor, &defs) && take(&mut c, armor, &defs));
        assert_eq!(c.armor.points, ARMOR_MAX.min(2.0 * armor.amount));
        c.armor.points = ARMOR_MAX;
        assert!(!take(&mut c, armor, &defs), "full armor: it stays");
        assert!(take(&mut c, cash, &defs));
        assert_eq!(c.money, cash.amount as u32);
        assert!(defs.pickups.values().all(|p| p.respawn > 0.0 && defs.object(&p.sprite).is_some()), "every pickup has an editor preset");
    }
}
