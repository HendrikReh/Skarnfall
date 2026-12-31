//! The Skarn: spawning, walking, healing, dying.

#[cfg(test)]
mod encounters;

use bevy::{ecs::entity::EntityHashMap, light::NotShadowCaster, prelude::*};
use rand::Rng;

use std::f32::consts::TAU;

use crate::{
    audio::{Sfx, Sound},
    data::*,
    fx::{Fx, Glow},
    game::{Level, Models, Phase, Run},
    land::Relief,
    motion::{Blend, Motion},
    rig::Rig,
    ui::RebuildUi,
    world::{CameraRig, Field, MainCamera, Tinted, smooth},
};

#[derive(Component)]
#[require(Motion)]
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
    pub(crate) age: f32,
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
    /// `dist` and `gait` to draw it with.
    pub fn drawn(&self, blend: &Blend) -> (f32, f32) {
        (self.before.0.lerp(self.dist, blend.0), self.before.1.lerp(self.gait, blend.0))
    }
    /// Draw beside the road using the heading across a short stretch of it.
    /// The heading of a single segment jumps at each joint. Keep the blended
    /// height for climbing and flight, and the Sexton's exposed-body position.
    pub fn draw_offset(&self, field: &Field, blend: &Blend, at: &mut Vec3) {
        if self.offset == 0.0 || self.kind == BugKind::Sexton {
            return;
        }
        let path = if self.def().flying { &field.air[self.lane] } else { &field.lanes[self.lane] };
        let d = self.drawn(blend).0;
        let (center, heading) = path.sample(d);
        // A quarter unit on either side spans roughly two pieces of a bend.
        let chord = path.sample(d + 0.25).0 - path.sample(d - 0.25).0;
        let dir = chord.normalize_or(heading);
        at.x = center.x - dir.z * self.offset;
        at.z = center.z + dir.x * self.offset;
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

/// Centre of mass, where weapons aim.
pub fn aim_point(b: &Bug, t: &Transform) -> Vec3 {
    t.translation + Vec3::Y * b.def().height * if b.def().flying { 0.0 } else { 0.5 }
}

pub fn spawn_bug(commands: &mut Commands, models: &Models, field: &Field, next: &mut u64, mut bug: Bug) {
    bug.order = *next;
    *next += 1;
    let (kind, lane, dist) = (bug.kind, bug.lane, bug.dist);
    let d = kind.def();
    let path = if d.flying { &field.air[lane] } else { &field.lanes[lane] };
    let (p, dir) = path.sample(dist);
    let mut e = commands.spawn((
        Level,
        bug,
        models.scene(d.model),
        Transform::from_translation(p).looking_to(dir, Vec3::Y).with_scale(Vec3::splat(d.scale)),
    ));
    if kind == BugKind::Sexton {
        // The earth it pushes up has the colour of the map.
        e.insert(Tinted);
    }
}

// ---------------------------------------------------------------- the Sexton

/// How far a point on the road is inside a stretch of open crawling; negative below ground.
fn openness(open: &[(f32, f32)], d: f32) -> f32 {
    open.iter().map(|&(a, b)| (d - a).min(b - d)).fold(f32::MIN, f32::max)
}

/// The part of a body from `tail` to `head` that is above ground.
fn exposed(open: &[(f32, f32)], tail: f32, head: f32) -> Option<(f32, f32)> {
    open.iter().map(|&(a, b)| (tail.max(a), head.min(b))).filter(|(a, b)| b > a).max_by(|x, y| (x.1 - x.0).total_cmp(&(y.1 - y.0)))
}

/// Where the middle of the body runs. The curve is fixed in the ground and the worm slides along
/// it, so that it arches out of one hole and dives head first into the next.
fn worm_spine(field: &Field, lane: usize, d: f32, sway: f32) -> Vec3 {
    let (p, dir) = field.floor(lane, d);
    let open = &field.open[lane];
    let s = openness(open, d);
    let up = smooth(-1.4, 1.0, s);
    let arch = 1.15 * (-((s - 1.1) / 1.1).powi(2)).exp();
    let side = Vec3::new(-dir.z, 0.0, dir.x) * ((d * 0.8 + sway * 5.0).sin() * 0.26 * up);
    p + side + Vec3::Y * (0.52 * up - 2.0 * (1.0 - up) + arch)
}

/// Bends the body along the road and pushes up the earth above it.
pub fn animate_worms(time: Res<Time>, blend: Res<Blend>, field: Res<Field>, worms: Query<(&Bug, &Rig, &Transform)>, mut parts: Query<&mut Transform, Without<Bug>>) {
    let t = time.elapsed_secs();
    for (b, rig, root) in worms.iter().filter(|(b, ..)| b.kind == BugKind::Sexton) {
        let open = &field.open[b.lane];
        let (dist, gait) = b.drawn(&blend);
        let back = root.compute_affine().inverse();
        let turn = root.rotation.inverse();
        let step = WORM_LEN / rig.chain.len().max(2) as f32;
        for (k, e) in rig.chain.iter().enumerate() {
            let Ok(mut j) = parts.get_mut(*e) else { continue };
            let d = dist - (k as f32 + 0.5) * step;
            let (a, c) = (worm_spine(&field, b.lane, d - 0.2, b.offset), worm_spine(&field, b.lane, d + 0.2, b.offset));
            j.translation = back.transform_point3((a + c) * 0.5);
            // It screws itself forward a little.
            let roll = Quat::from_rotation_z((gait * 0.55 - k as f32 * 0.5).sin() * 0.16);
            j.rotation = turn * Transform::default().looking_to(c - a, Vec3::Y).rotation * roll;
            // A squeeze that runs from head to tail.
            let squeeze = 1.0 + 0.07 * (gait * 1.1 + k as f32 * 0.9).sin();
            j.scale = Vec3::new(squeeze, squeeze, 1.0);
        }
        for (k, e) in rig.mounds.iter().enumerate() {
            let Ok(mut j) = parts.get_mut(*e) else { continue };
            let d = dist - 0.4 - k as f32 * 1.6;
            let (p, dir) = field.floor(b.lane, d);
            let deep = smooth(0.2, -1.4, openness(open, d)) * smooth(0.0, 2.0, dist);
            let heave = 1.0 + 0.10 * (t * 9.0 + k as f32 * 2.0).sin();
            j.translation = back.transform_point3(p - Vec3::Y * 0.05);
            j.rotation = turn * Transform::default().looking_to(dir, Vec3::Y).rotation * Quat::from_rotation_y(k as f32 * 1.9);
            j.scale = Vec3::new(1.0, 1.25 * heave, 1.0) * (1.0 - 0.15 * k as f32) * deep.max(0.001);
        }
    }
}

/// Dust over the tunnel, earth at the holes, and the noise of it all.
#[allow(clippy::too_many_arguments, reason = "Bevy injects system parameters and query filters from this signature")]
pub fn worm_signs(time: Res<Time>, blend: Res<Blend>, field: Res<Field>, worms: Query<(Entity, &Bug)>, mut heads: Local<EntityHashMap<f32>>, mut rig: ResMut<CameraRig>, mut sfx: MessageWriter<Sfx>, mut fx: Fx) {
    let dt = time.delta_secs();
    if dt == 0.0 {
        return;
    }
    let mut rng = rand::rng();
    let sextons = || worms.iter().filter(|(_, b)| b.kind == BugKind::Sexton);
    // Where the last frame drew them.
    let earlier = std::mem::replace(&mut *heads, sextons().map(|(e, b)| (e, b.drawn(&blend).0)).collect());
    for (e, b) in sextons() {
        let (lane, open) = (&field.lanes[b.lane], &field.open[b.lane]);
        let ground = |d: f32| field.floor(b.lane, d).0;
        let head = heads[&e];
        let was = earlier.get(&e).copied().unwrap_or(head);
        for &(a, z) in open {
            // The head breaks the surface.
            if head >= a && was < a {
                let p = ground(a);
                fx.spout(p, 34, 9.5);
                fx.shock(p, 3.4, Glow::Sulphur);
                rig.shake = (rig.shake + 0.22).min(0.6);
                sfx.write(Sfx::at(Sound::Breach, p));
            }
            // It goes down again.
            if head >= z && was < z {
                let p = ground(z);
                fx.spout(p, 12, 5.0);
                sfx.write(Sfx::at(Sound::Dig, p));
            }
            // Loose earth keeps falling for as long as the body slides through a hole.
            for h in [a, z] {
                if h > 0.0 && h < lane.len && head > h && head - WORM_LEN < h && rng.random_bool((dt as f64 * 16.0).min(1.0)) {
                    let q = rng.random_range(0.0..TAU);
                    let p = ground(h) + Vec3::new(q.cos(), 0.1, q.sin()) * 0.8;
                    fx.particle(p, Vec3::new(q.cos() * 1.4, rng.random_range(1.5..3.5), q.sin() * 1.4), Glow::Shell, 0.6, (0.14, 0.03), 13.0);
                    fx.particle(p, Vec3::Y * 0.7, Glow::Dust, 0.8, (0.25, 0.7), 0.0);
                }
            }
        }
        if b.under && rng.random_bool((dt as f64 * 11.0).min(1.0)) {
            let p = ground(head - rng.random_range(0.0..4.0)) + Vec3::new(rng.random_range(-0.5..0.5), 0.15, rng.random_range(-0.5..0.5));
            fx.particle(p, Vec3::Y * rng.random_range(0.6..1.5), Glow::Dust, rng.random_range(0.7..1.3), (0.22, 0.75), 0.0);
            if rng.random_bool(0.5) {
                fx.particle(p, Vec3::new(rng.random_range(-1.2..1.2), rng.random_range(1.8..3.6), rng.random_range(-1.2..1.2)), Glow::Shell, 0.6, (0.13, 0.03), 13.0);
            }
            sfx.write(Sfx::at(Sound::Dig, p));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn move_bugs(
    time: Res<Time>,
    mut commands: Commands,
    field: Res<Field>,
    mut run: ResMut<Run>,
    mut bugs: Query<(Entity, &mut Bug, &mut Transform)>,
    mut rig: ResMut<CameraRig>,
    mut sfx: MessageWriter<Sfx>,
    mut ui: MessageWriter<RebuildUi>,
    mut fx: Fx,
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
            rig.shake = (rig.shake + 0.35 + d.bite as f32 * 0.06).min(1.0);
            sfx.write(Sfx::ui(Sound::Alarm));
            if run.beacon == 0 && !run.over() {
                run.phase = Phase::Lost;
                sfx.write(Sfx::ui(Sound::Defeat));
                ui.write(RebuildUi);
            }
        }
    }
}

/// Choristers heal their neighbours; the Cathedral keeps giving birth.
#[allow(clippy::too_many_arguments, reason = "Bevy injects system parameters and query filters from this signature")]
pub fn bug_specials(time: Res<Time>, mut commands: Commands, field: Res<Field>, models: Res<Models>, mut run: ResMut<Run>, mut bugs: Query<(&mut Bug, &Transform)>, mut sfx: MessageWriter<Sfx>, mut fx: Fx) {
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
                    spawn_bug(&mut commands, &models, &field, &mut run.next_spawn, Bug::new(kind, b.lane, b.dist + 0.8 + k as f32 * 0.3, (k as f32 - 1.5) * 0.4, hp));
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

#[derive(Component)]
pub struct Dying {
    t: f32,
    roll: f32,
    fall: f32,
}

#[allow(clippy::too_many_arguments, reason = "Bevy injects system parameters and query filters from this signature")]
pub fn reap(mut commands: Commands, field: Res<Field>, models: Res<Models>, mut run: ResMut<Run>, bugs: Query<(Entity, &Bug, &Transform)>, mut rig: ResMut<CameraRig>, mut sfx: MessageWriter<Sfx>, mut fx: Fx) {
    let mut rng = rand::rng();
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
                spawn_bug(&mut commands, &models, &field, &mut run.next_spawn, Bug::new(BugKind::Nib, b.lane, b.dist - 0.5 + k as f32 * 0.28, (k as f32 - 2.0) * 0.32, hp));
            }
        }
        if b.kind == BugKind::Cathedral {
            fx.blast(p, 4.5);
            rig.shake = 1.0;
        }
        commands.entity(e).remove::<Bug>().insert(Dying {
            t: 0.0,
            roll: rng.random_range(1.2..2.6) * if rng.random_bool(0.5) { 1.0 } else { -1.0 },
            fall: if d.flying { 1.0 } else { 0.0 },
        });
    }
}

pub fn dying(time: Res<Time>, relief: Res<Relief>, mut commands: Commands, mut q: Query<(Entity, &mut Dying, &mut Transform)>) {
    let dt = time.delta_secs();
    for (e, mut d, mut t) in &mut q {
        d.t += dt;
        let k = (d.t / 0.35).min(1.0);
        if d.fall > 0.0 {
            d.fall += dt * 14.0;
            t.translation.y = (t.translation.y - d.fall * dt).max(relief.ground(t.translation) + 0.1);
            t.rotate_y(dt * d.roll * 3.0);
        } else if k < 1.0 {
            t.rotate_local_z(d.roll * dt / 0.35 * 0.55);
        }
        if d.t > 0.7 {
            t.translation.y -= dt * 1.2;
            let shrink = 1.0 - dt * 1.7;
            t.scale *= shrink;
        }
        if d.t > 1.7 {
            commands.entity(e).despawn();
        }
    }
}

pub fn animate_bugs(time: Res<Time>, blend: Res<Blend>, bugs: Query<(&Bug, &Rig)>, curled: Query<(&Dying, &Rig)>, mut joints: Query<&mut Transform, (Without<Bug>, Without<Dying>)>) {
    let t = time.elapsed_secs();
    for (b, rig) in &bugs {
        let gait = b.drawn(&blend).1;
        for &(e, phase, side) in &rig.legs {
            if let Ok(mut j) = joints.get_mut(e) {
                let (s, c) = (gait + phase).sin_cos();
                j.rotation = Quat::from_rotation_y(s * 0.30) * Quat::from_rotation_z(side * c.max(0.0) * 0.26);
            }
        }
        for &(e, side, hind) in &rig.wings {
            if let Ok(mut j) = joints.get_mut(e) {
                let a = (t * 17.0 + b.offset * 11.0 + if hind { 1.4 } else { 0.0 }).sin();
                j.rotation = Quat::from_rotation_z(side * (0.12 + a * 0.52));
            }
        }
    }
    for (d, rig) in &curled {
        let k = (d.t / 0.5).min(1.0);
        for &(e, _, side) in &rig.legs {
            if let Ok(mut j) = joints.get_mut(e) {
                j.rotation = Quat::from_rotation_z(-side * k * 0.9);
            }
        }
    }
}

// ---------------------------------------------------------------- health bars

#[derive(Component)]
pub struct HealthBar {
    owner: Entity,
    fill: Entity,
}

#[derive(Component)]
pub struct HasBar;

#[derive(Resource)]
pub struct BarAssets {
    quad: Handle<Mesh>,
    back: Handle<StandardMaterial>,
    fill: [Handle<StandardMaterial>; 3],
}

pub fn load_bars(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut m = |c: Color, bias: f32| mats.add(StandardMaterial { base_color: c, unlit: true, fog_enabled: false, depth_bias: bias, ..default() });
    commands.insert_resource(BarAssets {
        quad: meshes.add(Rectangle::new(1.0, 1.0)),
        back: m(Color::srgb(0.03, 0.03, 0.04), 0.0),
        fill: [m(Color::srgb(0.95, 0.22, 0.12), 60.0), m(Color::srgb(1.0, 0.68, 0.15), 60.0), m(Color::srgb(0.45, 0.88, 0.50), 60.0)],
    });
}

#[allow(clippy::type_complexity)]
pub fn health_bars(
    mut commands: Commands,
    assets: Res<BarAssets>,
    cam: Single<&Transform, (With<MainCamera>, Without<HealthBar>)>,
    hurt: Query<(Entity, &Bug), Without<HasBar>>,
    bugs: Query<(&Bug, &Transform), (Without<HealthBar>, Without<MainCamera>)>,
    mut bars: Query<(Entity, &HealthBar, &mut Transform)>,
    mut fills: Query<(&mut Transform, &mut MeshMaterial3d<StandardMaterial>), (Without<HealthBar>, Without<Bug>, Without<MainCamera>)>,
) {
    for (e, b) in &hurt {
        if b.hp < b.max_hp && b.hp > 0.0 {
            let fill = commands.spawn((Mesh3d(assets.quad.clone()), MeshMaterial3d(assets.fill[2].clone()), NotShadowCaster, Transform::from_xyz(0.0, 0.0, 0.02))).id();
            commands
                .spawn((Level, HealthBar { owner: e, fill }, Mesh3d(assets.quad.clone()), MeshMaterial3d(assets.back.clone()), NotShadowCaster, Transform::from_scale(Vec3::ZERO)))
                .add_child(fill);
            commands.entity(e).insert(HasBar);
        }
    }
    for (e, bar, mut t) in &mut bars {
        let Ok((b, bt)) = bugs.get(bar.owner) else {
            commands.entity(e).despawn();
            continue;
        };
        let d = b.def();
        let w = 0.75 + d.radius * 0.95;
        t.translation = bt.translation + Vec3::Y * (d.height * d.scale + 0.45);
        t.rotation = cam.rotation;
        t.scale = Vec3::new(w, 0.13, 1.0);
        let k = (b.hp / b.max_hp).clamp(0.0, 1.0);
        if let Ok((mut f, mut m)) = fills.get_mut(bar.fill) {
            f.scale = Vec3::new(k * 0.95, 0.66, 1.0);
            f.translation.x = -(1.0 - k) * 0.475;
            let want = &assets.fill[if k > 0.6 { 2 } else if k > 0.3 { 1 } else { 0 }];
            if m.0 != *want {
                m.0 = want.clone();
            }
        }
    }
}
