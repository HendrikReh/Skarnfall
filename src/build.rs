//! Placing, selecting, upgrading and selling towers, plus aiming the strike.

use bevy::{camera::visibility::NoFrustumCulling, light::NotShadowCaster, prelude::*, window::PrimaryWindow};

use crate::{
    audio::{Sfx, Sound},
    combat::{FLAT, STRIKE_RADIUS, Tower},
    data::*,
    fx::{Fx, Glow},
    game::{Action, Level, Models, Run},
    land::Relief,
    ui::PointerOverUi,
    world::{Field, MainCamera},
};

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

#[allow(clippy::too_many_arguments)]
pub fn build_actions(
    mut actions: MessageReader<Action>,
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    models: Res<Models>,
    mut run: ResMut<Run>,
    mut field: ResMut<Field>,
    mut selection: ResMut<Selection>,
    mut towers: Query<&mut Tower>,
    mut sfx: MessageWriter<Sfx>,
    mut fx: Fx,
) {
    for a in actions.read() {
        if run.over() || (run.paused && *a != Action::Cancel) {
            continue;
        }
        // A sale removes the cell immediately. ECS despawning is deferred, so later
        // messages can still see the old entity, even if its cell was reused.
        if let Action::Sell(e) | Action::Upgrade(e) | Action::CycleTarget(e) = *a
            && !towers.get(e).is_ok_and(|t| field.towers.get(&t.cell) == Some(&e))
        {
            continue;
        }
        match *a {
            Action::Pick(k) if !run.demo && !run.paused => {
                if run.ore < k.def().cost[0] {
                    sfx.write(Sfx::ui(Sound::Deny));
                } else {
                    *selection = if *selection == Selection::Placing(k) { Selection::None } else { Selection::Placing(k) };
                    sfx.write(Sfx::ui(Sound::Click));
                }
            }
            Action::ArmStrike if !run.demo && !run.paused => {
                if run.strike_cd > 0.0 {
                    sfx.write(Sfx::ui(Sound::Deny));
                } else {
                    *selection = if *selection == Selection::Strike { Selection::None } else { Selection::Strike };
                    sfx.write(Sfx::ui(Sound::Click));
                }
            }
            Action::Cancel => *selection = Selection::None,
            Action::Place(k, c) => {
                let cost = k.def().cost[0];
                if !field.can_place(k, c) || run.ore < cost {
                    sfx.write(Sfx::ui(Sound::Deny));
                    continue;
                }
                run.ore -= cost;
                let p = field.spot(k, c);
                for e in field.decor.remove(&c).unwrap_or_default() {
                    commands.entity(e).despawn();
                }
                let e = commands.spawn((Level, Tower::new(k, c), models.scene(k.def().model), Transform::from_translation(p).with_rotation(field.facing(k, c)).with_scale(Vec3::splat(0.2)))).id();
                field.towers.insert(c, e);
                fx.smoke(p + Vec3::Y * 0.15, 7, 0.55, Glow::Dust);
                fx.shock(p, 1.7, Glow::Fire);
                if !run.demo {
                    sfx.write(Sfx::at(Sound::Build, p));
                }
                let again = keys.pressed(KeyCode::ShiftLeft) && run.ore >= cost;
                if !again && matches!(*selection, Selection::Placing(_)) {
                    *selection = Selection::None;
                }
            }
            Action::Upgrade(e) => {
                let Ok(mut t) = towers.get_mut(e) else { continue };
                match t.upgrade_cost() {
                    Some(cost) if run.ore >= cost => {
                        run.ore -= cost;
                        t.spent += cost;
                        t.level += 1;
                        t.born = 0.12;
                        let p = field.spot(t.kind, t.cell);
                        fx.shock(p, 2.0, Glow::Green);
                        fx.burst(p + Vec3::Y, Glow::Tracer, 14, 5.0);
                        if !run.demo {
                            sfx.write(Sfx::at(Sound::Upgrade, p));
                        }
                    }
                    _ => {
                        sfx.write(Sfx::ui(Sound::Deny));
                    }
                }
            }
            Action::Sell(e) => {
                let Ok(t) = towers.get(e) else { continue };
                run.ore += t.refund();
                field.towers.remove(&t.cell);
                let p = field.spot(t.kind, t.cell);
                fx.smoke(p + Vec3::Y * 0.3, 9, 0.6, Glow::Dust);
                fx.burst(p + Vec3::Y * 0.5, Glow::Shell, 8, 4.0);
                sfx.write(Sfx::at(Sound::Sell, p));
                commands.entity(e).despawn();
                *selection = Selection::None;
            }
            Action::CycleTarget(e) => {
                if let Ok(mut t) = towers.get_mut(e)
                    && t.kind.aims()
                {
                    t.aim = t.aim.next();
                    sfx.write(Sfx::ui(Sound::Click));
                }
            }
            _ => {}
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
    Isometry3d::new(p + Vec3::Y * y, Quat::from_rotation_x(-FLAT))
}
