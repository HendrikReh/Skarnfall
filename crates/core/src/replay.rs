//! Opt-in development replays. Only the compact action tape is kept in memory.
//! State rows go to stdout. The host decides where a tape comes from.
use crate::{
    build::build_actions,
    combat::Tower,
    data::*,
    field::Field,
    run::{Action, Run, run_actions},
    snapshot::Snapshot,
};
use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use serde::{Deserialize, Serialize};
use std::io::Read;

const FORMAT: u32 = 1;
const RULES: u32 = 1;
pub const MAX_TICKS: usize = 3600;
const MAX_ACTIONS: usize = 4096;
const MAX_BYTES: u64 = 512 * 1024;

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Input {
    Place(TowerKind, [i32; 2]),
    Upgrade([i32; 2]),
    Sell([i32; 2]),
    CycleTarget([i32; 2]),
    Strike([f32; 3]),
    CallWave,
    Overclock,
    Pause,
}

impl Input {
    fn record(action: Action, towers: &Query<&Tower>) -> Option<Self> {
        let cell = |e| towers.get(e).ok().map(|t| t.cell.to_array());
        Some(match action {
            Action::Place(k, c) => Self::Place(k, c.to_array()),
            Action::Upgrade(e) => Self::Upgrade(cell(e)?),
            Action::Sell(e) => Self::Sell(cell(e)?),
            Action::CycleTarget(e) => Self::CycleTarget(cell(e)?),
            Action::Strike(p) => Self::Strike(p.to_array()),
            Action::CallWave => Self::CallWave,
            Action::Overclock => Self::Overclock,
            Action::Pause => Self::Pause,
            _ => return None,
        })
    }

    fn valid(self) -> bool {
        match self {
            Self::Place(_, [x, y])
            | Self::Upgrade([x, y])
            | Self::Sell([x, y])
            | Self::CycleTarget([x, y]) => (0..COLS).contains(&x) && (0..ROWS).contains(&y),
            Self::Strike(point) => point.iter().all(|n| n.is_finite() && n.abs() <= 1000.0),
            _ => true,
        }
    }

    fn resolve(self, field: &Field) -> Option<Action> {
        let tower = |cell| field.towers.get(&IVec2::from_array(cell)).copied();
        Some(match self {
            Self::Place(kind, cell) => Action::Place(kind, IVec2::from_array(cell)),
            Self::Upgrade(cell) => Action::Upgrade(tower(cell)?),
            Self::Sell(cell) => Action::Sell(tower(cell)?),
            Self::CycleTarget(cell) => Action::CycleTarget(tower(cell)?),
            Self::Strike(p) => Action::Strike(Vec3::from_array(p)),
            Self::CallWave => Action::CallWave,
            Self::Overclock => Action::Overclock,
            Self::Pause => Action::Pause,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    tick: usize,
    actions: Vec<Input>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tape {
    format: u32,
    simulation: u32,
    map: String,
    seed: u64,
    difficulty: String,
    ticks: usize,
    batches: Vec<Batch>,
}

impl Tape {
    fn new(map: usize, difficulty: Difficulty, ticks: usize) -> Self {
        Self {
            format: FORMAT,
            simulation: RULES,
            map: MAPS[map].id.into(),
            seed: MAPS[map].seed,
            difficulty: difficulty.id().into(),
            ticks,
            batches: vec![],
        }
    }

    /// Accepts only bounded tapes that this version of the rules can follow.
    pub fn read(reader: impl Read) -> Result<Self, &'static str> {
        let mut bytes = vec![];
        reader
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "cannot read tape")?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("tape too large");
        }
        let tape: Self = serde_json::from_slice(&bytes).map_err(|_| "invalid tape JSON")?;
        tape.identity()?;
        if tape.format != FORMAT || tape.simulation != RULES {
            return Err("incompatible replay version");
        }
        if !(1..=MAX_TICKS).contains(&tape.ticks) {
            return Err("invalid length");
        }
        let mut previous = 0;
        let mut count = 0;
        for batch in &tape.batches {
            count += batch.actions.len();
            if batch.tick < previous
                || batch.tick >= tape.ticks
                || batch.actions.is_empty()
                || count > MAX_ACTIONS
            {
                return Err("invalid batch order or size");
            }
            if batch.actions.iter().any(|a| !a.valid()) {
                return Err("invalid action coordinates");
            }
            previous = batch.tick;
        }
        Ok(tape)
    }

    /// How long the battle is.
    pub fn ticks(&self) -> usize {
        self.ticks
    }

    /// Which map to load for it, and how hard.
    pub fn identity(&self) -> Result<(usize, Difficulty), &'static str> {
        let map = MAPS
            .iter()
            .position(|m| m.id == self.map && m.seed == self.seed)
            .ok_or("unknown map or seed")?;
        let level = Difficulty::ALL
            .into_iter()
            .find(|d| d.id() == self.difficulty)
            .ok_or("unknown difficulty")?;
        Ok((map, level))
    }
}

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct ApplyBatch;

#[derive(Resource)]
pub struct Session {
    tape: Tape,
    replay: bool,
    next: usize,
    tick: usize,
    actions: usize,
    /// Whether the host showed a tower with a model. It proves that a rendered run really was one.
    pub rig_seen: bool,
    done: bool,
    failed: bool,
}

impl Session {
    fn new(tape: Tape, replay: bool) -> Self {
        Self {
            tape,
            replay,
            next: 0,
            tick: 0,
            actions: 0,
            rig_seen: false,
            done: false,
            failed: false,
        }
    }

    /// Records what is done in the next battle. The host adds `record` before the orders are carried out.
    pub fn recording(ticks: usize) -> Self {
        Self::new(Tape::new(0, Difficulty::Regular, ticks), false)
    }

    pub fn playback(tape: Tape) -> Self {
        Self::new(tape, true)
    }

    pub fn is_playback(&self) -> bool {
        self.replay
    }

    pub fn tape(&self) -> &Tape {
        &self.tape
    }

    /// `None` while it runs, then whether it reached the end of the tape.
    pub fn result(&self) -> Option<bool> {
        self.done.then_some(!self.failed)
    }

    pub fn install(self, app: &mut App) {
        if self.replay {
            app.add_systems(ApplyBatch, (build_actions, run_actions).chain())
                .add_systems(FixedPreUpdate, inject);
        }
        app.insert_resource(self)
            .add_systems(FixedPostUpdate, report);
    }

    fn fail(&mut self, reason: &str) {
        eprintln!("Replay failed at tick {}: {reason}", self.tick);
        self.failed = true;
        self.done = true;
    }
}

/// Has to see the same actions as the systems that carry them out, before they do.
pub fn record(
    mut session: ResMut<Session>,
    run: Res<Run>,
    mut actions: MessageReader<Action>,
    towers: Query<&Tower>,
    mut exit: MessageWriter<AppExit>,
) {
    if run.demo || session.done {
        actions.clear();
        return;
    }
    let inputs: Vec<_> = actions
        .read()
        .filter_map(|&a| Input::record(a, &towers))
        .collect();
    if inputs.is_empty() {
        return;
    }
    session.actions += inputs.len();
    if session.actions > MAX_ACTIONS || inputs.iter().any(|a| !a.valid()) {
        session.fail("unsupported action or action limit exceeded");
        exit.write(AppExit::error());
        return;
    }
    let tick = session.tick;
    session.tape.batches.push(Batch {
        tick,
        actions: inputs,
    });
}

// Two input frames can precede one tick. Flush each separately so a newly
// placed tower exists when the next frame tries to upgrade it.
fn inject(world: &mut World) {
    world.resource_scope(|world, mut session: Mut<Session>| {
        if session.done {
            return;
        }
        while let Some(batch) = session.tape.batches.get(session.next) {
            if batch.tick != session.tick {
                break;
            }
            for &input in &batch.actions {
                let Some(action) = input.resolve(world.resource::<Field>()) else {
                    session.fail("tower cell has no owner");
                    world.write_message(AppExit::error());
                    return;
                };
                world.write_message(action);
            }
            world.run_schedule(ApplyBatch);
            session.next += 1;
        }
        if world.resource::<Run>().paused {
            session.fail("unpaired pause");
            world.write_message(AppExit::error());
        }
    });
}

pub fn report(
    mut session: ResMut<Session>,
    run: Res<Run>,
    snapshot: Snapshot,
    mut exit: MessageWriter<AppExit>,
) {
    if session.done || run.demo || run.paused {
        return;
    }
    if session.tick == 0 && !session.replay {
        session.tape.map = MAPS[run.map].id.into();
        session.tape.difficulty = run.difficulty.id().into();
        session.tape.seed = MAPS[run.map].seed;
    }
    println!("tick {} {}", session.tick, snapshot.state());
    session.tick += 1;
    if session.tick == session.tape.ticks || run.over() {
        if session.replay && session.tick != session.tape.ticks {
            session.fail("run ended early");
            exit.write(AppExit::error());
            return;
        }
        session.done = true;
        session.tape.ticks = session.tick;
        println!("TRACE_RIG {}", session.rig_seen);
        println!(
            "TRACE_INPUT {}",
            serde_json::to_string(&session.tape).expect("finite actions")
        );
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests;
