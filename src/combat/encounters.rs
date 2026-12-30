//! Stationary formations isolate targeting and damage from movement.
use super::*;
use crate::{bugs, game::regression::encounter};

fn enemy(world: &mut World, kind: BugKind, at: Vec3, order: u64) -> Entity {
    let mut bug = Bug::new(kind, 0, 0.0, 0.0, 1.0);
    bug.order = order;
    bug.remaining = order as f32 + 1.0;
    world.spawn((bug, Transform::from_translation(at))).id()
}

fn ready(world: &mut World, kind: TowerKind, at: Vec3) -> Entity {
    let mut tower = Tower::new(kind, IVec2::ZERO);
    tower.cd = 0.0;
    tower.born = 1.0;
    world.spawn((tower, Transform::from_translation(at))).id()
}

fn damage(world: &World, id: Entity) -> f32 {
    let b = world.get::<Bug>(id).unwrap();
    b.max_hp - b.hp
}

#[test]
fn arc_breaks_distance_ties_by_spawn_order_and_never_revisits_a_target() {
    for (level, limit) in [4, 5, 7].into_iter().enumerate() {
        let mut app = encounter();
        app.add_systems(Update, (towers_fire, apply_hits).chain());
        let w = app.world_mut();
        let source = ready(w, TowerKind::Arc, Vec3::ZERO);
        w.get_mut::<Tower>(source).unwrap().level = level;
        // The first jump is tied at one metre on either side. Insert the later
        // spawn first so ordinary ECS iteration would choose the wrong neighbour.
        let mut targets: Vec<_> = [0., -1., 1., 3., 5., 7., 9., 11.]
            .into_iter()
            .enumerate()
            .rev()
            .map(|(i, x)| enemy(w, BugKind::Chorister, vec3(x, 0., -3.), i as u64))
            .collect();
        targets.reverse();
        let hidden = enemy(w, BugKind::Sexton, vec3(0., 0., -3.), 8);
        w.get_mut::<Bug>(hidden).unwrap().under = true;
        app.update();
        let mut total = 0.0;
        for (i, id) in targets.into_iter().enumerate() {
            let expected = if i < limit {
                TowerKind::Arc.def().damage[level] * 0.84_f32.powi(i as i32)
            } else {
                0.0
            };
            assert!(
                (damage(app.world(), id) - expected).abs() < 0.001,
                "level {level}, jump {i}"
            );
            total += expected;
        }
        let tower = app.world().get::<Tower>(source).unwrap();
        assert!((tower.dealt - total).abs() < 0.001);
        assert_eq!(damage(app.world(), hidden), 0.0);
    }
}

#[test]
fn lightning_cannot_bridge_a_gap_through_a_dead_target() {
    let mut app = encounter();
    app.add_systems(Update, (towers_fire, apply_hits).chain());
    let w = app.world_mut();
    ready(w, TowerKind::Arc, Vec3::ZERO);
    let primary = enemy(w, BugKind::Chorister, Vec3::NEG_Z, 0);
    let dead = enemy(w, BugKind::Chorister, -3.0 * Vec3::Z, 1);
    w.get_mut::<Bug>(dead).unwrap().hp = 0.0;
    let far = enemy(w, BugKind::Chorister, -5.1 * Vec3::Z, 2);
    app.update();
    assert_eq!(damage(app.world(), primary), TowerKind::Arc.def().damage[0]);
    assert_eq!(damage(app.world(), far), 0.0);
}

#[test]
fn lance_pierces_armour_only_in_the_forward_corridor_and_same_flight_class() {
    let mut app = encounter();
    app.add_systems(Update, (towers_fire, apply_hits).chain());
    let w = app.world_mut();
    let source = ready(w, TowerKind::Lance, Vec3::ZERO);
    let primary = enemy(w, BugKind::Bulwark, -6.0 * Vec3::Z, 0);
    let secondary = enemy(w, BugKind::Bulwark, -10.0 * Vec3::Z, 1);
    let side = enemy(w, BugKind::Bulwark, vec3(2., 0., -8.), 2);
    let behind = enemy(w, BugKind::Bulwark, Vec3::Z, 3);
    let distant = enemy(w, BugKind::Bulwark, -18.0 * Vec3::Z, 4);
    let flyer = enemy(w, BugKind::Veil, vec3(0., 2.7, -9.), 5);
    let hidden = enemy(w, BugKind::Sexton, -4.0 * Vec3::Z, 6);
    w.get_mut::<Bug>(hidden).unwrap().under = true;
    app.update();
    let full = TowerKind::Lance.def().damage[0];
    assert_eq!(damage(app.world(), primary), full);
    assert!((damage(app.world(), secondary) - full * 0.6).abs() < 0.001);
    for id in [side, behind, distant, flyer, hidden] {
        assert_eq!(damage(app.world(), id), 0.0);
    }
    assert!((app.world().get::<Tower>(source).unwrap().dealt - full * 1.6).abs() < 0.001);
}

#[test]
fn muster_volley_pays_armour_per_shot_and_aim_cycles_through_distinct_targets() {
    let mut app = encounter();
    app.add_systems(Update, (towers_fire, apply_hits).chain());
    let w = app.world_mut();
    let source = ready(w, TowerKind::Muster, Vec3::ZERO);
    let first = enemy(w, BugKind::Drudge, -4.0 * Vec3::Z, 0);
    let strongest = enemy(w, BugKind::Bulwark, -5.0 * Vec3::Z, 1);
    let closest = enemy(w, BugKind::Nib, -2.0 * Vec3::Z, 2);
    let last = enemy(w, BugKind::Chorister, -3.0 * Vec3::Z, 3);
    for expected in [first, strongest, closest, last] {
        app.update();
        let mut tower = app.world_mut().get_mut::<Tower>(source).unwrap();
        assert_eq!(tower.target, Some(expected), "{}", tower.aim.name());
        tower.aim = tower.aim.next();
    }
    assert_eq!(app.world().get::<Tower>(source).unwrap().aim, Aim::First);
    assert_eq!(
        damage(app.world(), first),
        3.0 * (TowerKind::Muster.def().damage[0] - BugKind::Drudge.def().armor)
    );
    assert_eq!(damage(app.world(), closest), 0.0);
}

#[test]
fn diving_before_impact_protects_the_sexton_but_not_its_neighbours() {
    let mut app = encounter();
    app.add_systems(Update, (projectiles, apply_hits).chain());
    let w = app.world_mut();
    let mortar = ready(w, TowerKind::Mortar, Vec3::ZERO);
    let battery = ready(w, TowerKind::Skyhook, Vec3::ZERO);
    let worm = enemy(w, BugKind::Sexton, Vec3::ZERO, 0);
    let ground = enemy(w, BugKind::Chorister, Vec3::ZERO, 1);
    let air = enemy(w, BugKind::Veil, Vec3::Y * 2.7, 2);
    let shell = w
        .spawn((
            Shell {
                from: Vec3::X,
                to: Vec3::ZERO,
                t: 0.0,
                dur: 0.03,
                damage: 40.0,
                splash: 2.0,
                pierce: 1.0,
                source: mortar,
            },
            Transform::default(),
        ))
        .id();
    let missile = w
        .spawn((
            Missile {
                target: worm,
                last: Vec3::X,
                vel: Vec3::ZERO,
                age: 0.0,
                damage: 10.0,
                splash: 2.0,
                pierce: 1.0,
                source: battery,
            },
            Transform::from_xyz(0., 3., 0.),
        ))
        .id();
    app.update();
    let w = app.world_mut();
    let last = w.get::<Missile>(missile).unwrap().last;
    assert_eq!(last, Vec3::Y * BugKind::Sexton.def().height * 0.5);
    w.get_mut::<Bug>(worm).unwrap().under = true;
    // Still inside both blast radii, but no longer trackable.
    w.get_mut::<Transform>(worm).unwrap().translation = Vec3::X;
    w.get_mut::<Transform>(missile).unwrap().translation = last;
    app.update();
    let w = app.world();
    assert!(w.get_entity(shell).is_err() && w.get_entity(missile).is_err());
    assert_eq!(damage(w, worm), 0.0);
    assert_eq!(damage(w, ground), 50.0);
    assert_eq!(damage(w, air), 25.0);
    assert_eq!(w.get::<Tower>(mortar).unwrap().dealt, 40.0);
    assert_eq!(w.get::<Tower>(battery).unwrap().dealt, 35.0);
}

#[test]
fn mine_reaches_a_buried_body_that_wire_and_lightning_cannot_target() {
    let mut app = encounter();
    app.add_systems(
        Update,
        (
            bugs::move_bugs,
            barricades,
            towers_fire,
            apply_hits,
            show_mines,
        )
            .chain(),
    );
    let w = app.world_mut();
    let field = w.resource::<Field>();
    let dist = field.open[0][0].1 + WORM_LEN + 1.0;
    let center = field.floor(0, dist - WORM_LEN / 2.0).0;
    let worm = w
        .spawn((
            Bug::new(BugKind::Sexton, 0, dist, 0.0, 1.0),
            Transform::default(),
        ))
        .id();
    let mines = ready(w, TowerKind::Minefield, center);
    let nodes: Vec<_> = (0..6).map(|_| w.spawn(Transform::default()).id()).collect();
    w.entity_mut(mines).insert(Rig {
        mines: nodes.clone(),
        ..default()
    });
    let arc = ready(w, TowerKind::Arc, center + Vec3::X);
    let wire = ready(w, TowerKind::Barricade, center);
    app.update();
    let w = app.world_mut();
    let b = w.get::<Bug>(worm).unwrap();
    assert!(b.under && b.caught.is_none());
    assert_eq!(w.get::<Tower>(wire).unwrap().held, 0);
    assert_eq!(w.get::<Tower>(arc).unwrap().target, None);
    let t = w.get::<Tower>(mines).unwrap();
    assert!(t.dealt > 0.0 && (t.dealt - damage(w, worm)).abs() < 0.001);
    assert_eq!((t.armed & 0b111).count_ones(), 2);
    let spent = t.armed.trailing_ones() as usize;
    assert!(w.get::<Transform>(nodes[spent]).unwrap().scale.x < 0.01);
    w.despawn(worm);
    for _ in 0..160 {
        app.update();
    }
    assert_eq!(
        app.world().get::<Tower>(mines).unwrap().armed & 0b111,
        0b111
    );
    assert!(app.world().get::<Transform>(nodes[spent]).unwrap().scale.x > 0.5);
    assert!(app.world().get::<Transform>(nodes[3]).unwrap().scale.x < 0.01);
}
