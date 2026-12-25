//! The Skarn: spawning, walking, healing, dying.

use bevy::{light::NotShadowCaster, prelude::*};
use rand::Rng;

use crate::{
    audio::{Sfx, Sound},
    data::*,
    fx::{Fx, Glow},
    game::{Level, Models, Phase, Run},
    rig::Rig,
    ui::RebuildUi,
    world::{CameraRig, Field, MainCamera, PATH_DEPTH},
};

#[derive(Component)]
pub struct Bug {
    pub kind: BugKind,
    pub hp: f32,
    pub max_hp: f32,
    pub lane: usize,
    pub dist: f32,
    pub offset: f32,
    /// Remaining slow time and strength.
    pub slow: (f32, f32),
    /// Heal or spawn cooldown, by kind.
    special: f32,
    gait: f32,
    age: f32,
    pub vel: Vec3,
    pub remaining: f32,
}

impl Bug {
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

#[allow(clippy::too_many_arguments)]
pub fn spawn_bug(commands: &mut Commands, models: &Models, field: &Field, kind: BugKind, lane: usize, dist: f32, offset: f32, hp_mult: f32) {
    let d = kind.def();
    let hp = d.hp * hp_mult;
    let path = if d.flying { &field.air[lane] } else { &field.lanes[lane] };
    let (p, dir) = path.sample(dist);
    let offset = if d.radius > 1.0 { offset * 0.25 } else { offset };
    commands.spawn((
        Level,
        Bug {
            kind,
            hp,
            max_hp: hp,
            lane,
            dist,
            offset,
            slow: (0.0, 0.0),
            special: 2.0,
            gait: offset * 9.0,
            age: 0.0,
            vel: Vec3::ZERO,
            remaining: path.len,
        },
        models.scene(d.model),
        Transform::from_translation(p).looking_to(dir, Vec3::Y).with_scale(Vec3::splat(d.scale)),
    ));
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
        let slow = if b.slow.0 > 0.0 { b.slow.1 } else { 0.0 };
        b.slow.0 -= dt;
        b.age += dt;
        let v = d.speed * (1.0 - slow);
        b.dist += v * dt;
        b.gait += v * dt * 5.2 / d.scale.max(d.radius);
        let path = if d.flying { &field.air[b.lane] } else { &field.lanes[b.lane] };
        let (p, dir) = path.sample(b.dist);
        b.vel = dir * v;
        b.remaining = path.len - b.dist;
        let side = Vec3::new(-dir.z, 0.0, dir.x);
        // Climb out of the burrow, then settle onto the road.
        let rise = (b.age * 1.4).min(1.0);
        let y = if d.flying { 2.7 + (b.age * 1.9 + b.offset * 7.0).sin() * 0.22 } else { -PATH_DEPTH - (1.0 - rise) * d.height * 0.8 };
        t.translation = p + side * b.offset + Vec3::Y * y;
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
pub fn bug_specials(time: Res<Time>, mut commands: Commands, field: Res<Field>, models: Res<Models>, run: Res<Run>, mut bugs: Query<(&mut Bug, &Transform)>, mut sfx: MessageWriter<Sfx>, mut fx: Fx) {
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
                    spawn_bug(&mut commands, &models, &field, kind, b.lane, b.dist + 0.8 + k as f32 * 0.3, (k as f32 - 1.5) * 0.4, hp);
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
                spawn_bug(&mut commands, &models, &field, BugKind::Nib, b.lane, b.dist - 0.5 + k as f32 * 0.28, (k as f32 - 2.0) * 0.32, hp);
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

pub fn dying(time: Res<Time>, mut commands: Commands, mut q: Query<(Entity, &mut Dying, &mut Transform)>) {
    let dt = time.delta_secs();
    for (e, mut d, mut t) in &mut q {
        d.t += dt;
        let k = (d.t / 0.35).min(1.0);
        if d.fall > 0.0 {
            d.fall += dt * 14.0;
            t.translation.y = (t.translation.y - d.fall * dt).max(-0.1);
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

pub fn animate_bugs(time: Res<Time>, bugs: Query<(&Bug, &Rig)>, curled: Query<(&Dying, &Rig)>, mut joints: Query<&mut Transform, (Without<Bug>, Without<Dying>)>) {
    let t = time.elapsed_secs();
    for (b, rig) in &bugs {
        for &(e, phase, side) in &rig.legs {
            if let Ok(mut j) = joints.get_mut(e) {
                let (s, c) = (b.gait + phase).sin_cos();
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
