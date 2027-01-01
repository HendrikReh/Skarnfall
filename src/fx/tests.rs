//! What the rules ask for turns up once, and where the model has its barrel.
use super::*;
use crate::game::regression::stage;
use skarnfall_core::{combat::Tower, data::TowerKind};

fn ask(app: &mut App, effect: Effect) {
    app.world_mut().write_message(effect);
    app.update();
}

#[test]
fn a_shot_leaves_from_the_barrel_once_there_is_a_model() {
    let mut app = stage();
    app.add_systems(Update, play_effects);
    let world = app.world_mut();
    let tower = world
        .spawn(Tower::new(TowerKind::Autocannon, IVec2::ZERO))
        .id();
    let rest = Vec3::Y;
    let flash = |barrel| Effect::Ball {
        at: Origin::Muzzle {
            tower,
            barrel,
            rest,
        },
        radius: 0.1,
        life: 1.0,
        glow: Glow::Fire,
    };
    let mut seen = vec![];
    let mut fresh = |app: &mut App| {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &Transform)>();
        let all: Vec<_> = q.iter(world).map(|(e, t)| (e, t.translation)).collect();
        let new: Vec<_> = all
            .iter()
            .filter(|(e, _)| !seen.contains(e))
            .map(|p| p.1)
            .collect();
        seen = all.iter().map(|p| p.0).collect();
        new
    };
    ask(&mut app, flash(0));
    assert_eq!(fresh(&mut app), [rest]);
    let muzzles: Vec<_> = [2.0, 3.0]
        .map(|x| {
            app.world_mut()
                .spawn(GlobalTransform::from_xyz(x, 0.0, 0.0))
                .id()
        })
        .into();
    app.world_mut().entity_mut(tower).insert(Rig {
        muzzles,
        ..default()
    });
    ask(&mut app, flash(3));
    assert_eq!(fresh(&mut app), [Vec3::X * 3.0]);
    // Nothing is shown a second time.
    app.update();
    assert!(fresh(&mut app).is_empty());
}

#[test]
fn shaking_adds_up_to_its_limit_and_a_tremor_never_calms_it() {
    let mut app = stage();
    app.add_systems(Update, play_effects);
    let shake = |app: &App| app.world().resource::<CameraRig>().shake;
    for expected in [0.4, 0.5, 0.5] {
        ask(
            &mut app,
            Effect::Shake {
                by: 0.4,
                limit: 0.5,
            },
        );
        assert!((shake(&app) - expected).abs() < 0.001);
    }
    ask(&mut app, Effect::Tremor(0.2));
    assert!((shake(&app) - 0.5).abs() < 0.001);
    ask(&mut app, Effect::Tremor(0.75));
    assert!((shake(&app) - 0.75).abs() < 0.001);
}
