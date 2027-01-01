//! Exercise the actual button tree and AccessKit request path without an audio device or renderer.
use super::*;
use crate::{
    build::{pick, settle},
    game::{self, LoadLevel},
    save::Storage,
    world::{self, BeaconSweep, CameraRig, MainCamera},
};
use bevy::{
    input::{
        gestures::PinchGesture,
        mouse::{AccumulatedMouseMotion, MouseWheel},
    },
    time::TimeUpdateStrategy,
};
use skarnfall_core::{build::build_actions, run::run_actions};
use std::time::Duration;

fn screen(demo: bool) -> App {
    let mut app = game::harness::stage(0, Difficulty::Regular);
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .insert_resource(Run::new(0, Difficulty::Regular, demo))
        .insert_resource(Storage::disabled())
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            50,
        )))
        .init_resource::<InputFocus>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<Announcer>()
        .add_message::<ActionRequest>()
        .add_observer(on_activate)
        .add_systems(
            RunFixedMainLoop,
            (
                drop_focus,
                assistive_press,
                game::keyboard,
                game::menu_actions,
                pick,
                build_actions,
                run_actions,
                settle,
                game::apply_speed,
            )
                .chain()
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
        )
        .add_systems(
            Update,
            (
                watch_run,
                rebuild,
                tower_panel,
                live_text,
                sync_buttons,
                settings::sync,
                caption,
            )
                .chain(),
        );
    app.world_mut().write_message(RebuildUi);
    app.update();
    app
}

fn control(app: &mut App, action: Action, hidden: bool) -> Entity {
    let w = app.world_mut();
    let mut q = w.query::<(Entity, &Act, &AccessibilityNode)>();
    let mut matches = q
        .iter(w)
        .filter(|(_, a, ax)| a.0 == action && ax.is_hidden() == hidden);
    let (id, _, ax) = matches
        .next()
        .unwrap_or_else(|| panic!("missing {action:?} hidden={hidden}"));
    assert!(matches.next().is_none(), "duplicate {action:?}");
    assert_eq!(ax.role(), Role::Button);
    assert_eq!(ax.supports_action(accesskit::Action::Click), !hidden);
    id
}

fn click(app: &mut App, id: Entity) {
    app.world_mut()
        .write_message(ActionRequest(accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(id.to_bits()),
            data: None,
        }));
    app.update();
}

fn activate(app: &mut App, action: Action) {
    let id = control(app, action, false);
    click(app, id);
}

fn names(app: &mut App) -> Vec<String> {
    let w = app.world_mut();
    let mut result = Vec::new();
    for ax in w.query_filtered::<&AccessibilityNode, With<Act>>().iter(w) {
        if !ax.is_hidden() {
            let name = ax.label().unwrap();
            assert!(!name.trim().is_empty() && name != "Button");
            assert!(ax.supports_action(accesskit::Action::Click));
            result.push(name.to_owned());
        }
    }
    result.sort();
    result
}

#[test]
fn settings_refresh_in_place_and_match_the_visible_selection() {
    let mut app = screen(true);
    let play = control(&mut app, Action::Play(0), false);
    let motion = control(&mut app, Action::ReduceMotion(true), false);
    let veteran = control(&mut app, Action::SetDifficulty(Difficulty::Veteran), false);
    let regular = control(&mut app, Action::SetDifficulty(Difficulty::Regular), false);
    for on in [true, false] {
        click(&mut app, motion);
        assert_eq!(control(&mut app, Action::ReduceMotion(!on), false), motion);
        let world = app.world();
        let label = world.get::<Children>(motion).unwrap()[0];
        let expected = if on {
            "Reduce motion · On"
        } else {
            "Reduce motion · Off"
        };
        assert_eq!(world.get::<Text>(label).unwrap().0, expected);
        assert_eq!(
            world.get::<AccessibilityNode>(motion).unwrap().label(),
            Some(spoken(Action::ReduceMotion(!on)).as_str())
        );
    }
    for (id, difficulty) in [
        (veteran, Difficulty::Veteran),
        (regular, Difficulty::Regular),
    ] {
        click(&mut app, id);
        assert_eq!(control(&mut app, Action::Play(0), false), play);
        let labels = names(&mut app);
        assert_eq!(
            labels.iter().filter(|s| s.ends_with(", selected")).count(),
            1
        );
        assert!(labels.contains(&format!("Difficulty {}, selected", difficulty.name())));
        let world = app.world_mut();
        assert_eq!(world.get::<Skin>(id).unwrap().0, TEAL);
        let mut lines = world.query::<(&settings::ResultLine, &TextColor)>();
        assert_eq!(lines.iter(world).count(), 6);
        for (line, color) in lines.iter(world) {
            assert_eq!(color.0, if line.0 == difficulty { CREAM } else { MUTED });
        }
    }
}

#[test]
fn repeated_volume_presses_keep_native_ids_and_update_both_labels_and_meter() {
    for demo in [true, false] {
        let mut app = screen(demo);
        if !demo {
            activate(&mut app, Action::Pause);
        }
        let up = control(&mut app, Action::Voice(1), false);
        let down = control(&mut app, Action::Voice(-1), false);
        for (id, level) in [(up, 9), (up, 10), (up, 10), (down, 9)] {
            click(&mut app, id);
            assert_eq!(control(&mut app, Action::Voice(1), false), up);
            assert_eq!(control(&mut app, Action::Voice(-1), false), down);
            let labels = names(&mut app);
            for direction in ["up", "down"] {
                assert!(labels.contains(&format!("Voice {direction}, {level} of 10")));
            }
            let w = app.world_mut();
            let mut bars = w.query::<(&settings::Segment, &BackgroundColor)>();
            let lit = bars.iter(w).filter(|(_, c)| c.0 == TEAL).count();
            assert_eq!(lit, 6 + 8 + level);
        }
    }
}

#[test]
fn about_exposes_only_its_controls_and_rejects_stale_and_covered_presses() {
    let mut app = screen(true);
    let menu = names(&mut app);
    assert!(menu.contains(&"Play Ochre Flats".to_owned()));
    assert!(!menu.contains(&"Play Pale Shelf".to_owned()));
    let old = control(&mut app, Action::Play(0), false);
    app.insert_resource(InputFocus::from_entity(old));
    activate(&mut app, Action::About(true));
    assert_eq!(app.world().resource::<InputFocus>().get(), None);
    assert_eq!(names(&mut app), ["Close", "Copy for a Bug Report"]);
    let covered = control(&mut app, Action::Quit, true);
    click(&mut app, covered);
    assert!(app.should_exit().is_none());
    activate(&mut app, Action::About(false));
    click(&mut app, old);
    assert!(app.world().resource::<Messages<LoadLevel>>().is_empty());
    assert_eq!(names(&mut app), menu);
}

#[test]
fn pause_only_exposes_dialog_controls_and_space_resumes_without_repeating_a_click() {
    let mut app = screen(false);
    assert!(names(&mut app).contains(&"Build Muster Post, 60 ore".to_owned()));
    let id = control(&mut app, Action::Pause, false);
    app.insert_resource(InputFocus::from_entity(id));
    click(&mut app, id);
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    let controls = names(&mut app);
    assert!(controls.contains(&"Resume".to_owned()) && !controls.contains(&"Pause".to_owned()));
    let covered = control(&mut app, Action::Pause, true);
    click(&mut app, covered);
    assert!(app.world().resource::<Run>().paused);
    let blocked = control(&mut app, Action::Pick(TowerKind::Muster), true);
    click(&mut app, blocked);
    assert_eq!(*app.world().resource::<Selection>(), Selection::None);
    assert_eq!(app.world().resource::<InputFocus>().get(), None);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    app.update();
    assert!(!app.world().resource::<Run>().paused);
    assert!(names(&mut app).contains(&"Pause".to_owned()));
}

#[test]
fn fighting_hides_call_and_results_hide_all_gameplay_buttons() {
    let mut app = screen(false);
    activate(&mut app, Action::CallWave);
    control(&mut app, Action::CallWave, true);
    app.world_mut().resource_mut::<Run>().phase = Phase::Prep(Some(16.));
    app.update();
    control(&mut app, Action::CallWave, false);
    for (phase, labels) in [
        (Phase::Lost, vec!["Main menu", "Restart map"]),
        (
            Phase::Won,
            vec!["Keep going", "Main menu", "Play Pale Shelf"],
        ),
    ] {
        app.world_mut().resource_mut::<Run>().phase = phase;
        app.world_mut().write_message(RebuildUi);
        app.update();
        assert_eq!(names(&mut app), labels);
    }
}

#[test]
fn audio_steps_are_independent_while_paused_and_muted_speech_keeps_its_caption() {
    let mut app = screen(false);
    activate(&mut app, Action::Pause);
    let levels = |app: &App| {
        let s = app.world().resource::<Save>();
        (s.music, s.effects, s.voice)
    };
    activate(&mut app, Action::Music(1));
    assert_eq!(levels(&app), (7, 8, 8));
    for _ in 0..3 {
        activate(&mut app, Action::Effects(1));
    }
    assert_eq!(levels(&app), (7, 10, 8));
    for _ in 0..9 {
        activate(&mut app, Action::Voice(-1));
    }
    assert_eq!(levels(&app), (7, 10, 0));
    let labels = names(&mut app);
    for expected in [
        "Music up, 7 of 10",
        "Effects down, 10 of 10",
        "Voice up, 0 of 10",
    ] {
        assert!(labels.iter().any(|name| name == expected));
    }
    assert!(app.world().resource::<Run>().paused);
    activate(&mut app, Action::Pause);
    app.world_mut().resource_mut::<Announcer>().words = "Hold the Beacon";
    app.update();
    let w = app.world_mut();
    let (node, children) = w
        .query_filtered::<(&Node, &Children), With<Caption>>()
        .single(w)
        .unwrap();
    assert_ne!(node.display, Display::None);
    assert_eq!(w.get::<Text>(children[0]).unwrap().0, "Hold the Beacon");
}

#[test]
fn reduced_motion_stops_the_menu_and_shake_but_keeps_manual_camera_control() {
    let mut app = screen(true);
    app.init_resource::<AccumulatedMouseMotion>()
        .init_resource::<CameraRig>()
        .init_resource::<PointerOverUi>()
        .add_message::<MouseWheel>()
        .add_message::<PinchGesture>()
        .add_systems(Update, (world::drive_camera, world::sweep_beacon));
    let camera = app
        .world_mut()
        .spawn((MainCamera, Transform::default()))
        .id();
    let beacon = app
        .world_mut()
        .spawn((BeaconSweep, Transform::default()))
        .id();
    activate(&mut app, Action::ReduceMotion(true));
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    let pose = |app: &App, id| *app.world().get::<Transform>(id).unwrap();
    let still = pose(&app, camera);
    app.world_mut().resource_mut::<CameraRig>().shake = 1.;
    app.update();
    assert_eq!(pose(&app, camera), still);
    assert_eq!(pose(&app, beacon).rotation, Quat::IDENTITY);
    assert_eq!(app.world().resource::<CameraRig>().shake, 0.);
    app.insert_resource(Run::new(0, Difficulty::Regular, false));
    app.world_mut().write_message(RebuildUi);
    app.update();
    assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    let start = pose(&app, camera);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowRight);
    app.update();
    assert_ne!(pose(&app, camera), start);
    activate(&mut app, Action::Pause);
    activate(&mut app, Action::ReduceMotion(false));
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    assert_ne!(pose(&app, beacon).rotation, Quat::IDENTITY);
}
