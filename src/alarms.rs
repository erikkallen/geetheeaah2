//! Car alarms. Getting into a parked car (player.rs sends `BrokeIn`) marks it `Stolen`; the
//! first time, its alarm may go off (`chance`, assets/defs/alarms.json): the car flashes for
//! `secs` and that's a `CrimeKind::CarAlarm`, which like any crime only counts when a cop sees
//! it (police.rs). No alarm, no crime; getting back into a stolen car is free.

use crate::common::{Car, Rng};
use crate::events::{BrokeIn, Crime, CrimeKind};
use crate::schedule::Stage;
use bevy::prelude::*;

/// Seconds per flash, on and off.
const BLINK: f32 = 0.25;
/// The flashing lights: an orange glow over the whole car.
const FLASH: LinearRgba = LinearRgba::rgb(1.0, 0.55, 0.0);

pub struct AlarmsPlugin;

impl Plugin for AlarmsPlugin {
    fn build(&self, app: &mut App) {
        let defs: AlarmDefs = crate::defs::settings(crate::defs::DEFS_DIR, "alarms.json", "alarms").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .add_systems(Update, break_in.in_set(Stage::Combat))
            .add_systems(Update, flash.in_set(Stage::Effects));
    }
}

/// The "alarms" section of assets/defs/alarms.json.
#[derive(Resource, serde::Deserialize)]
pub struct AlarmDefs {
    /// Chance (0..1) that breaking into a parked car sets off its alarm.
    pub chance: f32,
    /// Seconds it goes on.
    pub secs: f32,
}

/// The player has taken this car before: getting back in is no crime.
#[derive(Component)]
pub struct Stolen;

/// The alarm is going off: seconds left.
#[derive(Component)]
pub struct Alarm(pub f32);

fn break_in(
    mut commands: Commands,
    mut broke: MessageReader<BrokeIn>,
    defs: Res<AlarmDefs>,
    mut rng: ResMut<Rng>,
    mut crimes: MessageWriter<Crime>,
    cars: Query<(&Car, Has<Stolen>)>,
) {
    for b in broke.read() {
        let Ok((c, stolen)) = cars.get(b.car) else { continue };
        if stolen {
            continue;
        }
        commands.entity(b.car).insert(Stolen);
        if rng.next() < defs.chance {
            commands.entity(b.car).insert(Alarm(defs.secs));
            crimes.write(Crime { by: b.by, kind: CrimeKind::CarAlarm, at: c.pos });
        }
    }
}

/// Blink the car's glow (`emissive`: the garage's respray uses `base_color`), off at the end.
fn flash(
    mut commands: Commands,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut alarms: Query<(Entity, &mut Alarm, Option<&MeshMaterial3d<StandardMaterial>>)>,
) {
    for (e, mut a, m) in &mut alarms {
        a.0 -= time.delta_secs();
        let on = a.0 > 0.0 && (a.0 / BLINK) as u32 % 2 == 0;
        if let Some(mut mat) = m.and_then(|m| materials.get_mut(&m.0)) {
            mat.emissive = if on { FLASH } else { LinearRgba::BLACK };
        }
        if a.0 <= 0.0 {
            commands.entity(e).remove::<Alarm>();
        }
    }
}
