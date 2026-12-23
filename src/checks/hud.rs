//! The HUD's values (what it looks like is the `hud` scenario's screenshot).

use super::*;
use crate::common::{Health, SpawnSettings, Wanted, Weapon};
use crate::events::Damage;
use crate::hud::{HudHealth, HudName, HudMessage, HudSlot, HudSlotAmmo, HudSlotIcon, HudStars, SLOT_SELECTED, icon_path};

fn with_hud() -> Game {
    Game::build(maps::plain(), SpawnSettings::none(), |app| {
        app.add_plugins(crate::hud::HudPlugin);
    })
}

/// was part of `hud`: half health, wanted 3 and a pistol show; dying shows WASTED.
#[test]
fn health_stars_ammo_and_wasted() {
    let mut game = with_hud();
    let p = game.player;
    let max = game.get::<Health>(p).max;
    game.get_mut::<Health>(p).hp = max / 2.0;
    game.res_mut::<Wanted>().level = 3;
    game.world().entity_mut(p).insert(Weapon { kind: "pistol".into(), ammo: 12 });
    game.frames(3);
    let bar = game.all::<HudHealth>()[0];
    assert_eq!(game.get::<Node>(bar).width, percent(50.0));
    let stars = game.all::<HudStars>()[0];
    let unlit = game.get::<Children>(stars)[0];
    assert_eq!((game.get::<Text>(stars).0.as_str(), game.get::<TextSpan>(unlit).0.as_str()), ("***", "**"));
    let held = game.all::<HudSlot>().into_iter().find(|&s| game.get::<BackgroundColor>(s).0 == SLOT_SELECTED).expect("a slot in hand");
    let ammo = game.get::<Children>(held).iter().find(|&c| game.has::<HudSlotAmmo>(c)).expect("an ammo count");
    assert_eq!(game.get::<Text>(ammo).0, "12");
    // the weapon bar shows the pistol's icon, and every weapon's exists in both looks
    let icon = game.get::<Children>(held).iter().find(|&c| game.has::<HudSlotIcon>(c)).expect("an icon");
    let shown = game.res::<AssetServer>().get_path(&game.get::<ImageNode>(icon).image).map(|p| p.to_string());
    assert_eq!(shown, Some(icon_path("icon_pistol")));
    let weapons = &game.res::<crate::defs::Defs>().weapons;
    for icon in weapons.values().filter_map(|w| w.icon.as_deref()).chain(["icon_fist", "icon_ammo"]) {
        let path = icon_path(icon);
        for file in [crate::graphics::eight_bit_path(&path).unwrap(), path] {
            assert!(std::path::Path::new("assets").join(&file).exists(), "no {file}");
        }
    }

    game.world().write_message(Damage { target: p, amount: 10_000.0, source: None });
    game.frames(3);
    let message = game.all::<HudMessage>()[0];
    assert_eq!(game.get::<Text>(message).0, "WASTED");
    assert_ne!(*game.get::<Visibility>(message), Visibility::Hidden);
}

/// The name over the health bar follows `PlayerLook.name`.
#[test]
fn the_players_name_shows() {
    let mut game = with_hud();
    game.frame();
    let name = game.all::<HudName>()[0];
    assert_eq!(game.get::<Text>(name).0, "Sam");
    game.res_mut::<crate::character::PlayerLook>().name = "Alex".into();
    game.frame();
    assert_eq!(game.get::<Text>(name).0, "Alex");
}
