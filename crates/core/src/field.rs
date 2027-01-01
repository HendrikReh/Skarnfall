//! The playing field: roads, flight paths, building cells, rocks, table mountains and the height of the land.
//! Ranges and speeds are measured on the flat, heights only decide where things stand.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

use crate::data::*;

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

/// Draws a model and its size by weight.
pub fn pick(rng: &mut StdRng, from: &[Scatter]) -> (&'static str, f32) {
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
    pub beacon: Vec3,
    /// Table mountains and basins.
    pub features: Vec<Feature>,
    /// How high the foundation of a tower lies in each cell.
    level: Vec<f32>,
    /// Rocks that keep towers out of their cells: model, size and turn.
    pub boulders: Vec<(IVec2, &'static str, f32, Quat)>,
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
        let mut field = Self { boulders, scenery_rng, map, lanes, air, blocked, road, tunnels, open, towers: default(), beacon, features, level: vec![] };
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

    /// The map's random sequence after the rocks. Scenery without rules continues from here.
    pub fn scenery(&self) -> StdRng {
        self.scenery_rng.clone()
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

// ---------------------------------------------------------------- the lie of the land

/// How deep the road is cut into the land. It rises to the Beacon's doorstep at the end.
pub const ROAD_DEPTH: f32 = 0.60;
const DOORSTEP: f32 = 0.12;
/// Half the width of the road's floor, and where the land begins again.
pub const FLOOR: f32 = 1.06;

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

    /// The same for a caller that already knows how far away the road is.
    pub fn height_at(&self, p: Vec2, d: f32) -> f32 {
        // The cliffs stand in front of this slope and hide it.
        let w = smooth(FLOOR + 0.30, FLOOR + 0.50, d);
        let floor = self.road_level(Vec3::new(p.x, 0.0, p.y)) + 0.05 * (noise(p * 1.7, 0) - 0.5);
        if w <= 0.0 { floor } else { floor + (self.land_at(p, d) - floor) * w }
    }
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
}
