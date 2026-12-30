//! Exercise real message readers and deferred commands without starting a renderer.

use super::*;
use crate::{build::build_actions, combat::Aim};
use std::time::Duration;

pub(crate) fn stage() -> App {
    harness::stage(0, Difficulty::Regular)
}

/// Two lanes, inert assets and the resources shared by the combat systems.
pub(crate) fn encounter() -> App {
    let mut app = harness::stage(1, Difficulty::Regular);
    app.init_resource::<CameraRig>()
        .add_message::<crate::combat::Hit>();
    app
}

#[test]
fn the_last_spawn_does_not_clear_its_own_wave() {
    let mut app = stage();
    app.add_systems(Update, wave_flow);
    {
        let mut run = app.world_mut().resource_mut::<Run>();
        run.wave = 5;
        run.phase = Phase::Fighting;
        let group = run.waves[4].last().unwrap().clone();
        run.queue.push(Spawning {
            group,
            left: 1,
            timer: 0.0,
        });
    }
    app.update();
    let world = app.world_mut();
    let enemy = world
        .query_filtered::<Entity, With<Bug>>()
        .single(world)
        .unwrap();
    assert_eq!(world.resource::<Run>().phase, Phase::Fighting);
    assert_eq!(world.resource::<Run>().earned, 0);
    world.despawn(enemy);
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Run>().earned, wave_bonus(4));
}

fn tower(app: &mut App) -> Entity {
    app.add_systems(Update, (build_actions, run_actions).chain());
    let world = app.world_mut();
    let cell = IVec2::new(2, 2);
    let id = world.spawn(Tower::new(TowerKind::Muster, cell)).id();
    world.resource_mut::<Field>().towers.insert(cell, id);
    id
}

#[test]
fn selling_retires_the_tower_before_the_next_action() {
    for repeat in [true, false] {
        let mut app = stage();
        let id = tower(&mut app);
        let world = app.world_mut();
        let expected = world.resource::<Run>().ore + world.get::<Tower>(id).unwrap().refund();
        world.write_message(Action::Sell(id));
        world.write_message(if repeat {
            Action::Sell(id)
        } else {
            Action::Upgrade(id)
        });
        app.update();
        assert_eq!(app.world().resource::<Run>().ore, expected);
        assert!(app.world().resource::<Field>().towers.is_empty());
    }
}

#[test]
fn paused_actions_cannot_change_combat_or_the_economy() {
    let mut app = stage();
    let id = tower(&mut app);
    let world = app.world_mut();
    world.resource_mut::<Run>().paused = true;
    let ore = world.resource::<Run>().ore;
    for action in [
        Action::Upgrade(id),
        Action::CycleTarget(id),
        Action::Sell(id),
        Action::Speed,
        Action::Overclock,
        Action::Strike(Vec3::ZERO),
        Action::CallWave,
        Action::Music(-1),
    ] {
        world.write_message(action);
    }
    app.update();
    let run = app.world().resource::<Run>();
    assert_eq!(
        (run.ore, run.speed, run.overclock, run.strike_cd, run.wave),
        (ore, 1.0, 0.0, 0.0, 0)
    );
    let t = app.world().get::<Tower>(id).unwrap();
    assert_eq!((t.level, t.aim), (0, Aim::First));
    assert_eq!(app.world().resource::<Save>().music, 5);
    app.world_mut().write_message(Action::Pause);
    app.update();
    assert!(!app.world().resource::<Run>().paused);
}

/// Fire at a single target kept at the entrance. Only frame pacing varies.
fn frostline(frames_us: &[u64], speed: u32) -> (f32, f32) {
    use crate::{combat, rig::Rig};
    use bevy::time::TimeUpdateStrategy;

    let mut app = stage();
    app.add_plugins(MinimalPlugins)
        .add_message::<combat::Hit>()
        .init_resource::<CameraRig>()
        .add_systems(Startup, combat::load_strike)
        .add_systems(
            FixedUpdate,
            (|mut bugs: Query<&mut Bug>| {
                for mut bug in &mut bugs {
                    bug.dist = 0.0;
                }
            })
            .before(wave_flow),
        )
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    crate::install_simulation(&mut app);
    let world = app.world_mut();
    let entrance = world.resource::<Field>().lanes[0].sample(0.0).0;
    let tower = world
        .spawn((
            Tower::new(TowerKind::Cryo, IVec2::ZERO),
            Rig::default(),
            Transform::from_translation(entrance + Vec3::X),
        ))
        .id();
    world.spawn((
        Bug::new(BugKind::Nib, 0, 0.0, 0.0, 10_000.0),
        Transform::default(),
    ));
    world.resource_mut::<Run>().overclock = OVERCLOCK_TIME;
    world
        .resource_mut::<Time<Virtual>>()
        .set_relative_speed(speed as f32);
    app.update();
    // Bevy caps virtual time per frame after speed scaling. A long frame
    // must cost wall time, so compare exactly 180 simulated ticks.
    let mut left = app.world().resource::<Time<Fixed>>().timestep() * 180;
    for &step in frames_us.iter().cycle() {
        let remaining_ns = left.as_nanos().div_ceil(u128::from(speed)) as u64;
        let delta = Duration::from_micros(step).min(Duration::from_nanos(remaining_ns));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(delta));
        app.update();
        let advanced = app.world().resource::<Time<Virtual>>().delta();
        assert!(!advanced.is_zero());
        left = left.saturating_sub(advanced);
        if left.is_zero() {
            break;
        }
    }
    assert_eq!(
        app.world().resource::<Time<Fixed>>().elapsed(),
        app.world().resource::<Time<Fixed>>().timestep() * 180
    );
    let elapsed = app.world().resource::<Run>().time;
    let damage = app.world().get::<Tower>(tower).unwrap().dealt;
    app.world_mut().resource_mut::<Run>().paused = true;
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));
    app.update();
    assert_eq!(app.world().resource::<Run>().time, elapsed);
    assert_eq!(app.world().get::<Tower>(tower).unwrap().dealt, damage);
    (elapsed, damage)
}

#[test]
fn overclock_damage_is_independent_of_render_rate_and_speed() {
    let reference = frostline(&[16_667], 1);
    assert!((reference.0 - 3.0).abs() < 0.001 && reference.1 > 40.0);
    for speed in [1, 3, 5, 12] {
        for frames in [
            &[33_333][..],
            &[16_667],
            &[8_333],
            &[5_000, 113_000, 20_000],
        ] {
            assert_eq!(
                frostline(frames, speed),
                reference,
                "{speed}x at {frames:?} µs"
            );
        }
    }
}

#[test]
fn spawn_sequence_is_independent_of_cosmetic_draws() {
    fn trace(perturb: bool) -> Vec<Vec<(u64, u32, u32)>> {
        let mut app = stage();
        app.add_systems(Update, wave_flow);
        let mut run = app.world_mut().resource_mut::<Run>();
        run.wave = 1;
        run.phase = Phase::Fighting;
        let mut group = run.waves[0][0].clone();
        group.gap = 0.1;
        run.queue.push(Spawning {
            group,
            left: 4,
            timer: 0.0,
        });
        (0..30)
            .map(|_| {
                if perturb {
                    let _ = rand::random::<[u64; 8]>();
                    app.world_mut().spawn_empty();
                }
                app.update();
                let world = app.world_mut();
                let mut state: Vec<_> = world
                    .query::<&Bug>()
                    .iter(world)
                    .map(|b| (b.order, b.hp.to_bits(), b.offset.to_bits()))
                    .collect();
                state.sort_unstable();
                state
            })
            .collect()
    }
    let reference = trace(false);
    let last = reference.last().unwrap();
    assert_eq!(last.iter().map(|b| b.0).collect::<Vec<_>>(), [0, 1, 2, 3]);
    assert_ne!(last[0].2, last[1].2);
    assert_eq!(reference, trace(true));
}

#[test]
fn invalid_actions_do_not_spend_ore_start_cooldowns_or_load_a_map() {
    let mut app = stage();
    app.add_systems(Update, (build_actions, run_actions).chain());
    let world = app.world_mut();
    let ore = world.resource::<Run>().ore;
    for cell in [IVec2::new(-1, 0), IVec2::new(COLS, 0), IVec2::new(0, ROWS)] {
        world.write_message(Action::Place(TowerKind::Cryo, cell));
    }
    world.write_message(Action::Play(usize::MAX));
    world.write_message(Action::Play(1));
    world.write_message(Action::Strike(Vec3::NAN));
    app.update();
    let world = app.world();
    assert_eq!(world.resource::<Run>().ore, ore);
    assert_eq!(world.resource::<Run>().strike_cd, 0.0);
    assert!(world.resource::<Field>().towers.is_empty());
    assert!(world.resource::<Messages<LoadLevel>>().is_empty());
}

mod trace;
mod transitions;
