//! Models, mines and beams follow the rules.
use super::*;
use crate::{fx, game::regression::stage};
use skarnfall_core::{
    bugs::Bug,
    combat::{apply_hits, strikes, towers_fire},
};

fn joints<const N: usize>(world: &mut World) -> [Entity; N] {
    [(); N].map(|()| world.spawn(Transform::default()).id())
}

fn at(app: &App, e: Entity) -> Transform {
    *app.world().get(e).unwrap()
}

#[test]
fn a_tower_gets_its_model_and_clears_only_its_own_cell() {
    let mut app = stage();
    app.add_observer(dress_tower);
    let world = app.world_mut();
    let (cell, other) = (IVec2::new(2, 2), IVec2::new(3, 2));
    let [bush, stone, elsewhere] = joints(world);
    let mut scrub = world.resource_mut::<Scrub>();
    scrub.0.insert(cell, vec![bush, stone]);
    scrub.0.insert(other, vec![elsewhere]);
    let tower = world.spawn(Tower::new(TowerKind::Muster, cell)).id();
    world.flush();
    assert!(world.get::<WorldAssetRoot>(tower).is_some());
    assert!(world.get_entity(bush).is_err() && world.get_entity(stone).is_err());
    assert!(world.get_entity(elsewhere).is_ok());
    let left: Vec<_> = world.resource::<Scrub>().0.keys().copied().collect();
    assert_eq!(left, [other]);
}

#[test]
fn a_model_takes_the_aim_of_its_tower_and_the_wire_shakes_only_when_it_holds_someone() {
    let mut app = stage();
    app.add_systems(Update, pose_towers);
    let world = app.world_mut();
    let [left, right, pitch, spin, wire, calm] = joints(world);
    let mut gun = Tower::new(TowerKind::Autocannon, IVec2::ZERO);
    gun.born = 0.0;
    gun.orientation.yaw[1] = 0.8;
    gun.orientation.pitch = 0.3;
    let rig = Rig {
        yaw: vec![left, right],
        pitch: Some(pitch),
        spin: Some(spin),
        ..default()
    };
    let gun = world.spawn((gun, rig, Transform::default())).id();
    for (busy, wire) in [(1.0, wire), (0.0, calm)] {
        let mut wall = Tower::new(TowerKind::Barricade, IVec2::ONE);
        wall.busy = busy;
        let rig = Rig {
            wires: vec![wire],
            ..default()
        };
        world.spawn((wall, rig, Transform::default()));
    }
    app.update();
    assert!((at(&app, gun).scale - Vec3::splat(0.2)).length() < 0.001);
    assert_eq!(at(&app, left).rotation, Quat::from_rotation_y(0.0));
    assert_eq!(at(&app, right).rotation, Quat::from_rotation_y(0.8));
    assert_eq!(at(&app, pitch).rotation, Quat::from_rotation_x(0.3));
    assert_ne!(at(&app, spin).rotation, Quat::IDENTITY);
    assert!(at(&app, wire).rotation.angle_between(Quat::IDENTITY) > 0.001);
    assert!(at(&app, calm).rotation.angle_between(Quat::IDENTITY) < 0.001);
    app.world_mut().get_mut::<Tower>(gun).unwrap().born = 0.35;
    app.update();
    assert_eq!(at(&app, gun).scale, Vec3::ONE);
}

#[test]
fn a_spent_mine_disappears_until_a_new_one_is_laid() {
    let mut app = stage();
    app.add_systems(Update, (towers_fire, apply_hits, show_mines).chain());
    let world = app.world_mut();
    let nodes: [_; 6] = joints(world);
    let mut mines = Tower::new(TowerKind::Minefield, IVec2::ZERO);
    mines.born = 1.0;
    let rig = Rig {
        mines: nodes.to_vec(),
        ..default()
    };
    let mines = world.spawn((mines, rig, Transform::default())).id();
    let victim = world
        .spawn((
            Bug::new(BugKind::Drudge, 0, 0.0, 0.0, 1.0),
            Transform::default(),
        ))
        .id();
    let armed = |app: &App| app.world().get::<Tower>(mines).unwrap().armed & 0b111;
    for _ in 0..60 {
        if armed(&app) != 0b111 {
            break;
        }
        app.update();
    }
    assert_eq!(armed(&app).count_ones(), 2);
    let spent = armed(&app).trailing_ones() as usize;
    assert!(at(&app, nodes[spent]).scale.x < 0.01);
    app.world_mut().despawn(victim);
    for _ in 0..160 {
        app.update();
    }
    assert_eq!(armed(&app), 0b111);
    assert!(at(&app, nodes[spent]).scale.x > 0.5);
    // A small field has only three.
    assert!(at(&app, nodes[3]).scale.x < 0.01);
}

#[test]
fn every_strike_has_one_beam_from_the_hit_to_its_end() {
    let mut app = stage();
    app.add_systems(Startup, load_strike)
        .add_systems(Update, (strikes, fx::play_effects, strike_columns).chain());
    let world = app.world_mut();
    for x in [-5.0, 5.0] {
        world.spawn((Strike::new(), Transform::from_xyz(x, 0.0, 0.0)));
    }
    let mut widest = 0.0_f32;
    let mut seen = 0;
    for _ in 0..200 {
        app.update();
        let world = app.world_mut();
        let mut q = world.query::<&Strike>();
        let burning = q.iter(world).filter(|s| s.burnt().is_some()).count();
        let beams: Vec<_> = world
            .query_filtered::<&Transform, With<Column>>()
            .iter(world)
            .copied()
            .collect();
        assert_eq!(beams.len(), burning);
        seen += (burning == 2) as u32;
        widest = beams.iter().map(|b| b.scale.x).fold(widest, f32::max);
    }
    assert!(seen > 60 && widest > 1.5, "{seen} ticks, {widest} wide");
    let world = app.world_mut();
    assert_eq!(world.query::<&Strike>().iter(world).count(), 0);
}
