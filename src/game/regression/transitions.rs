//! Follow input through the pre-tick systems, level replacement and fixed simulation.
use super::*;
use crate::{
    build::{pick, settle},
    combat, fx,
};
use bevy::time::TimeUpdateStrategy;
use skarnfall_core::{
    Rules,
    bugs::Bug,
    build::build_actions,
    combat::{Aim, Hit},
    run::{PREP, run_actions},
};

fn session() -> App {
    let mut app = stage();
    // The real level builder also needs the scenery, Beacon and burrow handles.
    app.add_plugins((MinimalPlugins, Rules))
        .insert_resource(Models(
            model_names()
                .map(|name| (name, Handle::default()))
                .collect(),
        ))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<Palette>()
        .init_resource::<Assets<Image>>()
        .add_systems(Startup, combat::load_strike)
        .add_systems(
            RunFixedMainLoop,
            (
                keyboard,
                menu_actions,
                pick,
                build_actions,
                run_actions,
                settle,
                fx::play_effects,
                load_level,
                apply_speed,
            )
                .chain()
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
        );
    crate::show_battle(&mut app);
    let step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(step));
    app.update(); // Prime the real clock before counting simulated ticks.
    app
}

fn actions(app: &mut App, input: &[Action]) {
    for &action in input {
        app.world_mut().write_message(action);
    }
    app.update();
}

fn press(app: &mut App, keys: &[KeyCode]) {
    for &key in keys {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
    }
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
}

fn level_entities(app: &mut App) -> Vec<Entity> {
    let w = app.world_mut();
    let ids: Vec<_> = w.query_filtered::<Entity, With<Level>>().iter(w).collect();
    assert!(!ids.is_empty());
    ids
}

fn fresh_battle(app: &App, map: usize) {
    let w = app.world();
    let run = w.resource::<Run>();
    assert_eq!((run.map, w.resource::<Field>().map), (map, map));
    assert!(w.resource::<Field>().towers.is_empty());
    assert_eq!(*w.resource::<Selection>(), Selection::None);
    assert!(!run.demo && !run.paused && !run.endless && !run.record);
    assert_eq!(
        (run.wave, run.next_spawn, run.phase),
        (0, 0, Phase::Prep(None))
    );
    assert!(run.queue.is_empty());
    assert_eq!(
        (run.ore, run.beacon, run.kills, run.earned),
        (MAPS[map].start_ore, BEACON_HP, 0, 0)
    );
    assert_eq!(
        (run.strike_cd, run.overclock_cd, run.overclock),
        (0., 0., 0.)
    );
    let clock = w.resource::<Time<Virtual>>();
    assert!(!clock.is_paused());
    assert_eq!((clock.relative_speed(), run.speed), (1., 1.));
}

#[test]
fn menu_dialog_blocks_play_and_quit_until_dismissed_then_only_the_last_valid_map_loads() {
    let mut app = session();
    app.insert_resource(Run::new(0, Difficulty::Regular, true));
    actions(
        &mut app,
        &[Action::About(true), Action::Play(0), Action::Quit],
    );
    assert!(app.world().resource::<Run>().about);
    assert!(app.should_exit().is_none());
    press(&mut app, &[KeyCode::Enter, KeyCode::KeyN]);
    let run = app.world().resource::<Run>();
    assert!(run.demo && !run.about && matches!(run.phase, Phase::Prep(_)));
    actions(&mut app, &[Action::Play(1)]);
    assert!(app.world().resource::<Run>().demo);

    let w = app.world_mut();
    w.resource_mut::<Save>()
        .keep_marks(0, Difficulty::Regular, 2);
    w.resource_mut::<CameraRig>().yaw = 1.;
    let persistent = w.spawn_empty().id();
    let root = w.spawn(Level).id();
    let child = w.spawn(ChildOf(root)).id();
    actions(
        &mut app,
        &[
            Action::SetDifficulty(Difficulty::Veteran),
            Action::Play(0),
            Action::Play(1),
            Action::Play(2),
        ],
    );
    fresh_battle(&app, 1);
    let w = app.world_mut();
    assert!(w.get_entity(root).is_err() && w.get_entity(child).is_err());
    assert!(w.get_entity(persistent).is_ok());
    assert_eq!(w.resource::<Run>().difficulty, Difficulty::Veteran);
    assert_eq!(w.resource::<Field>().lanes.len(), 2);
    assert_eq!(w.resource::<CameraRig>().yaw, CameraRig::default().yaw);
    assert_eq!(
        w.resource_mut::<Messages<Say>>()
            .drain()
            .collect::<Vec<_>>(),
        [Say::soon("map_2")]
    );
    let scene = level_entities(&mut app);
    app.world_mut().write_message(LoadLevel {
        map: MAPS.len(),
        demo: true,
    });
    app.update();
    assert!(scene.iter().all(|&id| app.world().get_entity(id).is_ok()));
    fresh_battle(&app, 1);
}

#[test]
fn shortcuts_respect_selection_pause_and_command_modifiers() {
    use KeyCode::*;
    let mut app = session();
    press(&mut app, &[SuperLeft, Digit1, KeyN, KeyF]);
    fresh_battle(&app, 0);
    press(&mut app, &[Digit1]);
    assert_eq!(
        *app.world().resource::<Selection>(),
        Selection::Placing(TowerKind::Muster)
    );
    press(&mut app, &[Escape]);
    assert_eq!(*app.world().resource::<Selection>(), Selection::None);
    assert!(!app.world().resource::<Run>().paused);
    press(&mut app, &[KeyQ]);
    assert_eq!(*app.world().resource::<Selection>(), Selection::Strike);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Right);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .reset_all();
    assert_eq!(*app.world().resource::<Selection>(), Selection::None);

    press(&mut app, &[Escape]);
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    let frozen = app.world().resource::<Run>().time;
    press(&mut app, &[KeyN, KeyE, KeyF]);
    let run = app.world().resource::<Run>();
    assert_eq!(
        (run.time, run.wave, run.speed, run.overclock),
        (frozen, 0, 1., 0.)
    );
    press(&mut app, &[Space]);
    press(&mut app, &[KeyN, KeyE, KeyF]);
    let run = app.world().resource::<Run>();
    assert_eq!((run.phase, run.wave, run.speed), (Phase::Fighting, 1, 2.));
    assert!(run.overclock > 0. && run.time > frozen);
    let before = run.time;
    app.update();
    assert!((app.world().resource::<Run>().time - before - 2. / 60.).abs() < 1e-5);
}

#[test]
fn keyboard_tower_commands_follow_the_selected_owner_and_sale_clears_it() {
    let mut app = session();
    let cell = IVec2::new(1, 2);
    actions(&mut app, &[Action::Place(TowerKind::Muster, cell)]);
    let id = app.world().resource::<Field>().towers[&cell];
    app.insert_resource(Selection::Tower(id));
    press(&mut app, &[KeyCode::KeyU, KeyCode::KeyT]);
    let tower = app.world().get::<Tower>(id).unwrap();
    assert_eq!((tower.level, tower.aim), (1, Aim::Strongest));
    let ore = app.world().resource::<Run>().ore;
    assert_eq!(ore, MAPS[0].start_ore - tower.spent);
    let after_sale = ore + tower.refund();
    press(&mut app, &[KeyCode::KeyX]);
    let w = app.world();
    assert_eq!(*w.resource::<Selection>(), Selection::None);
    assert!(w.get_entity(id).is_err() && w.resource::<Field>().towers.is_empty());
    assert_eq!(w.resource::<Run>().ore, after_sale);
}

#[test]
fn loss_stops_catch_up_and_retry_replaces_the_scene_and_reseeds_spawns() {
    let mut app = session();
    let cell = IVec2::new(1, 2);
    actions(
        &mut app,
        &[
            Action::Place(TowerKind::Muster, cell),
            Action::Speed,
            Action::Speed,
            Action::Strike(Vec3::ZERO),
            Action::Overclock,
            Action::CallWave,
        ],
    );
    let w = app.world_mut();
    let tower = w.resource::<Field>().towers[&cell];
    w.insert_resource(Selection::Tower(tower));
    let end = w.resource::<Field>().lanes[0].len;
    let first_spawn = {
        let mut b = w.query::<&mut Bug>().single_mut(w).unwrap();
        b.dist = end;
        (b.order, b.offset)
    };
    w.resource_mut::<Run>().beacon = 1;
    let before = w.resource::<Run>().time;
    let active = w.resource::<Run>().overclock;
    assert!(active > 0.);
    w.resource_mut::<Save>()
        .keep_marks(0, Difficulty::Veteran, 3);
    let profile = w.resource::<Save>().clone();
    assert_eq!(w.resource::<Time<Virtual>>().relative_speed(), 3.);
    app.update();
    let run = app.world().resource::<Run>();
    assert_eq!(
        (run.phase, run.beacon, run.stars(), run.earned),
        (Phase::Lost, 0, 0, 0)
    );
    assert!((run.time - before - 1. / 60.).abs() < 1e-5);
    // Run time already ignores a lost phase. Overclock would still decay
    // if either of the remaining two fixed steps ran the combat chain.
    assert!((active - run.overclock - 1. / 60.).abs() < 1e-5);
    let lost_at = (run.time, run.overclock);
    actions(
        &mut app,
        &[Action::Endless, Action::CallWave, Action::Pause],
    );
    let stopped = app.world().resource::<Run>();
    assert_eq!((stopped.time, stopped.overclock), lost_at);
    assert_eq!(stopped.phase, Phase::Lost);
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    let old = level_entities(&mut app);
    actions(&mut app, &[Action::Retry]);
    fresh_battle(&app, 0);
    assert!(old.iter().all(|&e| app.world().get_entity(e).is_err()));
    assert_eq!(*app.world().resource::<Save>(), profile);
    actions(&mut app, &[Action::CallWave]);
    let w = app.world_mut();
    let b = w.query::<&Bug>().single(w).unwrap();
    assert_eq!((b.order, b.offset), first_spawn);
}

/// Compress inter-spawn delays and inject lethal hits. The schedule still owns
/// spawning, reaping, deciding when the wave clears and crediting the player.
fn finish_wave(app: &mut App) {
    let (wave, count, ore, earned, demo) = {
        let mut run = app.world_mut().resource_mut::<Run>();
        assert_eq!(run.phase, Phase::Fighting);
        let count: u32 = run.waves[run.wave - 1].iter().map(|g| g.count).sum();
        for spawn in &mut run.queue {
            spawn.timer = -(spawn.left as f32 * spawn.group.gap.max(0.02));
        }
        (run.wave, count, run.ore, run.earned, run.demo)
    };
    app.update();
    let w = app.world_mut();
    let targets: Vec<_> = w
        .query::<(Entity, &Bug)>()
        .iter(w)
        .map(|(id, b)| (id, b.def().bounty))
        .collect();
    assert_eq!(targets.len(), count as usize);
    let mut reward = 0;
    for (target, bounty) in targets {
        w.write_message(Hit {
            target,
            amount: 100_000.,
            pierce: 1.,
            slow: 0.,
            source: None,
            mine: false,
        });
        if !demo {
            reward += bounty;
        }
    }
    app.update();
    let run = app.world().resource::<Run>();
    assert_eq!((run.phase, run.earned), (Phase::Fighting, earned + reward));
    app.update();
    let run = app.world().resource::<Run>();
    if !demo {
        reward += wave_bonus(wave - 1);
    }
    assert_eq!((run.ore, run.earned), (ore + reward, earned + reward));
}

#[test]
fn victory_then_endless_keeps_only_completed_waves_when_leaving_mid_battle() {
    let mut app = session();
    let authored = {
        let mut run = app.world_mut().resource_mut::<Run>();
        run.wave = run.authored() - 1;
        run.beacon = BEACON_HP / 2;
        run.authored()
    };
    let best = |app: &App| app.world().resource::<Save>().best(0, Difficulty::Regular);
    actions(&mut app, &[Action::CallWave]);
    assert_eq!(best(&app), (0, 0));
    finish_wave(&mut app);
    let run = app.world().resource::<Run>();
    assert!(run.record && run.phase == Phase::Won);
    assert_eq!(best(&app), (2, 0));
    assert!(app.world().resource::<Save>().unlocked(1));
    let won = run.earned;
    actions(&mut app, &[Action::CallWave, Action::Overclock]);
    let run = app.world().resource::<Run>();
    assert_eq!(
        (run.phase, run.earned, run.overclock),
        (Phase::Won, won, 0.)
    );

    actions(&mut app, &[Action::Endless, Action::Endless]);
    let run = app.world().resource::<Run>();
    assert!(run.endless && !run.record && matches!(run.phase, Phase::Prep(Some(_))));
    assert_eq!(
        (run.wave, run.beacon, run.earned),
        (authored, BEACON_HP / 2, won)
    );
    assert_eq!(
        app.world_mut()
            .resource_mut::<Messages<Say>>()
            .drain()
            .collect::<Vec<_>>(),
        [Say::soon(Run::ENDLESS)]
    );
    // Let the countdown launch the first generated wave without an early bonus.
    app.world_mut().resource_mut::<Run>().phase = Phase::Prep(Some(0.001));
    app.update();
    let run = app.world().resource::<Run>();
    assert_eq!(
        (run.wave, run.waves.len(), run.earned),
        (authored + 1, authored + 1, won)
    );
    assert_eq!(best(&app), (2, 0));
    finish_wave(&mut app);
    let run = app.world().resource::<Run>();
    assert!(run.record && run.phase == Phase::Prep(Some(PREP)));
    assert_eq!(best(&app), (2, (authored + 1) as u32));
    let held = app.world().resource::<Save>().clone();
    let earned = run.earned;
    actions(&mut app, &[Action::CallWave, Action::CallWave]);
    let run = app.world().resource::<Run>();
    assert_eq!((run.wave, run.earned), (authored + 2, earned + 24));
    assert!(!run.queue.is_empty());
    let old = level_entities(&mut app);
    actions(&mut app, &[Action::Pause]);
    actions(&mut app, &[Action::Menu]);
    let w = app.world();
    assert!(old.iter().all(|&id| w.get_entity(id).is_err()));
    let run = w.resource::<Run>();
    assert!(run.demo && !run.endless && !run.paused && run.queue.is_empty());
    assert_eq!((run.earned, run.kills, run.wave), (0, 0, 3));
    assert!(!w.resource::<Time<Virtual>>().is_paused());
    assert_eq!(*w.resource::<Save>(), held);
    actions(&mut app, &[Action::Quit]);
    assert!(matches!(app.should_exit(), Some(AppExit::Success)));
    assert_eq!(*app.world().resource::<Save>(), held);
}

#[test]
fn menu_battle_loops_without_announcing_or_earning_progress() {
    let mut app = session();
    let mut demo = Run::new(0, Difficulty::Regular, true);
    // Wave five normally announces the first Sexton.
    demo.wave = 7;
    demo.phase = Phase::Prep(Some(0.001));
    app.insert_resource(demo);
    let before = app.world().resource::<Save>().clone();
    app.update();
    let run = app.world().resource::<Run>();
    assert_eq!((run.phase, run.wave), (Phase::Fighting, 5));
    assert_eq!(run.herald().as_deref(), Some("sexton"));
    assert!(app.world().resource::<Messages<Say>>().is_empty());
    finish_wave(&mut app);
    let w = app.world();
    let run = w.resource::<Run>();
    assert_eq!(run.phase, Phase::Prep(Some(2.)));
    assert!(run.kills > 0 && run.earned == 0 && !run.record);
    assert_eq!(*w.resource::<Save>(), before);
}
