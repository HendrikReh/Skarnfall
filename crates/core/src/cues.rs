//! What the rules tell a host: things to see, hear and say, results to keep and orders that were carried out.
//! No rule reads any of it back, so a host may ignore whatever it has no use for.

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::{
    data::{BugKind, Difficulty},
    run::Action,
};

/// The colours of blood, fire and dust.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Glow {
    Cyan,
    Amber,
    Violet,
    Rose,
    Green,
    Sulphur,
    Fire,
    Tracer,
    Arc,
    Lance,
    Frost,
    Shell,
    Smoke,
    Dust,
}

impl Glow {
    pub fn of(k: BugKind) -> Self {
        match k {
            BugKind::Nib => Self::Cyan,
            BugKind::Drudge | BugKind::Brooder => Self::Amber,
            BugKind::Veil => Self::Violet,
            BugKind::Chorister | BugKind::Cathedral => Self::Rose,
            BugKind::Bulwark => Self::Green,
            BugKind::Sexton => Self::Sulphur,
        }
    }
}

/// Where an effect starts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Origin {
    Point(Vec3),
    /// The barrel of a tower. Where that is depends on its model; `rest` serves until there is one.
    Muzzle {
        tower: Entity,
        barrel: usize,
        rest: Vec3,
    },
}

impl From<Vec3> for Origin {
    fn from(p: Vec3) -> Self {
        Self::Point(p)
    }
}

#[derive(Message, Clone, Copy, PartialEq, Debug)]
pub enum Effect {
    /// Chips flying outward and falling.
    Burst {
        at: Vec3,
        glow: Glow,
        count: usize,
        speed: f32,
    },
    Smoke {
        at: Vec3,
        count: usize,
        size: f32,
        glow: Glow,
    },
    /// Earth thrown up in a column.
    Spout {
        at: Vec3,
        count: usize,
        power: f32,
    },
    Shock {
        at: Vec3,
        radius: f32,
        glow: Glow,
    },
    Blast {
        at: Vec3,
        radius: f32,
    },
    Stain {
        at: Vec3,
        radius: f32,
    },
    Beam {
        from: Origin,
        to: Vec3,
        width: f32,
        life: f32,
        glow: Glow,
    },
    /// One of three rifles; nobody aims at quite the same spot.
    Rifle {
        from: Origin,
        to: Vec3,
    },
    Lightning {
        from: Origin,
        to: Vec3,
    },
    /// Cold mist blown at a target.
    Frost {
        from: Origin,
        to: Vec3,
    },
    Ball {
        at: Origin,
        radius: f32,
        life: f32,
        glow: Glow,
    },
    Light {
        at: Origin,
        color: Color,
        power: f32,
        life: f32,
    },
    /// A creature drags its feet through wire. Sent on every tick of it.
    Scuff {
        at: Vec3,
    },
    /// Smoke behind a missile on its way. Sent on every tick of its flight.
    Trail {
        at: Vec3,
        vel: Vec3,
    },
    /// The ground shakes harder, up to a limit.
    Shake {
        by: f32,
        limit: f32,
    },
    /// The ground shakes at least this hard.
    Tremor(f32),
}

/// Asks the host for effects.
#[derive(SystemParam)]
pub struct Effects<'w>(MessageWriter<'w, Effect>);

impl Effects<'_> {
    pub fn burst(&mut self, at: Vec3, glow: Glow, count: usize, speed: f32) {
        self.0.write(Effect::Burst {
            at,
            glow,
            count,
            speed,
        });
    }
    pub fn smoke(&mut self, at: Vec3, count: usize, size: f32, glow: Glow) {
        self.0.write(Effect::Smoke {
            at,
            count,
            size,
            glow,
        });
    }
    pub fn spout(&mut self, at: Vec3, count: usize, power: f32) {
        self.0.write(Effect::Spout { at, count, power });
    }
    pub fn shock(&mut self, at: Vec3, radius: f32, glow: Glow) {
        self.0.write(Effect::Shock { at, radius, glow });
    }
    pub fn blast(&mut self, at: Vec3, radius: f32) {
        self.0.write(Effect::Blast { at, radius });
    }
    pub fn stain(&mut self, at: Vec3, radius: f32) {
        self.0.write(Effect::Stain { at, radius });
    }
    pub fn beam(&mut self, from: impl Into<Origin>, to: Vec3, width: f32, life: f32, glow: Glow) {
        self.0.write(Effect::Beam {
            from: from.into(),
            to,
            width,
            life,
            glow,
        });
    }
    pub fn rifle(&mut self, from: impl Into<Origin>, to: Vec3) {
        self.0.write(Effect::Rifle {
            from: from.into(),
            to,
        });
    }
    pub fn lightning(&mut self, from: impl Into<Origin>, to: Vec3) {
        self.0.write(Effect::Lightning {
            from: from.into(),
            to,
        });
    }
    pub fn frost(&mut self, from: impl Into<Origin>, to: Vec3) {
        self.0.write(Effect::Frost {
            from: from.into(),
            to,
        });
    }
    pub fn ball(&mut self, at: impl Into<Origin>, radius: f32, life: f32, glow: Glow) {
        self.0.write(Effect::Ball {
            at: at.into(),
            radius,
            life,
            glow,
        });
    }
    pub fn light(&mut self, at: impl Into<Origin>, color: Color, power: f32, life: f32) {
        self.0.write(Effect::Light {
            at: at.into(),
            color,
            power,
            life,
        });
    }
    pub fn scuff(&mut self, at: Vec3) {
        self.0.write(Effect::Scuff { at });
    }
    pub fn trail(&mut self, at: Vec3, vel: Vec3) {
        self.0.write(Effect::Trail { at, vel });
    }
    pub fn shake(&mut self, by: f32, limit: f32) {
        self.0.write(Effect::Shake { by, limit });
    }
    pub fn tremor(&mut self, strength: f32) {
        self.0.write(Effect::Tremor(strength));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sound {
    Rifle,
    Cannon,
    Mortar,
    Blast,
    Pop,
    Zap,
    Cryo,
    Lance,
    Missile,
    Squish,
    BigDeath,
    Breach,
    Dig,
    Mine,
    Wire,
    Roar,
    Choir,
    Alarm,
    Horn,
    WaveClear,
    Build,
    Upgrade,
    Sell,
    Click,
    Deny,
    StrikeCharge,
    StrikeFire,
    Overclock,
    Victory,
    Defeat,
}

#[derive(Message, Clone, Copy, PartialEq, Debug)]
pub struct Sfx {
    pub sound: Sound,
    /// `None` for the interface, which is equally loud everywhere.
    pub at: Option<Vec3>,
}

impl Sfx {
    pub fn ui(sound: Sound) -> Self {
        Self { sound, at: None }
    }
    pub fn at(sound: Sound, p: Vec3) -> Self {
        Self { sound, at: Some(p) }
    }
}

/// Asks for a line from `LINES`. It cuts off the one before, so voices never pile up.
#[derive(Message, Clone, PartialEq, Debug)]
pub struct Say {
    pub line: String,
    /// Seconds until the voice starts. The words are on screen at once.
    pub after: f32,
}

impl Say {
    pub fn soon(line: impl Into<String>) -> Self {
        Self {
            line: line.into(),
            after: 0.8,
        }
    }
    /// The siren in the horn is loud for almost three and a half seconds.
    pub fn after_horn(line: impl Into<String>) -> Self {
        Self {
            line: line.into(),
            after: 2.8,
        }
    }
}

/// What a player has held out for. The host knows the earlier results and keeps the better one.
#[derive(Message, Clone, Copy, PartialEq, Debug)]
pub struct Held {
    pub map: usize,
    pub difficulty: Difficulty,
    pub feat: Feat,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Feat {
    /// All authored waves, with this many marks.
    Marks(u8),
    /// This many waves, the endless ones included.
    Waves(usize),
}

/// An order that was valid and has been carried out.
#[derive(Message, Clone, Copy, PartialEq, Debug)]
pub struct Done(pub Action);
