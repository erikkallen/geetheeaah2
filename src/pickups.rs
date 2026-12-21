//! Pickups: items lying on the map that the player takes by walking over them on foot: guns,
//! ammo, health, armor and money. assets/defs/pickups.json says which map sprite is which item,
//! how much it gives and how long it takes to come back. A picked-up map item is only hidden
//! and shows again after its respawn time; the map itself never changes in play mode.
//!
//! Dead pedestrians drop money where they lie (a `MoneyDrop`, not a map object), which stays
//! for `DROP_SECS`. The player's armor goes when they die.

use crate::AppState;
use crate::common::{Armor, Driving, Health, InPlay, Money, Pedestrian, Player, Rng, Sinking, Weapon};
use crate::defs::{Defs, PickupDef, PickupKind};
use crate::editor::{MapRes, ObjectSprite};
use crate::events::Died;
use crate::schedule::Stage;
use crate::sprite;
use bevy::prelude::*;

pub struct PickupsPlugin;

impl Plugin for PickupsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PickedUp>()
            .add_systems(OnEnter(AppState::Play), |mut money: ResMut<Money>| money.0 = 0)
            .add_systems(Update, (pick_up, pick_up_money).in_set(Stage::Combat))
            .add_systems(Update, (drop_money, lose_armor, expire_drops).in_set(Stage::Effects))
            // in the editor too: shows the picked-up items again after playing
            .add_systems(Update, hide_picked)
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

/// What the player carries, for `take`.
#[derive(Clone, Debug)]
pub struct Carried {
    pub weapon: Option<Weapon>,
    pub health: Health,
    pub armor: Armor,
    pub money: u32,
}

/// The weapon held after picking up `def` (a gun or ammo), or `None` if it gives none (ammo
/// without a gun to load it into). The same gun again or ammo adds that gun's ammo; another
/// gun replaces the one held.
fn weapon_after(held: Option<&Weapon>, def: &PickupDef, defs: &Defs) -> Option<Weapon> {
    if def.kind == PickupKind::Ammo {
        let held = held?;
        let ammo = held.ammo + defs.weapons.get(&held.kind)?.ammo;
        return Some(Weapon { kind: held.kind.clone(), ammo });
    }
    let (kind, w) = defs.weapons.iter().find(|(_, w)| w.sprite == def.sprite)?;
    let ammo = match held {
        Some(h) if h.kind == *kind => h.ammo + w.ammo,
        _ => w.ammo,
    };
    Some(Weapon { kind: kind.clone(), ammo })
}

/// Takes item `def` into `c` and returns true; or returns false and changes nothing when it
/// would give nothing (full health, full armor, ammo without a gun): then it stays lying there.
pub fn take(c: &mut Carried, def: &PickupDef, defs: &Defs) -> bool {
    match def.kind {
        PickupKind::Weapon | PickupKind::Ammo => {
            let Some(w) = weapon_after(c.weapon.as_ref(), def, defs) else { return false };
            c.weapon = Some(w);
        }
        PickupKind::Health if c.health.hp < c.health.max => c.health.hp = (c.health.hp + def.amount).min(c.health.max),
        PickupKind::Armor if c.armor.points < c.armor.max => c.armor.points = (c.armor.points + def.amount).min(c.armor.max),
        PickupKind::Money => c.money = c.money.saturating_add(def.amount as u32),
        PickupKind::Health | PickupKind::Armor => return false,
    }
    true
}

/// Whether the player at `player` is close enough to take an item at `at`.
fn in_reach(player: Vec3, at: Vec3) -> bool {
    at.xz().distance(player.xz()) <= PICKUP_RANGE && (at.y - player.y).abs() <= LEVEL_REACH
}

/// Walking over a map item picks it up (one per frame); items come back after their respawn time.
#[allow(clippy::type_complexity)]
fn pick_up(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<MapRes>,
    defs: Res<Defs>,
    driving: Res<Driving>,
    mut money: ResMut<Money>,
    mut picked: ResMut<PickedUp>,
    player: Single<(Entity, &Player, Option<&Weapon>, &mut Health, Option<&mut Armor>), Without<Sinking>>,
) {
    let now = time.elapsed_secs();
    picked.0.retain(|&(_, back)| back > now);
    let (e, p, held, mut health, armor) = player.into_inner();
    // ponytail: on foot only; driving over items could pick them up too (GTA does)
    if driving.0.is_some() {
        return;
    }
    for (i, o) in map.map.objects.iter().enumerate() {
        let Some(def) = defs.pickup(&o.sprite) else { continue };
        if picked.0.iter().any(|&(j, _)| j == i) || !in_reach(p.pos, Vec3::from(o.pos)) {
            continue;
        }
        let mut c = Carried {
            weapon: held.cloned(),
            health: *health,
            armor: armor.as_deref().copied().unwrap_or(Armor { points: 0.0, max: ARMOR_MAX }),
            money: money.0,
        };
        if !take(&mut c, def, &defs) {
            continue;
        }
        if let Some(w) = c.weapon {
            commands.entity(e).insert(w);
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
        commands.spawn((
            InPlay,
            MoneyDrop { pos: p.pos, amount, left: DROP_SECS },
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            sprite::transform(p.pos, 0.0, DROP_LIFT),
        ));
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
        Carried { weapon: None, health: Health::new(100.0), armor: Armor { points: 0.0, max: ARMOR_MAX }, money: 0 }
    }

    fn held(c: &Carried) -> Option<(String, u32)> {
        c.weapon.as_ref().map(|w| (w.kind.clone(), w.ammo))
    }

    #[test]
    fn guns_give_replace_and_refill() {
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
        assert_eq!(c.weapon.as_ref().unwrap().ammo, 3 * ammo_of("pistol"));
        assert!(take(&mut c, item("gun_smg"), &defs));
        assert_eq!(held(&c), Some(("smg".into(), ammo_of("smg"))), "another gun replaces it");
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
