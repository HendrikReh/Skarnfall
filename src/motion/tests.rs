//! Look at what is drawn, frame by frame, at the pace of different screens.
use super::*;
use crate::{bugs::worm_signs, combat::load_strike, game::regression::encounter};
use bevy::time::TimeUpdateStrategy;
use skarnfall_core::{
    Rules,
    cues::{Sfx, Sound},
    data::*,
};
use std::time::Duration;

/// 60, 120 and 144 Hz, a slow screen and an uneven one, in microseconds per frame.
const SCREENS: [&[u64]; 5] = [
    &[16_667],
    &[8_333],
    &[6_944],
    &[33_333],
    &[5_000, 21_000, 9_000, 16_000],
];

fn stage() -> App {
    let mut app = encounter();
    app.add_plugins((MinimalPlugins, Rules))
        .add_systems(Startup, load_strike);
    crate::show_battle(&mut app);
    frame(&mut app, 0);
    app
}

fn frame(app: &mut App, us: u64) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(
        us,
    )));
    app.update();
}

fn at(app: &App, e: Entity) -> Transform {
    *app.world().get(e).unwrap()
}

#[test]
fn a_creature_covers_the_same_ground_in_the_same_time_on_every_screen() {
    for speed in [1.0, 3.0] {
        for screen in SCREENS {
            let mut app = stage();
            let world = app.world_mut();
            world
                .resource_mut::<Time<Virtual>>()
                .set_relative_speed(speed);
            let start = 4.0;
            let e = world
                .spawn((
                    Bug::new(BugKind::Nib, 0, start, 0.0, 1.0),
                    Transform::default(),
                ))
                .id();
            let mut clock = 0.0;
            for &us in screen.iter().cycle().take(90) {
                frame(&mut app, us);
                let world = app.world();
                clock += world.resource::<Time<Virtual>>().delta_secs();
                // The picture is one step old. It needs two steps to go by.
                let walked = (clock - 1.0 / 60.0) * BugKind::Nib.def().speed;
                if clock < 2.0 / 60.0 {
                    continue;
                }
                let bug = world.get::<Bug>(e).unwrap();
                let dist = bug.drawn(world.resource::<Blend>().0).0;
                let place = world.resource::<Field>().lanes[0].sample(start + walked).0;
                let off = at(&app, e).translation.xz().distance(place.xz());
                assert!(
                    (dist - start - walked).abs() < 0.002 && off < 0.005,
                    "{speed}x at {screen:?} µs after {clock} s: {off} off, walked {walked}"
                );
            }
        }
    }
}

#[test]
fn nibs_round_both_undercroft_bends_without_hopping_sideways() {
    // Each tick must still start at the exact position used for targeting.
    fn check_restored(field: Res<Field>, bugs: Query<(&Bug, &Transform)>) {
        for (bug, t) in &bugs {
            if bug.age > 0.0 {
                let (p, dir) = field.lanes[bug.lane].sample(bug.dist);
                assert_eq!(t.translation.xz(), p.xz() + dir.xz().perp() * bug.offset);
            }
        }
    }

    // The first two turns on this road bend in opposite directions. Each
    // Nib gets the outside of one bend and the inside of the other.
    for screen in SCREENS {
        let mut app = stage();
        app.insert_resource(Field::new(2))
            .insert_resource(Run::new(2, Difficulty::Regular, false))
            .add_systems(FixedPreUpdate, check_restored);
        let offsets = [-0.62, 0.62];
        let pair = offsets.map(|offset| {
            app.world_mut()
                .spawn((
                    Bug::new(BugKind::Nib, 0, 7.5, offset, 1.0),
                    Transform::default(),
                ))
                .id()
        });
        let mut previous: Option<(f32, [Vec2; 2])> = None;
        for &us in screen.iter().cycle().take(1_200) {
            frame(&mut app, us);
            let world = app.world();
            let bug = world.get::<Bug>(pair[0]).unwrap();
            let dist = bug.drawn(world.resource::<Blend>().0).0;
            if dist < 8.0 {
                continue;
            }
            let (center, dir) = world.resource::<Field>().lanes[0].sample(dist);
            let positions = pair.map(|e| at(&app, e).translation.xz());
            for (p, offset) in positions.into_iter().zip(offsets) {
                let delta = p - center.xz();
                assert!((delta.length() - offset.abs()).abs() < 0.005);
                assert!(delta.dot(dir.xz().perp()) * offset > 0.0);
            }
            if let Some((last, before)) = previous {
                // A longer outside arc needs some extra travel, but a single
                // joint must never double the distance walked in one frame.
                for (p, q) in positions.into_iter().zip(before) {
                    let step = p.distance(q);
                    assert!(
                        step < 2.0 * (dist - last),
                        "{screen:?} µs at {dist}: moved {step} for {} along the road",
                        dist - last
                    );
                }
            }
            previous = Some((dist, positions));
            if dist >= 22.0 {
                break;
            }
        }
        assert!(previous.unwrap().0 >= 22.0);
    }
}

#[test]
fn pausing_stops_the_picture_where_it_is() {
    let mut app = stage();
    let e = app
        .world_mut()
        .spawn((
            Bug::new(BugKind::Nib, 0, 11.4, -0.62, 1.0),
            Transform::default(),
        ))
        .id();
    for _ in 0..9 {
        frame(&mut app, 11_000);
    }
    let seen = at(&app, e);
    app.world_mut().resource_mut::<Run>().paused = true;
    for us in [11_000, 3_000, 40_000] {
        frame(&mut app, us);
        assert_eq!(at(&app, e), seen);
    }
}

#[test]
fn the_steps_never_see_a_drawn_position() {
    #[derive(Resource, Default)]
    struct Seen(Vec<Vec3>);
    let walk = |screen: &[u64]| {
        let mut app = stage();
        app.init_resource::<Seen>()
            .add_systems(
                FixedPreUpdate,
                |bugs: Query<&Transform, With<Bug>>, mut seen: ResMut<Seen>| {
                    seen.0.extend(bugs.iter().map(|t| t.translation));
                },
            )
            .world_mut()
            .spawn((
                Bug::new(BugKind::Veil, 0, 4.0, 0.3, 1.0),
                Transform::default(),
            ));
        for &us in screen.iter().cycle() {
            frame(&mut app, us);
            if app.world().resource::<Seen>().0.len() >= 60 {
                break;
            }
        }
        let mut seen = app.world_mut().remove_resource::<Seen>().unwrap().0;
        seen.truncate(60);
        seen
    };
    let reference = walk(SCREENS[0]);
    for screen in SCREENS {
        assert_eq!(walk(screen), reference, "{screen:?} µs");
    }
}

#[test]
fn turrets_turn_in_every_frame() {
    let mut app = stage();
    let world = app.world_mut();
    let yaw = world.spawn((Motion::default(), Transform::default())).id();
    let rig = crate::rig::Rig {
        yaw: vec![yaw],
        ..default()
    };
    world.spawn((
        Tower::new(TowerKind::Autocannon, IVec2::new(2, 2)),
        rig,
        Transform::default(),
    ));
    for _ in 0..12 {
        frame(&mut app, 8_333);
    }
    // Idle turrets sweep slowly from side to side.
    let turns: Vec<_> = (0..20)
        .map(|_| {
            let before = at(&app, yaw).rotation;
            frame(&mut app, 8_333);
            before.angle_between(at(&app, yaw).rotation)
        })
        .collect();
    let mean = turns.iter().sum::<f32>() / turns.len() as f32;
    assert!(mean > 0.001);
    assert!(
        turns.iter().all(|t| (t / mean - 1.0).abs() < 0.5),
        "{turns:?}"
    );
}

#[test]
fn a_sexton_breaks_the_surface_once_on_every_screen() {
    #[derive(Resource, Default)]
    struct Heard(usize);
    for screen in SCREENS {
        let mut app = stage();
        app.init_resource::<Heard>().add_systems(
            Update,
            (
                worm_signs,
                |mut sounds: MessageReader<Sfx>, mut heard: ResMut<Heard>| {
                    heard.0 += sounds.read().filter(|s| s.sound == Sound::Breach).count();
                },
            )
                .chain(),
        );
        let world = app.world_mut();
        let up = world.resource::<Field>().open[0][1].0;
        let speed = BugKind::Sexton.def().speed;
        world.spawn((
            Bug::new(BugKind::Sexton, 0, up - speed * 0.5, 0.0, 1.0),
            Transform::default(),
        ));
        for &us in screen.iter().cycle() {
            frame(&mut app, us);
            if app.world().resource::<Time<Virtual>>().elapsed_secs() > 1.0 {
                break;
            }
        }
        assert_eq!(app.world().resource::<Heard>().0, 1, "{screen:?} µs");
    }
}
