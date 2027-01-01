use super::*;
use crate::{Rules, combat::Aim, stage};
use bevy::time::TimeUpdateStrategy;
use serde_json::json;
use std::time::Duration;

/// Whether the tape could be followed to its end.
fn follow(tape: Tape) -> bool {
    let (map, level) = tape.identity().unwrap();
    let limit = tape.ticks + 2;
    let mut app = stage(map, level);
    app.add_plugins((MinimalPlugins, Rules))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
    Session::playback(tape).install(&mut app);
    (0..limit)
        .find_map(|_| {
            app.update();
            app.world().resource::<Session>().result()
        })
        .expect("a replay that advances")
}

#[test]
fn authored_encounters_complete_all_recorded_ticks() {
    for input in [
        include_str!("../../../../tests/fixtures/replays/ochre_flats.json"),
        include_str!("../../../../tests/fixtures/replays/pale_shelf.json"),
        include_str!("../../../../tests/fixtures/replays/ordnance.json"),
    ] {
        let tape = Tape::read(input.as_bytes()).unwrap();
        assert!(follow(tape));
    }
}

fn sample() -> Tape {
    let mut tape = Tape::new(0, Difficulty::Regular, 120);
    tape.batches = vec![
        Batch {
            tick: 0,
            actions: vec![Input::Place(TowerKind::Cryo, [1, 2]), Input::CallWave],
        },
        Batch {
            tick: 0,
            actions: vec![Input::Upgrade([1, 2]), Input::CycleTarget([1, 2])],
        },
        Batch {
            tick: 80,
            actions: vec![Input::Overclock],
        },
    ];
    tape
}

#[test]
fn rejects_incompatible_or_unbounded_tapes() {
    let valid = serde_json::to_value(sample()).unwrap();
    let decode = |value| Tape::read(serde_json::to_vec(&value).unwrap().as_slice());
    assert!(decode(valid.clone()).is_ok());
    for (field, invalid) in [
        ("format", json!(FORMAT + 1)),
        ("simulation", json!(RULES + 1)),
        ("seed", json!(42)),
        ("map", json!("unknown")),
        ("difficulty", json!("easy")),
        ("ticks", json!(0)),
        ("ticks", json!(MAX_TICKS + 1)),
        ("extra", json!(true)),
    ] {
        let mut tape = valid.clone();
        tape[field] = invalid;
        assert!(decode(tape).is_err(), "{field}");
    }
    let mut tape = sample();
    tape.batches[0].tick = 1;
    assert!(decode(json!(tape)).is_err());
    tape.batches[0].tick = 0;
    tape.batches[2].tick = tape.ticks;
    assert!(decode(json!(tape)).is_err());
    tape.batches[2].tick = 5;
    for actions in [
        vec![],
        vec![Input::Upgrade([COLS, 0])],
        vec![Input::Sell([0, -1])],
        vec![Input::Strike([1001.0, 0.0, 0.0])],
        vec![Input::Pause; MAX_ACTIONS + 1],
    ] {
        tape.batches[0].actions = actions;
        assert!(decode(json!(tape)).is_err());
    }
    assert!(Tape::read(vec![b' '; MAX_BYTES as usize + 1].as_slice()).is_err());
    assert!(Tape::read(&b"{broken"[..]).is_err());
}

#[test]
fn input_frames_on_one_tick_preserve_deferred_spawns_and_ignore_entity_ids() {
    let mut source = stage(0, Difficulty::Regular);
    source
        .insert_resource(Session::recording(120))
        .add_systems(Update, (record, build_actions, run_actions).chain());
    let cell = IVec2::new(1, 2);
    source
        .world_mut()
        .write_message(Action::Place(TowerKind::Cryo, cell));
    source.world_mut().write_message(Action::CallWave);
    source.update();
    let original = source.world().resource::<Field>().towers[&cell];
    source.world_mut().write_message(Action::Upgrade(original));
    source
        .world_mut()
        .write_message(Action::CycleTarget(original));
    source.update();
    let tape = &source.world().resource::<Session>().tape;
    let encoded = serde_json::to_vec(tape).unwrap();
    let recorded = Tape::read(encoded.as_slice()).unwrap();
    assert_eq!(recorded.batches.len(), 2);
    assert!(recorded.batches.iter().all(|batch| batch.tick == 0));
    let mut replay = stage(0, Difficulty::Regular);
    for _ in 0..20 {
        replay.world_mut().spawn_empty();
    }
    Session::playback(recorded).install(&mut replay);
    replay.update();
    replay.world_mut().run_schedule(FixedPreUpdate);
    let world = replay.world();
    let entity = world.resource::<Field>().towers[&cell];
    assert_ne!(original, entity);
    let tower = world.get::<Tower>(entity).unwrap();
    assert_eq!((tower.level, tower.aim), (1, Aim::Strongest));
    assert_eq!(
        world.resource::<Run>().ore,
        source.world().resource::<Run>().ore
    );
    assert_eq!(world.resource::<Run>().wave, 1);
    assert_eq!(world.resource::<Session>().next, 2);
}

#[test]
fn missing_targets_or_an_unpaired_pause_fail_instead_of_hanging() {
    for input in [Input::Upgrade([1, 2]), Input::Pause] {
        let mut tape = sample();
        tape.batches = vec![Batch {
            tick: 0,
            actions: vec![input],
        }];
        assert!(!follow(tape));
    }
}
