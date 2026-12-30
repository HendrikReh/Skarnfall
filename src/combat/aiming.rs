//! Gameplay geometry in Bevy axes. A scene can load between any two ticks.
use super::*;

const GARRISON: [Vec3; 3] = [
    Vec3::new(0.0, 0.0, -0.30),
    Vec3::new(-0.32, 0.0, 0.08),
    Vec3::new(0.32, 0.0, 0.0),
];

// Same order as the numbered mine nodes in the authored model.
pub(super) const MINE_OFFSETS: [Vec3; 6] = [
    Vec3::new(-0.40, 0.0, -0.42),
    Vec3::new(0.46, 0.0, -0.08),
    Vec3::new(-0.16, 0.0, 0.46),
    Vec3::new(0.34, 0.0, -0.66),
    Vec3::new(0.44, 0.0, 0.60),
    Vec3::new(-0.68, 0.0, 0.08),
];

#[derive(Default)]
pub(super) struct Orientation {
    pub(super) yaw: [f32; 3],
    pub(super) pitch: f32,
}

impl Tower {
    pub(super) fn track(
        &mut self,
        pos: Vec3,
        target: Option<&Mark>,
        time: f32,
        dt: f32,
        rush: f32,
    ) -> bool {
        let pivots: &[Vec3] = match self.kind {
            TowerKind::Muster => &GARRISON,
            TowerKind::Arc => return target.is_some(),
            _ => &[Vec3::ZERO],
        };
        let mut aligned = target.is_some();
        let phase = (self.cell.y * COLS + self.cell.x) as f32;
        for (i, pivot) in pivots.iter().enumerate() {
            let want = match target {
                Some(m) => {
                    let to = m.p + m.vel * lead(self.kind, pos, m) - pos - *pivot;
                    (-to.x).atan2(-to.z)
                }
                None => (time * 0.25 + phase + i as f32 * 2.1).sin() * 1.3,
            };
            let current = &mut self.orientation.yaw[i];
            let diff = (want - *current + PI).rem_euclid(2.0 * PI) - PI;
            let rate = if target.is_some() { 9.0 } else { 1.2 };
            *current = (*current + diff * (1.0 - (-dt * rate * rush).exp()) + PI)
                .rem_euclid(2.0 * PI)
                - PI;
            aligned &= diff.abs() < 0.30;
        }
        let want = match (self.kind, target) {
            (TowerKind::Mortar, Some(m)) => 1.22 - 0.35 * (m.p.distance(pos) / self.range()),
            (TowerKind::Mortar, None) => 0.95,
            (TowerKind::Skyhook, None) => 0.5,
            (_, Some(m)) => {
                let to = m.p - (pos + Vec3::Y);
                to.y.atan2(to.xz().length()).clamp(-0.5, 0.8)
                    + if self.kind == TowerKind::Skyhook {
                        0.35
                    } else {
                        0.0
                    }
            }
            _ => 0.0,
        };
        let current = &mut self.orientation.pitch;
        *current += (want - *current) * (1.0 - (-dt * 8.0).exp()) + self.recoil * 0.02;
        aligned
    }

    /// The launch point must be current even when no transform propagation
    /// occurs between two fixed ticks in a single rendered frame.
    pub(super) fn launch_point(&self, pos: Vec3, barrel: usize) -> Vec3 {
        let (height, offset) = match self.kind {
            TowerKind::Mortar => (0.66, Vec3::new(0.0, 0.0, -0.92)),
            TowerKind::Lance => (1.36, Vec3::new(0.0, 0.0, -1.30)),
            TowerKind::Skyhook => (
                0.98,
                Vec3::new(if barrel == 0 { -0.34 } else { 0.34 }, 0.02, -0.45),
            ),
            _ => return pos + Vec3::Y,
        };
        pos + height * Vec3::Y
            + Quat::from_rotation_y(self.orientation.yaw[0])
                * (Quat::from_rotation_x(self.orientation.pitch) * offset)
    }
}
