//! Combat moves in steps of 1/60 s, the screen at a pace of its own. Whatever the steps move is
//! drawn on its way from the last step but one to the last. The picture is therefore up to one
//! step old, and even at any refresh rate. The steps themselves never see a drawn position.

use bevy::prelude::*;

use crate::{
    bugs::Bug,
    game::{Phase, Run},
    world::Field,
};

/// Where the last two steps left something. Anything a step moves needs this.
#[derive(Component, Default)]
pub struct Motion(Option<[Transform; 2]>);

/// How far the picture is between the last two steps, from 0 to 1.
#[derive(Resource)]
pub struct Blend(pub f32);

impl Default for Blend {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Before anything reads a position: back to where the last step left it.
pub fn restore(mut moving: Query<(&Motion, &mut Transform)>) {
    for (m, mut t) in &mut moving {
        if let Some([_, now]) = m.0
            && *t != now
        {
            *t = now;
        }
    }
}

/// At the end of a step.
pub fn record(mut moving: Query<(&mut Motion, &Transform)>) {
    for (mut m, t) in &mut moving {
        m.0 = Some([m.0.map_or(*t, |[_, last]| last), *t]);
    }
}

/// After the steps of a frame, however many there were.
pub fn blend(
    clock: Res<Time<Fixed>>,
    run: Res<Run>,
    field: Res<Field>,
    mut blend: ResMut<Blend>,
    mut moving: Query<(&Motion, &mut Transform, Option<&Bug>)>,
) {
    // The clock still ticks in the frame that pauses the game, but nobody moves.
    if !run.paused && run.phase != Phase::Lost {
        blend.0 = clock.overstep_fraction();
    }
    for (m, mut t, bug) in &mut moving {
        if let Some([from, to]) = m.0
            && from != to
        {
            *t = Transform {
                translation: from.translation.lerp(to.translation, blend.0),
                rotation: from.rotation.slerp(to.rotation, blend.0),
                scale: from.scale.lerp(to.scale, blend.0),
            };
            if let Some(bug) = bug {
                bug.draw_offset(&field, &blend, &mut t.translation);
            }
        }
    }
}

#[cfg(test)]
mod tests;
