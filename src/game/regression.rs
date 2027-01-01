//! Follow the game's own systems without starting a renderer.

use super::*;

pub(crate) fn stage() -> App {
    harness::stage(0, Difficulty::Regular)
}

/// The map with two lanes.
pub(crate) fn encounter() -> App {
    harness::stage(1, Difficulty::Regular)
}

#[test]
fn volumes_change_during_a_pause_and_unavailable_maps_stay_closed() {
    let mut app = stage();
    app.add_systems(Update, menu_actions);
    let world = app.world_mut();
    world.resource_mut::<Run>().paused = true;
    let music = world.resource::<Save>().music;
    world.write_message(Action::Music(-1));
    world.write_message(Action::Play(usize::MAX));
    world.write_message(Action::Play(1));
    app.update();
    assert_eq!(app.world().resource::<Save>().music, music - 1);
    assert!(app.world().resource::<Messages<LoadLevel>>().is_empty());
}

mod attached;
mod transitions;
