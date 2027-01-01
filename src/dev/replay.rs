//! Records a battle of the real game, or lets it follow a recorded one. The simulation package follows
//! tapes without a renderer.

use super::Dev;
use crate::rig::Rig;
use bevy::{app::RunFixedMainLoopSystems, prelude::*};
use skarnfall_core::{
    build::build_actions,
    combat::Tower,
    replay::{MAX_TICKS, Session, Tape, record, report},
};

pub(crate) fn from_env(dev: &Dev) -> Result<Option<Session>, &'static str> {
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
        Some("record") => Session::recording(match std::env::var_os("SKARN_TRACE_TICKS") {
            None => 360,
            Some(s) => s
                .to_str()
                .and_then(|s| s.parse().ok())
                .filter(|n| (1..=MAX_TICKS).contains(n))
                .ok_or("invalid tick count")?,
        }),
        Some("play") if dev.bot.is_none() => {
            Session::playback(Tape::read(std::io::stdin().lock())?)
        }
        _ => return Err("choose record or play. Only record accepts a bot"),
    };
    Ok(Some(session))
}

pub(crate) fn install(session: Session, app: &mut App) {
    if !session.is_playback() {
        app.add_systems(
            RunFixedMainLoop,
            record
                .after(crate::garrison::stage_demo)
                .before(build_actions)
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
        );
    }
    session.install(app);
    app.add_systems(FixedPostUpdate, look_for_models.before(report));
}

/// A trace only counts as rendered once a tower has shown its model.
fn look_for_models(mut session: ResMut<Session>, models: Query<(), (With<Tower>, With<Rig>)>) {
    session.rig_seen |= !models.is_empty();
}
