//! Combat moves in steps of 1/60 s, the screen at a pace of its own. Whatever the steps move is
//! drawn on its way from the last step but one to the last. The picture is therefore up to one
//! step old, and even at any refresh rate. The steps themselves never see a drawn position.

use bevy::prelude::*;

use skarnfall_core::{
    bugs::Bug,
    combat::{Missile, Shell, Tower},
    data::BugKind,
    field::Field,
    run::{Phase, Run},
};

/// Where the last two steps left something. Anything a step moves needs this.
#[derive(Component, Default)]
pub struct Motion(Option<[Transform; 2]>);

/// Everything the rules move is drawn between two steps.
pub fn follow_ticks(app: &mut App) {
    app.register_required_components::<Bug, Motion>();
    app.register_required_components::<Tower, Motion>();
    app.register_required_components::<Shell, Motion>();
    app.register_required_components::<Missile, Motion>();
}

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

/// Draw beside the road using the heading across a short stretch of it.
/// The heading of a single segment jumps at each joint. Keep the blended
/// height for climbing and flight, and the Sexton's exposed-body position.
fn draw_offset(bug: &Bug, field: &Field, blend: f32, at: &mut Vec3) {
    if bug.offset == 0.0 || bug.kind == BugKind::Sexton {
        return;
    }
    let path = if bug.def().flying {
        &field.air[bug.lane]
    } else {
        &field.lanes[bug.lane]
    };
    let d = bug.drawn(blend).0;
    let (center, heading) = path.sample(d);
    // A quarter unit on either side spans roughly two pieces of a bend.
    let chord = path.sample(d + 0.25).0 - path.sample(d - 0.25).0;
    let dir = chord.normalize_or(heading);
    at.x = center.x - dir.z * bug.offset;
    at.z = center.z + dir.x * bug.offset;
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
                draw_offset(bug, &field, blend.0, &mut t.translation);
            }
        }
    }
}

#[cfg(test)]
mod tests;
