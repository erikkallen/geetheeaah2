//! Car alarms. Getting into a parked car (player.rs sends `BrokeIn`) marks it `Stolen`; the
//! first time, its alarm may go off (`chance`, assets/defs/alarms.json): its indicators and
//! headlights blink orange for `secs` (car_lights.rs) and that's a `CrimeKind::CarAlarm`, which like any crime only counts when a cop sees
//! it (police.rs): the break-in itself, or the car while the alarm goes on (`Unseen`), once. No alarm, no crime; getting back into a stolen car is free.

use crate::common::{Car, Rng};
use crate::events::{BrokeIn, Crime, CrimeKind};
use crate::schedule::Stage;
use bevy::prelude::*;

pub struct AlarmsPlugin;

impl Plugin for AlarmsPlugin {
    fn build(&self, app: &mut App) {
        let defs: AlarmDefs = crate::defs::settings(crate::defs::DEFS_DIR, "alarms.json", "alarms").unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(defs)
            .add_systems(Update, break_in.in_set(Stage::Combat))
            .add_systems(Update, count_down.in_set(Stage::Effects));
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

/// The player has taken this car before, or a mission put it there (`spawn_car`): getting in is no
/// crime and sets off no alarm.
#[derive(Component)]
pub struct Stolen;

/// The alarm is going off: seconds left. car_lights.rs blinks the lights from it.
#[derive(Component)]
pub struct Alarm(pub f32);

/// No cop has seen the car since this one set off its alarm: when one does, that's the crime
/// (police.rs), and this goes. Goes with the alarm too.
#[derive(Component)]
pub struct Unseen(pub Entity);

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
            commands.entity(b.car).insert((Alarm(defs.secs), Unseen(b.by)));
            crimes.write(Crime { by: b.by, kind: CrimeKind::CarAlarm, at: c.pos });
        }
    }
}

/// The alarm stops after its time.
fn count_down(mut commands: Commands, time: Res<Time>, mut alarms: Query<(Entity, &mut Alarm)>) {
    for (e, mut a) in &mut alarms {
        a.0 -= time.delta_secs();
        if a.0 <= 0.0 {
            commands.entity(e).remove::<(Alarm, Unseen)>();
        }
    }
}
