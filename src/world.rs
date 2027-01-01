//! The level as it is drawn: terrain, scenery, lighting and the camera.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::{
    camera::Hdr,
    core_pipeline::tonemapping::Tonemapping,
    input::{
        gestures::PinchGesture,
        mouse::{AccumulatedMouseMotion, MouseScrollUnit, MouseWheel},
    },
    light::{CascadeShadowConfigBuilder, NotShadowCaster},
    post_process::bloom::Bloom,
    prelude::*,
};
use rand::{Rng, rngs::StdRng};
use skarnfall_core::{
    data::*,
    field::{Field, outside, pick, smooth},
    run::{Level, Run},
};

use crate::{
    game::Models,
    land::{Relief, ground_textures, pool_level, pool_texture, rock_mesh, spawn_motes, terrain_mesh},
    save::Save,
    ui::PointerOverUi,
};

// ---------------------------------------------------------------- scenery

/// Landscape models get their neutral materials swapped for these.
#[derive(Resource, Default)]
pub struct Palette(pub HashMap<&'static str, Handle<StandardMaterial>>);

#[derive(Component)]
pub struct Tinted;

/// Plants and rubble by cell. They make way for a tower.
#[derive(Resource, Default)]
pub struct Scrub(pub HashMap<IVec2, Vec<Entity>>);

#[allow(clippy::too_many_arguments)]
pub fn build_level(
    commands: &mut Commands,
    field: &Field,
    scrub: &mut Scrub,
    relief: &Relief,
    models: &Models,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    palette: &mut Palette,
) {
    let def = &MAPS[field.map];
    let mut mat = |c: Color, k: f32, rough: f32, em: LinearRgba| {
        let l = c.to_linear();
        materials.add(StandardMaterial {
            base_color: Color::linear_rgb(l.red * k, l.green * k, l.blue * k),
            perceptual_roughness: rough,
            emissive: em,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    };
    palette.0 = HashMap::from([
        ("rock", mat(def.rock, 0.85, 0.95, LinearRgba::BLACK)),
        ("rock_dk", mat(def.rock, 0.42, 0.9, LinearRgba::BLACK)),
        ("frond", mat(def.foliage, 0.9, 0.7, LinearRgba::BLACK)),
        ("stalk", mat(def.foliage, 0.35, 0.85, LinearRgba::BLACK)),
        ("x_violet", mat(Color::linear_rgb(def.crystal.red / 2.0, def.crystal.green / 2.0, def.crystal.blue / 2.0), 0.9, 0.15, def.crystal)),
    ]);

    let land = &def.land;
    let (albedo, normal) = ground_textures(land.soil, images);
    commands.spawn((
        Level,
        Mesh3d(meshes.add(terrain_mesh(field))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(albedo),
            normal_map_texture: Some(normal),
            perceptual_roughness: if land.soil == Soil::Ice { 0.72 } else { 0.96 },
            reflectance: if land.soil == Soil::Ice { 0.35 } else { 0.18 },
            ..default()
        })),
    ));
    let stone = StandardMaterial { perceptual_roughness: land.sheen, reflectance: 0.3, ..default() };
    commands.spawn((Level, Mesh3d(meshes.add(rock_mesh(field))), MeshMaterial3d(materials.add(stone))));
    if let Some(pool) = &land.pool {
        let skin = pool_texture(pool, images);
        let mat = materials.add(StandardMaterial {
            base_color: pool.color,
            base_color_texture: (pool.cracked).then(|| skin.clone()),
            emissive: pool.glow,
            emissive_texture: (!pool.cracked).then_some(skin),
            perceptual_roughness: pool.rough,
            reflectance: if pool.cracked { 0.6 } else { 0.05 },
            ..default()
        });
        let mesh = meshes.add(Circle::new(1.0).mesh().resolution(40).build());
        for f in field.features.iter().filter(|f| f.h < 0.0) {
            let at = Vec3::new(f.at.x, pool_level(field, f), f.at.y);
            commands.spawn((Level, Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), NotShadowCaster, Transform::from_translation(at).with_rotation(Quat::from_rotation_x(-PI / 2.0)).with_scale(Vec3::splat(f.r * 1.1))));
            if !pool.cracked {
                commands.spawn((Level, PointLight { color: Color::srgb(0.80, 0.25, 1.0), intensity: 150_000.0, range: 9.0, ..default() }, Transform::from_translation(at + Vec3::Y * 1.3)));
            }
        }
    } else {
        // Whatever made these craters is still down there.
        for f in field.features.iter().filter(|f| f.h < 0.0) {
            let at = Vec3::new(f.at.x, field.height(f.at) - 0.05, f.at.y);
            commands.spawn((Level, Tinted, models.scene("prop_crystal"), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(f.r * 9.0)).with_scale(Vec3::splat(0.55 + f.r * 0.2))));
        }
    }

    commands.spawn((
        Level,
        DirectionalLight { color: def.sun, illuminance: def.sun_lux, shadow_maps_enabled: true, ..default() },
        Transform::default().looking_to(def.sun_dir, Vec3::Y),
        CascadeShadowConfigBuilder { num_cascades: 3, maximum_distance: 130.0, first_cascade_far_bound: 48.0, ..default() }.build(),
    ));

    commands.spawn((Level, models.scene("beacon"), Transform::from_translation(field.beacon).with_scale(Vec3::splat(0.95))));
    for lane in &field.lanes {
        let (p, dir) = lane.sample(0.0);
        let p = p + Vec3::Y * field.road_level(p);
        commands.spawn((Level, models.scene("burrow"), Transform::from_translation(p - dir * 0.6 + Vec3::Y * 0.05).looking_to(dir, Vec3::Y).with_scale(Vec3::splat(1.15))));
        commands.spawn((
            Level,
            PointLight { color: Color::srgb(1.0, 0.25, 0.6), intensity: 260_000.0, range: 11.0, ..default() },
            Transform::from_translation(p + Vec3::Y * 1.9),
        ));
    }

    let mut rng = field.scenery();
    let spin = |rng: &mut StdRng| Quat::from_rotation_y(rng.random_range(0.0..TAU));
    for &(cell, model, scale, rotation) in &field.boulders {
        let p = cell_center(cell);
        commands.spawn((Level, Tinted, models.scene(model), Transform::from_xyz(p.x, relief.ground(p) - 0.03, p.z).with_rotation(rotation).with_scale(Vec3::splat(scale))));
    }
    scrub.0.clear();
    for _ in 0..150 {
        let c = IVec2::new(rng.random_range(0..COLS), rng.random_range(0..ROWS));
        if field.can_build(c) {
            let (m, s) = pick(&mut rng, land.scrub);
            let p = cell_center(c) + Vec3::new(rng.random_range(-0.7..0.7), 0.0, rng.random_range(-0.7..0.7));
            let turn = spin(&mut rng);
            // Both ends of a fence have to stay clear of the road.
            let reach = turn * Vec3::X * if m == "prop_fence" { 1.9 * s } else { 0.0 };
            if [p - reach, p, p + reach].iter().any(|q| field.path_distance(q.xz()) < 1.8) {
                continue;
            }
            let e = commands.spawn((Level, Tinted, models.scene(m), Transform::from_xyz(p.x, relief.ground(p) - 0.02, p.z).with_rotation(turn).with_scale(Vec3::splat(s)))).id();
            scrub.0.entry(c).or_default().push(e);
        }
    }

    // Outside: big silhouettes, denser toward the horizon.
    let mut n = 0;
    while n < 150 {
        let p = Vec2::new(rng.random_range(-70.0..70.0), rng.random_range(-68.0..34.0));
        let e = outside(p);
        let taken = field.features.iter().any(|f| f.at.distance(p) < f.r + 1.2) || land.sights.iter().any(|s| Vec2::new(s.1, s.2).distance(p) < 4.0);
        if e < 1.6 || field.path_distance(p) < 4.0 || taken {
            continue;
        }
        let (m, s) = pick(&mut rng, land.giants);
        // Nothing big between the camera and the field, and arches only where there is room.
        if (p.y > 17.0 && s > 1.4) || (m == "prop_arch" && (e < 6.0 || p.y > 0.0)) {
            continue;
        }
        n += 1;
        commands.spawn((
            Level,
            Tinted,
            models.scene(m),
            Transform::from_xyz(p.x, field.height(p) - 0.12 * s, p.y).with_rotation(spin(&mut rng)).with_scale(Vec3::splat(s)),
        ));
    }
    for &(m, x, z, turn, s) in land.sights {
        let y = field.height(Vec2::new(x, z)) - 0.08 * s;
        commands.spawn((Level, Tinted, models.scene(m), Transform::from_xyz(x, y, z).with_rotation(Quat::from_rotation_y(turn)).with_scale(Vec3::splat(s))));
    }
    spawn_motes(commands, field.map, meshes, materials, &mut rng);

    // The garrison's own clutter around the Beacon.
    let b = field.beacon;
    for (m, dx, dz, r, s) in [
        ("prop_mast", 4.4, -3.6, 0.4, 1.2),
        ("prop_crates", 3.4, 2.7, 0.8, 1.0),
        ("prop_crates", 4.6, 0.6, 2.2, 0.8),
        ("militia", 2.35, 1.5, -1.9, 1.15),
        ("militia", 2.2, -1.7, -1.2, 1.15),
        ("militia", -1.0, 2.5, 1.9, 1.15),
        ("militia", -0.9, -2.5, 1.3, 1.15),
    ] {
        let p = relief.on(b + Vec3::new(dx, 0.0, dz), 0.0);
        commands.spawn((Level, models.scene(m), Transform::from_translation(p).with_rotation(Quat::from_rotation_y(r)).with_scale(Vec3::splat(s))));
    }

    // The Beacon's sweeping light: real spotlight plus two visible shafts.
    // Vertex colours fade each shaft out along its length.
    let mut cone = ConicalFrustum { radius_top: 0.18, radius_bottom: 1.6, height: 17.0 }.mesh().resolution(28).segments(10).build();
    let fade: Vec<[f32; 4]> = cone
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|a| a.as_float3())
        .map(|v| v.iter().map(|p| [1.0, 1.0, 1.0, ((p[1] + 8.5) / 17.0).clamp(0.0, 1.0).powi(2)]).collect())
        .unwrap_or_default();
    cone.insert_attribute(Mesh::ATTRIBUTE_COLOR, fade);
    let shaft = meshes.add(cone);
    let beam = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.82, 0.5, 0.16),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    commands
        .spawn((Level, BeaconSweep, Visibility::default(), Transform::from_translation(b + Vec3::Y * 4.35)))
        .with_children(|p| {
            for s in [1.0, -1.0] {
                p.spawn((
                    Mesh3d(shaft.clone()),
                    MeshMaterial3d(beam.clone()),
                    NotShadowCaster,
                    Transform::from_xyz(0.0, -1.0, -8.5 * s).with_rotation(Quat::from_rotation_x(s * (PI / 2.0 + 0.12))),
                ));
            }
            p.spawn((
                SpotLight { color: Color::srgb(1.0, 0.78, 0.45), intensity: 1_800_000.0, range: 34.0, outer_angle: 0.34, inner_angle: 0.12, ..default() },
                Transform::default().looking_to(Vec3::new(0.0, -0.30, -1.0), Vec3::Y),
            ));
        });
}

#[derive(Component)]
pub struct BeaconSweep;

pub fn sweep_beacon(time: Res<Time<Real>>, save: Res<Save>, mut q: Query<&mut Transform, With<BeaconSweep>>) {
    if save.reduce_motion { return; }
    for mut t in &mut q {
        t.rotate_y(time.delta_secs() * 0.55);
    }
}

// ---------------------------------------------------------------- camera

#[derive(Component)]
pub struct MainCamera;

#[derive(Resource)]
pub struct CameraRig {
    pub focus: Vec3,
    pub yaw: f32,
    pub dist: f32,
    cur: (Vec3, f32, f32),
    pub shake: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        let f = Vec3::new(-0.3, 0.0, 1.6);
        Self { focus: f, yaw: 0.0, dist: 50.0, cur: (f, 0.0, 60.0), shake: 0.0 }
    }
}

pub fn spawn_camera(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let def = &MAPS[0];
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Hdr,
        Tonemapping::TonyMcMapface,
        Bloom { intensity: 0.17, ..Bloom::NATURAL },
        Projection::Perspective(PerspectiveProjection { fov: 38f32.to_radians(), near: 0.5, far: 260.0, ..default() }),
        EnvironmentMapLight { intensity: 700.0, ..EnvironmentMapLight::hemispherical_gradient(&mut images, def.sky[0], def.sky[1], def.sky[2]) },
        DistanceFog { color: def.fog, falloff: FogFalloff::Linear { start: 66.0, end: 150.0 }, ..default() },
        Transform::default(),
    ));
}

/// Re-light the camera when a new map loads.
pub fn light_camera(field: Res<Field>, mut commands: Commands, mut images: ResMut<Assets<Image>>, cam: Single<Entity, With<MainCamera>>, mut clear: ResMut<ClearColor>, mut ambient: ResMut<GlobalAmbientLight>) {
    if !field.is_changed() && !field.is_added() {
        return;
    }
    let def = &MAPS[field.map];
    clear.0 = def.fog;
    ambient.color = def.sky[1];
    ambient.brightness = 120.0;
    commands.entity(*cam).insert((
        EnvironmentMapLight { intensity: 700.0, ..EnvironmentMapLight::hemispherical_gradient(&mut images, def.sky[0], def.sky[1], def.sky[2]) },
        DistanceFog { color: def.fog, falloff: FogFalloff::Linear { start: 66.0, end: 150.0 }, ..default() },
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn drive_camera(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut wheel: MessageReader<MouseWheel>,
    mut pinch: MessageReader<PinchGesture>,
    over_ui: Res<PointerOverUi>,
    save: Res<Save>,
    run: Res<Run>,
    mut rig: ResMut<CameraRig>,
    mut cam: Single<&mut Transform, With<MainCamera>>,
) {
    let dt = time.delta_secs().min(0.05);
    if run.demo {
        // Menu backdrop: slow drift around the field.
        wheel.clear();
        pinch.clear();
        let t = if save.reduce_motion { 0.0 } else { time.elapsed_secs() };
        rig.focus = Vec3::new(4.5 + (t * 0.06).sin() * 3.0, 0.0, 0.5 + (t * 0.045).cos() * 1.5);
        rig.yaw = 0.30 + (t * 0.05).sin() * 0.22;
        rig.dist = 30.0;
    } else {
        let mut pan = Vec2::ZERO;
        for (k, v) in [
            (KeyCode::KeyW, Vec2::NEG_Y),
            (KeyCode::ArrowUp, Vec2::NEG_Y),
            (KeyCode::KeyS, Vec2::Y),
            (KeyCode::ArrowDown, Vec2::Y),
            (KeyCode::KeyA, Vec2::NEG_X),
            (KeyCode::ArrowLeft, Vec2::NEG_X),
            (KeyCode::KeyD, Vec2::X),
            (KeyCode::ArrowRight, Vec2::X),
        ] {
            if keys.pressed(k) && !keys.pressed(KeyCode::SuperLeft) {
                pan += v;
            }
        }
        let mut shift = pan.normalize_or_zero() * dt * rig.dist * 0.62;
        if mouse.pressed(MouseButton::Middle) {
            shift -= motion.delta * rig.dist * 0.0011;
        }
        if mouse.pressed(MouseButton::Right) {
            rig.yaw -= motion.delta.x * 0.005;
        }
        let turn = Quat::from_rotation_y(rig.yaw);
        rig.focus += turn * Vec3::new(shift.x, 0.0, shift.y);
        let mut zoom = pinch.read().map(|p| -p.0 * 1.4).sum::<f32>();
        for w in wheel.read() {
            if !over_ui.0 {
                zoom -= w.y * if w.unit == MouseScrollUnit::Line { 0.09 } else { 0.0045 };
            }
        }
        rig.dist = (rig.dist * zoom.clamp(-0.5, 0.5).exp()).clamp(14.0, 62.0);
        rig.focus = rig.focus.clamp(Vec3::new(-24.0, 0.0, -14.0), Vec3::new(24.0, 0.0, 15.0));
    }

    if save.reduce_motion {
        // Keep direct camera controls, without easing or residual impact shake.
        rig.cur = (rig.focus, rig.yaw, rig.dist);
        rig.shake = 0.0;
    } else {
        let k = 1.0 - (-dt * if run.demo { 1.5 } else { 11.0 }).exp();
        let (f, y, d) = rig.cur;
        rig.cur = (f.lerp(rig.focus, k), y + (rig.yaw - y) * k, d + (rig.dist - d) * k);
        rig.shake = (rig.shake - dt * 1.6).max(0.0);
    }
    let (f, y, d) = rig.cur;
    // Zooming in also tips the view toward the horizon.
    let tilt = if run.demo { 0.60 } else { 0.66 + 0.28 * smooth(14.0, 46.0, d) };
    let dir = Quat::from_rotation_y(y) * Vec3::new(0.0, tilt.sin(), tilt.cos());
    let t = time.elapsed_secs() * 34.0;
    let s = rig.shake.min(1.0).powi(2) * 0.55;
    let jitter = Vec3::new((t * 1.1).sin() + (t * 2.3).sin(), (t * 1.7).cos(), (t * 1.3).sin()) * s;
    **cam = Transform::from_translation(f + dir * d + jitter).looking_at(f + jitter * 0.6, Vec3::Y);
}
