//! Level geometry: lanes, terrain, scenery, lighting and the camera.

use std::collections::{HashMap, HashSet};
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
use rand::{Rng, SeedableRng, rngs::StdRng};

use crate::{
    data::*,
    game::{Level, Models, Run},
    land::{Feature, Relief, features, ground_textures, outside, pool_level, pool_texture, rock_mesh, spawn_motes, terrain_mesh},
    save::Save,
    ui::PointerOverUi,
};

const BEACON_REACH: f32 = 1.9;

/// A walkable route with rounded corners, addressed by distance travelled.
pub struct Lane {
    pub pts: Vec<Vec3>,
    cum: Vec<f32>,
    pub len: f32,
}

impl Lane {
    fn new(pts: Vec<Vec3>) -> Self {
        let mut cum = vec![0.0];
        for w in pts.windows(2) {
            cum.push(cum.last().unwrap() + w[0].distance(w[1]));
        }
        let len = *cum.last().unwrap();
        Self { pts, cum, len }
    }

    fn from_cells(cells: &[(i32, i32)]) -> Self {
        let raw: Vec<Vec3> = cells.iter().map(|&(x, y)| cell_center(IVec2::new(x, y))).collect();
        let mut pts = vec![raw[0]];
        for w in raw.windows(3) {
            let (a, b, c) = (w[0], w[1], w[2]);
            let (din, dout) = ((b - a).normalize(), (c - b).normalize());
            let r = 1.5;
            for k in 0..=8 {
                let t = k as f32 / 8.0;
                let (p, q) = (b - din * r, b + dout * r);
                pts.push(p.lerp(b, t).lerp(b.lerp(q, t), t));
            }
        }
        let (last, prev) = (raw[raw.len() - 1], raw[raw.len() - 2]);
        pts.push(last - (last - prev).normalize() * BEACON_REACH);
        Self::new(pts)
    }

    /// Position and heading at distance `d`.
    pub fn sample(&self, d: f32) -> (Vec3, Vec3) {
        let d = d.clamp(0.0, self.len);
        let i = self.cum.partition_point(|&c| c <= d).clamp(1, self.pts.len() - 1);
        let (a, b) = (self.pts[i - 1], self.pts[i]);
        let span = (self.cum[i] - self.cum[i - 1]).max(1e-4);
        (a.lerp(b, (d - self.cum[i - 1]) / span), (b - a).normalize_or(Vec3::X))
    }

    /// Like `sample`, but goes straight on beyond both ends.
    pub fn sample_past(&self, d: f32) -> (Vec3, Vec3) {
        let (p, dir) = self.sample(d);
        (p + dir * (d - d.clamp(0.0, self.len)), dir)
    }

    pub fn distance(&self, p: Vec2) -> f32 {
        self.pts
            .windows(2)
            .map(|w| {
                let (a, b) = (w[0].xz(), w[1].xz());
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                p.distance(a + ab * t)
            })
            .fold(f32::MAX, f32::min)
    }
}

fn pick(rng: &mut StdRng, from: &[Scatter]) -> (&'static str, f32) {
    let mut n = rng.random_range(0..from.iter().map(|s| s.1).sum());
    let s = from.iter().find(|s| {
        let hit = n < s.1;
        n = n.saturating_sub(s.1);
        hit
    });
    let (m, _, lo, hi) = *s.unwrap();
    (m, rng.random_range(lo..hi))
}

#[derive(Resource)]
pub struct Field {
    pub map: usize,
    pub lanes: Vec<Lane>,
    pub air: Vec<Lane>,
    pub blocked: HashSet<IVec2>,
    /// Road cells, where only mines and barricades may go.
    pub road: HashSet<IVec2>,
    /// The part of `road` that a Sexton passes underneath.
    pub tunnels: HashSet<IVec2>,
    /// By lane: where a Sexton is above ground.
    pub open: Vec<Vec<(f32, f32)>>,
    pub towers: HashMap<IVec2, Entity>,
    pub decor: HashMap<IVec2, Vec<Entity>>,
    pub beacon: Vec3,
    /// Table mountains and basins.
    pub features: Vec<Feature>,
    /// How high the foundation of a tower lies in each cell.
    level: Vec<f32>,
    boulders: Vec<(IVec2, &'static str, f32, Quat)>,
    scenery_rng: StdRng,
}

impl Field {
    pub fn new(map: usize) -> Self {
        let def = &MAPS[map];
        let lanes: Vec<Lane> = def.lanes.iter().map(|l| Lane::from_cells(l)).collect();
        let end = *def.lanes[0].last().unwrap();
        let beacon = cell_center(IVec2::new(end.0, end.1));
        let air = lanes
            .iter()
            .map(|l| {
                // Flyers take a lazy arc instead of the road.
                let (a, b) = (l.pts[0], beacon);
                let side = (b - a).cross(Vec3::Y).normalize() * if a.z > 0.0 { 5.0 } else { -5.0 };
                let pts = (0..=24)
                    .map(|k| {
                        let t = k as f32 / 24.0;
                        a.lerp(b, t) + side * (t * PI).sin()
                    })
                    .collect::<Vec<_>>();
                Lane::new(pts)
            })
            .collect::<Vec<_>>();
        let features = features(map, &lanes, &air, beacon);
        let mut blocked = HashSet::new();
        for x in 0..COLS {
            for y in 0..ROWS {
                let c = IVec2::new(x, y);
                let p = cell_center(c);
                if lanes.iter().any(|l| l.distance(p.xz()) < 1.75) || (c - IVec2::new(end.0, end.1)).abs().max_element() <= 1 {
                    blocked.insert(c);
                }
                if features.iter().any(|f| f.at.distance(p.xz()) < f.r + if f.h > 0.0 { 0.9 } else { 0.5 }) {
                    blocked.insert(c);
                }
            }
        }
        let open: Vec<_> = lanes.iter().map(|l| worm_windows(l.len)).collect();
        let (mut road, mut tunnels) = (HashSet::new(), HashSet::new());
        for (l, w) in lanes.iter().zip(&open) {
            let mut d = 3.0;
            while d < l.len {
                let near = world_to_cell(l.sample(d).0).filter(|c| blocked.contains(c) && (*c - IVec2::new(end.0, end.1)).abs().max_element() > 1);
                // Judge each cell by the road at its middle; corners are cut a little short of it.
                if let Some(c) = near.filter(|c| l.sample(d).0.distance(cell_center(*c)) < 0.7) {
                    road.insert(c);
                    if w.iter().all(|&(a, b)| d < a || d > b) {
                        tunnels.insert(c);
                    }
                }
                d += 0.25;
            }
        }
        // Keep the original draw order. Only these rocks affect legal placements.
        let mut scenery_rng = StdRng::seed_from_u64(def.seed);
        let mut boulders = Vec::with_capacity(15);
        for _ in 0..4096 {
            let cell = IVec2::new(scenery_rng.random_range(1..COLS - 1), scenery_rng.random_range(0..ROWS));
            if blocked.insert(cell) {
                let (model, scale) = pick(&mut scenery_rng, def.land.boulders);
                let rotation = Quat::from_rotation_y(scenery_rng.random_range(0.0..TAU));
                boulders.push((cell, model, scale, rotation));
                if boulders.len() == 15 { break; }
            }
        }
        let mut field = Self { boulders, scenery_rng, map, lanes, air, blocked, road, tunnels, open, towers: default(), decor: default(), beacon, features, level: vec![] };
        // The highest ground under the foundation counts, so that no hill pokes through it.
        let around: Vec<Vec2> = (0..9).map(|k| if k == 0 { Vec2::ZERO } else { Vec2::from_angle(k as f32 / 8.0 * TAU) * 0.85 }).collect();
        field.level = (0..COLS * ROWS)
            .map(|k| {
                let p = cell_center(IVec2::new(k % COLS, k / COLS)).xz();
                around.iter().map(|o| field.land(p + *o)).fold(f32::MIN, f32::max)
            })
            .collect();
        field
    }

    /// Whether this kind of tower fits here.
    pub fn can_place(&self, k: TowerKind, c: IVec2) -> bool {
        if k.on_road() { self.road.contains(&c) && !self.towers.contains_key(&c) } else { self.can_build(c) }
    }

    /// Where a tower of this kind stands in that cell.
    pub fn spot(&self, k: TowerKind, c: IVec2) -> Vec3 {
        let p = cell_center(c);
        p + Vec3::Y * if k.on_road() { self.road_level(p) } else { self.level[(c.y * COLS + c.x) as usize] }
    }

    /// Which way it faces there. A barricade lies across the road.
    pub fn facing(&self, k: TowerKind, c: IVec2) -> Quat {
        if k != TowerKind::Barricade {
            return Quat::IDENTITY;
        }
        let p = cell_center(c);
        let near = |l: &Lane| (0..=(l.len * 4.0) as i32).map(|i| l.sample(i as f32 * 0.25)).map(|(q, dir)| (q.distance_squared(p), dir)).min_by(|a, b| a.0.total_cmp(&b.0));
        let best = self.lanes.iter().filter_map(near).min_by(|a, b| a.0.total_cmp(&b.0));
        best.map_or(Quat::IDENTITY, |(_, dir)| Transform::default().looking_to(dir, Vec3::Y).rotation)
    }

    pub fn can_build(&self, c: IVec2) -> bool {
        (0..COLS).contains(&c.x) && (0..ROWS).contains(&c.y) && !self.blocked.contains(&c) && !self.towers.contains_key(&c)
    }

    pub fn path_distance(&self, p: Vec2) -> f32 {
        self.lanes.iter().map(|l| l.distance(p)).fold(f32::MAX, f32::min)
    }

}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn hash(p: IVec2) -> f32 {
    let mut n = (p.x as u32).wrapping_mul(374_761_393).wrapping_add((p.y as u32).wrapping_mul(668_265_263));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xffff) as f32 / 65535.0
}

/// Value noise; `wrap` makes it tile.
pub fn noise(p: Vec2, wrap: i32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let i = i.as_ivec2();
    let h = |x: i32, y: i32| {
        let c = i + IVec2::new(x, y);
        hash(if wrap > 0 { c.rem_euclid(IVec2::splat(wrap)) } else { c })
    };
    let a = h(0, 0) + (h(1, 0) - h(0, 0)) * u.x;
    let b = h(0, 1) + (h(1, 1) - h(0, 1)) * u.x;
    a + (b - a) * u.y
}

pub fn fbm(mut p: Vec2, oct: u32) -> f32 {
    let (mut s, mut a, mut n) = (0.0, 0.5, 0.0);
    for _ in 0..oct {
        s += a * noise(p, 0);
        n += a;
        p = p * 2.03 + 17.0;
        a *= 0.5;
    }
    s / n
}

// ---------------------------------------------------------------- scenery

/// Landscape models get their neutral materials swapped for these.
#[derive(Resource, Default)]
pub struct Palette(pub HashMap<&'static str, Handle<StandardMaterial>>);

#[derive(Component)]
pub struct Tinted;

#[allow(clippy::too_many_arguments)]
pub fn build_level(
    commands: &mut Commands,
    field: &mut Field,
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

    let mut rng = field.scenery_rng.clone();
    let spin = |rng: &mut StdRng| Quat::from_rotation_y(rng.random_range(0.0..TAU));
    for &(cell, model, scale, rotation) in &field.boulders {
        let p = cell_center(cell);
        commands.spawn((Level, Tinted, models.scene(model), Transform::from_xyz(p.x, relief.ground(p) - 0.03, p.z).with_rotation(rotation).with_scale(Vec3::splat(scale))));
    }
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
            field.decor.entry(c).or_default().push(e);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barricades_lie_across_the_road() {
        let f = Field::new(0);
        // The first stretch runs along X, the second along Z.
        for (c, along) in [((3, 3), Vec3::X), ((6, 7), Vec3::Z)] {
            let c = IVec2::new(c.0, c.1);
            assert!(f.can_place(TowerKind::Barricade, c));
            assert!((f.facing(TowerKind::Barricade, c) * Vec3::NEG_Z).dot(along) > 0.99, "{c}");
        }
    }

    #[test]
    fn seeded_rocks_block_the_same_cells_before_any_model_loads() {
        for map in 0..MAPS.len() {
            let field = Field::new(map);
            assert_eq!(field.boulders.len(), 15);
            assert_eq!(field.boulders, Field::new(map).boulders);
            for (cell, ..) in field.boulders.iter() {
                assert!(!field.can_build(*cell) && !field.road.contains(cell));
            }
        }
    }

    #[test]
    fn mines_on_the_road_and_nothing_else() {
        for (m, map) in MAPS.iter().enumerate() {
            let f = Field::new(m);
            assert!(f.road.len() > 30, "{}", map.name);
            for x in 0..COLS {
                for y in 0..ROWS {
                    let c = IVec2::new(x, y);
                    assert!(!(f.can_place(TowerKind::Minefield, c) && f.can_place(TowerKind::Muster, c)), "{c}");
                }
            }
            let beacon = world_to_cell(f.beacon).unwrap();
            assert!(f.road.iter().all(|c| f.blocked.contains(c) && (*c - beacon).abs().max_element() > 1));
        }
    }

    #[test]
    fn worms_dive_and_surface_on_every_road() {
        for (m, map) in MAPS.iter().enumerate() {
            let f = Field::new(m);
            assert!(f.tunnels.len() >= 10 && f.tunnels.is_subset(&f.road));
            for (l, w) in f.lanes.iter().zip(&f.open) {
                assert!(w.len() >= 4, "{}: {w:?}", map.name);
                let tunnels: Vec<f32> = w.windows(2).map(|p| p[1].0 - p[0].1).collect();
                assert!(tunnels.iter().all(|t| *t < 20.0), "{}: {tunnels:?}", map.name);
                // Mines have to matter: out of reach for a good part of the road, but not for most of it.
                let safe = tunnels.iter().map(|t| t - WORM_LEN).sum::<f32>() / l.len;
                assert!((0.35..0.55).contains(&safe), "{}: {safe}", map.name);
                // The guns around the Beacon always get their chance.
                assert!(w.last().unwrap().1 > l.len && l.len - w.last().unwrap().0 >= 7.0);
            }
        }
    }
}
