//! Replay captured battle passages through the player's decoder, sinks and mixer.
//! The mixer output goes to a meter instead of a sound device.

use super::*;
use crate::voice;
use bevy::audio::{CpalSample, Decodable, Source};
use rodio::{
    Player,
    mixer::{Mixer, mixer},
};
use std::{path::Path, time::Duration};

struct Cue {
    ms: u64,
    clip: &'static str,
    near: f32,
    pitch: f32,
}

fn cues() -> Vec<Cue> {
    include_str!("../../tests/fixtures/audio/undercroft.txt")
        .lines()
        .map(|line| {
            let mut fields = line.split_whitespace();
            let cue = Cue {
                ms: fields.next().unwrap().parse().unwrap(),
                clip: fields.next().unwrap(),
                near: fields.next().unwrap().parse().unwrap(),
                pitch: fields.next().unwrap().parse().unwrap(),
            };
            assert!(fields.next().is_none());
            cue
        })
        .collect()
}

fn recording(name: &str) -> AudioSource {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/audio");
    AudioSource {
        bytes: std::fs::read(dir.join(format!("{name}.ogg")))
            .unwrap()
            .into(),
    }
}

fn play(mix: &Mixer, cue: &Cue, save: &Save, duck: &mut Duck) -> AudioSink {
    let volume = if cue.clip.starts_with("voice/") {
        voice::volume(save.voice)
    } else {
        let (name, _) = cue.clip.rsplit_once('_').unwrap();
        let &(_, _, _, base, _, _, amount) = Sound::TABLE.iter().find(|row| row.1 == name).unwrap();
        duck.effect(amount, cue.near);
        playback_volume(effect_gain(base, cue.near, save.effects))
    };
    let player = Player::connect_new(mix);
    player.append(recording(cue.clip).decoder());
    let mut sink = AudioSink::new(player);
    sink.set_speed(cue.pitch);
    sink.set_volume(volume);
    sink
}

#[derive(Default)]
struct Meter {
    peak: f32,
    peak_frame: u64,
    over: usize,
    saturated: usize,
}

impl Meter {
    fn observe(&mut self, frame: u64, sample: f32) {
        assert!(sample.is_finite());
        // Rodio's device callback uses CPAL's conversion for the chosen format.
        let float = f32::from_sample(sample);
        if float.abs() > self.peak {
            self.peak = float.abs();
            self.peak_frame = frame;
        }
        if float.abs() > 1.0 {
            self.over += 1;
        }
        let pcm = i16::from_sample(sample);
        if (f32::from_sample(pcm) - sample).abs() > 1.0 / 32768.0 {
            self.saturated += 1;
        }
    }
}

fn passage(cues: &[Cue], save: &Save, rate: u32, start: u64, end: u64) -> Meter {
    let (mix, mut output) = mixer(2.try_into().unwrap(), rate.try_into().unwrap());
    // The log has no track start or fade events. Use its clock as loop phase
    // and keep both tracks at fighting intensity, including the lead-in.
    let mut tracks = Vec::new();
    for (track, name) in TRACKS {
        if track != Music::Menu {
            let player = Player::connect_new(&mix);
            player.append(
                recording(name)
                    .decoder()
                    .repeat_infinite()
                    .skip_duration(Duration::from_secs(start)),
            );
            tracks.push((track, AudioSink::new(player)));
        }
    }

    let mut duck = Duck::default();
    let mut meter = Meter::default();
    let mut playing: Vec<AudioSink> = Vec::new();
    let mut speaker: Option<AudioSink> = None;
    let rate = u64::from(rate);
    let at = |cue: &Cue| (cue.ms * rate + 500) / 1000;
    let mut pending = cues
        .iter()
        .skip_while(|cue| at(cue) < start * rate)
        .peekable();
    for frame in start * rate..end * rate {
        while let Some(cue) = pending.next_if(|cue| at(cue) == frame) {
            let sink = play(&mix, cue, save, &mut duck);
            if cue.clip.starts_with("voice/") {
                speaker = Some(sink);
            } else {
                playing.push(sink);
            }
        }
        if frame % (rate / 60) == 0 {
            playing.retain(|sink| !sink.empty());
            if speaker.as_ref().is_some_and(|sink| !sink.empty()) && save.voice > 0 {
                duck.0 = duck.0.max(voice::DUCK);
            }
            duck.recover(1.0 / 60.0);
            for (track, sink) in &mut tracks {
                sink.set_volume(track.volume(1.0, &duck, save));
            }
        }
        for _ in 0..2 {
            meter.observe(frame, output.next().unwrap());
        }
    }
    meter
}

#[test]
fn shared_trim_preserves_sliders_and_mute() {
    for level in 0..=10 {
        let save = Save {
            music: level,
            effects: level,
            voice: level,
            ..default()
        };
        let expected = level as f32 / 10.0 * 0.5;
        let duck = Duck(0.25);
        let close = |actual: Volume, gain: f32| {
            assert!((actual.to_linear() - expected * gain).abs() < 1e-6);
        };
        close(playback_volume(effect_gain(0.75, 0.8, level)), 0.75 * 0.8);
        close(voice::volume(level), 0.85);
        close(Music::Battle.volume(1.0, &duck, &save), 0.50 * 0.75);
        close(Music::Menu.volume(0.5, &duck, &save), 0.50 * 0.75 * 0.5);
        close(Music::Front.volume(1.0, &duck, &save), 0.30);
    }
}

#[test]
fn dense_battle() {
    let cues = cues();
    assert_eq!(cues.len(), 85);
    assert!(cues.windows(2).all(|pair| pair[0].ms <= pair[1].ms));
    let maximum = Save {
        music: 10,
        effects: 10,
        voice: 10,
        ..default()
    };
    let mut over = 0;
    let mut saturated = 0;
    for rate in [44100, 48000] {
        for (start, end) in [(69, 83), (114, 119)] {
            for (label, save) in [("default", &Save::default()), ("maximum", &maximum)] {
                let meter = passage(&cues, save, rate, start, end);
                println!(
                    "{rate} Hz {start}-{end}s {label}: peak {:.5} at {:.4}s, {} above full scale, {} saturated i16",
                    meter.peak,
                    meter.peak_frame as f64 / rate as f64,
                    meter.over,
                    meter.saturated
                );
                assert!(meter.peak > 0.1, "unexpectedly quiet fixture");
                over += meter.over;
                saturated += meter.saturated;
            }
        }
    }
    assert_eq!(saturated, 0, "integer output lost peaks");
    assert_eq!(over, 0, "floating-point mix exceeded full scale");
}
