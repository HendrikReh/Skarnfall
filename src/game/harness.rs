//! A simulation host with inert model handles and no renderer or audio device.
use super::*;
use crate::fx::load_fx;
use std::time::Duration;

pub(crate) fn stage(map: usize, difficulty: Difficulty) -> App {
    let mut app = App::new();
    let mut clock = Time::<()>::default();
    clock.advance_by(Duration::from_secs_f64(1.0 / 60.0));
    app.insert_resource(clock)
        .insert_resource(Run::new(map, difficulty, false))
        .insert_resource(Save {
            read_only: true,
            ..default()
        })
        .insert_resource(Models(
            BUGS.iter()
                .map(|b| (b.model, Handle::default()))
                .chain(TOWERS.iter().map(|t| (t.model, Handle::default())))
                .chain([("missile", Handle::default()), ("shell", Handle::default())])
                .collect(),
        ))
        .insert_resource(Field::new(map))
        .init_resource::<Selection>()
        .init_resource::<Relief>()
        .init_resource::<crate::motion::Blend>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(Startup, load_fx)
        .add_message::<Sfx>()
        .add_message::<RebuildUi>()
        .add_message::<Say>()
        .add_message::<LoadLevel>()
        .add_message::<Action>();
    app
}
