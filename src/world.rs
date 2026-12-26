//! Level geometry: lanes, terrain, scenery, lighting and the camera.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    camera::Hdr,
    core_pipeline::tonemapping::Tonemapping,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    input::{
        gestures::PinchGesture,
        mouse::{AccumulatedMouseMotion, MouseScrollUnit, MouseWheel},
    },
    light::{CascadeShadowConfigBuilder, NotShadowCaster},
    mesh::{Indices, PrimitiveTopology},
    post_process::bloom::Bloom,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use rand::{Rng, SeedableRng, rngs::StdRng};

use crate::{
    data::*,
    game::{Level, Models, Run},
    ui::PointerOverUi,
};

pub const PATH_DEPTH: f32 = 0.30;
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

    fn distance(&self, p: Vec2) -> f32 {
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

#[derive(Resource)]
pub struct Field {
    pub map: usize,
    pub lanes: Vec<Lane>,
    pub air: Vec<Lane>,
    pub blocked: HashSet<IVec2>,
    /// Road cells, where only a Minefield may go.
    pub road: HashSet<IVec2>,
    /// The part of `road` that a Sexton passes underneath.
    pub tunnels: HashSet<IVec2>,
    /// By lane: where a Sexton is above ground.
    pub open: Vec<Vec<(f32, f32)>>,
    pub towers: HashMap<IVec2, Entity>,
    pub decor: HashMap<IVec2, Vec<Entity>>,
    pub beacon: Vec3,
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
            .collect();
        let mut blocked = HashSet::new();
        for x in 0..COLS {
            for y in 0..ROWS {
                let c = IVec2::new(x, y);
                let p = cell_center(c);
                if lanes.iter().any(|l| l.distance(p.xz()) < 1.75) || (c - IVec2::new(end.0, end.1)).abs().max_element() <= 1 {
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
        Self { map, lanes, air, blocked, road, tunnels, open, towers: default(), decor: default(), beacon }
    }

    /// Whether this kind of tower fits here. Mines go on the road, everything else beside it.
    pub fn can_place(&self, k: TowerKind, c: IVec2) -> bool {
        if k == TowerKind::Minefield { self.road.contains(&c) && !self.towers.contains_key(&c) } else { self.can_build(c) }
    }

    /// Where a tower of this kind stands in that cell.
    pub fn spot(k: TowerKind, c: IVec2) -> Vec3 {
        cell_center(c) - Vec3::Y * if k == TowerKind::Minefield { PATH_DEPTH } else { 0.0 }
    }

    pub fn can_build(&self, c: IVec2) -> bool {
        !self.blocked.contains(&c) && !self.towers.contains_key(&c)
    }

    fn path_distance(&self, p: Vec2) -> f32 {
        self.lanes.iter().map(|l| l.distance(p)).fold(f32::MAX, f32::min)
    }

    pub fn height(&self, p: Vec2) -> f32 {
        let d = self.path_distance(p);
        let s = MAPS[self.map].seed as f32 * 13.7;
        let mut h = -PATH_DEPTH * (1.0 - smooth(1.12, 1.52, d));
        let half = Vec2::new(COLS as f32, ROWS as f32) * CELL / 2.0 + 1.0;
        let e = (p.abs() - half).max(Vec2::ZERO).length();
        if e > 0.0 {
            let near_road = smooth(2.5, 9.0, d);
            // Keep the camera side low so it never hides the field.
            let south = 1.0 - 0.70 * smooth(-8.0, 10.0, p.y);
            let n = fbm(p * 0.055 + s, 4);
            let ridge = 1.0 - (fbm(p * 0.035 + s + 40.0, 3) * 2.0 - 1.0).abs();
            h += smooth(0.0, 26.0, e) * near_road * south * (n * 6.0 + ridge * ridge * 9.0 - 1.0);
        }
        h
    }
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(p: IVec2) -> f32 {
    let mut n = (p.x as u32).wrapping_mul(374_761_393).wrapping_add((p.y as u32).wrapping_mul(668_265_263));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xffff) as f32 / 65535.0
}

/// Value noise; `wrap` makes it tile.
fn noise(p: Vec2, wrap: i32) -> f32 {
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

fn fbm(mut p: Vec2, oct: u32) -> f32 {
    let (mut s, mut a, mut n) = (0.0, 0.5, 0.0);
    for _ in 0..oct {
        s += a * noise(p, 0);
        n += a;
        p = p * 2.03 + 17.0;
        a *= 0.5;
    }
    s / n
}

// ---------------------------------------------------------------- terrain

/// Tiling gravel texture pair (albedo multiplier, normal map), with mipmaps.
fn ground_textures(images: &mut Assets<Image>) -> (Handle<Image>, Handle<Image>) {
    const N: usize = 256;
    let height = |x: usize, y: usize| {
        let p = Vec2::new((x % N) as f32, (y % N) as f32) / N as f32;
        let grains = noise(p * 64.0, 64);
        noise(p * 8.0, 8) * 0.40 + noise(p * 24.0, 24) * 0.30 + grains * grains * 0.45
    };
    let mut col = Vec::with_capacity(N * N);
    let mut nor = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let h = height(x, y);
            let v = 0.74 + 0.30 * h;
            col.push([v, v, v, 1.0]);
            let n = Vec3::new(height(x + N - 1, y) - height(x + 1, y), height(x, y + N - 1) - height(x, y + 1), 0.42).normalize();
            nor.push([n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, n.z * 0.5 + 0.5, 1.0]);
        }
    }
    let mut make = |mut level: Vec<[f32; 4]>| {
        let (mut size, mut bytes, mut mips) = (N, Vec::new(), 0);
        loop {
            bytes.extend(level.iter().flatten().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
            mips += 1;
            if size == 1 {
                break;
            }
            let half = size / 2;
            level = (0..half * half)
                .map(|i| {
                    let (x, y) = (i % half * 2, i / half * 2);
                    std::array::from_fn(|c| {
                        (level[y * size + x][c] + level[y * size + x + 1][c] + level[(y + 1) * size + x][c] + level[(y + 1) * size + x + 1][c]) / 4.0
                    })
                })
                .collect();
            size = half;
        }
        let mut img = Image::new_uninit(
            Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        img.data = Some(bytes);
        img.texture_descriptor.mip_level_count = mips;
        img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            anisotropy_clamp: 8,
            ..ImageSamplerDescriptor::linear()
        });
        images.add(img)
    };
    (make(col), make(nor))
}

fn terrain_mesh(field: &Field) -> Mesh {
    let def = &MAPS[field.map];
    // Fine grid under the playing field, coarse in the hills.
    let axis = |lo: f32, a: f32, b: f32, hi: f32| {
        let mut v = vec![];
        let mut x = lo;
        while x < hi {
            v.push(x);
            x += if x >= a && x < b { 0.25 } else { 1.0 };
        }
        v
    };
    let (xs, zs) = (axis(-105.0, -29.0, 29.0, 105.0), axis(-110.0, -19.0, 20.0, 60.0));
    let (nx, nz) = (xs.len(), zs.len());
    let at = |i: usize, j: usize| Vec2::new(xs[i.min(nx - 1)], zs[j.min(nz - 1)]);
    let h: Vec<f32> = (0..nx * nz).map(|k| field.height(at(k % nx, k / nx))).collect();
    let get = |i: usize, j: usize| h[j.min(nz - 1) * nx + i.min(nx - 1)];
    let [light, mid, dark] = def.ground.map(|c| c.to_linear().to_vec3());
    let rock = def.rock.to_linear().to_vec3();
    let glow = def.crystal.to_vec3().normalize();
    let (mut pos, mut nor, mut uv, mut col, mut tan) = (vec![], vec![], vec![], vec![], vec![]);
    for j in 0..nz {
        for i in 0..nx {
            let p = at(i, j);
            let y = get(i, j);
            let (a, b) = (at(i.saturating_sub(1), j.saturating_sub(1)), at(i + 1, j + 1));
            let n = Vec3::new((get(i.saturating_sub(1), j) - get(i + 1, j)) / (b.x - a.x), 1.0, (get(i, j.saturating_sub(1)) - get(i, j + 1)) / (b.y - a.y)).normalize();
            let d = field.path_distance(p);
            let patch = fbm(p * 0.13 + def.seed as f32, 4);
            let mut c = mid.lerp(light, smooth(0.32, 0.68, patch));
            // Trodden road, darker toward the middle, with a pale crumbling lip.
            let ragged = d + (noise(p * 1.9, 0) - 0.5) * 0.34 + (noise(p * 5.0, 0) - 0.5) * 0.16;
            let road = 1.0 - smooth(1.22, 1.44, ragged);
            let ruts = (1.0 - ((d - 0.62) / 0.24).abs()).max(0.0);
            c = c.lerp(dark * (0.92 + 0.35 * noise(p * 2.6, 0)) * (1.0 - 0.28 * ruts), road * 0.94);
            c = c.lerp(light * 1.16, (1.0 - ((ragged - 1.68) / 0.24).abs()).max(0.0) * 0.7);
            c = c.lerp(rock * 0.8, smooth(0.93, 0.74, n.y));
            // Ore dust seeps up near the hive.
            let (sx, _) = field.lanes[0].sample(0.0);
            c = c.lerp(c * 0.55 + glow * 0.05, 1.0 - smooth(1.0, 9.0, p.distance(sx.xz())));
            pos.push([p.x, y, p.y]);
            nor.push(n.to_array());
            uv.push([p.x / 5.0, p.y / 5.0]);
            col.push([c.x, c.y, c.z, 1.0]);
            tan.push([1.0, 0.0, 0.0, 1.0]);
        }
    }
    let mut idx = Vec::with_capacity(nx * nz * 6);
    for j in 0..nz as u32 - 1 {
        for i in 0..nx as u32 - 1 {
            let a = j * nx as u32 + i;
            let b = a + nx as u32;
            idx.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tan)
        .with_inserted_indices(Indices::U32(idx))
}

/// Landscape models get their neutral materials swapped for these.
#[derive(Resource, Default)]
pub struct Palette(pub HashMap<&'static str, Handle<StandardMaterial>>);

#[derive(Component)]
pub struct Tinted;

pub fn build_level(
    commands: &mut Commands,
    field: &mut Field,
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

    let (albedo, normal) = ground_textures(images);
    commands.spawn((
        Level,
        Mesh3d(meshes.add(terrain_mesh(field))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(albedo),
            normal_map_texture: Some(normal),
            perceptual_roughness: 0.96,
            reflectance: 0.18,
            ..default()
        })),
    ));

    commands.spawn((
        Level,
        DirectionalLight { color: def.sun, illuminance: def.sun_lux, shadow_maps_enabled: true, ..default() },
        Transform::default().looking_to(def.sun_dir, Vec3::Y),
        CascadeShadowConfigBuilder { num_cascades: 3, maximum_distance: 130.0, first_cascade_far_bound: 48.0, ..default() }.build(),
    ));

    commands.spawn((Level, models.scene("beacon"), Transform::from_translation(field.beacon).with_scale(Vec3::splat(0.95))));
    for lane in &field.lanes {
        let (p, dir) = lane.sample(0.0);
        commands.spawn((Level, models.scene("burrow"), Transform::from_translation(p - dir * 0.6 - Vec3::Y * 0.25).looking_to(dir, Vec3::Y).with_scale(Vec3::splat(1.15))));
        commands.spawn((
            Level,
            PointLight { color: Color::srgb(1.0, 0.25, 0.6), intensity: 260_000.0, range: 11.0, ..default() },
            Transform::from_translation(p + Vec3::Y * 1.6),
        ));
    }

    let mut rng = StdRng::seed_from_u64(def.seed);
    let spin = |rng: &mut StdRng| Quat::from_rotation_y(rng.random_range(0.0..TAU));

    // Inside the field: a few boulders that block building, plus shrubs that get cleared.
    let mut placed = 0;
    while placed < 15 {
        let c = IVec2::new(rng.random_range(1..COLS - 1), rng.random_range(0..ROWS));
        if field.can_build(c) {
            let m = ["prop_rock_a", "prop_crystal", "prop_columns", "prop_rock_a"][placed % 4];
            let s = if m == "prop_columns" { rng.random_range(0.55..0.7) } else { rng.random_range(0.85..1.1) };
            commands.spawn((Level, Tinted, models.scene(m), Transform::from_translation(cell_center(c)).with_rotation(spin(&mut rng)).with_scale(Vec3::splat(s))));
            field.blocked.insert(c);
            placed += 1;
        }
    }
    for _ in 0..70 {
        let c = IVec2::new(rng.random_range(0..COLS), rng.random_range(0..ROWS));
        if field.can_build(c) {
            let off = Vec3::new(rng.random_range(-0.7..0.7), 0.0, rng.random_range(-0.7..0.7));
            let m = if rng.random_bool(0.25) { "prop_bulb" } else { "prop_fan" };
            let e = commands
                .spawn((Level, Tinted, models.scene(m), Transform::from_translation(cell_center(c) + off).with_rotation(spin(&mut rng)).with_scale(Vec3::splat(rng.random_range(0.5..0.95)))))
                .id();
            field.decor.entry(c).or_default().push(e);
        }
    }

    // Outside: big silhouettes, denser toward the horizon.
    let half = Vec2::new(COLS as f32, ROWS as f32) * CELL / 2.0;
    let mut n = 0;
    while n < 150 {
        let p = Vec2::new(rng.random_range(-70.0..70.0), rng.random_range(-68.0..34.0));
        let e = (p.abs() - half).max(Vec2::ZERO).length();
        if e < 1.6 || field.path_distance(p) < 4.0 {
            continue;
        }
        n += 1;
        let (m, s) = match rng.random_range(0..100) {
            0..=9 if e > 6.0 && p.y < 0.0 => ("prop_arch", rng.random_range(1.4..2.8)),
            10..=29 if e > 3.0 && p.y < 18.0 => ("prop_columns", rng.random_range(1.2..2.8)),
            30..=49 if p.y < 18.0 => ("prop_rock_b", rng.random_range(1.0..2.4)),
            50..=62 => ("prop_crystal", rng.random_range(1.0..2.0)),
            63..=76 => ("prop_rock_a", rng.random_range(1.0..2.2)),
            77..=84 => ("prop_bulb", rng.random_range(0.9..1.5)),
            _ => ("prop_fan", rng.random_range(0.8..1.6)),
        };
        commands.spawn((
            Level,
            Tinted,
            models.scene(m),
            Transform::from_xyz(p.x, field.height(p) - 0.12 * s, p.y).with_rotation(spin(&mut rng)).with_scale(Vec3::splat(s)),
        ));
    }
    let wreck = Vec2::new(-9.0, -21.5);
    commands.spawn((Level, Tinted, models.scene("prop_lander"), Transform::from_xyz(wreck.x, field.height(wreck) - 0.2, wreck.y).with_rotation(Quat::from_rotation_y(2.1)).with_scale(Vec3::splat(1.7))));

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
        commands.spawn((Level, models.scene(m), Transform::from_translation(b + Vec3::new(dx, 0.0, dz)).with_rotation(Quat::from_rotation_y(r)).with_scale(Vec3::splat(s))));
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

pub fn sweep_beacon(time: Res<Time<Real>>, mut q: Query<&mut Transform, With<BeaconSweep>>) {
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
    run: Res<Run>,
    mut rig: ResMut<CameraRig>,
    mut cam: Single<&mut Transform, With<MainCamera>>,
) {
    let dt = time.delta_secs().min(0.05);
    if run.demo {
        // Menu backdrop: slow drift around the field.
        wheel.clear();
        pinch.clear();
        let t = time.elapsed_secs();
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

    let k = 1.0 - (-dt * if run.demo { 1.5 } else { 11.0 }).exp();
    let (f, y, d) = rig.cur;
    rig.cur = (f.lerp(rig.focus, k), y + (rig.yaw - y) * k, d + (rig.dist - d) * k);
    rig.shake = (rig.shake - dt * 1.6).max(0.0);
    let (f, y, d) = rig.cur;
    // Zooming in also tips the view toward the horizon.
    let tilt = if run.demo { 0.60 } else { 0.60 + 0.34 * smooth(14.0, 46.0, d) };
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
    fn mines_on_the_road_and_nothing_else() {
        for m in 0..MAPS.len() {
            let f = Field::new(m);
            assert!(f.road.len() > 30, "{}", MAPS[m].name);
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
        for m in 0..MAPS.len() {
            let f = Field::new(m);
            assert!(f.tunnels.len() >= 10 && f.tunnels.is_subset(&f.road));
            for (l, w) in f.lanes.iter().zip(&f.open) {
                assert!(w.len() >= 4, "{}: {w:?}", MAPS[m].name);
                let tunnels: Vec<f32> = w.windows(2).map(|p| p[1].0 - p[0].1).collect();
                assert!(tunnels.iter().all(|t| *t < 20.0), "{}: {tunnels:?}", MAPS[m].name);
                // Mines have to matter: out of reach for a good part of the road, but not for most of it.
                let safe = tunnels.iter().map(|t| t - WORM_LEN).sum::<f32>() / l.len;
                assert!((0.35..0.55).contains(&safe), "{}: {safe}", MAPS[m].name);
                // The guns around the Beacon always get their chance.
                assert!(w.last().unwrap().1 > l.len && l.len - w.last().unwrap().0 >= 7.0);
            }
        }
    }
}
