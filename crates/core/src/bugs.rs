//! The Skarn: spawning, walking, healing, dying.

#[cfg(test)]
mod encounters;

use bevy::prelude::*;

use crate::{
    cues::{Effects, Glow, Sfx, Sound},
    data::*,
    field::Field,
    run::{Level, Phase, Run},
};

#[derive(Component)]
pub struct Bug {
    /// Run-local spawn order, independent of cosmetic entity allocations.
    pub order: u64,
    pub kind: BugKind,
    pub hp: f32,
    pub max_hp: f32,
    pub lane: usize,
    pub dist: f32,
    pub offset: f32,
    /// Remaining slow time and strength.
    pub slow: (f32, f32),
    /// The same for barricades, which one it is, and how high it has climbed on it.
    pub snag: (f32, f32),
    pub caught: Option<Entity>,
    pub(crate) climb: f32,
    /// Heal or spawn cooldown, by kind.
    pub(crate) special: f32,
    gait: f32,
    /// `dist` and `gait` one step earlier.
    before: (f32, f32),
    pub age: f32,
    pub vel: Vec3,
    pub remaining: f32,
    /// All of it is below ground, where nothing but a mine can hurt it.
    pub under: bool,
}

impl Bug {
    pub fn new(kind: BugKind, lane: usize, dist: f32, offset: f32, hp_mult: f32) -> Self {
        let d = kind.def();
        let hp = d.hp * hp_mult;
        Self {
            kind,
            order: 0,
            hp,
            max_hp: hp,
            lane,
            dist,
            offset: if d.radius > 1.0 { offset * 0.25 } else { offset },
            slow: (0.0, 0.0),
            snag: (0.0, 0.0),
            caught: None,
            climb: 0.0,
            special: 2.0,
            gait: offset * 9.0,
            before: (dist, offset * 9.0),
            age: 0.0,
            vel: Vec3::ZERO,
            remaining: f32::MAX,
            under: false,
        }
    }
    /// Horizontal distance from `p` to the nearest part of the body; `at` is where the creature stands.
    pub fn reach(&self, field: &Field, at: Vec3, p: Vec3) -> f32 {
        if self.kind != BugKind::Sexton {
            return at.xz().distance(p.xz());
        }
        self.stretch(field, self.dist - WORM_LEN, self.dist, p)
    }
    /// The same, but only counting what is above ground. Infinite if nothing is.
    pub fn reach_open(&self, field: &Field, at: Vec3, p: Vec3) -> f32 {
        if self.kind != BugKind::Sexton {
            return at.xz().distance(p.xz());
        }
        exposed(&field.open[self.lane], self.dist - WORM_LEN, self.dist).map_or(f32::MAX, |(a, b)| self.stretch(field, a, b, p))
    }
    fn stretch(&self, field: &Field, a: f32, b: f32, p: Vec3) -> f32 {
        let lane = &field.lanes[self.lane];
        (0..=8).map(|k| lane.sample_past(a + (b - a) * k as f32 / 8.0).0.xz().distance(p.xz())).fold(f32::MAX, f32::min)
    }
    /// `dist` and `gait` on the way from the last step but one (0) to the last (1), to draw it with.
    pub fn drawn(&self, blend: f32) -> (f32, f32) {
        (self.before.0.lerp(self.dist, blend), self.before.1.lerp(self.gait, blend))
    }
    /// What cold and wire leave of its speed.
    pub fn pace(&self) -> f32 {
        let left = |(time, strength): (f32, f32)| if time > 0.0 { 1.0 - strength } else { 1.0 };
        (left(self.slow) * left(self.snag)).max(MIN_PACE)
    }
    pub fn def(&self) -> &'static BugDef {
        self.kind.def()
    }
    pub fn hurt(&mut self, amount: f32, pierce: f32) -> f32 {
        // Armour shaves a flat amount off each hit, but something always gets through.
        let dealt = (amount - self.def().armor * (1.0 - pierce)).max(amount * 0.15).min(self.hp);
        self.hp -= dealt;
        dealt
    }
}

/// Marks a Sexton. It also keeps Sextons apart from the others in memory, and with that the order in which
/// creatures are visited. Damage is added up in this order, so recorded battles depend on it.
#[derive(Component)]
pub struct Burrower;

/// Centre of mass, where weapons aim.
pub fn aim_point(b: &Bug, t: &Transform) -> Vec3 {
    t.translation + Vec3::Y * b.def().height * if b.def().flying { 0.0 } else { 0.5 }
}

pub fn spawn_bug(commands: &mut Commands, field: &Field, next: &mut u64, mut bug: Bug) {
    bug.order = *next;
    *next += 1;
    let (kind, lane, dist) = (bug.kind, bug.lane, bug.dist);
    let d = kind.def();
    let path = if d.flying { &field.air[lane] } else { &field.lanes[lane] };
    let (p, dir) = path.sample(dist);
    let mut e = commands.spawn((
        Level,
        bug,
        Transform::from_translation(p).looking_to(dir, Vec3::Y).with_scale(Vec3::splat(d.scale)),
    ));
    if kind == BugKind::Sexton {
        e.insert(Burrower);
    }
}

/// The part of a body from `tail` to `head` that is above ground.
fn exposed(open: &[(f32, f32)], tail: f32, head: f32) -> Option<(f32, f32)> {
    open.iter().map(|&(a, b)| (tail.max(a), head.min(b))).filter(|(a, b)| b > a).max_by(|x, y| (x.1 - x.0).total_cmp(&(y.1 - y.0)))
}

#[allow(clippy::too_many_arguments)]
pub fn move_bugs(
    time: Res<Time>,
    mut commands: Commands,
    field: Res<Field>,
    mut run: ResMut<Run>,
    mut bugs: Query<(Entity, &mut Bug, &mut Transform)>,
    mut sfx: MessageWriter<Sfx>,
    mut fx: Effects,
) {
    let dt = time.delta_secs();
    if dt == 0.0 {
        return;
    }
    for (e, mut b, mut t) in &mut bugs {
        let d = b.def();
        let v = d.speed * b.pace();
        b.before = (b.dist, b.gait);
        b.slow.0 -= dt;
        b.snag.0 -= dt;
        b.age += dt;
        b.dist += v * dt;
        b.gait += v * dt * 5.2 / d.scale.max(d.radius);
        let path = if d.flying { &field.air[b.lane] } else { &field.lanes[b.lane] };
        let (p, dir) = path.sample(b.dist);
        b.vel = dir * v;
        b.remaining = path.len - b.dist;
        let side = Vec3::new(-dir.z, 0.0, dir.x);
        // Climb out of the burrow, then settle onto the road.
        let rise = (b.age * 1.4).min(1.0);
        let y = if d.flying { 2.7 + (b.age * 1.9 + b.offset * 7.0).sin() * 0.22 } else { field.road_level(p) - (1.0 - rise) * d.height * 0.8 };
        // Over the barricade, not through it.
        let up = if b.caught.is_some() { 0.42 } else { 0.0 };
        b.climb += (up - b.climb) * (1.0 - (-dt * 5.0).exp());
        t.translation = p + side * b.offset + Vec3::Y * (y + b.climb);
        let mut dir = dir;
        if b.kind == BugKind::Sexton {
            // Stand where the body shows, so that weapons, bars and stains go there; or at its middle.
            let seen = exposed(&field.open[b.lane], b.dist - WORM_LEN, b.dist);
            b.under = seen.is_none();
            let mid = seen.map_or(b.dist - WORM_LEN * 0.5, |(a, z)| (a + z) * 0.5);
            let (p, heading) = field.floor(b.lane, mid);
            t.translation = p;
            dir = heading;
        }
        let want = Transform::default().looking_to(dir, Vec3::Y).rotation;
        t.rotation = t.rotation.slerp(want, 1.0 - (-dt * 7.0).exp());

        if b.dist >= path.len - d.radius * 0.6 {
            commands.entity(e).despawn();
            fx.burst(t.translation + Vec3::Y * 0.6, Glow::Fire, 14, 5.0);
            fx.shock(t.translation, 2.6, Glow::Fire);
            if run.demo {
                continue;
            }
            run.beacon = (run.beacon - d.bite).max(0);
            fx.shake(0.35 + d.bite as f32 * 0.06, 1.0);
            sfx.write(Sfx::ui(Sound::Alarm));
            if run.beacon == 0 && !run.over() {
                run.phase = Phase::Lost;
                sfx.write(Sfx::ui(Sound::Defeat));
            }
        }
    }
}

/// Choristers heal their neighbours; the Cathedral keeps giving birth.
pub fn bug_specials(time: Res<Time>, mut commands: Commands, field: Res<Field>, mut run: ResMut<Run>, mut bugs: Query<(&mut Bug, &Transform)>, mut sfx: MessageWriter<Sfx>, mut fx: Effects) {
    let dt = time.delta_secs();
    let mut songs = vec![];
    for (mut b, t) in &mut bugs {
        b.special -= dt;
        if b.special > 0.0 {
            continue;
        }
        match b.kind {
            BugKind::Chorister => {
                b.special = 2.2;
                songs.push(t.translation);
            }
            BugKind::Cathedral => {
                b.special = 5.5;
                let hp = run.hp_mult(run.wave.saturating_sub(1)) * 0.8;
                for k in 0..4 {
                    let kind = if k == 0 { BugKind::Drudge } else { BugKind::Nib };
                    spawn_bug(&mut commands, &field, &mut run.next_spawn, Bug::new(kind, b.lane, b.dist + 0.8 + k as f32 * 0.3, (k as f32 - 1.5) * 0.4, hp));
                }
                sfx.write(Sfx::at(Sound::Roar, t.translation));
                fx.shock(t.translation, 3.4, Glow::Rose);
            }
            _ => b.special = f32::MAX,
        }
    }
    for s in songs {
        fx.shock(s, 4.6, Glow::Rose);
        sfx.write(Sfx::at(Sound::Choir, s));
        for (mut b, t) in &mut bugs {
            if t.translation.distance(s) < 4.6 && b.kind != BugKind::Cathedral {
                b.hp = (b.hp + b.max_hp * 0.13).min(b.max_hp);
            }
        }
    }
}

/// Out of the fight. The body stays for a moment, for a host to show how it falls.
#[derive(Component)]
pub struct Dying {
    /// Seconds since the last blow.
    pub t: f32,
    pub flying: bool,
}

const DYING_TIME: f32 = 1.7;

pub fn reap(mut commands: Commands, field: Res<Field>, mut run: ResMut<Run>, bugs: Query<(Entity, &Bug, &Transform)>, mut sfx: MessageWriter<Sfx>, mut fx: Effects) {
    for (e, b, t) in &bugs {
        if b.hp > 0.0 {
            continue;
        }
        let d = b.def();
        run.kills += 1;
        if !run.demo {
            run.ore += d.bounty;
            run.earned += d.bounty;
        }
        let p = aim_point(b, t);
        let glow = Glow::of(b.kind);
        let big = d.radius > 1.0;
        fx.burst(p, glow, if big { 26 } else { 9 }, if big { 7.0 } else { 4.2 });
        fx.burst(p, Glow::Shell, if big { 18 } else { 5 }, if big { 6.0 } else { 3.6 });
        if !d.flying {
            fx.stain(t.translation, d.radius * 1.25);
        }
        sfx.write(Sfx::at(if big { Sound::BigDeath } else { Sound::Squish }, p));
        if b.kind == BugKind::Brooder {
            let hp = b.max_hp / d.hp;
            for k in 0..5 {
                spawn_bug(&mut commands, &field, &mut run.next_spawn, Bug::new(BugKind::Nib, b.lane, b.dist - 0.5 + k as f32 * 0.28, (k as f32 - 2.0) * 0.32, hp));
            }
        }
        if b.kind == BugKind::Cathedral {
            fx.blast(p, 4.5);
            fx.shake(1.0, 1.0);
        }
        commands.entity(e).remove::<Bug>().insert(Dying { t: 0.0, flying: d.flying });
    }
}

pub fn dying(time: Res<Time>, mut commands: Commands, mut q: Query<(Entity, &mut Dying)>) {
    for (e, mut d) in &mut q {
        d.t += time.delta_secs();
        if d.t > DYING_TIME {
            commands.entity(e).despawn();
        }
    }
}
