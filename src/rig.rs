//! Finds the named joints inside a spawned model so code can animate them.

use std::collections::HashMap;

use bevy::{gltf::GltfMaterialName, prelude::*, world_serialization::WorldInstanceReady};

use crate::{
    build::{Ghost, GhostMaterial},
    world::{Palette, Tinted},
};

#[derive(Component, Default)]
pub struct Rig {
    pub yaw: Vec<Entity>,
    pub pitch: Option<Entity>,
    pub muzzles: Vec<Entity>,
    /// (joint, gait phase, side)
    pub legs: Vec<(Entity, f32, f32)>,
    /// (joint, side, is hind wing)
    pub wings: Vec<(Entity, f32, bool)>,
    pub spin: Option<Entity>,
    /// Parts that appear at level 2 and 3.
    pub upgrades: [Vec<Entity>; 2],
}

#[allow(clippy::too_many_arguments)]
pub fn attach_rig(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    names: Query<(&Name, Has<Mesh3d>)>,
    mats: Query<&GltfMaterialName>,
    tinted: Query<(), With<Tinted>>,
    ghosts: Query<(), With<Ghost>>,
    palette: Res<Palette>,
    ghost_mat: Res<GhostMaterial>,
) {
    let root = ready.entity;
    let mut rig = Rig::default();
    let mut muzzles: HashMap<String, Entity> = default();
    for e in children.iter_descendants(root) {
        if let Ok(m) = mats.get(e) {
            if ghosts.contains(root) {
                commands.entity(e).insert(MeshMaterial3d(ghost_mat.0.clone()));
            } else if tinted.contains(root)
                && let Some(h) = palette.0.get(m.0.as_ref() as &str)
            {
                commands.entity(e).insert(MeshMaterial3d(h.clone()));
            }
        }
        let Ok((name, false)) = names.get(e) else { continue };
        let n = name.as_str();
        if n == "yaw" || n.starts_with("yaw_") {
            rig.yaw.push(e);
        } else if n == "pitch" {
            rig.pitch = Some(e);
        } else if n.starts_with("muzzle_") {
            muzzles.insert(n.into(), e);
        } else if n == "spin" {
            rig.spin = Some(e);
        } else if n.starts_with("lvl2") {
            rig.upgrades[0].push(e);
        } else if n.starts_with("lvl3") {
            rig.upgrades[1].push(e);
        } else if let Some(leg) = n.strip_prefix("leg_") {
            let side = if leg.starts_with('l') { -1.0 } else { 1.0 };
            let i: f32 = leg[1..].parse().unwrap_or(0.0);
            let phase = (i + if side > 0.0 { 1.0 } else { 0.0 }) * std::f32::consts::PI + i * 0.45;
            rig.legs.push((e, phase, side));
        } else if let Some(w) = n.strip_prefix("wing_") {
            rig.wings.push((e, if w.ends_with('l') { -1.0 } else { 1.0 }, w.starts_with('b')));
        }
    }
    let mut m: Vec<_> = muzzles.into_iter().collect();
    m.sort();
    rig.muzzles = m.into_iter().map(|(_, e)| e).collect();
    for e in rig.upgrades.iter().flatten() {
        commands.entity(*e).insert(Visibility::Hidden);
    }
    if let Ok(mut e) = commands.get_entity(root) {
        e.insert(rig);
    }
}
