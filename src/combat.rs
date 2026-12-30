//! Towers, projectiles, damage and the orbital strike.

#[cfg(test)]
mod encounters;

mod aiming;
#[cfg(any(test, feature = "developer"))]
mod snapshot;

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use rand::{Rng, SeedableRng, rngs::SmallRng};

use crate::{
    audio::{Sfx, Sound},
    bugs::{Bug, aim_point},
    data::*,
    fx::{Fx, Glow},
    game::{Level, Models, Run},
    motion::Motion,
    rig::Rig,
    world::{CameraRig, Field},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Aim {
    #[default]
    First,
    Strongest,
    Closest,
    Last,
}

impl Aim {
    pub fn name(self) -> &'static str {
        match self {
            Self::First => "First in line",
            Self::Strongest => "Strongest",
            Self::Closest => "Closest",
            Self::Last => "Last in line",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::First => Self::Strongest,
            Self::Strongest => Self::Closest,
            Self::Closest => Self::Last,
            Self::Last => Self::First,
        }
    }
}

#[derive(Component)]
#[require(Motion)]
pub struct Tower {
    pub kind: TowerKind,
    pub cell: IVec2,
    /// 0-based.
    pub level: usize,
    pub aim: Aim,
    pub spent: u32,
    pub kills: u32,
    pub dealt: f32,
    orientation: aiming::Orientation,
    cd: f32,
    barrel: usize,
    // Each battery has its own sequence, so unrelated towers can fire in any order.
    missiles: Option<SmallRng>,
    recoil: f32,
    target: Option<Entity>,
    pub born: f32,
    /// Minefield: which mines are live, one bit each, and progress on the next one.
    pub armed: u8,
    relay: f32,
    /// Barricade: creatures it has held back, and how hard they are shaking it.
    pub held: u32,
    busy: f32,
}

impl Tower {
    pub fn new(kind: TowerKind, cell: IVec2) -> Self {
        Self { kind, cell, level: 0, aim: default(), spent: kind.def().cost[0], kills: 0, dealt: 0.0, orientation: default(), cd: 0.3, barrel: 0, missiles: None, recoil: 0.0, target: None, born: 0.0, armed: 0xff, relay: 0.0, held: 0, busy: 0.0 }
    }
    pub fn def(&self) -> &'static TowerDef {
        self.kind.def()
    }
    pub fn range(&self) -> f32 {
        self.def().range[self.level]
    }
    pub fn refund(&self) -> u32 {
        (self.spent as f32 * SELL_REFUND) as u32
    }
    pub fn upgrade_cost(&self) -> Option<u32> {
        self.def().cost.get(self.level + 1).copied()
    }
}

#[derive(Message, Clone, Copy)]
pub struct Hit {
    pub target: Entity,
    pub amount: f32,
    pub pierce: f32,
    pub slow: f32,
    pub source: Option<Entity>,
    /// Mines reach what is underground. Nothing else does.
    pub mine: bool,
}

pub fn apply_hits(mut hits: MessageReader<Hit>, mut bugs: Query<&mut Bug>, mut towers: Query<&mut Tower>) {
    for h in hits.read() {
        let Ok(mut b) = bugs.get_mut(h.target) else { continue };
        if b.hp <= 0.0 || (b.under && !h.mine) {
            continue;
        }
        if h.slow > 0.0 {
            // The Cathedral shrugs off most of the cold.
            let s = if b.kind == BugKind::Cathedral { h.slow * 0.4 } else { h.slow };
            b.slow = (0.7, if b.slow.0 > 0.0 { b.slow.1.max(s) } else { s });
        }
        let dealt = b.hurt(h.amount, h.pierce);
        if let Some(Ok(mut t)) = h.source.map(|s| towers.get_mut(s)) {
            t.dealt += dealt;
            t.kills += (b.hp <= 0.0) as u32;
        }
    }
}

struct Mark {
    order: u64,
    e: Entity,
    p: Vec3,
    vel: Vec3,
    remaining: f32,
    hp: f32,
    flying: bool,
    radius: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn towers_fire(
    time: Res<Time>,
    mut commands: Commands,
    run: Res<Run>,
    models: Res<Models>,
    field: Res<Field>,
    bugs: Query<(Entity, &Bug, &Transform), Without<Tower>>,
    mut towers: Query<(Entity, &mut Tower, Option<&Rig>, &mut Transform)>,
    mut joints: Query<&mut Transform, (Without<Tower>, Without<Bug>)>,
    globals: Query<&GlobalTransform>,
    mut hits: MessageWriter<Hit>,
    mut sfx: MessageWriter<Sfx>,
    mut shake: ResMut<CameraRig>,
    mut fx: Fx,
) {
    let dt = time.delta_secs();
    if dt == 0.0 {
        return;
    }
    let mut rng = rand::rng();
    let marks: Vec<Mark> = bugs
        .iter()
        .filter(|(_, b, _)| b.hp > 0.0 && !b.under)
        .map(|(e, b, t)| Mark { order: b.order, e, p: aim_point(b, t), vel: b.vel, remaining: b.remaining, hp: b.hp, flying: b.def().flying, radius: b.def().radius })
        .collect();

    let empty = Rig::default();
    // Model attachment can move entities between archetypes. Resolve hits in cell order.
    for (te, mut tw, rig, mut root) in towers.iter_mut().sort_unstable_by_key::<&Tower, _>(|t| t.cell.to_array()) {
        let rig = rig.unwrap_or(&empty);
        let (d, lv) = (tw.def(), tw.level);
        let pos = root.translation;

        // Pop into place when built or upgraded.
        tw.born += dt;
        let k = (tw.born / 0.35).min(1.0);
        root.scale = Vec3::splat(if k < 1.0 { 1.0 + (k * PI).sin() * 0.16 - (1.0 - k).powi(3) * 0.8 } else { 1.0 });

        if d.kind == TowerKind::Barricade {
            continue;
        }
        let range = tw.range();
        let rush = if run.overclock > 0.0 { 1.6 } else { 1.0 };
        if d.kind == TowerKind::Minefield {
            tw.cd -= dt;
            let live: Vec<usize> = (0..MINES[lv]).filter(|i| tw.armed & (1 << i) != 0).collect();
            if live.len() == MINES[lv] {
                tw.relay = 0.0;
            } else {
                tw.relay += dt * rush * d.rate[lv];
                if tw.relay >= 1.0 {
                    tw.relay = 0.0;
                    let next = (0..MINES[lv]).find(|i| !live.contains(i)).unwrap_or(0);
                    tw.armed |= 1 << next;
                }
            }
            if tw.cd > 0.0 || tw.born < 0.5 || live.is_empty() {
                continue;
            }
            let walkers = || bugs.iter().filter(|(_, b, _)| b.hp > 0.0 && !b.def().flying);
            let Some((_, b, t)) = walkers()
                .filter(|(_, b, t)| b.reach(&field, t.translation, pos) < range + b.def().radius * 0.5)
                .min_by_key(|(_, b, _)| b.order) else { continue };
            // The live mine closest to whoever stepped in.
            let place = |i: usize| pos + aiming::MINE_OFFSETS[i];
            let Some((i, p)) = live.iter().map(|&i| (i, place(i))).min_by(|x, y| b.reach(&field, t.translation, x.1).total_cmp(&b.reach(&field, t.translation, y.1))) else { continue };
            tw.armed &= !(1 << i);
            tw.cd = MINE_GAP;
            for (e, b, t) in walkers() {
                let dist = b.reach(&field, t.translation, p) - b.def().radius * 0.5;
                if dist < d.splash {
                    let fall = 1.0 - 0.5 * (dist / d.splash).max(0.0);
                    hits.write(Hit { target: e, amount: d.damage[lv] * fall, pierce: d.pierce, slow: 0.0, source: Some(te), mine: true });
                }
            }
            fx.blast(p, 1.25);
            fx.spout(p, 16, 8.0);
            shake.shake = (shake.shake + 0.09).min(0.5);
            sfx.write(Sfx::at(Sound::Mine, p));
            continue;
        }
        let ok = |m: &Mark| {
            let dist = m.p.xz().distance(pos.xz());
            (if m.flying { d.air } else { d.ground }) && dist <= range + m.radius * 0.5 && dist >= d.min_range
        };
        let score = |m: &Mark| match tw.aim {
            Aim::First => -m.remaining,
            Aim::Last => m.remaining,
            Aim::Strongest => m.hp - m.remaining * 0.001,
            Aim::Closest => -m.p.xz().distance(pos.xz()),
        };
        // Skyhooks look at the sky first.
        let score = |m: &Mark| score(m) + if d.kind == TowerKind::Skyhook && m.flying { 1e6 } else { 0.0 };
        let target = marks.iter().filter(|m| ok(m)).max_by(|a, b| score(a).total_cmp(&score(b)).then_with(|| b.order.cmp(&a.order)));
        tw.target = target.map(|m| m.e);

        tw.cd -= dt * rush;
        tw.recoil = (tw.recoil - dt * 5.0).max(0.0);
        if let Some(s) = rig.spin
            && let Ok(mut j) = joints.get_mut(s)
        {
            j.rotate_y(dt * if target.is_some() { 5.0 } else { 0.9 });
        }

        let on_target = tw.track(pos, target, run.time, dt, rush);
        for (i, y) in rig.yaw.iter().take(3).enumerate() {
            if let Ok(mut j) = joints.get_mut(*y) {
                j.rotation = Quat::from_rotation_y(tw.orientation.yaw[i]);
            }
        }
        if let Some(p) = rig.pitch && let Ok(mut j) = joints.get_mut(p) {
            j.rotation = Quat::from_rotation_x(tw.orientation.pitch);
        }

        let Some(m) = target else {
            tw.cd = tw.cd.max(0.0);
            continue;
        };
        if tw.cd > 0.0 || !on_target {
            continue;
        }
        tw.cd = (tw.cd + 1.0 / d.rate[lv]).max(0.0);
        tw.recoil = 1.0;
        let muzzle = |i: usize| -> Vec3 {
            let n = rig.muzzles.len().max(1);
            rig.muzzles.get(i % n).and_then(|e| globals.get(*e).ok()).map_or(pos + Vec3::Y, |g| g.translation())
        };
        let hit = |target: Entity, amount: f32, slow: f32| Hit { target, amount, pierce: d.pierce, slow, source: Some(te), mine: false };
        let dmg = d.damage[lv];
        match d.kind {
            TowerKind::Minefield | TowerKind::Barricade => {}
            TowerKind::Muster => {
                for i in 0..3 {
                    let a = muzzle(i);
                    let b = m.p + Vec3::new(rng.random_range(-0.2..0.2), rng.random_range(-0.15..0.15), rng.random_range(-0.2..0.2));
                    fx.beam(a, b, 0.035, 0.07, Glow::Tracer);
                    fx.ball(a, 0.07, 0.05, Glow::Tracer);
                    hits.write(hit(m.e, dmg, 0.0));
                }
                fx.burst(m.p, Glow::Tracer, 2, 2.5);
                sfx.write(Sfx::at(Sound::Rifle, pos));
            }
            TowerKind::Autocannon => {
                tw.barrel += 1;
                let a = muzzle(tw.barrel);
                fx.beam(a, m.p, 0.055, 0.06, Glow::Tracer);
                fx.ball(a, 0.15, 0.05, Glow::Fire);
                if tw.barrel % 3 == 0 {
                    fx.light(a, Color::srgb(1.0, 0.7, 0.3), 90_000.0, 0.07);
                }
                fx.burst(m.p, Glow::Tracer, 1, 3.0);
                hits.write(hit(m.e, dmg, 0.0));
                sfx.write(Sfx::at(Sound::Cannon, pos));
            }
            TowerKind::Mortar => {
                let a = tw.launch_point(pos, 0);
                let to = (m.p + m.vel * lead(d.kind, pos, m)) * vec3(1.0, 0.0, 1.0) + Vec3::Y * (field.road_level(m.p) + 0.1);
                commands.spawn((
                    Level,
                    Shell { from: a, to, t: 0.0, dur: flight(pos, m.p), damage: dmg, splash: d.splash + lv as f32 * 0.25, pierce: d.pierce, source: te },
                    models.scene("shell"),
                    Transform::from_translation(a).with_scale(Vec3::splat(1.5)),
                ));
                fx.ball(a, 0.32, 0.09, Glow::Fire);
                fx.smoke(a, 4, 0.35, Glow::Smoke);
                fx.light(a, Color::srgb(1.0, 0.6, 0.25), 260_000.0, 0.14);
                sfx.write(Sfx::at(Sound::Mortar, pos));
            }
            TowerKind::Cryo => {
                let a = muzzle(0);
                let dir = (m.p - a).normalize_or_zero();
                for _ in 0..2 {
                    let v = dir * rng.random_range(9.0..13.0) + Vec3::new(rng.random_range(-1.3..1.3), rng.random_range(-0.7..0.9), rng.random_range(-1.3..1.3));
                    fx.particle(a, v, Glow::Frost, rng.random_range(0.4..0.7), (0.14, 0.85), 0.0);
                }
                for o in marks.iter().filter(|o| ok(o) && o.p.distance(m.p) < d.splash + o.radius * 0.5) {
                    hits.write(hit(o.e, dmg, CRYO_SLOW[lv]));
                }
                sfx.write(Sfx::at(Sound::Cryo, pos));
            }
            TowerKind::Arc => {
                let mut from = muzzle(0);
                fx.ball(from, 0.34, 0.10, Glow::Arc);
                fx.light(from, Color::srgb(0.45, 0.65, 1.0), 300_000.0, 0.16);
                let mut done: Vec<Entity> = vec![];
                let mut next = Some(m);
                let mut power = dmg;
                while let Some(o) = next {
                    fx.lightning(from, o.p);
                    fx.burst(o.p, Glow::Arc, 2, 3.0);
                    hits.write(hit(o.e, power, 0.0));
                    done.push(o.e);
                    from = o.p;
                    power *= 0.84;
                    next = (done.len() < ARC_JUMPS[lv])
                        .then(|| marks.iter().filter(|c| !done.contains(&c.e) && c.p.distance(from) < 4.0).min_by(|a, b| a.p.distance(from).total_cmp(&b.p.distance(from)).then_with(|| a.order.cmp(&b.order))))
                        .flatten();
                }
                sfx.write(Sfx::at(Sound::Zap, pos));
            }
            TowerKind::Lance => {
                let a = tw.launch_point(pos, 0);
                let dir = (m.p - a).normalize_or_zero();
                let end = a + dir * range;
                // Stop the visible beam at the ground.
                let end = if dir.y < -0.01 { a + dir * ((a.y - field.road_level(m.p)) / -dir.y).min(range) } else { end };
                fx.beam(a, end, 0.30, 0.34, Glow::Lance);
                fx.beam(a, end, 0.11, 0.42, Glow::Tracer);
                fx.ball(a, 0.42, 0.16, Glow::Lance);
                fx.light(a, Color::srgb(1.0, 0.3, 0.4), 520_000.0, 0.3);
                fx.burst(m.p, Glow::Lance, 12, 6.0);
                // Anyone standing along the line on the ground plane gets a share.
                let flat = dir.xz().normalize_or_zero();
                for o in &marks {
                    let r = o.p.xz() - a.xz();
                    let along = r.dot(flat);
                    let off = (r - flat * along).length();
                    if o.e == m.e || (o.flying == m.flying && along > 0.0 && along < range && off < 0.45 + o.radius * 0.6) {
                        hits.write(hit(o.e, if o.e == m.e { dmg } else { dmg * 0.6 }, 0.0));
                    }
                }
                sfx.write(Sfx::at(Sound::Lance, pos));
            }
            TowerKind::Skyhook => {
                let cell = (tw.cell.y * COLS + tw.cell.x) as u64;
                let seed = MAPS[run.map].seed.rotate_left(32) ^ cell;
                let origins = [tw.launch_point(pos, 0), tw.launch_point(pos, 1)];
                let launches = tw.missiles.get_or_insert_with(|| SmallRng::seed_from_u64(seed));
                for a in origins {
                    let out = (m.p - pos).normalize_or_zero() * 3.0 + Vec3::Y * 7.0 + Vec3::new(launches.random_range(-2.0..2.0), 0.0, launches.random_range(-2.0..2.0));
                    commands.spawn((
                        Level,
                        Missile { target: m.e, last: m.p, vel: out, age: 0.0, damage: dmg, splash: d.splash, pierce: d.pierce, source: te },
                        models.scene("missile"),
                        Transform::from_translation(a).with_scale(Vec3::splat(1.35)),
                    ));
                    fx.smoke(a, 2, 0.22, Glow::Smoke);
                }
                sfx.write(Sfx::at(Sound::Missile, pos));
            }
        }
    }
}

fn flight(from: Vec3, to: Vec3) -> f32 {
    0.75 + from.distance(to) * 0.045
}

/// Seconds ahead to aim.
fn lead(k: TowerKind, pos: Vec3, m: &Mark) -> f32 {
    if k == TowerKind::Mortar { flight(pos, m.p) } else { 0.0 }
}

#[allow(clippy::type_complexity, reason = "Bevy injects system parameters and query filters from this signature")]
pub fn show_upgrades(towers: Query<(&Tower, &Rig), Or<(Changed<Tower>, Added<Rig>)>>, mut vis: Query<&mut Visibility>) {
    for (t, rig) in &towers {
        for (i, set) in rig.upgrades.iter().enumerate() {
            let want = if t.level > i { Visibility::Inherited } else { Visibility::Hidden };
            for e in set {
                if let Ok(mut v) = vis.get_mut(*e)
                    && *v != want
                {
                    *v = want;
                }
            }
        }
    }
}

/// Everyone who climbs over a barricade is held back by the one that has the best grip on them.
#[allow(clippy::type_complexity)]
pub fn barricades(
    time: Res<Time>,
    field: Res<Field>,
    mut bugs: Query<(&mut Bug, &Transform), Without<Tower>>,
    mut towers: Query<(Entity, &mut Tower, Option<&Rig>, &Transform)>,
    mut joints: Query<&mut Transform, (Without<Tower>, Without<Bug>)>,
    mut sfx: MessageWriter<Sfx>,
    mut fx: Fx,
) {
    let dt = time.delta_secs();
    if dt == 0.0 {
        return;
    }
    let mut rng = rand::rng();
    let walls: Vec<_> = towers.iter().filter(|(_, t, ..)| t.kind == TowerKind::Barricade && t.born > 0.3).map(|(e, t, _, at)| (e, at.translation, t.level, t.range(), t.cell.to_array())).collect();
    for (mut b, at) in &mut bugs {
        if b.hp <= 0.0 || b.def().flying || walls.is_empty() {
            b.caught = None;
            continue;
        }
        let grip = walls
            .iter()
            .map(|&(e, p, level, range, cell)| (e, p, snag(level, b.kind), b.reach_open(&field, at.translation, p), range, cell))
            .filter(|w| w.2 > 0.0 && w.3 < w.4)
            .max_by(|x, y| x.2.total_cmp(&y.2).then(y.3.total_cmp(&x.3)).then_with(|| y.5.cmp(&x.5)));
        let Some((e, p, strength, ..)) = grip else {
            b.caught = None;
            continue;
        };
        b.snag = (SNAG_TIME, strength);
        let Ok((_, mut t, ..)) = towers.get_mut(e) else { continue };
        t.busy = (t.busy + dt * 6.0 * b.def().radius.max(0.4)).min(1.0);
        if b.caught != Some(e) {
            b.caught = Some(e);
            t.held += 1;
            sfx.write(Sfx::at(Sound::Wire, p));
            fx.burst(at.translation + Vec3::Y * 0.4, Glow::Tracer, 2, 2.2);
        }
        if rng.random_bool((dt as f64 * 2.5).min(1.0)) {
            let q = at.translation + Vec3::new(rng.random_range(-0.4..0.4), 0.25, rng.random_range(-0.4..0.4));
            fx.particle(q, Vec3::Y * 0.8, Glow::Dust, 0.7, (0.14, 0.45), 0.0);
        }
    }
    let now = time.elapsed_secs();
    for (_, mut t, rig, _) in &mut towers {
        if t.kind != TowerKind::Barricade {
            continue;
        }
        t.busy *= (-dt * 3.5).exp();
        let Some(rig) = rig else { continue };
        for (i, e) in rig.wires.iter().enumerate() {
            let Ok(mut j) = joints.get_mut(*e) else { continue };
            let w = now * (31.0 + i as f32 * 7.0);
            j.rotation = Quat::from_euler(EulerRot::XYZ, w.sin() * 0.16 * t.busy, (w * 0.7).sin() * 0.03 * t.busy, (w * 0.83).cos() * 0.04 * t.busy);
        }
    }
}

/// Spent mines disappear until the garrison has put new ones down.
pub fn show_mines(time: Res<Time>, towers: Query<(&Tower, &Rig)>, mut joints: Query<&mut Transform, Without<Tower>>) {
    let k = 1.0 - (-time.delta_secs() * 9.0).exp();
    for (t, rig) in towers.iter().filter(|(t, _)| t.kind == TowerKind::Minefield) {
        for (i, e) in rig.mines.iter().enumerate() {
            let Ok(mut j) = joints.get_mut(*e) else { continue };
            let live = i < MINES[t.level] && t.armed & (1 << i) != 0;
            j.scale = if live { j.scale.lerp(Vec3::ONE, k) } else { Vec3::splat(0.001) };
        }
    }
}

// ---------------------------------------------------------------- projectiles

#[derive(Component)]
#[require(Motion)]
pub struct Shell {
    from: Vec3,
    to: Vec3,
    t: f32,
    dur: f32,
    damage: f32,
    splash: f32,
    pierce: f32,
    source: Entity,
}

#[derive(Component)]
#[require(Motion)]
pub struct Missile {
    target: Entity,
    last: Vec3,
    vel: Vec3,
    age: f32,
    damage: f32,
    splash: f32,
    pierce: f32,
    source: Entity,
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn projectiles(
    time: Res<Time>,
    mut commands: Commands,
    mut shells: Query<(Entity, &mut Shell, &mut Transform), (Without<Bug>, Without<Missile>)>,
    mut missiles: Query<(Entity, &mut Missile, &mut Transform), (Without<Bug>, Without<Shell>)>,
    bugs: Query<(Entity, &Bug, &Transform)>,
    mut hits: MessageWriter<Hit>,
    mut sfx: MessageWriter<Sfx>,
    mut rig: ResMut<CameraRig>,
    mut fx: Fx,
) {
    let dt = time.delta_secs();
    if dt == 0.0 {
        return;
    }
    for (e, mut s, mut t) in &mut shells {
        s.t += dt / s.dur;
        if s.t >= 1.0 {
            commands.entity(e).despawn();
            for (o, b, bt) in &bugs {
                let dist = bt.translation.xz().distance(s.to.xz()) - b.def().radius * 0.5;
                if !b.def().flying && dist < s.splash {
                    let fall = 1.0 - 0.5 * (dist / s.splash).max(0.0);
                    hits.write(Hit { target: o, amount: s.damage * fall, pierce: s.pierce, slow: 0.0, source: Some(s.source), mine: false });
                }
            }
            fx.blast(s.to, s.splash);
            fx.smoke(s.to, 4, 0.7, Glow::Dust);
            rig.shake = (rig.shake + 0.10).min(0.5);
            sfx.write(Sfx::at(Sound::Blast, s.to));
            continue;
        }
        let arc = s.from.distance(s.to) * 0.42 + 1.5;
        let at = |k: f32| s.from.lerp(s.to, k) + Vec3::Y * (4.0 * arc * k * (1.0 - k));
        let p = at(s.t);
        t.look_to(at((s.t + 0.02).min(1.02)) - p, Vec3::Y);
        t.translation = p;
    }
    let mut rng = rand::rng();
    for (e, mut m, mut t) in &mut missiles {
        m.age += dt;
        // A target that dives leaves the missile with the place where it was last seen.
        if let Some((_, b, bt)) = bugs.get(m.target).ok().filter(|(_, b, _)| !b.under) {
            m.last = aim_point(b, bt);
        }
        let to = m.last - t.translation;
        if to.length() < 0.55 || m.age > 5.0 {
            commands.entity(e).despawn();
            let p = t.translation;
            for (o, b, bt) in &bugs {
                if aim_point(b, bt).distance(p) < m.splash + b.def().radius * 0.6 {
                    let k = if b.def().flying { SKYHOOK_AIR_BONUS } else { 1.0 };
                    hits.write(Hit { target: o, amount: m.damage * k, pierce: m.pierce, slow: 0.0, source: Some(m.source), mine: false });
                }
            }
            fx.ball(p, 0.6, 0.12, Glow::Fire);
            fx.burst(p, Glow::Fire, 7, 5.0);
            fx.smoke(p, 2, 0.45, Glow::Smoke);
            fx.light(p, Color::srgb(1.0, 0.6, 0.3), 260_000.0, 0.18);
            sfx.write(Sfx::at(Sound::Pop, p));
            continue;
        }
        // Boost up, then turn harder and harder onto the target.
        let speed = (6.0 + m.age * 26.0).min(24.0);
        let turn = (m.age * 9.0).min(14.0);
        let want = to.normalize() * speed;
        let v = m.vel;
        m.vel = v + (want - v) * (1.0 - (-dt * turn).exp());
        t.translation += m.vel * dt;
        let dir = m.vel;
        t.look_to(dir, Vec3::Y);
        if rng.random_bool((dt as f64 * 55.0).min(1.0)) {
            // One step back, where the missile is still being drawn.
            fx.particle(t.translation - dir * dt, -dir * 0.05, Glow::Smoke, 0.5, (0.10, 0.34), 0.0);
        }
    }
}

// ---------------------------------------------------------------- orbital strike

pub const STRIKE_RADIUS: f32 = 3.4;
const STRIKE_DELAY: f32 = 0.85;
const STRIKE_TIME: f32 = 1.5;

#[derive(Component)]
pub struct Strike {
    t: f32,
    tick: f32,
    column: Option<Entity>,
}

impl Strike {
    pub fn new() -> Self {
        Self { t: 0.0, tick: 0.0, column: None }
    }
}

#[derive(Resource)]
pub struct StrikeAssets(Handle<Mesh>, Handle<StandardMaterial>, Handle<StandardMaterial>);

pub fn load_strike(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut m = |c: LinearRgba| mats.add(StandardMaterial { base_color: c.into(), alpha_mode: AlphaMode::Add, unlit: true, fog_enabled: false, cull_mode: None, ..default() });
    let (outer, core) = (m(LinearRgba::new(2.2, 0.9, 0.25, 0.4)), m(LinearRgba::new(14.0, 9.5, 5.0, 0.9)));
    commands.insert_resource(StrikeAssets(meshes.add(Cylinder::new(1.0, 60.0).mesh().resolution(32).build()), outer, core));
}

#[allow(clippy::too_many_arguments)]
pub fn strikes(
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<StrikeAssets>,
    run: Res<Run>,
    mut q: Query<(Entity, &mut Strike, &Transform), Without<Bug>>,
    mut columns: Query<&mut Transform, (Without<Strike>, Without<Bug>)>,
    bugs: Query<(Entity, &Bug, &Transform)>,
    mut hits: MessageWriter<Hit>,
    mut sfx: MessageWriter<Sfx>,
    mut rig: ResMut<CameraRig>,
    mut fx: Fx,
) {
    let dt = time.delta_secs();
    for (e, mut s, t) in &mut q {
        let before = s.t;
        s.t += dt;
        let p = t.translation;
        if s.t < STRIKE_DELAY {
            s.tick -= dt;
            if s.tick <= 0.0 {
                s.tick = 0.2;
                fx.shock(p, STRIKE_RADIUS, Glow::Fire);
                fx.beam(p, p + Vec3::Y * 50.0, 0.06, 0.2, Glow::Fire);
            }
            continue;
        }
        if before < STRIKE_DELAY {
            let col = commands
                .spawn((Level, Motion::default(), Mesh3d(assets.0.clone()), MeshMaterial3d(assets.1.clone()), bevy::light::NotShadowCaster, Transform::from_translation(p + Vec3::Y * 30.0)))
                .with_child((Mesh3d(assets.0.clone()), MeshMaterial3d(assets.2.clone()), bevy::light::NotShadowCaster, Transform::from_scale(Vec3::new(0.45, 1.0, 0.45))))
                .id();
            s.column = Some(col);
            s.tick = 0.0;
            sfx.write(Sfx::at(Sound::StrikeFire, p));
            fx.blast(p, STRIKE_RADIUS);
            fx.light(p + Vec3::Y * 2.5, Color::srgb(1.0, 0.75, 0.4), 6_000_000.0, STRIKE_TIME);
        }
        let k = (s.t - STRIKE_DELAY) / STRIKE_TIME;
        if let Some(mut c) = s.column.and_then(|c| columns.get_mut(c).ok()) {
            let w = STRIKE_RADIUS * 0.62 * ((k * 12.0).min(1.0) * (1.0 - k).max(0.0).powf(0.4)) * (1.0 + (s.t * 60.0).sin() * 0.06);
            c.scale = Vec3::new(w.max(0.001), 1.0, w.max(0.001));
        }
        rig.shake = rig.shake.max(0.75 * (1.0 - k));
        s.tick -= dt;
        if s.tick <= 0.0 && k < 0.9 {
            s.tick += 0.15;
            // Scales with the wave so it stays worth waiting for.
            let dmg = 34.0 * run.hp_mult(run.wave.saturating_sub(1));
            for (o, b, bt) in &bugs {
                if bt.translation.xz().distance(p.xz()) < STRIKE_RADIUS + b.def().radius * 0.4 {
                    hits.write(Hit { target: o, amount: dmg, pierce: 1.0, slow: 0.35, source: None, mine: false });
                }
            }
            fx.burst(p + Vec3::Y * 0.2, Glow::Fire, 9, 9.0);
            fx.smoke(p, 3, 0.9, Glow::Smoke);
        }
        if k >= 1.0 {
            commands.entity(e).despawn();
            if let Some(c) = s.column {
                commands.entity(c).despawn();
            }
        }
    }
}

/// Sparks crawl over every tower while Overclock is on.
pub fn overclock_fx(time: Res<Time>, run: Res<Run>, towers: Query<&Transform, With<Tower>>, mut fx: Fx) {
    if run.overclock <= 0.0 || time.delta_secs() == 0.0 {
        return;
    }
    let mut rng = rand::rng();
    for t in &towers {
        if rng.random_bool((time.delta_secs() as f64 * 9.0).min(1.0)) {
            let a = rng.random_range(0.0..2.0 * PI);
            fx.particle(t.translation + Vec3::new(a.cos() * 0.8, 0.3, a.sin() * 0.8), Vec3::Y * rng.random_range(1.5..3.5), Glow::Amber, 0.6, (0.10, 0.0), 0.0);
        }
    }
}

/// How much road a tower at `cell` would cover; used by the menu demo and test bot.
pub fn coverage(field: &Field, cell: IVec2, range: f32, min: f32) -> f32 {
    let c = cell_center(cell);
    let mut n = 0.0;
    for l in &field.lanes {
        let mut d = 0.0;
        while d < l.len {
            let r = l.sample(d).0.distance(c);
            if r < range && r > min {
                n += 1.0;
            }
            d += 0.5;
        }
    }
    n
}

pub const FLAT: f32 = FRAC_PI_2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skyhook_uses_spawn_order_and_its_own_launch_sequence() {
        fn launch(reverse: bool, cell: IVec2) -> Vec<(Vec3, Vec3)> {
            let mut app = crate::game::regression::stage();
            app.init_resource::<CameraRig>().add_message::<Hit>().add_systems(Update, towers_fire);
            let world = app.world_mut();
            let at = cell_center(cell);
            let tower = world.spawn((Tower::new(TowerKind::Skyhook, cell), Transform::from_translation(at))).id();
            for order in if reverse { [1, 0] } else { [0, 1] } {
                let mut bug = Bug::new(BugKind::Nib, 0, 0.0, 0.0, 1.0);
                bug.order = order;
                bug.remaining = 5.0;
                world.spawn((bug, Transform::from_translation(at + Vec3::X)));
            }
            for tick in 0..100 {
                if reverse && tick == 30 {
                    // A scene arrives after the first volley with an unrelated muzzle position.
                    let joint = app.world_mut().spawn((Transform::from_xyz(8.0, 0.0, 3.0), GlobalTransform::from_xyz(99.0, 0.0, 99.0))).id();
                    app.world_mut().entity_mut(tower).insert(Rig { yaw: vec![joint], muzzles: vec![joint], ..default() });
                }
                if reverse {
                    let _ = rand::random::<[u32; 8]>();
                    app.world_mut().spawn_empty();
                }
                app.update();
            }
            let world = app.world_mut();
            let salvos: Vec<_> = world.query::<(&Missile, &Transform)>().iter(world).map(|(m, t)| {
                assert_eq!(world.get::<Bug>(m.target).unwrap().order, 0);
                (m.vel, t.translation - at)
            }).collect();
            assert_eq!(salvos.len(), 4);
            assert_ne!(salvos[0].0, salvos[2].0);
            salvos
        }
        let reference = launch(false, IVec2::ZERO);
        assert_eq!(reference, launch(true, IVec2::ZERO));
        assert_ne!(reference[0].0, launch(false, IVec2::X)[0].0);
    }

    /// One worm, one tower, one hit. Returns the damage done and whether it was slowed.
    fn strike(under: bool, mine: bool) -> (f32, bool) {
        let mut app = App::new();
        app.add_message::<Hit>().add_systems(Update, apply_hits);
        let mut worm = Bug::new(BugKind::Sexton, 0, 10.0, 0.0, 1.0);
        worm.under = under;
        let full = worm.hp;
        let target = app.world_mut().spawn(worm).id();
        let source = app.world_mut().spawn(Tower::new(TowerKind::Minefield, IVec2::ZERO)).id();
        app.world_mut().write_message(Hit { target, amount: 50.0, pierce: 1.0, slow: 0.5, source: Some(source), mine });
        app.update();
        let w = app.world().get::<Bug>(target).unwrap();
        let dealt = app.world().get::<Tower>(source).unwrap().dealt;
        assert_eq!(full - w.hp, dealt);
        (dealt, w.slow.0 > 0.0)
    }

    /// How fast a creature walks over a barricade of this level, as a share of its usual pace.
    fn crossing(kind: BugKind, level: usize, dist: f32) -> f32 {
        let field = Field::new(0);
        let (p, _) = field.lanes[0].sample(dist);
        let near = field.road.iter().copied().min_by(|a, b| cell_center(*a).distance(p).total_cmp(&cell_center(*b).distance(p))).unwrap();
        let mut b = Bug::new(kind, 0, dist, 0.0, 1.0);
        let walls = [(field.spot(TowerKind::Barricade, near), level, TowerKind::Barricade.def().range[level])];
        for (at, level, range) in walls {
            let s = snag(level, kind);
            if s > 0.0 && b.reach_open(&field, p, at) < range {
                b.snag = (SNAG_TIME, s);
            }
        }
        b.pace()
    }

    #[test]
    fn heavy_creatures_need_a_better_barricade() {
        for (kind, pace) in [(BugKind::Nib, [0.5, 0.4, 0.3]), (BugKind::Bulwark, [1.0, 0.6, 0.4]), (BugKind::Cathedral, [1.0, 1.0, 0.5])] {
            for (level, want) in pace.into_iter().enumerate() {
                assert!((crossing(kind, level, 12.0) - want).abs() < 1e-5, "{kind:?} {level}");
            }
        }
    }

    #[test]
    fn a_buried_sexton_passes_under_the_wire() {
        let (up, down) = Field::new(0).open[0][1];
        assert_eq!(crossing(BugKind::Sexton, 0, (up + down) * 0.5), 0.5);
        assert_eq!(crossing(BugKind::Sexton, 0, down + WORM_LEN + 2.0), 1.0);
    }

    #[test]
    fn cold_and_wire_add_up_but_never_stop_anyone() {
        let mut b = Bug::new(BugKind::Nib, 0, 0.0, 0.0, 1.0);
        (b.slow, b.snag) = ((1.0, 0.38), (1.0, 0.50));
        assert!((b.pace() - 0.31).abs() < 1e-5);
        (b.slow, b.snag) = ((1.0, CRYO_SLOW[2]), (1.0, SNAG[2][0]));
        assert_eq!(b.pace(), MIN_PACE);
    }

    #[test]
    fn only_mines_reach_underground() {
        assert_eq!(strike(true, false), (0.0, false));
        assert_eq!(strike(true, true), (50.0, true));
    }

    #[test]
    fn above_ground_it_is_like_any_other() {
        assert_eq!(strike(false, false), (50.0, true));
        assert_eq!(strike(false, true), (50.0, true));
    }
}
