//! What the Skarn look like: walking, digging, falling, and how much is left of them.

#[cfg(test)]
mod encounters;

use bevy::{ecs::entity::EntityHashMap, light::NotShadowCaster, prelude::*};
use rand::Rng;
use skarnfall_core::{
    bugs::{Bug, Dying},
    cues::{Glow, Sfx, Sound},
    data::*,
    field::{Field, smooth},
    run::Level,
};

use std::f32::consts::TAU;

use crate::{
    fx::Fx,
    game::Models,
    land::Relief,
    motion::Blend,
    rig::Rig,
    world::{CameraRig, MainCamera, Tinted},
};

/// Gives a creature its model as soon as the rules have made it.
pub fn dress(born: On<Add<Bug>>, bugs: Query<&Bug>, models: Res<Models>, mut commands: Commands) {
    let Ok(b) = bugs.get(born.entity) else { return };
    let mut e = commands.entity(born.entity);
    e.insert(models.scene(b.def().model));
    if b.kind == BugKind::Sexton {
        // The earth it pushes up has the colour of the map.
        e.insert(Tinted);
    }
}

// ---------------------------------------------------------------- the Sexton

/// How far a point on the road is inside a stretch of open crawling; negative below ground.
fn openness(open: &[(f32, f32)], d: f32) -> f32 {
    open.iter().map(|&(a, b)| (d - a).min(b - d)).fold(f32::MIN, f32::max)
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
        let (dist, gait) = b.drawn(blend.0);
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
    let earlier = std::mem::replace(&mut *heads, sextons().map(|(e, b)| (e, b.drawn(blend.0).0)).collect());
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

// ---------------------------------------------------------------- the dead

/// How a body turns and drops.
#[derive(Component)]
pub struct Tumble {
    roll: f32,
    fall: f32,
}

pub fn start_tumble(dead: On<Add<Dying>>, mut commands: Commands) {
    let mut rng = rand::rng();
    let roll = rng.random_range(1.2..2.6) * if rng.random_bool(0.5) { 1.0 } else { -1.0 };
    commands.entity(dead.entity).insert(Tumble { roll, fall: 1.0 });
}

pub fn tumble(time: Res<Time>, relief: Res<Relief>, mut q: Query<(&Dying, &mut Tumble, &mut Transform)>) {
    let dt = time.delta_secs();
    for (d, mut b, mut t) in &mut q {
        let k = (d.t / 0.35).min(1.0);
        if d.flying {
            b.fall += dt * 14.0;
            t.translation.y = (t.translation.y - b.fall * dt).max(relief.ground(t.translation) + 0.1);
            t.rotate_y(dt * b.roll * 3.0);
        } else if k < 1.0 {
            t.rotate_local_z(b.roll * dt / 0.35 * 0.55);
        }
        if d.t > 0.7 {
            t.translation.y -= dt * 1.2;
            let shrink = 1.0 - dt * 1.7;
            t.scale *= shrink;
        }
    }
}

// ---------------------------------------------------------------- limbs

pub fn animate_bugs(time: Res<Time>, blend: Res<Blend>, bugs: Query<(&Bug, &Rig)>, curled: Query<(&Dying, &Rig)>, mut joints: Query<&mut Transform, (Without<Bug>, Without<Dying>)>) {
    let t = time.elapsed_secs();
    for (b, rig) in &bugs {
        let gait = b.drawn(blend.0).1;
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
