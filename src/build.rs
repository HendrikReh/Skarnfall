//! What is selected, what the pointer is over, and how both are shown. The rules carry out the orders.

use std::f32::consts::FRAC_PI_2;

use bevy::{camera::visibility::NoFrustumCulling, light::NotShadowCaster, prelude::*, window::PrimaryWindow};

use skarnfall_core::{
    combat::{STRIKE_RADIUS, Tower},
    cues::{Done, Sfx, Sound},
    data::*,
    field::Field,
    run::{Action, Level, Run},
};

use crate::{game::Models, land::Relief, ui::PointerOverUi, world::MainCamera};

#[derive(Resource, Clone, Copy, PartialEq, Debug, Default)]
pub enum Selection {
    #[default]
    None,
    Placing(TowerKind),
    Tower(Entity),
    Strike,
}

/// Cell and ground point under the cursor.
#[derive(Resource, Default)]
pub struct Hover {
    pub cell: Option<IVec2>,
    pub point: Option<Vec3>,
}

#[derive(Component)]
pub struct Ghost(TowerKind);

#[derive(Component)]
pub struct RangeDisc;

#[derive(Resource)]
pub struct GhostMaterial(pub Handle<StandardMaterial>);

#[derive(Resource)]
pub struct DiscMaterial(Handle<StandardMaterial>);

const GOOD: LinearRgba = LinearRgba::new(0.20, 1.1, 0.75, 0.42);
const BAD: LinearRgba = LinearRgba::new(1.6, 0.16, 0.08, 0.42);
const CREAM: LinearRgba = LinearRgba::new(1.0, 0.8, 0.5, 1.0);

pub fn load_build(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(GhostMaterial(mats.add(StandardMaterial { base_color: GOOD.into(), alpha_mode: AlphaMode::Blend, unlit: true, ..default() })));
    let disc = mats.add(StandardMaterial { base_color: Color::NONE, alpha_mode: AlphaMode::Blend, unlit: true, cull_mode: None, fog_enabled: false, depth_bias: 20.0, ..default() });
    commands.insert_resource(DiscMaterial(disc.clone()));
    commands.spawn((
        RangeDisc,
        Mesh3d(meshes.add(Relief::default().drape(Vec3::ZERO, 1.0, 0.0))),
        MeshMaterial3d(disc),
        NotShadowCaster,
        NoFrustumCulling,
        Transform::default(),
        Visibility::Hidden,
    ));
}

pub fn track_hover(window: Single<&Window, With<PrimaryWindow>>, cam: Single<(&Camera, &GlobalTransform), With<MainCamera>>, over_ui: Res<PointerOverUi>, relief: Res<Relief>, mut hover: ResMut<Hover>) {
    let (camera, ct) = *cam;
    hover.point = window
        .cursor_position()
        .filter(|_| !over_ui.0)
        .and_then(|c| camera.viewport_to_world(ct, c).ok())
        .and_then(|r| relief.pick(r));
    hover.cell = hover.point.and_then(world_to_cell);
}

pub fn click_world(mouse: Res<ButtonInput<MouseButton>>, run: Res<Run>, hover: Res<Hover>, field: Res<Field>, mut selection: ResMut<Selection>, mut out: MessageWriter<Action>, mut sfx: MessageWriter<Sfx>) {
    if run.demo || run.paused || run.over() || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Some(point) = hover.point else { return };
    match *selection {
        Selection::Placing(k) => {
            if let Some(c) = hover.cell {
                out.write(Action::Place(k, c));
            }
        }
        Selection::Strike => {
            out.write(Action::Strike(point));
        }
        _ => {
            let hit = hover.cell.and_then(|c| field.towers.get(&c));
            *selection = hit.map_or(Selection::None, |e| Selection::Tower(*e));
            if hit.is_some() {
                sfx.write(Sfx::ui(Sound::Click));
            }
        }
    }
}

/// Orders that only change what is selected. Runs before the rules carry out the others.
pub fn pick(mut actions: MessageReader<Action>, run: Res<Run>, mut selection: ResMut<Selection>, mut sfx: MessageWriter<Sfx>) {
    for a in actions.read() {
        if run.over() || (run.paused && *a != Action::Cancel) {
            continue;
        }
        let (ready, wanted) = match *a {
            Action::Cancel => {
                *selection = Selection::None;
                continue;
            }
            Action::Pick(k) if !run.demo => (run.ore >= k.def().cost[0], Selection::Placing(k)),
            Action::ArmStrike if !run.demo => (run.strike_cd <= 0.0, Selection::Strike),
            _ => continue,
        };
        if !ready {
            sfx.write(Sfx::ui(Sound::Deny));
            continue;
        }
        *selection = if *selection == wanted { Selection::None } else { wanted };
        sfx.write(Sfx::ui(Sound::Click));
    }
}

/// Lets go of the selection once its order has been carried out.
pub fn settle(mut done: MessageReader<Done>, keys: Res<ButtonInput<KeyCode>>, run: Res<Run>, mut selection: ResMut<Selection>) {
    for Done(a) in done.read() {
        let finished = match *a {
            Action::Place(k, _) => {
                let again = keys.pressed(KeyCode::ShiftLeft) && run.ore >= k.def().cost[0];
                !again && matches!(*selection, Selection::Placing(_))
            }
            Action::Sell(_) | Action::Strike(_) => true,
            _ => false,
        };
        if finished {
            *selection = Selection::None;
        }
    }
}

/// Placement preview, range disc and outline rings.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn draw_selection(
    mut commands: Commands,
    mut selection: ResMut<Selection>,
    hover: Res<Hover>,
    field: Res<Field>,
    relief: Res<Relief>,
    run: Res<Run>,
    models: Res<Models>,
    towers: Query<&Tower>,
    ghost_mat: Res<GhostMaterial>,
    disc_mat: Res<DiscMaterial>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut ghosts: Query<(Entity, &Ghost, &mut Transform, &mut Visibility), Without<RangeDisc>>,
    disc: Single<(&Mesh3d, &mut Visibility), With<RangeDisc>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut drawn: Local<(Vec3, f32)>,
    mut gizmos: Gizmos,
) {
    if let Selection::Tower(e) = *selection
        && !towers.contains(e)
    {
        *selection = Selection::None;
    }
    let mut show: Option<(Vec3, f32, f32, LinearRgba)> = None;
    let placing = match *selection {
        Selection::Placing(k) => Some(k),
        _ => None,
    };
    let mut have = false;
    for (e, g, mut t, mut v) in &mut ghosts {
        if Some(g.0) != placing {
            commands.entity(e).despawn();
            continue;
        }
        have = true;
        *v = Visibility::Hidden;
        if let Some(c) = hover.cell {
            let good = field.can_place(g.0, c) && run.ore >= g.0.def().cost[0];
            let color = if good { GOOD } else { BAD };
            t.translation = field.spot(g.0, c) + Vec3::Y * 0.02;
            if good {
                t.rotation = field.facing(g.0, c);
            }
            *v = Visibility::Visible;
            if let Some(mut m) = mats.get_mut(&ghost_mat.0)
                && m.base_color != color.into()
            {
                m.base_color = color.into();
            }
            let d = g.0.def();
            show = Some((cell_center(c), d.range[0], d.min_range, color));
        }
    }
    if let (Some(k), false) = (placing, have) {
        commands.spawn((Level, Ghost(k), models.scene(k.def().model), Transform::from_xyz(0.0, -50.0, 0.0), Visibility::Hidden));
    }
    match *selection {
        Selection::Tower(e) => {
            if let Ok(t) = towers.get(e) {
                show = Some((cell_center(t.cell), t.range(), t.def().min_range, CREAM));
                gizmos.circle(flat(field.spot(t.kind, t.cell), 0.12), 1.12, Color::from(CREAM));
            }
        }
        Selection::Strike => {
            if let Some(p) = hover.point {
                show = Some((p, STRIKE_RADIUS, 0.0, BAD));
            }
        }
        _ => {}
    }
    // Show where towers can go while choosing.
    if let Some(k) = placing {
        for x in 0..COLS {
            for y in 0..ROWS {
                let c = IVec2::new(x, y);
                if field.can_place(k, c) {
                    // Show the whole road at once, and brighter where a Sexton passes underneath.
                    let deep = k.on_road() && field.tunnels.contains(&c);
                    let near = if k.on_road() { 0.0 } else { hover.point.map_or(1.0, |p| p.xz().distance(cell_center(c).xz()) / 13.0) };
                    let a = if deep { 0.95 } else { 0.30 } * (1.0 - near).max(0.0);
                    if a > 0.01 {
                        let color = if deep { Color::srgba(1.0, 0.80, 0.10, a) } else { Color::srgba(1.0, 0.92, 0.75, a) };
                        gizmos.rect(flat(field.spot(k, c), 0.05), Vec2::splat(CELL * if deep { 0.82 } else { 0.90 }), color);
                    }
                }
            }
        }
    }
    let (sheet, mut dv) = disc.into_inner();
    if let Some((p, r, min, color)) = show {
        *dv = Visibility::Visible;
        // The disc lies on the ground, so it has to be cut anew for every place.
        if relief.is_changed() || *drawn != (p, r) {
            *drawn = (p, r);
            let _ = meshes.insert(sheet.id(), relief.drape(p, r, 0.10));
        }
        let tint = LinearRgba { alpha: 0.075, ..color };
        if let Some(mut m) = mats.get_mut(&disc_mat.0)
            && m.base_color != tint.into()
        {
            m.base_color = tint.into();
        }
        let line = Color::from(LinearRgba { alpha: 0.9, ..color });
        gizmos.linestrip(relief.circle(p, r, 0.14), line);
        if min > 0.0 {
            gizmos.linestrip(relief.circle(p, min, 0.14), Color::from(LinearRgba { alpha: 0.4, ..BAD }));
        }
    } else {
        *dv = Visibility::Hidden;
    }
}

fn flat(p: Vec3, y: f32) -> Isometry3d {
    Isometry3d::new(p + Vec3::Y * y, Quat::from_rotation_x(-FRAC_PI_2))
}
