//! Everything the game hangs on a battle must leave the battle alone.
#![cfg(feature = "developer")]
use super::*;
use crate::{combat, fx, rig::Rig};
use bevy::time::TimeUpdateStrategy;
use skarnfall_core::{Rules, build::build_actions, run::run_actions, snapshot::Snapshot};

#[derive(Resource, Default)]
struct States(Vec<String>);

/// A busy battle, tick by tick. Models arrive late, as they do when they are still loading.
fn battle(mut app: App) -> Vec<String> {
    use TowerKind::*;
    app.add_plugins((MinimalPlugins, Rules))
        .init_resource::<States>()
        .add_systems(
            RunFixedMainLoop,
            (build_actions, run_actions)
                .chain()
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
        )
        .add_systems(
            FixedPostUpdate,
            |snapshot: Snapshot, mut states: ResMut<States>| {
                states.0.push(snapshot.state().to_string());
            },
        );
    let step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(step));
    app.world_mut().resource_mut::<Run>().ore = 9_999;
    let plan = [
        Muster, Autocannon, Mortar, Cryo, Arc, Lance, Skyhook, Minefield, Barricade,
    ];
    for frame in 0..2_400 {
        let world = app.world_mut();
        if let Some(&kind) = plan.get(frame) {
            let field = world.resource::<Field>();
            let cell = skarnfall_core::garrison::best_cell(field, kind).unwrap();
            world.write_message(Action::Place(kind, cell));
        }
        if frame % 300 == 10 {
            world.write_message(Action::CallWave);
        }
        if frame % 400 == 200 {
            let at = world.resource::<Field>().lanes[0].sample(20.0).0;
            world.write_message(Action::Strike(at));
            world.write_message(Action::Overclock);
        }
        app.update();
    }
    app.world_mut().remove_resource::<States>().unwrap().0
}

#[test]
fn models_effects_and_a_camera_do_not_change_a_single_tick() {
    let bare = battle(skarnfall_core::stage(0, Difficulty::Veteran));
    let mut app = harness::stage(0, Difficulty::Veteran);
    app.add_systems(Startup, combat::load_strike).add_systems(
        Update,
        (
            fx::animate_fx,
            // Rigs move their towers to another archetype at an arbitrary moment.
            |mut commands: Commands,
             mut frame: Local<usize>,
             bare: Query<Entity, (With<Tower>, Without<Rig>)>| {
                *frame += 1;
                if frame.is_multiple_of(90)
                    && let Some(tower) = bare.iter().last()
                {
                    let joint = commands
                        .spawn((
                            Transform::default(),
                            GlobalTransform::from_xyz(9.0, 9.0, 9.0),
                        ))
                        .id();
                    commands.entity(tower).insert(Rig {
                        yaw: vec![joint],
                        muzzles: vec![joint],
                        ..default()
                    });
                }
            },
        ),
    );
    crate::show_battle(&mut app);
    let dressed = battle(app);
    assert!(bare.len() > 2_300);
    assert_eq!(bare.len(), dressed.len());
    for (tick, (a, b)) in bare.iter().zip(&dressed).enumerate() {
        assert_eq!(a, b, "tick {tick}");
    }
}
