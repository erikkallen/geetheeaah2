//! Items to pick up: health, armor, guns, money, stamina pills.

use super::*;
use crate::common::{Armor, Health, Money};
use crate::defs::Defs;
use crate::events::Damage;
use crate::pickups::{Glow, MoneyDrop, PickedUp};
use crate::player::{Stamina, StaminaDefs};
use crate::weapons::WeaponBar;

fn picked(game: &Game, i: usize) -> bool {
    game.res::<PickedUp>().0.iter().any(|&(j, _)| j == i)
}

/// was `pickups`: health heals, armor takes the next hit first, a gun comes back after its
/// respawn time, a dead pedestrian's money adds to `Money`.
#[test]
fn health_armor_guns_and_money() {
    let mut game = Game::new(maps::plain());
    let p = game.player;
    let start = Vec3::new(8.5, 1.0, 8.5);
    game.place(start);
    game.get_mut::<Health>(p).hp = 40.0;
    let (heal, vest) = {
        let defs = game.res::<Defs>();
        (defs.pickup("health_pack").unwrap().amount, defs.pickup("armor_vest").unwrap().amount)
    };
    game.object("health_pack", start);
    game.object("armor_vest", start);
    game.frames(2);
    let max = game.get::<Health>(p).max;
    assert_eq!(game.get::<Health>(p).hp, (40.0 + heal).min(max));
    assert_eq!(game.get::<Armor>(p).points, vest);

    // armor first
    game.world().write_message(Damage { target: p, amount: vest + 10.0, source: None });
    game.frames(2);
    assert_eq!((game.get::<Health>(p).hp, game.world().get::<Armor>(p).map_or(0.0, |a| a.points)), ((40.0 + heal).min(max) - 10.0, 0.0));

    // a gun, back after 2 s instead of its usual time
    for def in game.res_mut::<Defs>().pickups.values_mut().filter(|d| d.sprite == "gun_pistol") {
        def.respawn = 2.0;
    }
    let gun_at = Vec3::new(4.5, 1.0, 4.5);
    let gun = game.object("gun_pistol", gun_at);
    game.place(gun_at);
    game.frames(2);
    assert!(game.get::<WeaponBar>(p).guns.iter().any(|g| g.kind == "pistol"), "no pistol after the pickup");
    assert!(picked(&game, gun), "the gun is still lying there");
    game.place(start);
    assert!(game.until(2.5, |g| !picked(g, gun)), "the gun didn't come back");

    // a dead pedestrian drops money
    let ped = game.pedestrian(Vec3::new(11.5, 1.0, 8.5));
    game.frame();
    game.world().write_message(Damage { target: ped, amount: 1000.0, source: Some(p) });
    let dropped = game.until(1.0, |g| !g.all::<MoneyDrop>().is_empty());
    assert!(dropped, "no money by the body");
    let drop = game.all::<MoneyDrop>()[0];
    let (amount, at) = (game.get::<MoneyDrop>(drop).amount, game.get::<MoneyDrop>(drop).pos);
    // it bobs over a glow that stays on the ground (as every item does)
    let glow = game.get::<Children>(drop).iter().find(|&c| game.has::<Glow>(c)).expect("a glow under the money");
    let heights = |g: &Game| (g.get::<Transform>(drop).translation.y, g.get::<Transform>(drop).translation.y + g.get::<Transform>(glow).translation.y);
    let before = heights(&game);
    game.frames(10);
    let after = heights(&game);
    assert!((after.0 - before.0).abs() > 0.002 && (after.1 - before.1).abs() < 1e-4, "bobbing over its glow: {before:?} -> {after:?}");
    game.place(at);
    game.frames(2);
    assert_eq!(game.res::<Money>().0, amount);
    assert!(game.all::<MoneyDrop>().is_empty(), "the money is still lying there");
}

/// was `pill`: out of breath, a pill gives its stamina back and is gone.
#[test]
fn a_pill_gives_stamina() {
    let mut game = Game::new(maps::plain());
    let p = game.player;
    let at = Vec3::new(8.5, 1.0, 8.5);
    let (sprite, amount) = {
        let pill = &game.res::<StaminaDefs>().pill;
        (pill.sprite.clone(), pill.amount)
    };
    let pill = game.object(&sprite, at + Vec3::X);
    game.place(at);
    {
        let mut s = game.get_mut::<Stamina>(p);
        (s.left, s.spent) = (0.0, true);
    }
    game.place(at + Vec3::X);
    game.frames(2);
    let s = *game.get::<Stamina>(p);
    assert!(s.left >= amount && s.left < amount + 1.0, "stamina {} after the pill (amount {amount})", s.left);
    assert!(!s.spent, "still out of breath");
    assert!(picked(&game, pill), "the pill is still lying there");
}
