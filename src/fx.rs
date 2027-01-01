//! Particles, beams, blasts and stains. All meshes and materials are shared.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use rand::Rng;
use skarnfall_core::{
    cues::{Effect, Glow, Origin},
    field::smooth,
    run::Level,
};

use crate::{land::Relief, rig::Rig, world::CameraRig};

/// In the order of the enum, which numbers the materials.
const GLOWS: [Glow; 14] = [
    Glow::Cyan, Glow::Amber, Glow::Violet, Glow::Rose, Glow::Green, Glow::Sulphur, Glow::Fire, Glow::Tracer, Glow::Arc, Glow::Lance, Glow::Frost, Glow::Shell, Glow::Smoke, Glow::Dust,
];

#[derive(Resource)]
pub struct FxAssets {
    chip: Handle<Mesh>,
    puff: Handle<Mesh>,
    beam: Handle<Mesh>,
    ring: Handle<Mesh>,
    disc: Handle<Mesh>,
    mats: Vec<Handle<StandardMaterial>>,
    rings: Vec<Handle<StandardMaterial>>,
    stain: Handle<StandardMaterial>,
    scorch: Handle<StandardMaterial>,
}

pub fn load_fx(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let glow = |g: Glow| match g {
        Glow::Cyan => (0.2, 3.5, 5.0),
        Glow::Amber => (6.0, 2.0, 0.25),
        Glow::Violet => (3.0, 0.8, 6.0),
        Glow::Rose => (6.0, 0.9, 2.4),
        Glow::Green => (1.6, 5.5, 0.5),
        Glow::Sulphur => (5.5, 4.2, 0.3),
        Glow::Fire => (11.0, 3.6, 0.5),
        Glow::Tracer => (12.0, 7.5, 2.6),
        Glow::Arc => (3.0, 6.5, 16.0),
        Glow::Lance => (18.0, 1.8, 3.8),
        Glow::Frost => (0.9, 2.6, 3.6),
        Glow::Shell | Glow::Smoke | Glow::Dust => (0.0, 0.0, 0.0),
    };
    let mut solid = vec![];
    let mut rings = vec![];
    for g in GLOWS {
        let (r, gr, b) = glow(g);
        solid.push(mats.add(match g {
            Glow::Shell => StandardMaterial { base_color: Color::srgb(0.13, 0.11, 0.14), perceptual_roughness: 0.6, ..default() },
            Glow::Smoke => StandardMaterial { base_color: Color::srgba(0.20, 0.18, 0.17, 0.42), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, ..default() },
            Glow::Dust => StandardMaterial { base_color: Color::srgba(0.62, 0.48, 0.36, 0.34), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, ..default() },
            Glow::Frost => StandardMaterial { base_color: Color::linear_rgba(r, gr, b, 0.13), alpha_mode: AlphaMode::Blend, unlit: true, ..default() },
            _ => StandardMaterial { base_color: Color::linear_rgb(r, gr, b), unlit: true, fog_enabled: false, ..default() },
        }));
        rings.push(mats.add(StandardMaterial { base_color: Color::linear_rgba(r, gr, b, 0.22), alpha_mode: AlphaMode::Add, unlit: true, cull_mode: None, fog_enabled: false, ..default() }));
    }
    let mut stain = |c: Color| mats.add(StandardMaterial { base_color: c, alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.35, depth_bias: 40.0, ..default() });
    commands.insert_resource(FxAssets {
        chip: meshes.add(Tetrahedron::default()),
        puff: meshes.add(Sphere::new(0.5).mesh().ico(2).unwrap()),
        beam: meshes.add(Cylinder::new(0.5, 1.0).mesh().resolution(8).build()),
        ring: meshes.add(Annulus::new(0.86, 1.0).mesh().resolution(48).build()),
        disc: meshes.add(splat_mesh()),
        stain: stain(Color::srgba(0.05, 0.03, 0.06, 0.42)),
        scorch: stain(Color::srgba(0.03, 0.02, 0.02, 0.45)),
        mats: solid,
        rings,
    });
}

/// Lobed blot with a few flung droplets.
fn splat_mesh() -> Mesh {
    let (mut pos, mut idx) = (vec![[0.0, 0.0, 0.0]], vec![]);
    let n = 44u32;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let r = 0.62 + 0.13 * (a * 3.0 + 0.7).sin() + 0.12 * (a * 5.0 + 2.1).sin() + 0.10 * (a * 11.0).sin();
        pos.push([a.cos() * r, a.sin() * r, 0.0]);
        idx.extend([0, 1 + i, 1 + (i + 1) % n]);
    }
    for (a, d, r) in [(0.6f32, 1.02f32, 0.10f32), (2.3, 1.10, 0.07), (3.9, 0.98, 0.12), (5.1, 1.18, 0.06)] {
        let base = pos.len() as u32;
        for k in 0..8 {
            let b = k as f32 / 8.0 * TAU;
            pos.push([a.cos() * d + b.cos() * r, a.sin() * d + b.sin() * r, 0.0]);
        }
        for k in 1..7 {
            idx.extend([base, base + k, base + k + 1]);
        }
    }
    let normals = vec![[0.0, 0.0, 1.0]; pos.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(idx))
}

#[derive(Component)]
pub struct Particle {
    vel: Vec3,
    gravity: f32,
    drag: f32,
    life: f32,
    max: f32,
    /// Size at birth and at death.
    size: (f32, f32),
    spin: Vec3,
}

/// Anything whose scale is animated once and then removed.
#[derive(Component)]
pub enum Flash {
    /// Beam that thins out.
    Beam { t: f32, max: f32, width: f32 },
    Ring { t: f32, max: f32, radius: f32 },
    Ball { t: f32, max: f32, radius: f32 },
    Light { t: f32, max: f32, power: f32 },
    Stain { t: f32, max: f32, radius: f32 },
}

#[derive(SystemParam)]
pub struct Fx<'w, 's> {
    commands: Commands<'w, 's>,
    assets: Res<'w, FxAssets>,
    relief: Res<'w, Relief>,
    alive: Query<'w, 's, (), With<Particle>>,
    lights: Query<'w, 's, (), (With<PointLight>, With<Flash>)>,
}

impl Fx<'_, '_> {
    fn mat(&self, g: Glow) -> MeshMaterial3d<StandardMaterial> {
        MeshMaterial3d(self.assets.mats[g as usize].clone())
    }

    pub fn particle(&mut self, p: Vec3, vel: Vec3, g: Glow, life: f32, size: (f32, f32), gravity: f32) {
        if self.alive.iter().len() > 1400 {
            return;
        }
        let mut rng = rand::rng();
        let mesh = if matches!(g, Glow::Smoke | Glow::Dust | Glow::Frost) { &self.assets.puff } else { &self.assets.chip };
        let spin = Vec3::new(rng.random_range(-9.0..9.0), rng.random_range(-9.0..9.0), rng.random_range(-9.0..9.0));
        self.commands.spawn((
            Level,
            Particle { vel, gravity, drag: if gravity == 0.0 { 2.2 } else { 0.4 }, life, max: life, size, spin },
            Mesh3d(mesh.clone()),
            self.mat(g),
            NotShadowCaster,
            Transform::from_translation(p).with_scale(Vec3::splat(size.0)),
        ));
    }

    /// Chips flying outward and falling.
    pub fn burst(&mut self, p: Vec3, g: Glow, n: usize, speed: f32) {
        let mut rng = rand::rng();
        for _ in 0..n {
            let a = rng.random_range(0.0..TAU);
            let up = rng.random_range(0.25..1.25);
            let v = Vec3::new(a.cos(), up, a.sin()) * speed * rng.random_range(0.4..1.0);
            let s = rng.random_range(0.07..0.20);
            self.particle(p, v, g, rng.random_range(0.35..0.8), (s, 0.0), 13.0);
        }
    }

    pub fn smoke(&mut self, p: Vec3, n: usize, size: f32, g: Glow) {
        let mut rng = rand::rng();
        for _ in 0..n {
            let v = Vec3::new(rng.random_range(-1.0..1.0), rng.random_range(0.4..1.8), rng.random_range(-1.0..1.0)) * size;
            let life = rng.random_range(0.5..1.2);
            self.particle(p, v, g, life, (size * rng.random_range(0.5..0.9), size * 1.7), 0.0);
        }
    }

    /// Earth thrown up in a column, for mines and for whatever comes out of the ground.
    pub fn spout(&mut self, p: Vec3, n: usize, power: f32) {
        let mut rng = rand::rng();
        for _ in 0..n {
            let v = Vec3::new(rng.random_range(-1.6..1.6), power * rng.random_range(0.5..1.15), rng.random_range(-1.6..1.6));
            let s = rng.random_range(0.10..0.30);
            self.particle(p, v, Glow::Shell, rng.random_range(0.6..1.2), (s, s * 0.5), 13.0);
        }
        for i in 0..n / 3 {
            self.particle(p + Vec3::Y * (0.2 + i as f32 * 0.22), Vec3::Y * power * 0.35, Glow::Dust, rng.random_range(0.7..1.3), (0.35, 0.95), 0.0);
        }
    }

    pub fn beam(&mut self, a: Vec3, b: Vec3, width: f32, life: f32, g: Glow) {
        let d = b - a;
        let len = d.length();
        if len < 0.01 {
            return;
        }
        self.commands.spawn((
            Level,
            Flash::Beam { t: 0.0, max: life, width },
            Mesh3d(self.assets.beam.clone()),
            self.mat(g),
            NotShadowCaster,
            Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d / len)).with_scale(Vec3::new(width, len, width)),
        ));
    }

    pub fn lightning(&mut self, a: Vec3, b: Vec3) {
        let mut rng = rand::rng();
        let n = ((a.distance(b) * 1.6) as usize).clamp(3, 9);
        let mut prev = a;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let mut p = a.lerp(b, t);
            if i < n {
                p += Vec3::new(rng.random_range(-0.32..0.32), rng.random_range(-0.25..0.4), rng.random_range(-0.32..0.32));
            }
            self.beam(prev, p, 0.075, 0.16, Glow::Arc);
            prev = p;
        }
    }

    pub fn shock(&mut self, p: Vec3, radius: f32, g: Glow) {
        // Above the edge of the road, so that the walls do not cut the ring off.
        let y = self.relief.circle(p, radius * 0.7, 0.12).step_by(10).map(|q| q.y).fold(p.y, f32::max);
        self.commands.spawn((
            Level,
            Flash::Ring { t: 0.0, max: 0.5, radius },
            Mesh3d(self.assets.ring.clone()),
            MeshMaterial3d(self.assets.rings[g as usize].clone()),
            NotShadowCaster,
            Transform::from_xyz(p.x, y, p.z).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)).with_scale(Vec3::splat(0.05)),
        ));
    }

    pub fn ball(&mut self, p: Vec3, radius: f32, life: f32, g: Glow) {
        self.commands.spawn((
            Level,
            Flash::Ball { t: 0.0, max: life, radius },
            Mesh3d(self.assets.puff.clone()),
            self.mat(g),
            NotShadowCaster,
            Transform::from_translation(p).with_scale(Vec3::splat(radius)),
        ));
    }

    pub fn light(&mut self, p: Vec3, color: Color, power: f32, life: f32) {
        if self.lights.iter().len() < 28 {
            self.commands.spawn((Level, Flash::Light { t: 0.0, max: life, power }, PointLight { color, intensity: power, range: 13.0, ..default() }, Transform::from_translation(p)));
        }
    }

    pub fn stain(&mut self, p: Vec3, r: f32) {
        let m = self.assets.stain.clone();
        self.decal(p, r, m);
    }

    fn decal(&mut self, p: Vec3, r: f32, m: Handle<StandardMaterial>) {
        let mut rng = rand::rng();
        self.commands.spawn((
            Level,
            Flash::Stain { t: 0.0, max: 9.0, radius: r },
            Mesh3d(self.assets.disc.clone()),
            MeshMaterial3d(m),
            NotShadowCaster,
            // A hair of random height stops overlapping stains flickering.
            Transform::from_translation(self.relief.on(p, rng.random_range(0.03..0.055))).with_rotation(self.relief.tilt(p, r * 0.5) * Quat::from_rotation_y(rng.random_range(0.0..TAU)) * Quat::from_rotation_x(-FRAC_PI_2)).with_scale(Vec3::splat(r)),
        ));
    }

    pub fn blast(&mut self, p: Vec3, r: f32) {
        // A clump of uneven fireballs reads as an explosion; one big sphere does not.
        let mut rng = rand::rng();
        for i in 0..6 {
            let a = i as f32 / 6.0 * TAU + rng.random_range(0.0..0.8);
            let o = Vec3::new(a.cos(), rng.random_range(0.1..0.9), a.sin()) * r * rng.random_range(0.12..0.36);
            self.ball(p + o, r * rng.random_range(0.14..0.27), rng.random_range(0.10..0.24), if i % 3 == 0 { Glow::Tracer } else { Glow::Fire });
        }
        self.shock(p, r * 1.15, Glow::Fire);
        self.burst(p + Vec3::Y * 0.2, Glow::Fire, (r * 5.0) as usize, 3.0 + r * 1.6);
        self.smoke(p + Vec3::Y * 0.3, (r * 2.5) as usize, r * 0.42, Glow::Smoke);
        self.light(p + Vec3::Y * 1.2, Color::srgb(1.0, 0.55, 0.2), 420_000.0 * r, 0.3);
        let m = self.assets.scorch.clone();
        self.decal(p, r * 0.7, m);
    }
}

/// Where models have their barrels.
#[derive(SystemParam)]
pub struct Muzzles<'w, 's> {
    rigs: Query<'w, 's, &'static Rig>,
    globals: Query<'w, 's, &'static GlobalTransform>,
}

impl Muzzles<'_, '_> {
    fn find(&self, o: Origin) -> Vec3 {
        let (tower, barrel, rest) = match o {
            Origin::Point(p) => return p,
            Origin::Muzzle { tower, barrel, rest } => (tower, barrel, rest),
        };
        let muzzles = self.rigs.get(tower).map_or(&[][..], |r| &r.muzzles);
        muzzles.get(barrel % muzzles.len().max(1)).and_then(|e| self.globals.get(*e).ok()).map_or(rest, |g| g.translation())
    }
}

/// Shows what the rules asked for. Runs after the orders of a frame and at the end of every tick, so that
/// nothing is asked for twice.
pub fn play_effects(time: Res<Time>, muzzles: Muzzles, mut asked: ResMut<Messages<Effect>>, mut rig: ResMut<CameraRig>, mut fx: Fx) {
    if asked.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    let mut rng = rand::rng();
    for e in asked.drain() {
        match e {
            Effect::Burst { at, glow, count, speed } => fx.burst(at, glow, count, speed),
            Effect::Smoke { at, count, size, glow } => fx.smoke(at, count, size, glow),
            Effect::Spout { at, count, power } => fx.spout(at, count, power),
            Effect::Shock { at, radius, glow } => fx.shock(at, radius, glow),
            Effect::Blast { at, radius } => fx.blast(at, radius),
            Effect::Stain { at, radius } => fx.stain(at, radius),
            Effect::Beam { from, to, width, life, glow } => fx.beam(muzzles.find(from), to, width, life, glow),
            Effect::Rifle { from, to } => {
                let a = muzzles.find(from);
                let b = to + Vec3::new(rng.random_range(-0.2..0.2), rng.random_range(-0.15..0.15), rng.random_range(-0.2..0.2));
                fx.beam(a, b, 0.035, 0.07, Glow::Tracer);
                fx.ball(a, 0.07, 0.05, Glow::Tracer);
            }
            Effect::Lightning { from, to } => fx.lightning(muzzles.find(from), to),
            Effect::Frost { from, to } => {
                let a = muzzles.find(from);
                let dir = (to - a).normalize_or_zero();
                for _ in 0..2 {
                    let v = dir * rng.random_range(9.0..13.0) + Vec3::new(rng.random_range(-1.3..1.3), rng.random_range(-0.7..0.9), rng.random_range(-1.3..1.3));
                    fx.particle(a, v, Glow::Frost, rng.random_range(0.4..0.7), (0.14, 0.85), 0.0);
                }
            }
            Effect::Ball { at, radius, life, glow } => fx.ball(muzzles.find(at), radius, life, glow),
            Effect::Light { at, color, power, life } => fx.light(muzzles.find(at), color, power, life),
            Effect::Scuff { at } => {
                if rng.random_bool((dt as f64 * 2.5).min(1.0)) {
                    let q = at + Vec3::new(rng.random_range(-0.4..0.4), 0.25, rng.random_range(-0.4..0.4));
                    fx.particle(q, Vec3::Y * 0.8, Glow::Dust, 0.7, (0.14, 0.45), 0.0);
                }
            }
            Effect::Trail { at, vel } => {
                if rng.random_bool((dt as f64 * 55.0).min(1.0)) {
                    // One step back, where the missile is still being drawn.
                    fx.particle(at - vel * dt, -vel * 0.05, Glow::Smoke, 0.5, (0.10, 0.34), 0.0);
                }
            }
            Effect::Shake { by, limit } => rig.shake = (rig.shake + by).min(limit),
            Effect::Tremor(strength) => rig.shake = rig.shake.max(strength),
        }
    }
}

pub fn animate_fx(
    time: Res<Time>,
    relief: Res<Relief>,
    mut commands: Commands,
    mut parts: Query<(Entity, &mut Particle, &mut Transform), Without<Flash>>,
    mut flashes: Query<(Entity, &mut Flash, &mut Transform, Option<&mut PointLight>), Without<Particle>>,
) {
    let dt = time.delta_secs();
    for (e, mut p, mut t) in &mut parts {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        p.vel.y -= p.gravity * dt;
        let drag = (-p.drag * dt).exp();
        p.vel *= drag;
        t.translation += p.vel * dt;
        if p.gravity > 0.0 && p.vel.y < 0.0 {
            let floor = relief.ground(t.translation) + 0.04;
            if t.translation.y < floor {
                t.translation.y = floor;
                p.vel = Vec3::new(p.vel.x * 0.5, -p.vel.y * 0.35, p.vel.z * 0.5);
            }
        }
        let k = 1.0 - p.life / p.max;
        // Puffs swell and then collapse, so nothing pops out of existence.
        let size = p.size.0 + (p.size.1 - p.size.0) * k;
        let fade = if p.gravity == 0.0 { 1.0 - (k * 2.0 - 1.0).max(0.0).powi(2) } else { 1.0 };
        t.scale = Vec3::splat(size * fade);
        t.rotation = Quat::from_scaled_axis(p.spin * dt) * t.rotation;
    }
    for (e, mut f, mut t, light) in &mut flashes {
        let (Flash::Beam { t: age, max, .. } | Flash::Ring { t: age, max, .. } | Flash::Ball { t: age, max, .. } | Flash::Light { t: age, max, .. } | Flash::Stain { t: age, max, .. }) = &mut *f;
        *age += dt;
        let k = *age / *max;
        if k >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        match *f {
            Flash::Beam { width, .. } => {
                let w = width * (1.0 - k * k);
                (t.scale.x, t.scale.z) = (w, w);
            }
            Flash::Ring { radius, .. } => t.scale = Vec3::splat(radius * (1.0 - (1.0 - k).powi(3))),
            Flash::Ball { radius, .. } => t.scale = Vec3::splat(radius * 2.0 * (1.0 - k).sqrt() * (0.6 + 0.6 * k)),
            Flash::Stain { radius, .. } => t.scale = Vec3::splat(radius * (k * 40.0).min(1.0) * (1.0 - smoothstep_tail(k))),
            Flash::Light { power, .. } => {
                if let Some(mut l) = light {
                    l.intensity = power * (1.0 - k).powi(2);
                }
            }
        }
    }
}

fn smoothstep_tail(k: f32) -> f32 {
    smooth(0.7, 1.0, k)
}

#[cfg(test)]
mod tests;
