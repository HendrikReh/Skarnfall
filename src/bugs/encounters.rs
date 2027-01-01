//! Joints, bars and bodies follow the rules.
use super::*;
use crate::game::regression::encounter;
use skarnfall_core::bugs::{dying, move_bugs, reap};
use std::time::Duration;

fn advance(app: &mut App, seconds: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(seconds));
    app.update();
}

#[test]
fn sexton_limbs_show_the_exposed_tail_then_the_emerging_head() {
    let mut app = encounter();
    app.add_systems(Update, (move_bugs, animate_worms).chain());
    let w = app.world_mut();
    let open = &w.resource::<Field>().open[0];
    let (down, up) = (open[0].1, open[1].0);
    let chain: Vec<_> = (0..6).map(|_| w.spawn(Transform::default()).id()).collect();
    let (head, tail) = (chain[0], chain[5]);
    let mound = w.spawn(Transform::default()).id();
    let worm = w
        .spawn((
            Bug::new(BugKind::Sexton, 0, 0., 0., 1.),
            Transform::default(),
            Rig {
                chain,
                mounds: vec![mound],
                ..default()
            },
        ))
        .id();
    for (dist, head_up, tail_up) in [
        (down + WORM_LEN / 2., false, true),
        (down + WORM_LEN + 2., false, false),
        (up + 2.5, true, false),
    ] {
        app.world_mut().get_mut::<Bug>(worm).unwrap().dist = dist;
        app.update();
        let w = app.world();
        let field = w.resource::<Field>();
        let root = w.get::<Transform>(worm).unwrap();
        for (joint, above) in [(head, head_up), (tail, tail_up)] {
            let part = w.get::<Transform>(joint).unwrap();
            let point = root.transform_point(part.translation);
            assert_eq!(point.y > field.road_level(point), above);
            assert!(part.rotation.is_normalized());
        }
        assert_eq!(w.get::<Transform>(mound).unwrap().scale.x > 0.5, !head_up);
    }
}

#[test]
fn health_bar_tracks_damage_and_leaves_as_the_flyer_falls() {
    let mut app = encounter();
    app.add_systems(Startup, load_bars)
        .add_observer(start_tumble)
        .add_systems(
            Update,
            (reap, dying, tumble, animate_bugs, health_bars).chain(),
        );
    let w = app.world_mut();
    let camera = Quat::from_rotation_y(0.7);
    w.spawn((MainCamera, Transform::from_rotation(camera)));
    let wing = w.spawn(Transform::default()).id();
    let leg = w.spawn(Transform::default()).id();
    let ground = w
        .spawn((
            Bug::new(BugKind::Drudge, 0, 0., 0., 1.),
            Transform::default(),
            Rig {
                legs: vec![(leg, 0., 1.)],
                ..default()
            },
        ))
        .id();
    let mut flyer = Bug::new(BugKind::Veil, 0, 0., 0., 1.);
    let hp = flyer.max_hp;
    flyer.hp = hp * 0.5;
    let air = w
        .spawn((
            flyer,
            Transform::from_xyz(0., 2.7, 0.),
            Rig {
                wings: vec![(wing, 1., false)],
                ..default()
            },
        ))
        .id();
    app.update();
    let w = app.world_mut();
    let (bar, info) = w.query::<(Entity, &HealthBar)>().single(w).unwrap();
    assert_eq!(info.owner, air);
    let fill = info.fill;
    assert_ne!(w.get::<Transform>(wing).unwrap().rotation, Quat::IDENTITY);
    assert!(w.get::<Transform>(leg).unwrap().rotation.z > 0.);
    for (fraction, colour) in [(0.5, 1), (0.2, 0), (0.9, 2)] {
        app.world_mut().get_mut::<Bug>(air).unwrap().hp = hp * fraction;
        app.update();
        let w = app.world();
        assert_eq!(w.get::<Transform>(bar).unwrap().rotation, camera);
        let front = w.get::<Transform>(fill).unwrap();
        assert!((front.scale.x - 0.95 * fraction).abs() < 0.0001);
        // The left edge stays anchored as health changes.
        assert!((front.translation.x - front.scale.x / 2. + 0.475).abs() < 0.0001);
        let material = w.get::<MeshMaterial3d<StandardMaterial>>(fill).unwrap();
        assert_eq!(material.0, w.resource::<BarAssets>().fill[colour]);
    }
    for id in [air, ground] {
        app.world_mut().get_mut::<Bug>(id).unwrap().hp = 0.;
    }
    app.update();
    let w = app.world();
    assert!(w.get_entity(bar).is_err() && w.get_entity(fill).is_err());
    assert!(w.get::<Transform>(air).unwrap().translation.y < 2.7);
    assert!(w.get::<Transform>(leg).unwrap().rotation.z < 0.);
    advance(&mut app, 1.8);
    assert!(app.world().get_entity(air).is_err());
    assert!(app.world().get_entity(ground).is_err());
}
