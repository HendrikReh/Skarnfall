//! The lie of the land: relief, layered cliffs, table mountains, basins, rubble and what drifts through the air.
//! Nothing here touches the rules. Ranges and speeds are measured on the flat.

use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use rand::{Rng, SeedableRng, rngs::StdRng};

use crate::{
    data::*,
    game::{Level, Run},
    world::{CameraRig, Field, Lane, fbm, hash, noise, smooth},
};

/// How deep the road is cut into the land. It rises to the Beacon's doorstep at the end.
pub const ROAD_DEPTH: f32 = 0.60;
const DOORSTEP: f32 = 0.12;
/// Half the width of the road's floor, and where the land begins again.
const FLOOR: f32 = 1.06;

pub const HALF: Vec2 = Vec2::new(COLS as f32 * CELL / 2.0, ROWS as f32 * CELL / 2.0);

/// A table mountain (height above zero) or a basin (below).
#[derive(Clone, Copy, Debug)]
pub struct Feature {
    pub at: Vec2,
    pub r: f32,
    pub h: f32,
}

/// How far outside the playing field a point is.
pub fn outside(p: Vec2) -> f32 {
    (p.abs() - HALF).max(Vec2::ZERO).length()
}

/// Picks places for table mountains and basins, inside the field only where no tower would miss the room.
pub fn features(map: usize, lanes: &[Lane], air: &[Lane], beacon: Vec3) -> Vec<Feature> {
    let l = &MAPS[map].land;
    let mut rng = StdRng::seed_from_u64(MAPS[map].seed * 7 + 5);
    let mut out: Vec<Feature> = vec![];
    let near = |lanes: &[Lane], p: Vec2| lanes.iter().map(|l| l.distance(p)).fold(f32::MAX, f32::min);
    // Road within reach of a tower that would stand there.
    let worth = |p: Vec2| lanes.iter().map(|l| (0..(l.len * 2.0) as i32).filter(|i| l.sample(*i as f32 * 0.5).0.xz().distance(p) < 8.0).count()).sum::<usize>() as f32 * 0.5;
    let inside = l.mesas + l.basins;
    let mut tries = 0;
    while out.len() < inside + 9 && tries < 20_000 {
        tries += 1;
        let inner = out.len() < inside;
        let high = if inner { out.len() < l.mesas } else { rng.random_bool(0.62) };
        let p = if inner { Vec2::new(rng.random_range(-24.0..24.0), rng.random_range(-14.5..14.5)) } else { Vec2::new(rng.random_range(-40.0..40.0), rng.random_range(-27.0..22.0)) };
        let r = if inner { rng.random_range(1.5..2.3) } else { rng.random_range(2.4..4.6) };
        // Give up a little more room the longer the search takes.
        let limit = 8.0 + tries as f32 * 0.004;
        let room = if inner { r + 3.6 } else { r + 2.4 };
        let clear = near(lanes, p) > room && p.distance(beacon.xz()) > r + 6.0 && out.iter().all(|f| f.at.distance(p) > f.r + r + 1.0) && l.sights.iter().all(|s| Vec2::new(s.1, s.2).distance(p) > r + 3.0);
        if !clear || (inner && worth(p) > limit) || (!inner && outside(p) < r + 0.6) {
            continue;
        }
        // Nothing tall where it would hide the road from the camera or stand in the way of flyers.
        if high && (near(air, p) < r + 1.2 || (!inner && p.y > 6.0 && p.x.abs() < 31.0)) {
            continue;
        }
        let h = match (high, inner) {
            (true, true) => rng.random_range(1.7..2.7),
            (true, false) => rng.random_range(3.0..6.5),
            (false, true) => -rng.random_range(0.8..1.1),
            (false, false) => -rng.random_range(0.9..1.5),
        };
        out.push(Feature { at: p, r, h });
    }
    out
}

impl Field {
    /// Height of the road's floor.
    pub fn road_level(&self, p: Vec3) -> f32 {
        -(DOORSTEP + (ROAD_DEPTH - DOORSTEP) * smooth(3.4, 9.0, p.xz().distance(self.beacon.xz())))
    }

    /// Where the lane runs, on the road's floor.
    pub fn floor(&self, lane: usize, d: f32) -> (Vec3, Vec3) {
        let (p, dir) = self.lanes[lane].sample_past(d);
        (p + Vec3::Y * self.road_level(p), dir)
    }

    /// The land as it would be without the road.
    pub fn land(&self, p: Vec2) -> f32 {
        self.land_at(p, self.path_distance(p))
    }

    fn land_at(&self, p: Vec2, d: f32) -> f32 {
        let def = &MAPS[self.map];
        let (l, s) = (&def.land, def.seed as f32 * 13.7);
        // Level ground around the Beacon.
        let calm = smooth(4.0, 9.0, p.distance(self.beacon.xz()));
        let roll = fbm(p * 0.085 + s, 3);
        let away = smooth(2.2, 7.5, d);
        let mut h = calm * (0.24 * roll + away * l.hills * (roll * 1.8 - 0.55));
        // Ripples, broken up by a second noise so that they come and go.
        let (rh, len) = l.ripples;
        let warp = noise(p * 0.22 + s, 0) * 5.0;
        h += rh * ((p.x * 0.35 + p.y) * TAU / len + warp).sin() * smooth(1.6, 2.6, d) * smooth(0.25, 0.7, noise(p * 0.16 + s + 9.0, 0));
        let e = outside(p);
        if e > 0.0 {
            let near_road = smooth(2.5, 9.0, d);
            // Keep the camera side low so it never hides the field.
            let south = 1.0 - 0.82 * smooth(-8.0, 10.0, p.y);
            let n = fbm(p * 0.055 + s, 4);
            let ridge = 1.0 - (fbm(p * 0.035 + s + 40.0, 3) * 2.0 - 1.0).abs();
            let mut m = smooth(0.4, 19.0, e) * near_road * south * (n * 6.0 + ridge * ridge * l.peaks - 1.0);
            if l.terrace > 0.0 {
                let t = m / l.terrace + (noise(p * 0.5 + s, 0) - 0.5) * 0.35;
                m = l.terrace * (t.floor() + smooth(0.62, 0.95, t - t.floor()));
            }
            h += m;
        }
        for f in &self.features {
            let q = p.distance(f.at) / f.r;
            if q > 1.9 {
                continue;
            }
            let q = q + (noise(p * 0.9 + s, 0) - 0.5) * 0.30 + (noise(p * 2.7 + s, 0) - 0.5) * 0.10;
            if f.h > 0.0 {
                // Scree at the foot.
                h += 0.55 * (1.0 - smooth(0.9, 1.6, q));
            } else {
                h += f.h * (1.0 - smooth(0.50, 1.0, q)) + 0.34 * (-((q - 1.14) / 0.17).powi(2)).exp();
            }
        }
        h
    }

    /// The surface: the land with the road cut into it.
    pub fn height(&self, p: Vec2) -> f32 {
        let d = self.path_distance(p);
        self.height_at(p, d)
    }

    fn height_at(&self, p: Vec2, d: f32) -> f32 {
        // The cliffs stand in front of this slope and hide it.
        let w = smooth(FLOOR + 0.30, FLOOR + 0.50, d);
        let floor = self.road_level(Vec3::new(p.x, 0.0, p.y)) + 0.05 * (noise(p * 1.7, 0) - 0.5);
        if w <= 0.0 { floor } else { floor + (self.land_at(p, d) - floor) * w }
    }
}

// ---------------------------------------------------------------- lookup

/// Heights of the surface on a grid, for everything that has to stand, lie or fall on it.
#[derive(Resource, Default)]
pub struct Relief {
    h: Vec<f32>,
}
const LO: Vec2 = Vec2::new(-34.0, -27.0);
const STEP: f32 = 0.25;
const NX: usize = 273;
const NZ: usize = 197;

impl Relief {
    pub fn new(field: &Field) -> Self {
        Self { h: (0..NX * NZ).map(|k| field.height(LO + Vec2::new((k % NX) as f32, (k / NX) as f32) * STEP)).collect() }
    }

    pub fn ground(&self, p: Vec3) -> f32 {
        if self.h.is_empty() {
            return 0.0;
        }
        let q = ((p.xz() - LO) / STEP).clamp(Vec2::ZERO, Vec2::new(NX as f32 - 1.001, NZ as f32 - 1.001));
        let (i, f) = (q.floor(), q - q.floor());
        let at = |x: usize, z: usize| self.h[(i.y as usize + z) * NX + i.x as usize + x];
        let (a, b) = (at(0, 0) + (at(1, 0) - at(0, 0)) * f.x, at(0, 1) + (at(1, 1) - at(0, 1)) * f.x);
        a + (b - a) * f.y
    }

    /// The point on the ground, a little lifted.
    pub fn on(&self, p: Vec3, up: f32) -> Vec3 {
        Vec3::new(p.x, self.ground(p) + up, p.z)
    }

    /// Leans something flat of this size against the slope.
    pub fn tilt(&self, p: Vec3, r: f32) -> Quat {
        let d = |v: Vec3| self.ground(p + v * r) - self.ground(p - v * r);
        Quat::from_rotation_arc(Vec3::Y, Vec3::new(-d(Vec3::X), 2.0 * r, -d(Vec3::Z)).normalize_or(Vec3::Y))
    }

    /// Where a line of sight meets the ground.
    pub fn pick(&self, ray: Ray3d) -> Option<Vec3> {
        let dir = *ray.direction;
        if dir.y > -0.05 {
            return None;
        }
        let from = ((ray.origin.y - 4.0) / -dir.y).max(0.0);
        let to = (ray.origin.y + 2.0) / -dir.y;
        let mut t = from;
        while t < to {
            let p = ray.origin + dir * t;
            if p.y <= self.ground(p) {
                return Some(self.on(p, 0.0));
            }
            t += 0.12;
        }
        Some(self.on(ray.origin + dir * to, 0.0))
    }

    /// A circular sheet that lies on the ground.
    pub fn drape(&self, c: Vec3, r: f32, up: f32) -> Mesh {
        const RINGS: u32 = 26;
        const SPOKES: u32 = 72;
        let (mut pos, mut idx) = (vec![self.on(c, up).to_array()], vec![]);
        for i in 1..=RINGS {
            for k in 0..SPOKES {
                let a = k as f32 / SPOKES as f32 * TAU;
                pos.push(self.on(c + Vec3::new(a.cos(), 0.0, a.sin()) * r * i as f32 / RINGS as f32, up).to_array());
                let (n, at) = ((k + 1) % SPOKES, |ring: u32, k: u32| 1 + (ring - 1) * SPOKES + k);
                if i == 1 {
                    idx.extend([0, at(1, n), at(1, k)]);
                } else {
                    idx.extend([at(i - 1, k), at(i - 1, n), at(i, k), at(i, k), at(i - 1, n), at(i, n)]);
                }
            }
        }
        let nor = vec![[0.0, 1.0, 0.0]; pos.len()];
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
            .with_inserted_indices(Indices::U32(idx))
    }

    pub fn circle(&self, c: Vec3, r: f32, up: f32) -> impl Iterator<Item = Vec3> {
        (0..=120).map(move |k| {
            let a = k as f32 / 120.0 * TAU;
            self.on(c + Vec3::new(a.cos(), 0.0, a.sin()) * r, up)
        })
    }
}

// ---------------------------------------------------------------- ground

/// Distance to the nearest of a tiling set of random points, and how much farther the second one is.
fn cells(p: Vec2, wrap: i32) -> (f32, f32, f32) {
    let i = p.floor().as_ivec2();
    let (mut a, mut b, mut id) = (9.0f32, 9.0f32, 0.0);
    for y in -1..=1 {
        for x in -1..=1 {
            let c = i + IVec2::new(x, y);
            let w = c.rem_euclid(IVec2::splat(wrap));
            let q = c.as_vec2() + Vec2::new(hash(w), hash(w + 71)) * 0.9;
            let d = q.distance(p);
            if d < a {
                (a, b, id) = (d, a, hash(w + 131));
            } else if d < b {
                b = d;
            }
        }
    }
    (a, b - a, id)
}

/// Tiling texture pair (albedo multiplier, normal map) with mipmaps, one kind per map.
pub fn ground_textures(soil: Soil, images: &mut Assets<Image>) -> (Handle<Image>, Handle<Image>) {
    const N: usize = 512;
    let heights: Vec<f32> = (0..N * N)
        .map(|k| {
            let p = Vec2::new((k % N) as f32, (k / N) as f32) / N as f32;
            let grains = noise(p * 128.0, 128).powi(2);
            match soil {
                Soil::Sand => {
                    let wave = (TAU * (14.0 * p.y + 1.6 * noise(p * 5.0, 5) + 0.5 * noise(p * 11.0, 11))).sin() * 0.5 + 0.5;
                    wave.powf(1.6) * 0.42 * smooth(0.25, 0.75, noise(p * 4.0 + 3.0, 4)) + noise(p * 40.0, 40) * 0.22 + grains * 0.30
                }
                Soil::Ice => {
                    let scour = noise(Vec2::new(p.x * 9.0, p.y * 70.0), 630);
                    let (_, edge, _) = cells(p * 5.0, 5);
                    noise(p * 12.0, 12) * 0.40 + scour * 0.26 + grains * 0.16 - 0.55 * (1.0 - smooth(0.0, 0.028, edge)) * smooth(0.45, 0.6, noise(p * 3.0, 3))
                }
                Soil::Slabs => {
                    let bent = p * 9.0 + Vec2::new(noise(p * 18.0, 18), noise(p * 18.0 + 5.0, 18)) * 0.22;
                    let (_, edge, id) = cells(bent, 9);
                    smooth(0.0, 0.16, edge) * (0.45 + 0.30 * id) + noise(p * 48.0, 48) * 0.14 + grains * 0.16
                }
            }
        })
        .collect();
    let at = |x: usize, y: usize| heights[(y % N) * N + x % N];
    let bump = match soil {
        Soil::Sand => 0.30,
        Soil::Ice => 0.42,
        Soil::Slabs => 0.34,
    };
    let (mut col, mut nor) = (Vec::with_capacity(N * N), Vec::with_capacity(N * N));
    for y in 0..N {
        for x in 0..N {
            let v = 0.70 + 0.36 * at(x, y);
            col.push([v, v, v, 1.0]);
            let n = Vec3::new(at(x + N - 1, y) - at(x + 1, y), at(x, y + N - 1) - at(x, y + 1), bump).normalize();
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
                    std::array::from_fn(|c| (level[y * size + x][c] + level[y * size + x + 1][c] + level[(y + 1) * size + x][c] + level[(y + 1) * size + x + 1][c]) / 4.0)
                })
                .collect();
            size = half;
        }
        let mut img = Image::new_uninit(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
        img.data = Some(bytes);
        img.texture_descriptor.mip_level_count = mips;
        img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, anisotropy_clamp: 8, ..ImageSamplerDescriptor::linear() });
        images.add(img)
    };
    (make(col), make(nor))
}

/// What a pool looks like from above: ice that is deeper toward the middle, or a dark crust that glows where it has torn.
pub fn pool_texture(pool: &Pool, images: &mut Assets<Image>) -> Handle<Image> {
    const N: usize = 256;
    let bytes = (0..N * N)
        .flat_map(|k| {
            let p = Vec2::new((k % N) as f32, (k / N) as f32) / N as f32;
            let r = p.distance(Vec2::splat(0.5)) * 2.0;
            let v = if pool.cracked {
                0.50 + 0.45 * smooth(0.25, 0.95, r) + 0.18 * (fbm(p * 7.0, 3) - 0.5)
            } else {
                let bent = p + Vec2::new(fbm(p * 6.0, 3), fbm(p * 6.0 + 9.0, 3)) * 0.16;
                let (_, edge, id) = cells(bent * 6.0, 99);
                let torn = 1.0 - smooth(0.02, 0.16 + 0.10 * id, edge);
                (0.10 + 0.14 * id + 0.90 * torn) * (1.0 - 0.45 * smooth(0.5, 0.95, r))
            };
            [v, v, v, 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
        })
        .collect();
    let mut img = Image::new(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 }, TextureDimension::D2, bytes, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    img.sampler = ImageSampler::linear();
    images.add(img)
}

pub fn terrain_mesh(field: &Field) -> Mesh {
    let def = &MAPS[field.map];
    // Fine grid under the playing field, coarse in the hills.
    let axis = |lo: f32, a: f32, b: f32, hi: f32| {
        let mut v = vec![];
        let mut x = lo;
        while x < hi {
            v.push(x);
            let far = (a - x).max(x - b).max(0.0);
            x += if far == 0.0 { 0.2 } else { (0.2 + far * 0.06).min(1.0) };
        }
        v
    };
    let (xs, zs) = (axis(-105.0, -31.0, 31.0, 105.0), axis(-110.0, -24.0, 19.0, 60.0));
    let (nx, nz) = (xs.len(), zs.len());
    let at = |i: usize, j: usize| Vec2::new(xs[i.min(nx - 1)], zs[j.min(nz - 1)]);
    let dist: Vec<f32> = (0..nx * nz).map(|k| field.path_distance(at(k % nx, k / nx))).collect();
    let h: Vec<f32> = dist.iter().enumerate().map(|(k, d)| field.height_at(at(k % nx, k / nx), *d)).collect();
    let get = |i: i32, j: i32| h[j.clamp(0, nz as i32 - 1) as usize * nx + i.clamp(0, nx as i32 - 1) as usize];
    let [light, mid, dark] = def.ground.map(|c| c.to_linear().to_vec3());
    let tones = def.land.strata.map(|c| c.to_linear().to_vec3());
    let glow = def.crystal.to_vec3().normalize();
    let (mut pos, mut nor, mut uv, mut col, mut tan) = (vec![], vec![], vec![], vec![], vec![]);
    for j in 0..nz {
        for i in 0..nx {
            let p = at(i, j);
            let (ii, jj) = (i as i32, j as i32);
            let y = get(ii, jj);
            let (a, b) = (at(i.saturating_sub(1), j.saturating_sub(1)), at(i + 1, j + 1));
            let n = Vec3::new((get(ii - 1, jj) - get(ii + 1, jj)) / (b.x - a.x), 1.0, (get(ii, jj - 1) - get(ii, jj + 1)) / (b.y - a.y)).normalize();
            let d = dist[j * nx + i];
            let patch = fbm(p * 0.13 + def.seed as f32, 4);
            let mut c = mid.lerp(light, smooth(0.32, 0.68, patch));
            // Crests are bleached, hollows are not.
            c *= 1.0 + 0.16 * (y - 0.3).clamp(-1.2, 1.5) * smooth(1.6, 3.0, d);
            // The floor of the road: trodden, darker toward the middle.
            let ruts = (1.0 - ((d - 0.55) / 0.24).abs()).max(0.0);
            c = c.lerp(dark * (0.92 + 0.35 * noise(p * 2.6, 0)) * (1.0 - 0.28 * ruts), 1.0 - smooth(1.30, 1.44, d));
            // A pale, crumbling edge.
            c = c.lerp(light * 1.14, (1.0 - ((d + (noise(p * 1.9, 0) - 0.5) * 0.5 - 1.80) / 0.34).abs()).max(0.0) * 0.55);
            // Bare rock on the slopes, in the same layers as the cliffs.
            let layer = (y * 1.5 + noise(p * 0.35, 0) * 1.4).rem_euclid(5.0);
            c = c.lerp(tones[layer as usize % 5] * (0.8 + 0.3 * noise(p * 1.3, 0)), smooth(0.90, 0.70, n.y) * smooth(1.6, 1.9, d));
            // Light has a hard time in corners.
            let ring = |r: i32| [(r, 0), (-r, 0), (0, r), (0, -r), (r, r), (-r, r), (r, -r), (-r, -r)].iter().map(|(x, z)| (get(ii + x, jj + z) - y).clamp(-0.4, 1.6)).sum::<f32>() / 8.0;
            let shut = (ring(2) * 0.9 + ring(5) * 0.7 + ring(11) * 0.35).clamp(-0.12, 0.62);
            c *= 1.0 - shut;
            for f in field.features.iter().filter(|f| f.h < 0.0) {
                // Damp and stained around the basins.
                let q = p.distance(f.at) / f.r;
                c = c.lerp(c * 0.45 + glow * 0.02, 1.0 - smooth(0.7, 1.05, q));
            }
            // Ore dust seeps up near the hive.
            let (sx, _) = field.lanes[0].sample(0.0);
            c = c.lerp(c * 0.55 + glow * 0.05, 1.0 - smooth(1.0, 9.0, p.distance(sx.xz())));
            pos.push([p.x, y, p.y]);
            nor.push(n.to_array());
            uv.push([p.x / 8.0, p.y / 8.0]);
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

// ---------------------------------------------------------------- rock

/// Hard-edged stone: every face has its own colour and its own corners.
#[derive(Default)]
struct Stone {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
}

impl Stone {
    fn tri(&mut self, v: [Vec3; 3], c: Vec3) {
        let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        for p in v {
            self.pos.push(p.to_array());
            self.nor.push(n.to_array());
            self.col.push([c.x, c.y, c.z, 1.0]);
        }
    }

    /// Corners in order around the face; `out` says which side is the front.
    fn quad(&mut self, v: [Vec3; 4], out: Vec3, c: Vec3) {
        let n = (v[1] - v[0]).cross(v[2] - v[0]) + (v[2] - v[0]).cross(v[3] - v[0]);
        let [a, b, d, e] = if n.dot(out) >= 0.0 { v } else { [v[0], v[3], v[2], v[1]] };
        self.tri([a, b, d], c);
        self.tri([a, d, e], c);
    }

    /// A lump with eight uneven corners.
    fn lump(&mut self, rng: &mut StdRng, at: Vec3, r: f32, c: Vec3) {
        let turn = Quat::from_euler(EulerRot::YXZ, rng.random_range(0.0..TAU), rng.random_range(-0.4..0.4), rng.random_range(-0.4..0.4));
        let flat = Vec3::new(1.0, rng.random_range(0.5..0.9), rng.random_range(0.7..1.0));
        let v: [Vec3; 8] = std::array::from_fn(|i| {
            let s = Vec3::new(if i & 1 == 0 { -1.0 } else { 1.0 }, if i & 2 == 0 { -1.0 } else { 1.0 }, if i & 4 == 0 { -1.0 } else { 1.0 });
            // The top is smaller than the bottom.
            let k = if s.y > 0.0 { rng.random_range(0.40..0.72) } else { rng.random_range(0.70..0.98) };
            at + turn * (Vec3::new(s.x * k, s.y * 0.62, s.z * k) * flat * r)
        });
        for f in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] {
            let q = f.map(|i| v[i]);
            let mid = (q[0] + q[1] + q[2] + q[3]) / 4.0;
            self.quad(q, mid - at, c * rng.random_range(0.88..1.12));
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
    }
}

const LAYERS: usize = 5;

/// Both walls of the road, layer upon layer.
fn cliffs(field: &Field, stone: &mut Stone) {
    let def = &MAPS[field.map];
    let tones = def.land.strata.map(|c| c.to_linear().to_vec3());
    let dust = def.ground[0].to_linear().to_vec3();
    let seed = def.seed as f32;
    for (li, lane) in field.lanes.iter().enumerate() {
        for side in [-1.0f32, 1.0] {
            // One column of corners: where each layer begins and ends, plus the lip.
            let column = |s: f32| -> Option<([Vec3; LAYERS * 2 + 1], Vec3)> {
                let (p, dir) = lane.sample(s);
                let n = Vec3::new(-dir.z, 0.0, dir.x) * side;
                let probe = FLOOR + 0.16;
                // Inside corners fold over themselves, and two roads meet: leave those out.
                if field.path_distance((p + n * probe).xz()) < probe - 0.05 {
                    return None;
                }
                let floor = field.road_level(p) - 0.12;
                let q = p + n * (FLOOR + 0.55);
                let top = field.land(q.xz()) + 0.035;
                let mut v = [Vec3::ZERO; LAYERS * 2 + 1];
                let mut out = FLOOR - 0.02;
                let u = s + li as f32 * 200.0 + side * 60.0 + seed;
                for k in 0..LAYERS {
                    let kk = k as f32;
                    let wild = (noise(Vec2::new(u * 0.75, kk * 7.3), 0) - 0.5) * 0.30 + (noise(Vec2::new(u * 2.9, kk * 3.1 + 40.0), 0) - 0.5) * 0.16;
                    out = (FLOOR + 0.03 + 0.085 * kk + wild).max(out + 0.02).min(FLOOR + 0.48);
                    let level = |i: usize| {
                        let t = [0.0, 0.24, 0.42, 0.64, 0.84, 1.0][i] + if i == 0 || i == LAYERS { 0.0 } else { (noise(Vec2::new(u * 0.4, i as f32 * 11.0), 0) - 0.5) * 0.13 };
                        floor + (top - floor) * t
                    };
                    v[k * 2] = p + n * out + Vec3::Y * level(k);
                    v[k * 2 + 1] = p + n * out + Vec3::Y * level(k + 1);
                }
                let lip = p + n * (FLOOR + 0.62 + 0.25 * noise(Vec2::new(u * 1.3, 90.0), 0));
                v[LAYERS * 2] = Vec3::new(lip.x, field.land(lip.xz()) - 0.16, lip.z);
                Some((v, n))
            };
            let mut last: Option<([Vec3; LAYERS * 2 + 1], Vec3)> = None;
            let mut s = 0.0;
            while s < lane.len {
                let now = column(s);
                if let (Some((a, _)), Some((b, n))) = (&last, &now)
                    && a[0].distance(b[0]) < 1.1
                {
                    for k in 0..LAYERS * 2 {
                        let layer = k / 2;
                        let tone = tones[layer] * (0.84 + 0.32 * hash(IVec2::new((s * 1.4) as i32 + li as i32 * 977, layer as i32 * 31 + side as i32)));
                        // Faces look at the road, ledges at the sky.
                        let (out, c) = if k % 2 == 0 { (-*n, tone * (0.62 + 0.38 * layer as f32 / (LAYERS - 1) as f32)) } else { (Vec3::Y, if layer == LAYERS - 1 { dust * 0.98 } else { tone.lerp(dust, 0.30) }) };
                        stone.quad([a[k], a[k + 1], b[k + 1], b[k]], out, c);
                    }
                }
                if now.is_some() {
                    last = now;
                }
                s += 0.24;
            }
        }
    }
}

/// A table mountain, wider at the foot, with one broad step on the way up.
fn mesa(field: &Field, f: &Feature, stone: &mut Stone, rng: &mut StdRng) {
    const N: usize = 30;
    let def = &MAPS[field.map];
    let tones = def.land.strata.map(|c| c.to_linear().to_vec3());
    let dust = def.ground[0].to_linear().to_vec3();
    let base = field.land(f.at) - 0.6;
    let layers = (f.h / 0.34).ceil() as usize + 2;
    let top = base + f.h + 0.6;
    let (seed, step) = (rng.random_range(0.0..500.0), rng.random_range(0.42..0.62));
    let ring = |k: usize| -> [Vec2; N] {
        let t = k as f32 / layers as f32;
        let prof = 1.02 - 0.16 * t - if t > step { 0.27 } else { 0.0 };
        std::array::from_fn(|i| {
            let a = i as f32 / N as f32 * TAU;
            let dir = Vec2::from_angle(a);
            // Big lobes shared by all layers, small ones of their own.
            let lobes = 1.0 + 0.34 * (noise(dir * 1.5 + seed, 0) - 0.5) + 0.16 * (noise(dir * 4.5 + seed + k as f32 * 0.25, 0) - 0.5) + 0.08 * (noise(dir * 3.0 + k as f32 * 9.0 + seed, 0) - 0.5);
            f.at + dir * f.r * prof * lobes
        })
    };
    let up = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let y = |k: usize| base + (top - base) * k as f32 / layers as f32 + if k == 0 || k == layers { 0.0 } else { (hash(IVec2::new(k as i32, seed as i32)) - 0.5) * 0.12 };
    for k in 0..layers {
        let (r, next) = (ring(k), ring(k + 1));
        // The layers run through every mountain at the same height.
        let layer = ((y(k) * 2.4) as i32).rem_euclid(5) as usize;
        for i in 0..N {
            let j = (i + 1) % N;
            let out = (r[i] + r[j]) * 0.5 - f.at;
            let shade = 0.80 + 0.30 * hash(IVec2::new(i as i32 / 2, k as i32 * 13)) + 0.12 * k as f32 / layers as f32;
            stone.quad([up(r[i], y(k)), up(r[j], y(k)), up(r[j], y(k + 1)), up(r[i], y(k + 1))], up(out, 0.0), tones[layer] * shade);
            if k + 1 < layers {
                stone.quad([up(r[i], y(k + 1)), up(r[j], y(k + 1)), up(next[j], y(k + 1)), up(next[i], y(k + 1))], Vec3::Y, tones[layer].lerp(dust, 0.55));
            } else {
                stone.quad([up(r[i], y(k + 1)), up(r[j], y(k + 1)), up(f.at, y(k + 1) + 0.10), up(f.at, y(k + 1) + 0.10)], Vec3::Y, dust * (0.98 + 0.05 * hash(IVec2::new(i as i32, 5))));
            }
        }
    }
    for _ in 0..(f.r * 9.0) as usize {
        let a = rng.random_range(0.0..TAU);
        let p = f.at + Vec2::from_angle(a) * f.r * rng.random_range(1.02..1.45);
        let r = rng.random_range(0.08f32..0.34);
        let tone = tones[rng.random_range(0..5)];
        stone.lump(rng, up(p, field.height(p) + r * 0.2), r, tone);
    }
}

/// Everything made of rock on one map, in a single mesh.
pub fn rock_mesh(field: &Field) -> Mesh {
    let def = &MAPS[field.map];
    let tones = def.land.strata.map(|c| c.to_linear().to_vec3());
    let mut rng = StdRng::seed_from_u64(def.seed * 3 + 1);
    let mut stone = Stone::default();
    cliffs(field, &mut stone);
    for f in field.features.iter().filter(|f| f.h > 0.0) {
        mesa(field, f, &mut stone, &mut rng);
    }
    // Rubble: at the foot of the cliffs, on their edge, and pebbles everywhere.
    for (li, lane) in field.lanes.iter().enumerate() {
        for i in 0..(lane.len * 3.2) as usize {
            let (p, dir) = lane.sample(rng.random_range(1.5..lane.len - 1.0));
            let n = Vec3::new(-dir.z, 0.0, dir.x) * if rng.random_bool(0.5) { 1.0 } else { -1.0 };
            let low = i % 3 != 0;
            let q = p + n * if low { rng.random_range(0.92..1.12) } else { rng.random_range(1.55..1.95) };
            if field.path_distance(q.xz()) < 0.88 {
                continue;
            }
            let r = if low { rng.random_range(0.05f32..0.17) } else { rng.random_range(0.05f32..0.13) };
            let y = if low { field.road_level(q) } else { field.land(q.xz()) };
            stone.lump(&mut rng, Vec3::new(q.x, y + r * 0.3, q.z), r, tones[(i + li) % 5] * if low { 0.75 } else { 1.0 });
        }
    }
    for _ in 0..90 {
        let c = Vec2::new(rng.random_range(-31.0..31.0), rng.random_range(-24.0..19.0));
        for _ in 0..rng.random_range(2..7) {
            let p = c + Vec2::new(rng.random_range(-0.9..0.9), rng.random_range(-0.9..0.9));
            if field.path_distance(p) > 1.7 {
                let r = rng.random_range(0.03f32..0.10);
                let tone = tones[rng.random_range(1..5)];
                stone.lump(&mut rng, Vec3::new(p.x, field.height(p) + r * 0.3, p.y), r, tone);
            }
        }
    }
    if def.land.pool.as_ref().is_some_and(|p| p.cracked) {
        for f in field.features.iter().filter(|f| f.h < 0.0) {
            crazed(f, pool_level(field, f) + 0.012, &mut stone, &mut rng);
        }
    }
    stone.mesh()
}

/// Cracks across a frozen lake.
fn crazed(f: &Feature, y: f32, stone: &mut Stone, rng: &mut StdRng) {
    for _ in 0..9 {
        let mut p = f.at + Vec2::from_angle(rng.random_range(0.0..TAU)) * f.r * rng.random_range(0.0..0.5);
        let mut a = rng.random_range(0.0..TAU);
        let mut w = rng.random_range(0.022..0.05);
        for _ in 0..rng.random_range(5..11) {
            a += rng.random_range(-0.7..0.7);
            let q = p + Vec2::from_angle(a) * f.r * rng.random_range(0.10..0.22);
            if q.distance(f.at) > f.r * 0.86 {
                break;
            }
            let side = Vec2::from_angle(a + PI / 2.0) * w;
            let up = |p: Vec2| Vec3::new(p.x, y, p.y);
            stone.quad([up(p - side), up(p + side), up(q + side * 0.8), up(q - side * 0.8)], Vec3::Y, Vec3::new(0.75, 0.92, 1.0));
            (p, w) = (q, w * 0.88);
        }
    }
}

pub fn pool_level(field: &Field, f: &Feature) -> f32 {
    field.land(f.at) - f.h * 0.45
}

// ---------------------------------------------------------------- air

/// Dust, snow or spores. They wander in a box around the camera and come back in on the other side.
#[derive(Component)]
pub struct Mote {
    phase: f32,
    pace: f32,
}

pub fn spawn_motes(commands: &mut Commands, map: usize, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, rng: &mut StdRng) {
    let (color, size, _) = MAPS[map].land.motes;
    let mesh = meshes.add(Sphere::new(0.5).mesh().ico(1).unwrap());
    let mat = materials.add(StandardMaterial { base_color: color.into(), unlit: true, ..default() });
    for _ in 0..130 {
        let p = Vec3::new(rng.random_range(-26.0..26.0), rng.random_range(0.0..9.0), rng.random_range(-20.0..20.0));
        commands.spawn((
            Level,
            Mote { phase: rng.random_range(0.0..TAU), pace: rng.random_range(0.6..1.4) },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            NotShadowCaster,
            Transform::from_translation(p).with_scale(Vec3::splat(size * rng.random_range(0.6..1.5))),
        ));
    }
}

pub fn drift(time: Res<Time>, run: Res<Run>, rig: Res<CameraRig>, mut motes: Query<(&Mote, &mut Transform)>) {
    // At triple speed the battle hurries, the weather does not.
    let dt = time.delta_secs() / run.speed.max(1.0);
    let t = time.elapsed_secs();
    let wind = MAPS[run.map].land.motes.2;
    for (m, mut at) in &mut motes {
        let sway = Vec3::new((t * 0.7 + m.phase).sin(), (t * 0.9 + m.phase * 2.0).sin() * 0.4, (t * 0.6 + m.phase * 3.0).cos()) * 0.35;
        let p = at.translation + (wind * m.pace + sway) * dt;
        let wrap = |v: f32, c: f32, half: f32| c + (v - c + half).rem_euclid(2.0 * half) - half;
        at.translation = Vec3::new(wrap(p.x, rig.focus.x, 26.0), wrap(p.y, 4.5, 4.5), wrap(p.z, rig.focus.z, 20.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_land_leaves_the_rules_alone() {
        for (m, map) in MAPS.iter().enumerate() {
            let f = Field::new(m);
            let land = &map.land;
            assert!(f.features.len() >= land.mesas + land.basins, "{}: only {} features", map.name, f.features.len());
            for a in &f.features {
                assert!(f.path_distance(a.at) > a.r + 2.3, "{}: {a:?} stands in the road", map.name);
                assert!(a.h < 0.0 || f.air.iter().all(|l| l.distance(a.at) > a.r + 1.0), "{}: {a:?} stands in the way of flyers", map.name);
            }
            // Most of the field stays free for towers.
            let free = (0..COLS * ROWS).filter(|k| f.can_build(IVec2::new(k % COLS, k / COLS))).count();
            assert!(free > 200, "{}: {free} cells", map.name);
        }
    }

    #[test]
    fn towers_stand_on_the_ground_and_mines_on_the_road() {
        for (m, map) in MAPS.iter().enumerate() {
            let f = Field::new(m);
            let relief = Relief::new(&f);
            for k in 0..COLS * ROWS {
                let c = IVec2::new(k % COLS, k / COLS);
                if f.can_build(c) {
                    let p = f.spot(TowerKind::Muster, c);
                    // The foundation reaches 0.93 down, and nothing sticks out above it.
                    let gap = p.y - f.land(p.xz());
                    assert!((-0.001..0.80).contains(&gap), "{} {c}: {gap}", map.name);
                } else if f.can_place(TowerKind::Minefield, c) {
                    let p = f.spot(TowerKind::Minefield, c);
                    assert!((p.y - relief.ground(p)).abs() < 0.06, "{} {c}", map.name);
                }
            }
        }
    }

    #[test]
    fn a_click_finds_the_ground_it_points_at() {
        let f = Field::new(0);
        let relief = Relief::new(&f);
        for x in -10..10 {
            let to = relief.on(Vec3::new(x as f32 * 2.3, 0.0, x as f32 * 0.9), 0.0);
            let from = Vec3::new(0.0, 40.0, 32.0);
            let hit = relief.pick(Ray3d::new(from, Dir3::new(to - from).unwrap())).unwrap();
            // Unless an edge is in the way, in which case it is nearer to the camera.
            assert!(hit.distance(to) < 0.25 || hit.distance(from) < to.distance(from), "{to} {hit}");
            assert_eq!(hit.y, relief.ground(hit));
        }
    }
}
