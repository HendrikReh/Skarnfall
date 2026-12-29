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
    pub voice: i8,
    /// Test runs never touch the player's file.
    pub read_only: bool,
}

impl Default for Save {
    fn default() -> Self {
        Self { stars: [0; MAPS.len()], difficulty: default(), music: 6, effects: 8, voice: 8, read_only: false }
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
        let mut voice = None;
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let n: i8 = v.trim().parse().unwrap_or(0);
            match k.trim() {
                "music" => s.music = n.clamp(0, 10),
                "effects" => s.effects = n.clamp(0, 10),
                "voice" => voice = Some(n.clamp(0, 10)),
                "difficulty" => s.difficulty = Difficulty::ALL[n.clamp(0, 2) as usize],
                k => {
                    if let Some(i) = k.strip_prefix("map").and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < s.stars.len()) {
                        s.stars[i] = n.clamp(0, 3) as u8;
                    }
                }
            }
        }
        // Files from before the announcer: whoever turned the effects off does not want a voice either.
        s.voice = voice.unwrap_or(s.effects);
        s
    }

    fn text(&self) -> String {
        let mut t = format!("music={}\neffects={}\nvoice={}\ndifficulty={}\n", self.music, self.effects, self.voice, self.difficulty as u8);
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
        let s = Save { stars: [3, 1, 0], difficulty: Difficulty::Veteran, music: 2, effects: 10, voice: 3, read_only: false };
        assert_eq!(Save::parse(&s.text()), s);
    }

    #[test]
    fn ignores_nonsense() {
        assert_eq!(Save::parse("map99=3\nwhat\nmusic=zebra\nmusic=6\n"), Save::default());
    }

    #[test]
    fn files_without_a_voice_still_load() {
        let old = "music=4\neffects=5\ndifficulty=2\nmap0=3\nmap1=1\nmap2=0\n";
        assert_eq!(Save::parse(old), Save { stars: [3, 1, 0], difficulty: Difficulty::Veteran, music: 4, effects: 5, voice: 5, read_only: false });
        assert_eq!(Save::parse("music=0\neffects=0\n").voice, 0);
        assert_eq!(Save::parse("voice=7\neffects=0\n").voice, 7);
    }

    #[test]
    fn maps_unlock_in_order() {
        let s = Save { stars: [1, 0, 0], ..default() };
        assert_eq!([s.unlocked(0), s.unlocked(1), s.unlocked(2)], [true, true, false]);
    }
}
