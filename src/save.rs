//! In-memory progress and the legacy text reader. Only storage performs I/O.

mod storage;
pub use storage::{Storage, persist};

use bevy::prelude::*;

use skarnfall_core::data::{Difficulty, MAPS};

const LEVELS: usize = Difficulty::ALL.len();

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct Save {
    /// Best result per map and difficulty, 0 to 3.
    pub stars: [[u8; LEVELS]; MAPS.len()],
    /// The highest endless wave held per map and difficulty, 0 for none.
    pub endless: [[u32; LEVELS]; MAPS.len()],
    pub difficulty: Difficulty,
    /// Volumes, 0 to 10.
    pub music: i8,
    pub effects: i8,
    pub voice: i8,
    pub reduce_motion: bool,
    /// Test runs never touch the player's file.
    pub read_only: bool,
}

impl Default for Save {
    fn default() -> Self {
        Self { stars: default(), endless: default(), difficulty: default(), music: 6, effects: 8, voice: 8, reduce_motion: false, read_only: false }
    }
}

// Frozen positions from the two legacy text formats.
const OLD_MAPS: [&str; 3] = ["ochre_flats", "pale_shelf", "undercroft"];
const OLD_LEVELS: [Difficulty; 3] = [Difficulty::Conscript, Difficulty::Regular, Difficulty::Veteran];

/// `3,1,0`: one number per difficulty. What is missing or makes no sense counts as 0.
fn per_level(v: &str) -> [u32; LEVELS] {
    let mut v = v.split(',').map(|n| n.trim().parse().unwrap_or(0));
    let mut result = [0; LEVELS];
    for level in OLD_LEVELS {
        result[level as usize] = v.next().unwrap_or(0);
    }
    result
}

impl Save {
    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        let mut voice = None;
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let n: i8 = v.trim().parse().unwrap_or(0);
            match k.trim() {
                "music" => s.music = n.clamp(0, 10),
                "effects" => s.effects = n.clamp(0, 10),
                "voice" => voice = Some(n.clamp(0, 10)),
                "difficulty" => s.difficulty = OLD_LEVELS[n.clamp(0, 2) as usize],
                k => {
                    let map = |name: &str| {
                        let id = OLD_MAPS.get(k.strip_prefix(name)?.parse::<usize>().ok()?)?;
                        MAPS.iter().position(|m| m.id == *id)
                    };
                    if let Some(i) = map("marks") {
                        s.stars[i] = per_level(v).map(|n| n.min(3) as u8);
                    } else if let Some(i) = map("endless") {
                        s.endless[i] = per_level(v);
                    } else if let Some(i) = map("map") {
                        // Up to 0.3 the file did not say on which difficulty, so the marks count for the easiest.
                        s.stars[i][Difficulty::Conscript as usize] = n.clamp(0, 3) as u8;
                    }
                }
            }
        }
        // Files from before the announcer: whoever turned the effects off does not want a voice either.
        s.voice = voice.unwrap_or(s.effects);
        s
    }

    pub fn best(&self, map: usize, d: Difficulty) -> (u8, u32) {
        (self.stars[map][d as usize], self.endless[map][d as usize])
    }

    pub fn unlocked(&self, map: usize) -> bool {
        map < MAPS.len() && (map == 0 || self.stars[map - 1].iter().any(|s| *s > 0))
    }

    /// Remembers the marks for a map that was held. Says whether they beat the ones before.
    pub fn keep_marks(&mut self, map: usize, d: Difficulty, stars: u8) -> bool {
        let best = &mut self.stars[map][d as usize];
        let better = stars > *best;
        *best = stars.max(*best);
        better
    }

    /// The same for an endless wave.
    pub fn keep_endless(&mut self, map: usize, d: Difficulty, wave: usize) -> bool {
        let best = &mut self.endless[map][d as usize];
        let better = wave as u32 > *best;
        *best = (wave as u32).max(*best);
        better
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_nonsense() {
        assert_eq!(Save::parse("map99=3\nmarks3=1,1,1\nendless=5\nwhat\nmusic=zebra\nmusic=6\n"), Save::default());
        assert_eq!(Save::parse("marks0=9,-1\nendless0=x,20,3,4\n"), Save { stars: [[3, 0, 0], [0; 3], [0; 3]], endless: [[0, 20, 3], [0; 3], [0; 3]], ..default() });
    }

    #[test]
    fn files_without_a_voice_still_load() {
        let old = "music=4\neffects=5\ndifficulty=2\nmap0=3\nmap1=1\nmap2=0\n";
        let s = Save::parse(old);
        assert_eq!((s.difficulty, s.music, s.effects, s.voice), (Difficulty::Veteran, 4, 5, 5));
        assert_eq!(Save::parse("music=0\neffects=0\n").voice, 0);
        assert_eq!(Save::parse("voice=7\neffects=0\n").voice, 7);
    }

    #[test]
    fn marks_from_before_the_difficulties_count_for_conscript() {
        let s = Save::parse("music=4\neffects=5\ndifficulty=2\nmap0=3\nmap1=1\nmap2=0\n");
        assert_eq!(s.stars, [[3, 0, 0], [1, 0, 0], [0; 3]]);
        assert_eq!(s.endless, [[0; 3]; 3]);
        assert!(s.unlocked(2), "nobody loses a map");
    }

    #[test]
    fn maps_unlock_in_order_on_any_difficulty() {
        assert_eq!([0, 1, 2].map(|m| Save::default().unlocked(m)), [true, false, false]);
        for d in 0..3 {
            let mut s = Save::default();
            s.stars[0][d] = 1;
            assert_eq!([0, 1, 2].map(|m| s.unlocked(m)), [true, true, false]);
        }
    }

    #[test]
    fn only_a_better_result_replaces_the_old_one() {
        let mut s = Save::default();
        let d = Difficulty::Regular;
        assert_eq!([2, 1, 2, 3].map(|n| s.keep_marks(1, d, n)), [true, false, false, true]);
        assert_eq!([13, 13, 12, 14].map(|n| s.keep_endless(1, d, n)), [true, false, false, true]);
        assert_eq!((s.stars, s.endless), ([[0; 3], [0, 3, 0], [0; 3]], [[0; 3], [0, 14, 0], [0; 3]]));
    }
}
