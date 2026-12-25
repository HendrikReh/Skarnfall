//! Progress and settings, as `key=value` lines in Application Support.

use std::{fs, path::PathBuf};

use bevy::prelude::*;

use crate::data::{Difficulty, MAPS};

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct Save {
    /// Best result per map, 0 to 3.
    pub stars: [u8; MAPS.len()],
    pub difficulty: Difficulty,
    /// Volumes, 0 to 10.
    pub music: i8,
    pub effects: i8,
    /// Test runs never touch the player's file.
    pub read_only: bool,
}

impl Default for Save {
    fn default() -> Self {
        Self { stars: [0; MAPS.len()], difficulty: default(), music: 6, effects: 8, read_only: false }
    }
}

fn path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/Skarnfall/progress.txt"))
}

impl Save {
    pub fn load() -> Self {
        path().and_then(|p| fs::read_to_string(p).ok()).map_or_else(Self::default, |s| Self::parse(&s))
    }

    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let n: i8 = v.trim().parse().unwrap_or(0);
            match k.trim() {
                "music" => s.music = n.clamp(0, 10),
                "effects" => s.effects = n.clamp(0, 10),
                "difficulty" => s.difficulty = Difficulty::ALL[n.clamp(0, 2) as usize],
                k => {
                    if let Some(i) = k.strip_prefix("map").and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < s.stars.len()) {
                        s.stars[i] = n.clamp(0, 3) as u8;
                    }
                }
            }
        }
        s
    }

    fn text(&self) -> String {
        let mut t = format!("music={}\neffects={}\ndifficulty={}\n", self.music, self.effects, self.difficulty as u8);
        for (i, s) in self.stars.iter().enumerate() {
            t += &format!("map{i}={s}\n");
        }
        t
    }

    pub fn write(&self) {
        if self.read_only {
            return;
        }
        let Some(p) = path() else { return };
        let done = p.parent().map(fs::create_dir_all).transpose().and_then(|_| fs::write(&p, self.text()));
        if let Err(e) = done {
            warn!("could not save progress to {}: {e}", p.display());
        }
    }

    pub fn unlocked(&self, map: usize) -> bool {
        map == 0 || self.stars[map - 1] > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let s = Save { stars: [3, 1, 0], difficulty: Difficulty::Veteran, music: 2, effects: 10, read_only: false };
        assert_eq!(Save::parse(&s.text()), s);
    }

    #[test]
    fn ignores_nonsense() {
        assert_eq!(Save::parse("map99=3\nwhat\nmusic=zebra\nmusic=6\n"), Save::default());
    }

    #[test]
    fn maps_unlock_in_order() {
        let s = Save { stars: [1, 0, 0], ..default() };
        assert_eq!([s.unlocked(0), s.unlocked(1), s.unlocked(2)], [true, true, false]);
    }
}
