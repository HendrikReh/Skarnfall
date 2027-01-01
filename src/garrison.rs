//! Builds the towers of the battle behind the menu.

use crate::game::Models;
use bevy::prelude::*;
use skarnfall_core::{
    combat::Tower,
    field::Field,
    garrison::{PLAN, best_cell},
    run::{Action, Run},
};

/// A small garrison for the battle behind the menu.
#[allow(
    clippy::too_many_arguments,
    reason = "Bevy injects the demo state, asset readiness and player preferences separately"
)]
pub fn stage_demo(
    run: Res<Run>,
    field: Res<Field>,
    models: Res<Models>,
    server: Res<AssetServer>,
    save: Res<crate::save::Save>,
    mut out: MessageWriter<Action>,
    mut placed: Local<(usize, usize)>,
    towers: Query<Entity, With<Tower>>,
) {
    if !run.demo {
        *placed = (usize::MAX, 0);
        return;
    }
    if save.reduce_motion {
        return;
    }
    if placed.0 != run.map {
        *placed = (run.map, 0);
    }
    // One per frame, because each choice depends on the last one having landed.
    if placed.1 < 11
        && towers.iter().len() == placed.1
        && models
            .handles()
            .all(|h| server.is_loaded_with_dependencies(h))
    {
        let k = PLAN[placed.1];
        if let Some(c) = best_cell(&field, k) {
            out.write(Action::Place(k, c));
        }
        placed.1 += 1;
    } else if placed.1 >= 11 && placed.1 < 11 + towers.iter().len() {
        if let Some(e) = towers.iter().nth(placed.1 - 11) {
            out.write(Action::Upgrade(e));
        }
        placed.1 += 1;
    }
}
