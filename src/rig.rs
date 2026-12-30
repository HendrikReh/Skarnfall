//! Finds the named joints inside a spawned model so code can animate them.

use bevy::{gltf::GltfMaterialName, prelude::*, world_serialization::WorldInstanceReady};

use crate::{
    build::{Ghost, GhostMaterial},
    motion::Motion,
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
    /// Body of a worm, head first, and the earth it pushes up.
    pub chain: Vec<Entity>,
    pub mounds: Vec<Entity>,
    pub mines: Vec<Entity>,
    pub wires: Vec<Entity>,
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
    // Numbered nodes, sorted once all of them are known.
    let mut numbered: [Vec<(String, Entity)>; 5] = default();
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
        } else if let Some(i) = ["muzzle_", "seg_", "mound_", "mine_", "wire_"].iter().position(|k| n.starts_with(k)) {
            numbered[i].push((n.into(), e));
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
    [rig.muzzles, rig.chain, rig.mounds, rig.mines, rig.wires] = numbered.map(|mut v| {
        v.sort();
        v.into_iter().map(|(_, e)| e).collect()
    });
    // The joints that combat turns. All others are posed anew for every frame.
    for e in rig.yaw.iter().chain(&rig.pitch).chain(&rig.spin).chain(&rig.wires) {
        commands.entity(*e).insert(Motion::default());
    }
    for e in rig.upgrades.iter().flatten() {
        commands.entity(*e).insert(Visibility::Hidden);
    }
    if let Ok(mut e) = commands.get_entity(root) {
        e.insert(rig);
    }
}
