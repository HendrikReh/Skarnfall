//! Skarnfall's rules. Everything that decides a battle is in here: maps, waves, creatures, towers, orders and
//! the fixed tick that moves them. There is no window, model, sound or file. A host sends `Action`s, lets the
//! ticks run and shows whatever it likes of the state and of the messages in `cues`.

#![forbid(unsafe_code)]

pub mod bugs;
pub mod build;
pub mod combat;
pub mod cues;
pub mod data;
pub mod field;
pub mod garrison;
#[cfg(test)]
mod properties;
#[cfg(test)]
mod regression;
#[cfg(any(test, feature = "replay"))]
pub mod replay;
pub mod run;
#[cfg(any(test, feature = "replay"))]
pub mod snapshot;

use std::time::Duration;

use bevy::prelude::*;

use run::{Phase, Run};

/// The parts of one simulation tick, in `FixedUpdate`. A paused or lost run skips all of it.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tick {
    /// The whole tick. It is entered or skipped once, so the tick that ends a battle still runs to its end.
    Step,
    /// Everything that decides the battle.
    Rules,
    /// For the host: whatever has to follow the rules tick by tick. No rule waits for it or reads from it.
    Show,
}

/// Combat receives the same delta at 1× and 3×. A defeat also stops any
/// remaining catch-up ticks in this frame, before virtual time is paused.
///
/// The host adds the run, the field and the systems that carry out orders, which belong before the ticks.
pub struct Rules;

impl Plugin for Rules {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(60.0))
            .add_message::<run::Action>()
            .add_message::<combat::Hit>()
            .add_message::<cues::Effect>()
            .add_message::<cues::Sfx>()
            .add_message::<cues::Say>()
            .add_message::<cues::Held>()
            .add_message::<cues::Done>()
            .configure_sets(
                FixedUpdate,
                Tick::Step.run_if(|run: Res<Run>| !run.paused && run.phase != Phase::Lost),
            )
            .configure_sets(
                FixedUpdate,
                (Tick::Rules, Tick::Show).chain().in_set(Tick::Step),
            )
            .add_systems(
                FixedUpdate,
                (
                    run::wave_flow,
                    bugs::move_bugs,
                    bugs::bug_specials,
                    combat::barricades,
                    combat::towers_fire,
                    combat::projectiles,
                    combat::strikes,
                    combat::apply_hits,
                    bugs::reap,
                    bugs::dying,
                )
                    .chain()
                    .in_set(Tick::Rules),
            );
    }
}

/// A battle without a host: the state and messages the rules need, and a clock that stands at the first tick.
/// Add `Rules` and a runner to let it run, or single systems to look at one rule.
pub fn stage(map: usize, difficulty: data::Difficulty) -> App {
    let mut app = App::new();
    let mut clock = Time::<()>::default();
    clock.advance_by(Duration::from_secs_f64(1.0 / 60.0));
    app.insert_resource(clock)
        .insert_resource(Run::new(map, difficulty, false))
        .insert_resource(field::Field::new(map))
        .add_message::<run::Action>()
        .add_message::<combat::Hit>()
        .add_message::<cues::Effect>()
        .add_message::<cues::Sfx>()
        .add_message::<cues::Say>()
        .add_message::<cues::Held>()
        .add_message::<cues::Done>();
    app
}
