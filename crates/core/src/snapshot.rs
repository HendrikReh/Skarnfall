//! Shared stable state projection. Only used in tests and explicit development traces.
use crate::{
    bugs::Bug,
    combat::{Missile, Shell, Strike, Tower},
    run::Run,
};
use bevy::{ecs::system::SystemParam, prelude::*};
use rand::Rng;
use serde_json::{Value, json};

#[derive(SystemParam)]
pub struct Snapshot<'w, 's> {
    run: Res<'w, Run>,
    towers: Query<'w, 's, &'static Tower>,
    bugs: Query<'w, 's, (&'static Bug, &'static Transform)>,
    missiles: Query<'w, 's, (&'static Missile, &'static Transform)>,
    shells: Query<'w, 's, &'static Shell>,
    strikes: Query<'w, 's, (&'static Strike, &'static Transform)>,
}

fn sorted(values: impl Iterator<Item = Value>) -> Vec<Value> {
    let mut result: Vec<_> = values.collect();
    result.sort_by_cached_key(Value::to_string);
    result
}

impl Snapshot<'_, '_> {
    pub fn state(&self) -> Value {
        let run = &self.run;
        let order = |entity| self.bugs.get(entity).ok().map(|(bug, _)| bug.order);
        let cell = |entity| {
            self.towers
                .get(entity)
                .ok()
                .map(|tower| tower.cell.to_array())
        };
        let towers: serde_json::Map<_, _> = self
            .towers
            .iter()
            .map(|t| (format!("{},{}", t.cell.x, t.cell.y), t.snapshot(order)))
            .collect();
        let bugs: serde_json::Map<_, _> = self
            .bugs
            .iter()
            .map(|(b, t)| {
                (
                    b.order.to_string(),
                    json!({
                        "kind": b.def().model, "hp": b.hp, "max_hp": b.max_hp, "lane": b.lane,
                        "dist": b.dist, "remaining": b.remaining, "at": t.translation.to_array(),
                        "offset": b.offset, "velocity": b.vel.to_array(), "under": b.under,
                        "slow": b.slow, "snag": b.snag, "caught": b.caught.and_then(cell),
                        "age": b.age, "climb": b.climb, "special": b.special,
                    }),
                )
            })
            .collect();
        let queue: Vec<_> = run
            .queue
            .iter()
            .map(|s| {
                json!({
                    "kind": s.group.kind.def().model, "lane": s.group.lane, "left": s.left,
                    "gap": s.group.gap, "timer": s.timer,
                })
            })
            .collect();
        json!({
            "run": {
                "phase": format!("{:?}", run.phase), "wave": run.wave, "endless": run.endless,
                "time": run.time, "ore": run.ore, "beacon": run.beacon, "earned": run.earned,
                "kills": run.kills, "overclock": run.overclock, "overclock_cd": run.overclock_cd,
                "strike_cd": run.strike_cd, "next_spawn": run.next_spawn,
                "next_draw": run.spawn_rng.clone().random::<u64>(),
            },
            "queue": queue, "towers": towers, "bugs": bugs,
            "missiles": sorted(self.missiles.iter().map(|(m,t)| m.snapshot(t.translation, cell, order))),
            "shells": sorted(self.shells.iter().map(|s| s.snapshot(cell))),
            "strikes": sorted(self.strikes.iter().map(|(s,t)| s.snapshot(t.translation))),
        })
    }
}
