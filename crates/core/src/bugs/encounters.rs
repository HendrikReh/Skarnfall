//! Creature abilities and their effects on the rest of the encounter.
use super::*;
use crate::{
    Rules,
    combat::{Hit, Tower, apply_hits},
    cues::Effect,
    regression::encounter,
};
use std::time::Duration;

fn advance(app: &mut App, seconds: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(seconds));
    app.update();
}

#[test]
fn chorister_pulses_heal_nearby_ground_and_air_but_skip_the_cathedral() {
    let mut app = encounter();
    app.add_systems(Update, bug_specials);
    let mut spawn = |kind, point, fraction| {
        let mut b = Bug::new(kind, 0, 0., 0., 1.);
        b.hp *= fraction;
        b.special = if kind == BugKind::Chorister { 0. } else { 10. };
        app.world_mut()
            .spawn((b, Transform::from_translation(point)))
            .id()
    };
    let singer = spawn(BugKind::Chorister, Vec3::ZERO, 0.5);
    let near = spawn(BugKind::Drudge, Vec3::X * 4., 0.5);
    let far = spawn(BugKind::Drudge, Vec3::X * 4.7, 0.5);
    let air = spawn(BugKind::Veil, Vec3::Y * 2.7, 0.97);
    let boss = spawn(BugKind::Cathedral, Vec3::Z, 0.5);
    for (delta, fraction) in [(0.01, 0.63_f32), (2.19, 0.63), (0.02, 0.76)] {
        advance(&mut app, delta);
        for (id, expected) in [
            (singer, fraction),
            (near, fraction),
            (air, 1.),
            (far, 0.5),
            (boss, 0.5),
        ] {
            let b = app.world().get::<Bug>(id).unwrap();
            assert!(
                (b.hp / b.max_hp - expected).abs() < 0.0001,
                "{:?} after {delta}",
                b.kind
            );
        }
    }
}

#[test]
fn cathedral_summons_in_lane_order_then_pays_its_own_bounty_on_death() {
    let mut app = encounter();
    app.add_systems(Update, (bug_specials, apply_hits, reap).chain());
    let w = app.world_mut();
    let (ore, scale) = {
        let mut run = w.resource_mut::<Run>();
        run.wave = 4;
        run.next_spawn = 9;
        (run.ore, run.hp_mult(3) * 0.8)
    };
    let mut b = Bug::new(BugKind::Cathedral, 1, 10., 0., 1.);
    b.special = 0.;
    let boss = w.spawn((b, Transform::default())).id();
    app.update();
    advance(&mut app, 5.49);
    let w = app.world_mut();
    let mut brood: Vec<_> = w
        .query::<&Bug>()
        .iter(w)
        .filter(|b| b.kind != BugKind::Cathedral)
        .collect();
    brood.sort_by_key(|b| b.order);
    assert_eq!(brood.len(), 4);
    for (i, b) in brood.iter().enumerate() {
        let expected = if i == 0 {
            BugKind::Drudge
        } else {
            BugKind::Nib
        };
        assert_eq!((b.kind, b.lane, b.order), (expected, 1, 9 + i as u64));
        assert_eq!(b.hp, expected.def().hp * scale);
        assert!(b.dist > 10.);
    }
    advance(&mut app, 0.02);
    assert_eq!(app.world().resource::<Run>().next_spawn, 17);
    app.world_mut().write_message(Hit {
        target: boss,
        amount: 10_000.,
        pierce: 1.,
        slow: 0.,
        source: None,
        mine: false,
    });
    app.update();
    let run = app.world().resource::<Run>();
    assert_eq!((run.kills, run.ore, run.earned), (1, ore + 400, 400));
    let mut effects = app.world_mut().resource_mut::<Messages<Effect>>();
    let shake = Effect::Shake { by: 1., limit: 1. };
    assert_eq!(effects.drain().filter(|e| *e == shake).count(), 1);
}

#[test]
fn brooder_overkill_pays_once_and_the_wave_waits_for_all_five_nibs() {
    let mut app = encounter();
    app.add_plugins((MinimalPlugins, Rules));
    let tick = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(tick));
    app.update(); // Prime the real clock before counting simulation steps.
    let w = app.world_mut();
    let ore = {
        let mut run = w.resource_mut::<Run>();
        run.phase = Phase::Fighting;
        run.wave = 1;
        run.next_spawn = 1;
        run.ore
    };
    let parent = w
        .spawn((
            Bug::new(BugKind::Brooder, 1, 10., 0., 1.5),
            Transform::default(),
        ))
        .id();
    // Only the queued hits can fire. The source has no world transform.
    let tower = w.spawn(Tower::new(TowerKind::Lance, IVec2::ZERO)).id();
    let hit = Hit {
        target: parent,
        amount: 1000.,
        pierce: 1.,
        slow: 0.,
        source: Some(tower),
        mine: false,
    };
    w.write_message(hit);
    w.write_message(hit);
    app.update();
    let w = app.world_mut();
    assert!(w.get::<Dying>(parent).is_some());
    let source = w.get::<Tower>(tower).unwrap();
    assert_eq!((source.kills, source.dealt), (1, 360.));
    let mut children: Vec<_> = w
        .query::<(Entity, &Bug)>()
        .iter(w)
        .map(|(id, b)| {
            assert_eq!((b.kind, b.lane, b.hp), (BugKind::Nib, 1, 39.));
            (b.order, id)
        })
        .collect();
    children.sort_by_key(|&(order, _)| order);
    assert_eq!(
        children.iter().map(|p| p.0).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5]
    );
    app.update();
    let run = app.world().resource::<Run>();
    assert_eq!(
        (run.phase, run.kills, run.ore, run.earned),
        (Phase::Fighting, 1, ore + 18, 18)
    );
    for (_, target) in children {
        app.world_mut().write_message(Hit { target, ..hit });
    }
    app.update();
    let run = app.world().resource::<Run>();
    assert_eq!((run.phase, run.kills, run.earned), (Phase::Fighting, 6, 38));
    app.update();
    let run = app.world().resource::<Run>();
    assert!(matches!(run.phase, Phase::Prep(Some(_))));
    assert_eq!(run.earned, 38 + wave_bonus(0));
    assert_eq!(run.ore, ore + run.earned);
}

#[test]
fn a_brooder_at_the_beacon_neither_splits_nor_pays_a_bounty() {
    for demo in [false, true] {
        let mut app = encounter();
        app.add_systems(Update, (move_bugs, reap).chain());
        let w = app.world_mut();
        let ore = {
            let mut run = w.resource_mut::<Run>();
            run.demo = demo;
            run.beacon = 1;
            run.phase = Phase::Fighting;
            run.ore
        };
        let end = w.resource::<Field>().lanes[1].len;
        let parent = w
            .spawn((
                Bug::new(BugKind::Brooder, 1, end, 0., 1.),
                Transform::default(),
            ))
            .id();
        app.update();
        let w = app.world_mut();
        assert!(w.get_entity(parent).is_err());
        assert_eq!(w.query::<&Bug>().iter(w).count(), 0);
        let run = w.resource::<Run>();
        assert_eq!((run.kills, run.earned, run.ore), (0, 0, ore));
        let expected = if demo {
            (1, Phase::Fighting)
        } else {
            (0, Phase::Lost)
        };
        assert_eq!((run.beacon, run.phase), expected);
    }
}

#[test]
fn sexton_aim_follows_the_exposed_tail_then_the_emerging_head() {
    let mut app = encounter();
    app.add_systems(Update, move_bugs);
    let w = app.world_mut();
    let open = &w.resource::<Field>().open[0];
    let (down, up) = (open[0].1, open[1].0);
    let worm = w
        .spawn((
            Bug::new(BugKind::Sexton, 0, 0., 0., 1.),
            Transform::default(),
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
        let b = w.get::<Bug>(worm).unwrap();
        let root = w.get::<Transform>(worm).unwrap();
        let mid = if tail_up {
            (b.dist - WORM_LEN + down) / 2.
        } else if head_up {
            (up + b.dist) / 2.
        } else {
            b.dist - WORM_LEN / 2.
        };
        let aim = field.floor(0, mid).0;
        assert!(root.translation.abs_diff_eq(aim, 0.0001));
        assert_eq!(b.under, !head_up && !tail_up);
        let reach = b.reach_open(field, root.translation, aim);
        if b.under {
            assert_eq!(reach, f32::MAX);
            assert!(b.reach(field, root.translation, aim) < 0.001);
        } else {
            assert!(reach < 0.001);
        }
    }
}
