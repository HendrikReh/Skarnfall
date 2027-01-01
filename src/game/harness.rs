//! A battle as the game sees it, with inert model handles and no renderer or audio device.
use super::*;
use crate::fx::load_fx;

/// The state the game needs around the rules. No system runs yet, and nothing gets a model.
pub(crate) fn stage(map: usize, difficulty: Difficulty) -> App {
    let mut app = skarnfall_core::stage(map, difficulty);
    app.insert_resource(Save {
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
    .init_resource::<Selection>()
    .init_resource::<Relief>()
    .init_resource::<Scrub>()
    .init_resource::<CameraRig>()
    .init_resource::<crate::motion::Blend>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<Assets<Mesh>>()
    .init_resource::<Assets<StandardMaterial>>()
    .add_systems(Startup, load_fx)
    .add_message::<RebuildUi>()
    .add_message::<LoadLevel>();
    app
}
