//! Sound effects with rate limiting, two crossfading music tracks, and the distant front under every battle.

use std::collections::HashMap;

use bevy::{audio::Volume, prelude::*};
use rand::Rng;

use crate::{
    dev::Dev,
    game::{Phase, Run},
    save::Save,
    world::CameraRig,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sound {
    Rifle,
    Cannon,
    Mortar,
    Blast,
    Pop,
    Zap,
    Cryo,
    Lance,
    Missile,
    Squish,
    BigDeath,
    Breach,
    Dig,
    Mine,
    Wire,
    Roar,
    Choir,
    Alarm,
    Horn,
    WaveClear,
    Build,
    Upgrade,
    Sell,
    Click,
    Deny,
    StrikeCharge,
    StrikeFire,
    Overclock,
    Victory,
    Defeat,
}

impl Sound {
    /// file, variants, volume, shortest gap between two plays, pitch wobble, how far it pushes the music down
    const TABLE: [(Self, &'static str, u8, f32, f32, f32, f32); 30] = [
        (Self::Rifle, "rifle", 3, 0.30, 0.10, 0.08, 0.0),
        (Self::Cannon, "cannon", 4, 0.34, 0.075, 0.06, 0.0),
        (Self::Mortar, "mortar", 3, 0.55, 0.12, 0.05, 0.10),
        (Self::Blast, "blast", 3, 0.85, 0.11, 0.10, 0.30),
        (Self::Pop, "pop", 3, 0.50, 0.09, 0.10, 0.10),
        (Self::Zap, "zap", 3, 0.30, 0.12, 0.08, 0.12),
        (Self::Cryo, "cryo", 1, 0.16, 0.42, 0.06, 0.0),
        (Self::Lance, "lance", 2, 0.75, 0.14, 0.05, 0.25),
        (Self::Missile, "missile", 2, 0.42, 0.13, 0.08, 0.05),
        (Self::Squish, "squish", 4, 0.34, 0.07, 0.16, 0.0),
        (Self::BigDeath, "bigdeath", 1, 0.95, 0.30, 0.07, 0.45),
        (Self::Breach, "breach", 2, 0.80, 0.35, 0.07, 0.35),
        (Self::Dig, "dig", 2, 0.42, 1.5, 0.08, 0.0),
        (Self::Mine, "mine", 3, 0.85, 0.09, 0.08, 0.25),
        (Self::Wire, "wire", 3, 0.34, 0.22, 0.12, 0.0),
        (Self::Roar, "roar", 1, 0.90, 1.2, 0.06, 0.40),
        (Self::Choir, "choir", 1, 0.36, 0.9, 0.05, 0.0),
        (Self::Alarm, "alarm", 1, 0.75, 0.80, 0.0, 0.35),
        (Self::Horn, "horn", 1, 0.62, 2.0, 0.0, 0.35),
        (Self::WaveClear, "waveclear", 1, 0.55, 0.5, 0.0, 0.25),
        (Self::Build, "build", 1, 0.70, 0.05, 0.06, 0.0),
        (Self::Upgrade, "upgrade", 1, 0.65, 0.05, 0.0, 0.0),
        (Self::Sell, "sell", 1, 0.55, 0.05, 0.05, 0.0),
        (Self::Click, "click", 1, 0.40, 0.03, 0.04, 0.0),
        (Self::Deny, "deny", 1, 0.50, 0.15, 0.0, 0.0),
        (Self::StrikeCharge, "strikecharge", 1, 0.75, 0.5, 0.0, 0.40),
        (Self::StrikeFire, "strikefire", 1, 1.0, 0.5, 0.0, 0.75),
        (Self::Overclock, "overclock", 1, 0.70, 0.5, 0.0, 0.30),
        (Self::Victory, "victory", 1, 0.85, 1.0, 0.0, 0.80),
        (Self::Defeat, "defeat", 1, 0.95, 1.0, 0.0, 0.80),
    ];
    /// Steady fire. It leaves some voices free, so that a big blast is never lost in it.
    fn chatter(self) -> bool {
        matches!(self, Self::Rifle | Self::Cannon | Self::Squish | Self::Cryo | Self::Pop | Self::Wire)
    }
}
const VOICES: usize = 56;
const KEPT_FREE: usize = 18;

#[derive(Message, Clone, Copy)]
pub struct Sfx {
    sound: Sound,
    at: Option<Vec3>,
}

impl Sfx {
    pub fn ui(sound: Sound) -> Self {
        Self { sound, at: None }
    }
    pub fn at(sound: Sound, p: Vec3) -> Self {
        Self { sound, at: Some(p) }
    }
}

struct Clip {
    files: Vec<Handle<AudioSource>>,
    turn: usize,
    volume: f32,
    gap: f32,
    wobble: f32,
    duck: f32,
    last: f32,
}

#[derive(Resource)]
pub struct Clips(HashMap<Sound, Clip>);

/// How far the music is pushed down right now, 0 to 1. Rises at once, recovers slowly.
#[derive(Resource, Default)]
pub struct Duck(pub f32);

#[derive(Component, PartialEq, Clone, Copy)]
pub enum Music {
    Menu,
    Battle,
    /// Artillery past the horizon. Follows the effects volume.
    Front,
}

#[derive(Component)]
pub struct Playing;

pub fn load_audio(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(Clips(
        Sound::TABLE
            .iter()
            .map(|&(s, f, n, volume, gap, wobble, duck)| {
                let files = (1..=n).map(|i| server.load(format!("audio/{f}_{i}.ogg"))).collect();
                (s, Clip { files, turn: 0, volume, gap, wobble, duck, last: -10.0 })
            })
            .collect(),
    ));
    for (m, f) in [(Music::Menu, "music_menu"), (Music::Battle, "music_battle"), (Music::Front, "front")] {
        commands.spawn((m, AudioPlayer::new(server.load(format!("audio/{f}.ogg"))), PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0))));
    }
}

pub fn play_sfx(mut commands: Commands, time: Res<Time<Real>>, mut reqs: MessageReader<Sfx>, mut clips: ResMut<Clips>, save: Res<Save>, run: Res<Run>, rig: Res<CameraRig>, dev: Res<Dev>, mut duck: ResMut<Duck>, playing: Query<(), With<Playing>>) {
    let now = time.elapsed_secs();
    let mut rng = rand::rng();
    let mut free = VOICES.saturating_sub(playing.iter().len());
    let effects = if dev.log_sound { 8 } else { save.effects };
    for r in reqs.read() {
        // The menu battle is scenery: keep it silent apart from the interface.
        if effects == 0 || free == if r.sound.chatter() { KEPT_FREE } else { 0 } || (run.demo && !matches!(r.sound, Sound::Click | Sound::Deny)) {
            continue;
        }
        let Some(c) = clips.0.get_mut(&r.sound) else { continue };
        if now - c.last < c.gap {
            continue;
        }
        c.last = now;
        free -= 1;
        c.turn = (c.turn + rng.random_range(1..c.files.len().max(2))) % c.files.len();
        let near = r.at.map_or(1.0, |p| 1.0 / (1.0 + (p.distance(rig.focus) / 22.0).powi(2)) * (30.0 / rig.dist).clamp(0.6, 1.35));
        let v = c.volume * near * effects as f32 / 10.0;
        duck.0 = duck.0.max(c.duck * (near * 1.3).min(1.0));
        let pitch = 1.0 + if c.wobble > 0.0 { rng.random_range(-c.wobble..c.wobble) } else { 0.0 };
        if dev.log_sound {
            println!("SFX {now:.3} {:?} {} {v:.3} {pitch:.3}", r.sound, c.turn + 1);
        }
        let v = if save.effects == 0 { 0.0 } else { v };
        commands.spawn((Playing, AudioPlayer::new(c.files[c.turn].clone()), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(v)).with_speed(pitch)));
    }
}

pub fn mix_music(time: Res<Time<Real>>, run: Res<Run>, save: Res<Save>, mut duck: ResMut<Duck>, mut q: Query<(&Music, &mut AudioSink)>, mut levels: Local<[f32; 3]>) {
    let dt = time.delta_secs();
    duck.0 *= (-dt * 0.9).exp();
    let quiet = run.paused || run.over();
    let fighting = matches!(run.phase, Phase::Fighting);
    for (m, mut sink) in &mut q {
        let goal = match (m, run.demo) {
            (Music::Menu, true) => 1.0,
            (Music::Battle, false) => if quiet { 0.45 } else if fighting { 1.0 } else { 0.7 },
            (Music::Front, false) => if quiet { 0.15 } else if fighting { 1.0 } else { 0.55 },
            _ => 0.0,
        };
        let l = &mut levels[*m as usize];
        *l += (goal - *l) * (1.0 - (-dt * 1.4).exp());
        let v = match m {
            Music::Front => *l * 0.30 * save.effects as f32 / 10.0,
            _ => *l * 0.50 * (1.0 - duck.0) * save.music as f32 / 10.0,
        };
        sink.set_volume(Volume::Linear(v));
    }
}
