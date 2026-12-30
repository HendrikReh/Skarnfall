//! A short scripted encounter. Keep the trace in memory unless explicitly requested.
use super::*;
use crate::combat;
use bevy::time::TimeUpdateStrategy;

const CELL: IVec2 = IVec2::new(1, 2);
const TICKS: usize = 360;

#[derive(Default, Resource)]
struct Trace(Vec<String>);

fn script(trace: Res<Trace>, field: Res<Field>, mut actions: MessageWriter<Action>) {
    match trace.0.len() {
        0 => {
            actions.write(Action::Place(TowerKind::Cryo, CELL));
            actions.write(Action::CallWave);
        }
        30 => {
            actions.write(Action::Overclock);
        }
        60 => {
            actions.write(Action::Upgrade(field.towers[&CELL]));
        }
        90 => {
            actions.write(Action::CycleTarget(field.towers[&CELL]));
        }
        120 => {
            actions.write(Action::Strike(field.lanes[0].sample(3.0).0));
        }
        300 => {
            actions.write(Action::Sell(field.towers[&CELL]));
        }
        _ => {}
    }
}

fn capture(mut trace: ResMut<Trace>, snapshot: snapshot::Snapshot) {
    let tick = trace.0.len();
    trace.0.push(format!("tick {tick} {}", snapshot.state()));
}

fn play(speed: f32, frames_us: &[u64]) -> Vec<String> {
    let mut app = stage();
    app.add_plugins(MinimalPlugins)
        .add_message::<combat::Hit>()
        .init_resource::<CameraRig>()
        .init_resource::<Trace>()
        .add_systems(Startup, combat::load_strike)
        .add_systems(FixedPreUpdate, (script, build_actions, run_actions).chain())
        .add_systems(FixedPostUpdate, capture)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    crate::install_simulation(&mut app);
    let world = app.world_mut();
    world
        .resource_mut::<Time<Virtual>>()
        .set_relative_speed(speed);
    app.update();
    for &dt in frames_us.iter().cycle().take(TICKS * 3) {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(
            dt,
        )));
        app.update();
        if app.world().resource::<Trace>().0.len() >= TICKS {
            break;
        }
    }
    let world = app.world_mut();
    let mut trace = world.remove_resource::<Trace>().unwrap().0;
    assert!(trace.len() >= TICKS);
    trace.truncate(TICKS);
    assert!(world.resource::<Run>().kills > 0);
    assert!(world.resource::<Field>().towers.is_empty());
    assert!(world.resource::<Run>().strike_cd > 0.0);
    trace
}

#[test]
fn scripted_wave_agrees_at_every_tick() {
    let reference = play(1.0, &[16_667]);
    if std::env::var("SKARN_PRINT_TRACE").as_deref() == Ok("1") {
        for line in &reference {
            println!("{line}");
        }
    }
    for (speed, frames) in [
        (1.0, &[8_333][..]),
        (3.0, &[33_333]),
        (5.0, &[5_000, 113_000, 20_000]),
        (12.0, &[16_667]),
    ] {
        let trial = play(speed, frames);
        for (expected, actual) in reference.iter().zip(&trial) {
            assert_eq!(
                expected, actual,
                "first difference at {speed}× with {frames:?} µs frames"
            );
        }
    }
}
