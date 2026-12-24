//! Punching (F or Left Ctrl, on foot, without a loaded gun): hits the nearest pedestrian just in
//! front of the player. Each punch sends `Damage` and `Punched` (pedestrians.rs knocks them down,
//! or lays them out beaten when it kills them) and is a `Crime`. Cars can't be punched.

use crate::common::{Dead, Driving, Health, Pedestrian, Player, Sinking, Weapon, forward};
use crate::events::{Crime, CrimeKind, Damage, Punched};
use crate::schedule::Stage;
use crate::weapons::FIRE_KEYS;
use bevy::prelude::*;

pub struct MeleePlugin;

impl Plugin for MeleePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, punch.in_set(Stage::Combat));
    }
}

/// Health one punch takes; pedestrians have a few punches' worth (pedestrians.rs).
pub const PUNCH_DAMAGE: f32 = 1.0;
/// Reach, feet to feet (cells), and how far to either side of straight ahead (radians).
const REACH: f32 = 0.35;
const ARC: f32 = std::f32::consts::FRAC_PI_4;
/// Someone more than this far above or below (another level) is out of reach.
const LEVEL_REACH: f32 = 0.6;
/// Seconds between punches (holding the key keeps punching).
const COOLDOWN: f32 = 0.4;

/// Who a punch from `from` facing `heading` hits: the nearest of `people` within reach, in the
/// arc in front and on the same level.
pub fn punch_target(from: Vec3, heading: f32, people: impl Iterator<Item = (Entity, Vec3)>) -> Option<Entity> {
    let fwd = forward(heading);
    people
        .filter(|(_, at)| (at.y - from.y).abs() < LEVEL_REACH)
        .map(|(e, at)| (e, at.xz() - from.xz()))
        // standing right on top of each other counts as in front
        .filter(|(_, d)| d.length() <= REACH && (d.length() < 1e-3 || d.normalize().dot(fwd) >= ARC.cos() - 1e-5))
        .min_by(|a, b| a.1.length().total_cmp(&b.1.length()))
        .map(|(e, _)| e)
}

/// The fire key held without a loaded gun (weapons.rs fires then): punch every `COOLDOWN` seconds.
#[allow(clippy::too_many_arguments)]
fn punch(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    driving: Res<Driving>,
    player: Single<(Entity, &Player, Option<&Weapon>), (Without<Sinking>, Without<crate::common::Fallen>)>,
    pedestrians: Query<(Entity, &Pedestrian, &Health), Without<Dead>>,
    mut damage: MessageWriter<Damage>,
    mut punched: MessageWriter<Punched>,
    mut crimes: MessageWriter<Crime>,
    mut cooldown: Local<f32>,
) {
    *cooldown = (*cooldown - time.delta_secs()).max(0.0);
    let (pe, p, weapon) = *player;
    if driving.0.is_some() || !keys.any_pressed(FIRE_KEYS) || *cooldown > 0.0 || weapon.is_some_and(|w| w.ammo > 0) {
        return;
    }
    *cooldown = COOLDOWN;
    // ponytail: a swing at nothing shows nothing; a punch animation can come with the player sprite
    let Some(target) = punch_target(p.pos, p.heading, pedestrians.iter().map(|(e, ped, _)| (e, ped.pos))) else { return };
    let Ok((_, _, h)) = pedestrians.get(target) else { return };
    damage.write(Damage { target, amount: PUNCH_DAMAGE, source: Some(pe) });
    punched.write(Punched { target, by: pe });
    let kind = if h.hp > 0.0 && h.hp <= PUNCH_DAMAGE { CrimeKind::Murder } else { CrimeKind::Assault };
    crimes.write(Crime { by: pe, kind, at: p.pos });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(people: &[(u32, Vec3)]) -> Option<u32> {
        // facing north (-z) from the origin
        punch_target(Vec3::ZERO, 0.0, people.iter().map(|&(i, at)| (Entity::from_raw_u32(i).unwrap(), at))).map(|e| e.index_u32())
    }

    #[test]
    fn who_a_punch_hits() {
        assert_eq!(hit(&[(1, Vec3::new(0.0, 0.0, -0.3))]), Some(1), "straight ahead");
        assert_eq!(hit(&[(1, Vec3::new(0.2, 0.0, -0.2))]), Some(1), "45 degrees off");
        assert_eq!(hit(&[(1, Vec3::new(0.25, 0.0, -0.1))]), None, "too far to the side");
        assert_eq!(hit(&[(1, Vec3::new(0.0, 0.0, 0.2))]), None, "behind");
        assert_eq!(hit(&[(1, Vec3::new(0.0, 0.0, -0.5))]), None, "out of reach");
        assert_eq!(hit(&[(1, Vec3::new(0.0, 1.0, -0.2))]), None, "a level up");
        assert_eq!(hit(&[(1, Vec3::new(0.0, 0.0, -0.3)), (2, Vec3::new(0.05, 0.0, -0.15))]), Some(2), "the nearest");
    }

    #[test]
    fn three_to_five_punches_kill_but_one_bullet_still_does() {
        let defs = crate::defs::Defs::load(crate::defs::DEFS_DIR).unwrap();
        for punches in 3..=5 {
            let mut h = Health::new(punches as f32 * PUNCH_DAMAGE);
            let mut n = 0;
            while h.hp > 0.0 {
                h.hp = (h.hp - PUNCH_DAMAGE).max(0.0); // as damage.rs applies it
                n += 1;
            }
            assert_eq!(n, punches);
            for (kind, w) in &defs.weapons {
                assert!(w.damage >= h.max, "one {kind} bullet kills someone with {} health", h.max);
            }
        }
    }
}
