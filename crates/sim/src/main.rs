//! Runs Skarnfall battles without a window, models or sound.

#![forbid(unsafe_code)]

use bevy::{prelude::*, time::TimeUpdateStrategy};
use skarnfall_core::{
    Rules,
    replay::{Session, Tape},
    stage,
};
use std::{process::ExitCode, time::Duration};

const USAGE: &str = "Usage: skarnfall-sim replay < actions.json
Follows a recorded battle and prints its state after every tick.";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("replay") || args.next().is_some() {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let tape = match Tape::read(std::io::stdin().lock()) {
        Ok(tape) => tape,
        Err(error) => {
            eprintln!("Invalid replay: {error}");
            return ExitCode::from(2);
        }
    };
    if follow(tape) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Whether the battle could be followed to the end of the tape.
fn follow(tape: Tape) -> bool {
    let (map, difficulty) = tape.identity().expect("validated tape");
    let session = Session::playback(tape);
    // Every update brings at least one tick. The first only starts the clock.
    let limit = session.tape().ticks() + 2;
    let mut app = stage(map, difficulty);
    app.add_plugins((MinimalPlugins, Rules))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
    session.install(&mut app);
    for _ in 0..limit {
        app.update();
        if let Some(complete) = app.world().resource::<Session>().result() {
            return complete;
        }
    }
    eprintln!("Replay did not advance");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDNANCE: &str = include_str!("../../../tests/fixtures/replays/ordnance.json");

    #[test]
    fn a_recorded_battle_runs_to_its_end() {
        assert!(follow(Tape::read(ORDNANCE.as_bytes()).unwrap()));
    }

    #[test]
    fn an_order_for_a_missing_tower_fails() {
        let tower = r#"{"place": ["skyhook", [0, 6]]}"#;
        assert!(ORDNANCE.contains(tower));
        let tape = ORDNANCE.replace(tower, r#""overclock""#);
        assert!(!follow(Tape::read(tape.as_bytes()).unwrap()));
    }
}
