//! Diagnostic state for replay comparisons. Resolve ECS references at the boundary.
use super::*;
use rand::Rng;
use serde_json::{Value, json};

impl Tower {
    pub(crate) fn snapshot(&self, order: impl Fn(Entity) -> Option<u64>) -> Value {
        json!({
            "kind": self.def().model, "level": self.level, "aim": format!("{:?}", self.aim),
            "spent": self.spent, "kills": self.kills, "dealt": self.dealt,
            "cooldown": self.cd, "born": self.born, "barrel": self.barrel,
            "target": self.target.and_then(order), "yaw": self.orientation.yaw,
            "pitch": self.orientation.pitch, "recoil": self.recoil,
            "armed": self.armed, "relay": self.relay, "held": self.held,
            "next_launch": self.missiles.clone().map(|mut r| r.random::<u64>()),
        })
    }
}

impl Missile {
    pub(crate) fn snapshot(
        &self,
        at: Vec3,
        cell: impl Fn(Entity) -> Option<[i32; 2]>,
        order: impl Fn(Entity) -> Option<u64>,
    ) -> Value {
        json!({"source": cell(self.source), "target": order(self.target),
            "at": at.to_array(), "last": self.last.to_array(), "velocity": self.vel.to_array(),
            "age": self.age, "damage": self.damage, "splash": self.splash, "pierce": self.pierce})
    }
}

impl Shell {
    pub(crate) fn snapshot(&self, cell: impl Fn(Entity) -> Option<[i32; 2]>) -> Value {
        json!({"source": cell(self.source), "from": self.from.to_array(), "to": self.to.to_array(),
            "progress": self.t, "duration": self.dur, "damage": self.damage, "splash": self.splash, "pierce": self.pierce})
    }
}

impl Strike {
    pub(crate) fn snapshot(&self, at: Vec3) -> Value {
        json!({"at": at.to_array(), "elapsed": self.t, "tick": self.tick})
    }
}
