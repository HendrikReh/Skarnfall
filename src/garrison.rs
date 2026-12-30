//! Shared placement strategy for the menu battle and development bot.

use crate::{
    combat::{Tower, coverage},
    data::*,
    game::{Action, Models, Run},
    world::Field,
};
use bevy::prelude::*;

/// Where the bot (and the menu backdrop) likes to put things.
pub fn best_cell(field: &Field, k: TowerKind) -> Option<IVec2> {
    let d = k.def();
    let mut best = None;
    for x in 0..COLS {
        for y in 0..ROWS {
            let c = IVec2::new(x, y);
            if !field.can_place(k, c) {
                continue;
            }
            if k == TowerKind::Minefield {
                // Under a tunnel, well down the road, and spread out.
                let company = field
                    .towers
                    .keys()
                    .filter(|t| field.road.contains(t) && (**t - c).abs().max_element() <= 3)
                    .count() as f32;
                let s = if field.tunnels.contains(&c) {
                    10.0
                } else {
                    0.0
                } + coverage(field, c, 3.0, 0.0) * 0.2
                    - company * 4.0
                    - (x as f32 - COLS as f32 * 0.5).abs() * 0.1;
                if best.is_none_or(|(b, _)| s > b) {
                    best = Some((s, c));
                }
                continue;
            }
            if k == TowerKind::Barricade {
                // In the open, where as many guns as possible can use the time.
                let guns = field
                    .towers
                    .keys()
                    .filter(|t| {
                        !field.road.contains(t) && cell_center(**t).distance(cell_center(c)) < 7.0
                    })
                    .count() as f32;
                let company = field
                    .towers
                    .keys()
                    .filter(|t| field.road.contains(t) && (**t - c).abs().max_element() <= 2)
                    .count() as f32;
                let s = guns + if field.tunnels.contains(&c) { 0.0 } else { 1.5 } - company * 5.0;
                if best.is_none_or(|(b, _)| s > b) {
                    best = Some((s, c));
                }
                continue;
            }
            // Covering road is good; sitting near friends is a little better.
            let friends = field
                .towers
                .keys()
                .filter(|t| (**t - c).abs().max_element() <= 3)
                .count() as f32;
            let s = coverage(field, c, d.range[0], d.min_range) + friends * 0.6 + x as f32 * 0.02;
            if best.is_none_or(|(b, _)| s > b) {
                best = Some((s, c));
            }
        }
    }
    best.map(|b| b.1)
}

pub const PLAN: [TowerKind; 20] = [
    TowerKind::Muster,
    TowerKind::Autocannon,
    TowerKind::Muster,
    TowerKind::Cryo,
    TowerKind::Mortar,
    TowerKind::Minefield,
    TowerKind::Autocannon,
    TowerKind::Arc,
    TowerKind::Skyhook,
    TowerKind::Lance,
    TowerKind::Barricade,
    TowerKind::Minefield,
    TowerKind::Mortar,
    TowerKind::Arc,
    TowerKind::Lance,
    TowerKind::Barricade,
    TowerKind::Cryo,
    TowerKind::Skyhook,
    TowerKind::Autocannon,
    TowerKind::Lance,
];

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
