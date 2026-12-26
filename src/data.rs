//! Every number and name in the game: towers, creatures, maps, waves.

use bevy::prelude::*;

pub const CELL: f32 = 2.0;
pub const COLS: i32 = 26;
pub const ROWS: i32 = 16;

pub fn cell_center(c: IVec2) -> Vec3 {
    Vec3::new(
        (c.x as f32 - COLS as f32 / 2.0 + 0.5) * CELL,
        0.0,
        (c.y as f32 - ROWS as f32 / 2.0 + 0.5) * CELL,
    )
}

pub fn world_to_cell(p: Vec3) -> Option<IVec2> {
    let c = IVec2::new(
        (p.x / CELL + COLS as f32 / 2.0).floor() as i32,
        (p.z / CELL + ROWS as f32 / 2.0).floor() as i32,
    );
    (c.x >= 0 && c.y >= 0 && c.x < COLS && c.y < ROWS).then_some(c)
}

// ---------------------------------------------------------------- towers

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TowerKind {
    Muster,
    Autocannon,
    Mortar,
    Cryo,
    Arc,
    Lance,
    Skyhook,
    Minefield,
}

pub struct TowerDef {
    pub kind: TowerKind,
    pub name: &'static str,
    pub model: &'static str,
    pub blurb: &'static str,
    pub cost: [u32; 3],
    pub damage: [f32; 3],
    /// Shots per second.
    pub rate: [f32; 3],
    pub range: [f32; 3],
    pub min_range: f32,
    pub splash: f32,
    /// Share of the target's armour this weapon ignores.
    pub pierce: f32,
    pub air: bool,
    pub ground: bool,
}

pub const TOWERS: [TowerDef; 8] = [
    TowerDef {
        kind: TowerKind::Muster,
        name: "Muster Post",
        model: "tower_muster",
        blurb: "Three volunteers, two helmets that fit. Cheap, cheerful, hits ground and air.",
        cost: [60, 55, 110],
        damage: [5.5, 9.0, 15.0],
        rate: [1.1, 1.3, 1.6],
        range: [6.5, 7.0, 7.8],
        min_range: 0.0,
        splash: 0.0,
        pierce: 0.0,
        air: true,
        ground: true,
    },
    TowerDef {
        kind: TowerKind::Autocannon,
        name: "Autocannon",
        model: "tower_autocannon",
        blurb: "Steady twin-barrel fire. Dependable against anything without much armour.",
        cost: [110, 100, 190],
        damage: [9.0, 14.0, 20.0],
        rate: [4.0, 4.6, 5.6],
        range: [7.5, 8.2, 9.0],
        min_range: 0.0,
        splash: 0.0,
        pierce: 0.1,
        air: true,
        ground: true,
    },
    TowerDef {
        kind: TowerKind::Mortar,
        name: "Drumfire Mortar",
        model: "tower_mortar",
        blurb: "Lobs shells into crowds. Cannot hit flyers or anything standing next to it.",
        cost: [150, 140, 260],
        damage: [46.0, 78.0, 130.0],
        rate: [0.5, 0.55, 0.65],
        range: [12.0, 13.0, 14.5],
        min_range: 3.5,
        splash: 2.3,
        pierce: 0.5,
        air: false,
        ground: true,
    },
    TowerDef {
        kind: TowerKind::Cryo,
        name: "Frostline",
        model: "tower_cryo",
        blurb: "Sprays coolant that slows everything it touches. Pair it with bigger guns.",
        cost: [100, 90, 160],
        damage: [1.2, 2.2, 4.0],
        rate: [8.0, 8.0, 8.0],
        range: [5.4, 6.0, 6.8],
        min_range: 0.0,
        splash: 1.5,
        pierce: 1.0,
        air: true,
        ground: true,
    },
    TowerDef {
        kind: TowerKind::Arc,
        name: "Arc Pylon",
        model: "tower_arc",
        blurb: "Lightning that jumps from creature to creature. Loves a tight formation.",
        cost: [180, 170, 300],
        damage: [28.0, 45.0, 70.0],
        rate: [1.1, 1.25, 1.5],
        range: [6.2, 6.8, 7.6],
        min_range: 0.0,
        splash: 0.0,
        pierce: 0.6,
        air: true,
        ground: true,
    },
    TowerDef {
        kind: TowerKind::Lance,
        name: "Meridian Lance",
        model: "tower_lance",
        blurb: "A slow, very long beam that ignores armour and passes through the whole queue.",
        cost: [260, 240, 420],
        damage: [145.0, 245.0, 410.0],
        rate: [0.36, 0.40, 0.48],
        range: [14.0, 15.5, 17.5],
        min_range: 0.0,
        splash: 0.0,
        pierce: 1.0,
        air: true,
        ground: true,
    },
    TowerDef {
        kind: TowerKind::Skyhook,
        name: "Skyhook Battery",
        model: "tower_skyhook",
        blurb: "Homing missiles. Hits anything, but does two and a half times the damage to flyers.",
        cost: [160, 150, 260],
        damage: [30.0, 48.0, 74.0],
        rate: [0.9, 1.1, 1.4],
        range: [11.0, 12.0, 13.5],
        min_range: 0.0,
        splash: 1.3,
        pierce: 0.4,
        air: true,
        ground: true,
    },
    // `rate` is how many mines the garrison replaces per second, `range` how close a foot must come.
    TowerDef {
        kind: TowerKind::Minefield,
        name: "Minefield",
        model: "tower_mines",
        blurb: "Goes on the road and hurts anything on foot. Nothing else reaches a Sexton underground; yellow squares show where it digs.",
        cost: [90, 80, 150],
        damage: [70.0, 115.0, 185.0],
        rate: [0.40, 0.48, 0.60],
        range: [1.1, 1.25, 1.4],
        min_range: 0.0,
        splash: 1.7,
        pierce: 0.6,
        air: false,
        ground: true,
    },
];

/// Mines a Minefield holds, by level. The model has places for six.
pub const MINES: [usize; 3] = [3, 4, 6];
/// Shortest time between two mines of the same field.
pub const MINE_GAP: f32 = 0.30;

pub const SKYHOOK_AIR_BONUS: f32 = 2.5;
pub const SELL_REFUND: f32 = 0.7;

impl TowerKind {
    pub fn def(self) -> &'static TowerDef {
        TOWERS.iter().find(|t| t.kind == self).unwrap()
    }
}

/// Fraction of speed removed by the Frostline, by level.
pub const CRYO_SLOW: [f32; 3] = [0.38, 0.48, 0.58];
pub const ARC_JUMPS: [usize; 3] = [4, 5, 7];

// ---------------------------------------------------------------- creatures

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BugKind {
    Nib,
    Drudge,
    Veil,
    Brooder,
    Chorister,
    Bulwark,
    Cathedral,
    Sexton,
}

pub struct BugDef {
    pub kind: BugKind,
    pub name: &'static str,
    pub model: &'static str,
    pub note: &'static str,
    pub hp: f32,
    pub speed: f32,
    pub armor: f32,
    pub bounty: u32,
    /// Damage dealt to the Beacon on arrival.
    pub bite: i32,
    pub scale: f32,
    pub radius: f32,
    pub height: f32,
    pub flying: bool,
    pub glow: Color,
}

pub const BUGS: [BugDef; 8] = [
    BugDef {
        kind: BugKind::Nib,
        name: "Nib",
        model: "nib",
        note: "Small, fast, never alone",
        hp: 26.0,
        speed: 3.1,
        armor: 0.0,
        bounty: 4,
        bite: 1,
        scale: 1.25,
        radius: 0.35,
        height: 0.8,
        flying: false,
        glow: Color::srgb(0.2, 0.85, 1.0),
    },
    BugDef {
        kind: BugKind::Drudge,
        name: "Drudge",
        model: "drudge",
        note: "The working class of the hive",
        hp: 92.0,
        speed: 1.75,
        armor: 2.0,
        bounty: 8,
        bite: 1,
        scale: 1.15,
        radius: 0.6,
        height: 0.9,
        flying: false,
        glow: Color::srgb(1.0, 0.55, 0.12),
    },
    BugDef {
        kind: BugKind::Veil,
        name: "Veil",
        model: "veil",
        note: "Flies straight over your mortars",
        hp: 68.0,
        speed: 2.5,
        armor: 0.0,
        bounty: 9,
        bite: 1,
        scale: 1.1,
        radius: 0.6,
        height: 0.6,
        flying: true,
        glow: Color::srgb(0.65, 0.3, 1.0),
    },
    BugDef {
        kind: BugKind::Brooder,
        name: "Brooder",
        model: "brooder",
        note: "Bursts into nibs when killed",
        hp: 240.0,
        speed: 1.3,
        armor: 1.0,
        bounty: 18,
        bite: 2,
        scale: 1.15,
        radius: 0.75,
        height: 1.4,
        flying: false,
        glow: Color::srgb(1.0, 0.4, 0.1),
    },
    BugDef {
        kind: BugKind::Chorister,
        name: "Chorister",
        model: "chorister",
        note: "Its song heals every Skarn nearby",
        hp: 190.0,
        speed: 1.5,
        armor: 0.0,
        bounty: 22,
        bite: 1,
        scale: 1.05,
        radius: 0.6,
        height: 1.9,
        flying: false,
        glow: Color::srgb(1.0, 0.35, 0.6),
    },
    BugDef {
        kind: BugKind::Bulwark,
        name: "Bulwark",
        model: "bulwark",
        note: "Heavy armour. Bring a Lance",
        hp: 640.0,
        speed: 0.95,
        armor: 9.0,
        bounty: 36,
        bite: 3,
        scale: 1.05,
        radius: 1.1,
        height: 1.5,
        flying: false,
        glow: Color::srgb(0.4, 1.0, 0.2),
    },
    BugDef {
        kind: BugKind::Cathedral,
        name: "Cathedral",
        model: "cathedral",
        note: "The hive's holy place, on legs",
        hp: 7200.0,
        speed: 0.62,
        armor: 6.0,
        bounty: 400,
        bite: 15,
        scale: 0.95,
        radius: 1.9,
        height: 4.2,
        flying: false,
        glow: Color::srgb(1.0, 0.3, 0.7),
    },
    BugDef {
        kind: BugKind::Sexton,
        name: "Sexton",
        model: "sexton",
        note: "Sandworm. Underground, only mines hurt it",
        hp: 300.0,
        speed: 1.7,
        armor: 3.0,
        bounty: 28,
        bite: 3,
        scale: 1.35,
        radius: 0.9,
        height: 1.1,
        flying: false,
        glow: Color::srgb(1.0, 0.88, 0.25),
    },
];

/// The Sexton: how long it is, how much road lies between coming up and going down, and how much it
/// likes to dig in between. The real tunnels are evened out to fit each road. It can be shot as long
/// as any of it shows, so only `deep - len` of each tunnel is safe from everything but mines.
pub const WORM_LEN: f32 = 5.8;
pub const WORM_OPEN: f32 = 5.0;
pub const WORM_DEEP: f32 = 15.5;
/// Open road at both ends: it shows itself when it leaves the hive and again in front of the Beacon.
pub const WORM_ENDS: (f32, f32) = (5.0, 7.0);

/// Stretches of a road of length `len` where the Sexton is above ground. Always the same ones, so
/// that they can be learned.
pub fn worm_windows(len: f32) -> Vec<(f32, f32)> {
    let (first, last) = (WORM_ENDS.0, len - WORM_ENDS.1);
    let n = ((last - first - WORM_DEEP) / (WORM_OPEN + WORM_DEEP)).round().max(0.0);
    let deep = (last - first - n * WORM_OPEN) / (n + 1.0);
    let mut w = vec![(-1.0, first)];
    for i in 0..n as usize {
        let a = first + deep * (i as f32 + 1.0) + WORM_OPEN * i as f32;
        w.push((a, a + WORM_OPEN));
    }
    w.push((last, len + 20.0));
    w
}

impl BugKind {
    pub fn def(self) -> &'static BugDef {
        BUGS.iter().find(|b| b.kind == self).unwrap()
    }
}

// ---------------------------------------------------------------- waves

#[derive(Clone, Debug)]
pub struct Group {
    pub kind: BugKind,
    pub count: u32,
    pub gap: f32,
    pub delay: f32,
    pub lane: usize,
}

pub type Wave = Vec<Group>;

/// `nib*12@0.5+3/1` = 12 nibs, 0.5 s apart, starting 3 s in, on lane 1.
fn parse_wave(s: &str) -> Wave {
    s.split_whitespace()
        .map(|tok| {
            let (name, rest) = tok.split_once('*').expect("count");
            let (rest, lane) = rest.split_once('/').map_or((rest, 0), |(a, b)| (a, b.parse().unwrap()));
            let (rest, delay) = rest.split_once('+').map_or((rest, 0.0), |(a, b)| (a, b.parse().unwrap()));
            let (count, gap) = rest.split_once('@').map_or((rest, 1.0), |(a, b)| (a, b.parse().unwrap()));
            let kind = BUGS.iter().find(|b| b.model == name).unwrap_or_else(|| panic!("unknown creature {name}")).kind;
            Group { kind, count: count.parse().unwrap(), gap, delay, lane }
        })
        .collect()
}

pub struct MapDef {
    pub name: &'static str,
    pub place: &'static str,
    pub brief: &'static str,
    pub lanes: &'static [&'static [(i32, i32)]],
    pub start_ore: u32,
    pub seed: u64,
    pub ground: [Color; 3],
    pub rock: Color,
    pub foliage: Color,
    pub crystal: LinearRgba,
    pub sun: Color,
    pub sun_lux: f32,
    pub sun_dir: Vec3,
    pub sky: [Color; 3],
    pub fog: Color,
    pub hp_scale: f32,
    pub waves: &'static [&'static str],
}

impl MapDef {
    pub fn waves(&self) -> Vec<Wave> {
        self.waves.iter().map(|w| parse_wave(w)).collect()
    }
}

pub const MAPS: [MapDef; 3] = [
    MapDef {
        name: "Ochre Flats",
        place: "Outer Farmstead 9",
        brief: "One road in. The land is flat, the crops are dead and the lighthouse is, for reasons of budget, inland.",
        lanes: &[&[(-1, 3), (6, 3), (6, 11), (12, 11), (12, 4), (18, 4), (18, 10), (23, 10)]],
        start_ore: 280,
        seed: 11,
        ground: [Color::srgb(0.70, 0.56, 0.40), Color::srgb(0.58, 0.42, 0.29), Color::srgb(0.285, 0.215, 0.185)],
        rock: Color::srgb(0.60, 0.36, 0.25),
        foliage: Color::srgb(0.70, 0.22, 0.14),
        crystal: LinearRgba::new(1.5, 0.34, 0.05, 1.0),
        sun: Color::srgb(1.0, 0.91, 0.78),
        sun_lux: 11500.0,
        sun_dir: Vec3::new(-0.55, -0.85, -0.42),
        sky: [Color::srgb(0.55, 0.62, 0.78), Color::srgb(0.86, 0.66, 0.48), Color::srgb(0.34, 0.22, 0.15)],
        fog: Color::srgb(0.78, 0.62, 0.48),
        hp_scale: 1.55,
        waves: &[
            "nib*8@0.9",
            "nib*14@0.6",
            "drudge*6@1.5 nib*6@0.6+6",
            "drudge*10@1.2",
            "nib*18@0.4 drudge*3@1.5+2 sexton*1+15",
            "veil*6@1.4 drudge*6@1.4+3",
            "brooder*2@4 nib*14@0.5+3",
            "sexton*2@7+3 drudge*11@0.9 veil*4@1.2+6",
            "brooder*4@2.8 drudge*8@1.1+2",
            "bulwark*1 sexton*2@6+6 drudge*9@0.9+3 nib*12@0.4+8",
            "veil*14@0.7 brooder*3@3+4",
            "bulwark*3@5 sexton*2@6+8 drudge*12@0.8+2 nib*16@0.35+10",
        ],
    },
    MapDef {
        name: "Pale Shelf",
        place: "Glacial Relay 4",
        brief: "Two roads meet under the ice. The relay crew asked for a second garrison and received a second flag.",
        lanes: &[
            &[(-1, 2), (5, 2), (5, 7), (11, 7), (11, 2), (18, 2), (18, 8), (23, 8)],
            &[(-1, 13), (8, 13), (8, 10), (14, 10), (14, 13), (20, 13), (20, 8), (23, 8)],
        ],
        start_ore: 420,
        seed: 29,
        ground: [Color::srgb(0.74, 0.82, 0.90), Color::srgb(0.54, 0.65, 0.78), Color::srgb(0.27, 0.32, 0.41)],
        rock: Color::srgb(0.46, 0.55, 0.68),
        foliage: Color::srgb(0.34, 0.60, 0.66),
        crystal: LinearRgba::new(0.06, 0.62, 1.5, 1.0),
        sun: Color::srgb(0.86, 0.92, 1.0),
        sun_lux: 8200.0,
        sun_dir: Vec3::new(0.62, -0.70, -0.45),
        sky: [Color::srgb(0.36, 0.50, 0.78), Color::srgb(0.68, 0.76, 0.90), Color::srgb(0.32, 0.38, 0.48)],
        fog: Color::srgb(0.60, 0.70, 0.84),
        hp_scale: 1.42,
        waves: &[
            "nib*8@0.8 nib*8@0.8+4/1",
            "drudge*5@1.5 nib*10@0.6+2/1",
            "drudge*7@1.2/1 nib*14@0.5+4",
            "veil*7@1.1 drudge*6@1.3+2/1",
            "brooder*2@4 brooder*2@4+3/1",
            "drudge*10@0.9 drudge*8@0.9+4/1 sexton*2@6+3/1",
            "chorister*2@4+2 drudge*14@0.8",
            "bulwark*2@6/1 nib*26@0.3+3",
            "veil*14@0.7/1 brooder*3@3+3",
            "chorister*3@3+2/1 drudge*14@0.7/1 sexton*2@6+4 nib*14@0.3+6",
            "bulwark*3@5 veil*10@0.9+6/1",
            "brooder*5@2.4 chorister*3@3+3 drudge*16@0.7+2/1",
            "nib*40@0.2 bulwark*2@5+4/1 sexton*3@5+3",
            "bulwark*4@4 chorister*4@3+4 veil*16@0.6+8/1",
        ],
    },
    MapDef {
        name: "The Undercroft",
        place: "Hive Threshold",
        brief: "We found where they come from. Naturally, we built a lighthouse on it.",
        lanes: &[
            &[(-1, 7), (4, 7), (4, 2), (10, 2), (10, 6), (15, 6), (15, 2), (21, 2), (21, 7), (23, 7)],
            &[(3, 16), (3, 11), (9, 11), (9, 14), (15, 14), (15, 10), (20, 10), (20, 7), (23, 7)],
        ],
        start_ore: 520,
        seed: 47,
        ground: [Color::srgb(0.32, 0.31, 0.42), Color::srgb(0.21, 0.18, 0.29), Color::srgb(0.115, 0.09, 0.155)],
        rock: Color::srgb(0.30, 0.25, 0.40),
        foliage: Color::srgb(0.52, 0.22, 0.56),
        crystal: LinearRgba::new(1.3, 0.14, 1.9, 1.0),
        sun: Color::srgb(0.80, 0.70, 1.0),
        sun_lux: 6800.0,
        sun_dir: Vec3::new(-0.40, -0.80, 0.50),
        sky: [Color::srgb(0.30, 0.20, 0.52), Color::srgb(0.48, 0.28, 0.58), Color::srgb(0.16, 0.10, 0.20)],
        fog: Color::srgb(0.22, 0.14, 0.32),
        hp_scale: 1.2,
        waves: &[
            "nib*12@0.6 nib*12@0.6+3/1",
            "drudge*8@1.1 drudge*6@1.3+3/1",
            "veil*8@1.0 nib*18@0.4+2/1",
            "brooder*2@3 drudge*8@0.9+2/1 sexton*2@6+4",
            "bulwark*2@6 nib*24@0.3+3/1",
            "chorister*3@3+2 drudge*18@0.7 veil*6@1.2+6/1",
            "brooder*3@2.5/1 bulwark*1+4 sexton*2@6+3/1",
            "veil*20@0.5 drudge*14@0.8+4/1",
            "nib*60@0.15 chorister*3@3+2/1 drudge*14@0.7+2/1",
            "bulwark*3@4.5 brooder*3@2.6+4/1 sexton*3@5+6/1",
            "cathedral*1 nib*30@0.4+6/1",
            "veil*24@0.4/1 bulwark*3@5 chorister*4@2.6+3",
            "drudge*32@0.45 brooder*4@2.2+4/1 sexton*4@4+5",
            "bulwark*7@3.2/1 chorister*5@2.5+4/1 veil*18@0.6+8",
            "cathedral*1 cathedral*1@1+30/1 nib*50@0.3+8 bulwark*3@6+10/1",
        ],
    },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Difficulty {
    Conscript,
    #[default]
    Regular,
    Veteran,
}

impl Difficulty {
    pub const ALL: [Self; 3] = [Self::Conscript, Self::Regular, Self::Veteran];
    pub fn name(self) -> &'static str {
        match self {
            Self::Conscript => "Conscript",
            Self::Regular => "Regular",
            Self::Veteran => "Veteran",
        }
    }
    pub fn hp(self) -> f32 {
        match self {
            Self::Conscript => 0.70,
            Self::Regular => 1.0,
            Self::Veteran => 1.6,
        }
    }
}

pub const BEACON_HP: i32 = 20;
/// Creature health multiplier for a wave (0-based). Endless waves keep climbing.
pub fn wave_hp(wave: usize) -> f32 {
    0.82 + 0.15 * wave as f32 + 0.010 * (wave as f32).powi(2)
}
pub fn wave_bonus(wave: usize) -> u32 {
    24 + 6 * wave as u32
}

/// Procedural waves once the authored list runs out.
pub fn endless_wave(n: usize, lanes: usize) -> Wave {
    let k = n as u32;
    let lane = |i: usize| i % lanes;
    let g = |kind, count, gap, delay, l| Group { kind, count, gap, delay, lane: lane(l) };
    let mut w = vec![g(BugKind::Drudge, 10 + k, 0.6, 0.0, n), g(BugKind::Nib, 14 + 2 * k, 0.25, 4.0, n + 1)];
    match n % 4 {
        0 => w.push(g(BugKind::Veil, 8 + k, 0.5, 3.0, n)),
        1 => w.push(g(BugKind::Brooder, 2 + k / 3, 2.4, 2.0, n + 1)),
        2 => w.extend([g(BugKind::Bulwark, 2 + k / 4, 3.5, 2.0, n), g(BugKind::Sexton, 1 + k / 5, 4.0, 5.0, n + 1)]),
        _ => w.push(g(BugKind::Chorister, 2 + k / 5, 2.5, 3.0, n)),
    }
    if n % 5 == 4 {
        w.push(g(BugKind::Cathedral, 1 + k / 20, 12.0, 6.0, n + 1));
    }
    w
}

pub const BULLETINS: &[&str] = &[
    "Morale is up nine points since we stopped measuring it.",
    "Reminder: the Beacon is load-bearing. Please do not let anything eat it.",
    "Enlist this week and choose your own sock colour.",
    "The Department of Certainty is fairly sure the eastern road is safe.",
    "Your ration bar is not a building material. Stop reporting that it works.",
    "Skarn ore powers nine homes in ten. The tenth home has asked questions.",
    "Civic tip: if you can hear singing, you are standing too close.",
    "Lost: one lander, enamel white, some impact damage. Sentimental value.",
    "All helmets are now one size. The size is large.",
    "Citizens are asked to scream in an orderly fashion, alphabetically by surname.",
    "The enemy has no concept of paperwork. That is why we will prevail.",
    "Weather today: ash, clearing to bugs.",
    "Congratulations to Outpost 6, now an excellent view of Outpost 7.",
    "Volunteers needed. The definition of volunteer has been updated.",
    "Scientists confirm the creatures are more afraid of you. Scientists have been replaced.",
    "The ground is not shaking. The Department of Certainty has felt it and is certain.",
    "Buy a brick for the new barracks. The old barracks are inside a Bulwark.",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_wave_parses_and_uses_real_lanes() {
        for m in &MAPS {
            for w in m.waves() {
                assert!(!w.is_empty());
                assert!(w.iter().all(|g| g.lane < m.lanes.len() && g.count > 0));
            }
        }
    }

    #[test]
    fn wave_syntax() {
        let w = parse_wave("nib*12@0.5+3/1");
        assert_eq!((w[0].kind, w[0].count, w[0].gap, w[0].delay, w[0].lane), (BugKind::Nib, 12, 0.5, 3.0, 1));
    }

    #[test]
    fn lanes_are_axis_aligned_and_share_the_beacon() {
        for m in &MAPS {
            let end = m.lanes[0].last().unwrap();
            for l in m.lanes {
                assert_eq!(l.last().unwrap(), end);
                for s in l.windows(2) {
                    assert!(s[0].0 == s[1].0 || s[0].1 == s[1].1, "{}: {:?}", m.name, s);
                }
            }
        }
    }

    #[test]
    fn cells_round_trip() {
        for x in 0..COLS {
            for y in 0..ROWS {
                assert_eq!(world_to_cell(cell_center(IVec2::new(x, y))), Some(IVec2::new(x, y)));
            }
        }
    }

    #[test]
    fn upgrades_always_improve() {
        for t in &TOWERS {
            for l in 0..2 {
                assert!(t.damage[l + 1] * t.rate[l + 1] > t.damage[l] * t.rate[l]);
                assert!(t.range[l + 1] > t.range[l]);
            }
        }
    }
}

/// The player's guide quotes these numbers. When a test here fails, it prints the rows to paste.
#[cfg(test)]
mod guide {
    use super::*;

    fn check(page: &str, rows: Vec<String>) {
        let text = std::fs::read_to_string(format!("{}/{page}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let missing: Vec<_> = rows.iter().filter(|r| !text.contains(r.as_str())).collect();
        assert!(missing.is_empty(), "{page} needs:\n{}", rows.join("\n"));
    }

    #[test]
    fn towers() {
        let use_for = ["the first waves, ground and air", "nibs, veils, everyday work", "crowds on the ground, not flyers", "slowing, ground and air", "tight groups", "Bulwarks, Cathedrals, long straight roads", "veils: 2.5 times the damage to flyers", "Sextons, and anything else on foot"];
        let three = |f: &dyn Fn(usize) -> f32| [0, 1, 2].map(|l| format!("{:.0}", f(l))).join(" / ");
        let rows = TOWERS.iter().zip(use_for).map(|(d, u)| {
            let shots = crate::ui::volley(d.kind);
            format!(
                "        <tr><th>{}</th><td>{}</td><td>{}</td><td>{}</td><td class=\"wide\">{u}</td></tr>",
                d.name, three(&|l| d.cost[l] as f32), three(&|l| d.damage[l] * d.rate[l] * shots), three(&|l| d.range[l] * 4.0)
            )
        });
        check("pages/guide.html", rows.collect());
        let last = |v: [String; 3]| format!("{}, {} or {}", v[0], v[1], v[2]);
        let supply = TowerKind::Minefield.def().rate.map(|r| format!("{:.1}", 1.0 / r));
        check("pages/guide.html", vec![format!("It holds {} mines", last(MINES.map(|m| m.to_string()))), format!("a new mine every {} seconds", last(supply))]);
        check("pages/index.html", TOWERS.iter().map(|d| format!("<h3>{}</h3>\n          <p class=\"cost\">{} ore</p>", d.name, d.cost[0])).collect());
    }

    #[test]
    fn creatures() {
        let know = [
            "Fast, and always in swarms",
            "Walks in long columns",
            "Flies in a wide arc and ignores the road. Mortars cannot hit it.",
            "Bursts into five nibs when it dies",
            "Heals every Skarn within 18 m by 13% about every two seconds, except Cathedrals",
            "Slow and very tough. Bring a Lance or mortars.",
            "Calls a drudge and three nibs every five and a half seconds",
            "Digs under most of the road. <a href=\"#sexton\">Down there, only mines hurt it.</a>",
        ];
        let rows = BUGS.iter().zip(know).map(|(b, k)| {
            format!("        <tr><th>{}</th><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"wide\">{k}</td></tr>", b.name, b.hp, b.armor, b.bounty, b.bite)
        });
        check("pages/guide.html", rows.collect());
    }

    #[test]
    fn maps_and_difficulty() {
        let expect = ["One road with six bends. The first Sexton in wave 5, three Bulwarks at the end.", "Two roads that meet before the Beacon, Choristers, Sextons, and Veils in numbers.", "Two roads from two hives, every kind of Skarn and three Cathedrals."];
        let rows = MAPS.iter().zip(expect).map(|(m, e)| format!("        <tr><th>{}</th><td>{}</td><td>{}</td><td>{}</td><td>{e}</td></tr>", m.name, m.waves.len(), m.lanes.len(), m.start_ore));
        check("pages/guide.html", rows.collect());
        let who = ["A first look, or a quiet evening", "The way the maps are meant", "You know your towers and want to sweat"];
        let rows = Difficulty::ALL.iter().zip(who).map(|(d, w)| format!("        <tr><th>{}</th><td>{:.0}%</td><td>{w}</td></tr>", d.name(), d.hp() * 100.0));
        check("pages/guide.html", rows.collect());
        assert!(MAPS.iter().map(|m| m.waves.len()).sum::<usize>() == 41, "the landing page says 41 waves");
    }
}
