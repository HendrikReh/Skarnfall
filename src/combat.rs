//! What towers and weapons look like: turning, recoiling and upgraded models, mines, wire and the beam of the orbital strike.

#[cfg(test)]
mod tests;

use std::f32::consts::PI;

use bevy::prelude::*;
use rand::Rng;
use skarnfall_core::{
    combat::{Missile, STRIKE_RADIUS, Shell, Strike, Tower},
    cues::Glow,
    data::*,
    run::{Level, Run},
};

use crate::{fx::Fx, game::Models, motion::Motion, rig::Rig, world::Scrub};

/// Gives a tower its model as soon as the rules have made it, and clears the plants out of its cell.
pub fn dress_tower(built: On<Add<Tower>>, towers: Query<&Tower>, models: Res<Models>, mut scrub: ResMut<Scrub>, mut commands: Commands) {
    let Ok(t) = towers.get(built.entity) else { return };
    commands.entity(built.entity).insert(models.scene(t.def().model));
    for e in scrub.0.remove(&t.cell).unwrap_or_default() {
        commands.entity(e).despawn();
    }
}

pub fn dress_shell(fired: On<Add<Shell>>, models: Res<Models>, mut commands: Commands) {
    commands.entity(fired.entity).insert(models.scene("shell"));
}

pub fn dress_missile(fired: On<Add<Missile>>, models: Res<Models>, mut commands: Commands) {
    commands.entity(fired.entity).insert(models.scene("missile"));
}

/// Brings the model into the position that the rules have just decided on.
pub fn pose_towers(time: Res<Time>, mut towers: Query<(&Tower, Option<&Rig>, &mut Transform)>, mut joints: Query<&mut Transform, Without<Tower>>) {
    let (dt, now) = (time.delta_secs(), time.elapsed_secs());
    for (t, rig, mut root) in &mut towers {
        // Pop into place when built or upgraded.
        let k = (t.born / 0.35).min(1.0);
        root.scale = Vec3::splat(if k < 1.0 { 1.0 + (k * PI).sin() * 0.16 - (1.0 - k).powi(3) * 0.8 } else { 1.0 });

        let Some(rig) = rig else { continue };
        if t.kind == TowerKind::Barricade {
            // Whoever is caught shakes the wire.
            for (i, e) in rig.wires.iter().enumerate() {
                let Ok(mut j) = joints.get_mut(*e) else { continue };
                let w = now * (31.0 + i as f32 * 7.0);
                j.rotation = Quat::from_euler(EulerRot::XYZ, w.sin() * 0.16 * t.busy, (w * 0.7).sin() * 0.03 * t.busy, (w * 0.83).cos() * 0.04 * t.busy);
            }
        }
        if t.kind.on_road() {
            continue;
        }
        if let Some(s) = rig.spin
            && let Ok(mut j) = joints.get_mut(s)
        {
            j.rotate_y(dt * if t.target.is_some() { 5.0 } else { 0.9 });
        }
        for (i, y) in rig.yaw.iter().take(3).enumerate() {
            if let Ok(mut j) = joints.get_mut(*y) {
                j.rotation = Quat::from_rotation_y(t.orientation.yaw[i]);
            }
        }
        if let Some(p) = rig.pitch && let Ok(mut j) = joints.get_mut(p) {
            j.rotation = Quat::from_rotation_x(t.orientation.pitch);
        }
    }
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

// ---------------------------------------------------------------- orbital strike

/// The beam of a strike. It widens, flickers and thins out.
#[derive(Component)]
#[require(Motion)]
pub struct Column(Entity);

#[derive(Resource)]
pub struct StrikeAssets(Handle<Mesh>, Handle<StandardMaterial>, Handle<StandardMaterial>);

pub fn load_strike(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut m = |c: LinearRgba| mats.add(StandardMaterial { base_color: c.into(), alpha_mode: AlphaMode::Add, unlit: true, fog_enabled: false, cull_mode: None, ..default() });
    let (outer, core) = (m(LinearRgba::new(2.2, 0.9, 0.25, 0.4)), m(LinearRgba::new(14.0, 9.5, 5.0, 0.9)));
    commands.insert_resource(StrikeAssets(meshes.add(Cylinder::new(1.0, 60.0).mesh().resolution(32).build()), outer, core));
}

/// One beam for every strike that has come down, for as long as that strike lasts.
pub fn strike_columns(mut commands: Commands, assets: Res<StrikeAssets>, strikes: Query<(Entity, &Strike, &Transform), Without<Column>>, mut columns: Query<(Entity, &Column, &mut Transform)>) {
    let mut lit = vec![];
    for (e, c, mut t) in &mut columns {
        let Ok((_, s, _)) = strikes.get(c.0) else {
            commands.entity(e).despawn();
            continue;
        };
        lit.push(c.0);
        let k = s.burnt().unwrap_or(0.0);
        let w = STRIKE_RADIUS * 0.62 * ((k * 12.0).min(1.0) * (1.0 - k).max(0.0).powf(0.4)) * (1.0 + (s.t * 60.0).sin() * 0.06);
        t.scale = Vec3::new(w.max(0.001), 1.0, w.max(0.001));
    }
    for (e, _, at) in strikes.iter().filter(|(e, s, _)| s.burnt().is_some() && !lit.contains(e)) {
        commands
            .spawn((Level, Column(e), Mesh3d(assets.0.clone()), MeshMaterial3d(assets.1.clone()), bevy::light::NotShadowCaster, Transform::from_translation(at.translation + Vec3::Y * 30.0)))
            .with_child((Mesh3d(assets.0.clone()), MeshMaterial3d(assets.2.clone()), bevy::light::NotShadowCaster, Transform::from_scale(Vec3::new(0.45, 1.0, 0.45))));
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
