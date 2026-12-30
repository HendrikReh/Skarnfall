//! Opt-in development replays. Only the compact action tape is kept in memory.
//! State rows go to stdout on explicit request. Playback reads a bounded tape on stdin.
use super::*;
use crate::{
    build::build_actions,
    combat, fx,
    game::{self, harness},
    rig::Rig,
};
use bevy::{ecs::schedule::ScheduleLabel, time::TimeUpdateStrategy};
use serde::{Deserialize, Serialize};
use std::{io::Read, time::Duration};

const FORMAT: u32 = 1;
const RULES: u32 = 1;
const MAX_TICKS: usize = 3600;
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
struct Tape {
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

    fn read(reader: impl Read) -> Result<Self, &'static str> {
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

    fn identity(&self) -> Result<(usize, Difficulty), &'static str> {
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
pub(crate) struct Session {
    tape: Tape,
    replay: bool,
    headless: bool,
    next: usize,
    tick: usize,
    actions: usize,
    rig_seen: bool,
    done: bool,
    failed: bool,
}

impl Session {
    fn new(tape: Tape, replay: bool, headless: bool) -> Self {
        Self {
            tape,
            replay,
            headless,
            next: 0,
            tick: 0,
            actions: 0,
            rig_seen: false,
            done: false,
            failed: false,
        }
    }

    pub(crate) fn from_env(dev: &Dev) -> Result<Option<Self>, &'static str> {
        let Some(mode) = std::env::var_os("SKARN_TRACE") else {
            return Ok(None);
        };
        if dev.scratch
            || !dev.set.is_empty()
            || dev.film.is_some()
            || !dev.shots.is_empty()
            || !dev.end_shots.is_empty()
            || !dev.then.is_empty()
            || !dev.ui.is_empty()
        {
            return Err("use a separate session for saves, custom ore, UI or captures");
        }
        let session = match mode.to_str() {
            Some("record") => {
                let ticks = match std::env::var_os("SKARN_TRACE_TICKS") {
                    None => 360,
                    Some(s) => s
                        .to_str()
                        .and_then(|s| s.parse().ok())
                        .filter(|n| (1..=MAX_TICKS).contains(n))
                        .ok_or("invalid tick count")?,
                };
                Self::new(Tape::new(0, Difficulty::Regular, ticks), false, false)
            }
            Some(mode @ ("play" | "headless")) if dev.bot.is_none() => Self::new(
                Tape::read(std::io::stdin().lock())?,
                true,
                mode == "headless",
            ),
            _ => return Err("choose record, play or headless. Only record accepts a bot"),
        };
        Ok(Some(session))
    }

    pub(crate) fn playback(&self) -> Option<(usize, Difficulty)> {
        self.replay
            .then(|| self.tape.identity().expect("validated tape"))
    }

    pub(crate) fn headless(&self) -> bool {
        self.headless
    }

    pub(crate) fn install(self, app: &mut App) {
        if self.replay {
            app.add_systems(ApplyBatch, (build_actions, game::run_actions).chain())
                .add_systems(FixedPreUpdate, inject);
        } else {
            app.add_systems(
                RunFixedMainLoop,
                record
                    .after(crate::garrison::stage_demo)
                    .before(build_actions)
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            );
        }
        app.insert_resource(self)
            .add_systems(FixedPostUpdate, report);
    }

    pub(crate) fn run_headless(self) -> bool {
        let (map, level) = self.playback().expect("playback mode");
        let mut app = harness::stage(map, level);
        app.add_plugins(MinimalPlugins)
            .init_resource::<CameraRig>()
            .add_message::<combat::Hit>()
            .add_systems(Startup, combat::load_strike)
            .add_systems(Update, fx::animate_fx)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )));
        crate::install_simulation(&mut app);
        let limit = self.tape.ticks + 2;
        self.install(&mut app);
        for _ in 0..limit {
            app.update();
            let session = app.world().resource::<Session>();
            if session.done {
                return !session.failed;
            }
        }
        eprintln!("Replay did not advance");
        false
    }

    fn fail(&mut self, reason: &str) {
        eprintln!("Replay failed at tick {}: {reason}", self.tick);
        self.failed = true;
        self.done = true;
    }
}

fn record(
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

fn report(
    mut session: ResMut<Session>,
    run: Res<Run>,
    snapshot: game::snapshot::Snapshot,
    rigs: Query<(), (With<Tower>, With<Rig>)>,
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
    session.rig_seen |= !rigs.is_empty();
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
