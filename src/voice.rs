//! The announcer. It says what is coming at the moments that matter, and the same words appear on screen.

use bevy::{audio::Volume, prelude::*};

use crate::{audio::Duck, data::LINES, game::Run, save::Save};

/// Asks for a line from `LINES`. It cuts off the one before, so voices never pile up.
#[derive(Message, Clone, PartialEq, Debug)]
pub struct Say {
    pub line: String,
    /// Seconds until the voice starts. The words are on screen at once.
    after: f32,
}

impl Say {
    pub fn soon(line: impl Into<String>) -> Self {
        Self { line: line.into(), after: 0.8 }
    }
    /// The siren in the horn is loud for almost three and a half seconds.
    pub fn after_horn(line: impl Into<String>) -> Self {
        Self { line: line.into(), after: 2.8 }
    }
}

/// What is being announced. All times are real ones: at triple speed nobody talks faster.
#[derive(Resource, Default)]
pub struct Announcer {
    /// Empty when there is nothing to say.
    pub words: &'static str,
    file: String,
    wait: f32,
    shown: f32,
}

/// The voice itself, while it speaks.
#[derive(Component)]
pub struct Speaking;

const LOUD: f32 = 0.85;
/// How far the music steps back for it.
pub(crate) const DUCK: f32 = 0.6;

pub(crate) fn volume(level: i8) -> Volume {
    crate::audio::playback_volume(LOUD * level as f32 / 10.0)
}

#[allow(clippy::too_many_arguments)]
pub fn announce(
    mut commands: Commands,
    time: Res<Time<Real>>,
    server: Res<AssetServer>,
    run: Res<Run>,
    save: Res<Save>,
    #[cfg(feature = "developer")] dev: Option<Res<crate::dev::Dev>>,
    mut asked: MessageReader<Say>,
    mut now: ResMut<Announcer>,
    mut duck: ResMut<Duck>,
    mut speaking: Query<(Entity, Option<&mut AudioSink>), With<Speaking>>,
) {
    let next = asked.read().last().and_then(|s| Some((s, LINES.iter().find(|l| l.0 == s.line)?)));
    // The menu battle is scenery, and once a map is won or lost there is nothing left to announce.
    let silent = run.demo || run.over();
    if silent || next.is_some() {
        speaking.iter().for_each(|(e, _)| commands.entity(e).despawn());
        *now = default();
    }
    if let Some((say, &(line, words))) = next.filter(|_| !silent) {
        *now = Announcer { words, file: format!("audio/voice/{line}.ogg"), wait: say.after, shown: say.after + 1.5 + words.len() as f32 * 0.055 };
        return;
    }
    for (_, sink) in &mut speaking {
        let Some(mut sink) = sink else { continue };
        sink.set_volume(volume(save.voice));
        if run.paused { sink.pause() } else { sink.play() }
    }
    if run.paused || now.words.is_empty() {
        return;
    }
    // A window that was hidden for a while comes back with one very long frame.
    let dt = time.delta_secs().min(0.1);
    now.shown -= dt;
    if now.wait > 0.0 {
        now.wait -= dt;
        if now.wait <= 0.0 {
            #[cfg(feature = "developer")]
            if dev.as_ref().is_some_and(|dev| dev.log_sound) {
                println!("SFX {:.3} {} 1 {:.3} 1.000", time.elapsed_secs(), now.file.trim_start_matches("audio/").trim_end_matches(".ogg"), LOUD * 0.8);
            }
            if save.voice > 0 {
                commands.spawn((Speaking, AudioPlayer::new(server.load(&now.file)), PlaybackSettings::DESPAWN.with_volume(volume(save.voice))));
            }
        }
    } else if !speaking.is_empty() {
        if save.voice > 0 {
            duck.0 = duck.0.max(DUCK);
        }
    } else if now.shown <= 0.0 {
        // The words stay until everybody had the time to read them, and the voice to say them.
        *now = default();
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, time::Duration};

    use bevy::{asset::AssetPlugin, audio::{Decodable, Source}, time::TimeUpdateStrategy};

    use super::*;
    use crate::{data::*, game::Phase};

    /// Every line the map can ask for, the authored waves first and then many endless ones.
    fn heralds(map: usize) -> Vec<Option<String>> {
        let mut run = Run::new(map, Difficulty::Regular, false);
        (0..200)
            .map(|w| {
                run.wave = w;
                run.next_wave();
                run.wave = w + 1;
                run.herald()
            })
            .collect()
    }

    #[test]
    fn every_line_is_written_and_recorded() {
        let mut asked: BTreeSet<String> = (0..MAPS.len()).flat_map(|m| heralds(m).into_iter().flatten().chain([Run::opening(m)])).collect();
        asked.insert(Run::ENDLESS.into());
        let written: BTreeSet<String> = LINES.iter().map(|l| l.0.to_string()).collect();
        assert_eq!(asked, written, "what the game asks for, and what LINES has");
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/audio/voice");
        let recorded: BTreeSet<String> = std::fs::read_dir(folder)
            .expect("no recordings: run tools/build_voice.py")
            .filter_map(|f| f.unwrap().file_name().to_str()?.strip_suffix(".ogg").map(String::from))
            .collect();
        assert_eq!(recorded, written, "what is recorded, and what LINES has: run tools/build_voice.py");
        for line in recorded {
            // Decoded the way the game does it.
            let sound = AudioSource { bytes: std::fs::read(format!("{folder}/{line}.ogg")).unwrap().into() }.decoder();
            let rate = sound.sample_rate().get() as f32 * sound.channels().get() as f32;
            let seconds = sound.count() as f32 / rate;
            assert!((2.0..7.0).contains(&seconds), "{line} takes {seconds} s");
        }
    }

    #[test]
    fn only_the_moments_that_matter_are_announced() {
        let of = |map: usize| {
            let all = heralds(map);
            all[..MAPS[map].waves.len()].iter().map(|l| l.clone().unwrap_or_default()).collect::<Vec<_>>()
        };
        assert_eq!(of(0), ["nib", "", "drudge", "", "sexton", "veil", "brooder", "", "", "bulwark", "", "last_1"]);
        assert_eq!(of(1), ["nib", "drudge", "", "veil", "brooder", "sexton", "chorister", "bulwark", "", "", "", "", "", "last_2"]);
        assert_eq!(of(2), ["nib", "drudge", "veil", "brooder_sexton", "bulwark", "chorister", "", "", "", "", "cathedral", "", "", "", "last_3"]);
        // Endless waves on the first map still bring one creature it has not seen, and Cathedrals.
        let endless = heralds(0);
        assert_eq!(endless[12..20].iter().flatten().collect::<Vec<_>>(), ["cathedral", "chorister", "cathedral"]);
    }

    #[test]
    fn the_numbers_in_the_lines_are_right() {
        let last = |map: usize, kind| MAPS[map].waves().last().unwrap().iter().filter(|g| g.kind == kind).map(|g| g.count).sum::<u32>();
        assert_eq!((last(0, BugKind::Bulwark), last(2, BugKind::Cathedral)), (3, 2));
        assert!(last(1, BugKind::Bulwark) > 0 && last(1, BugKind::Veil) > 0 && last(1, BugKind::Chorister) > 0);
        assert_eq!(MAPS.map(|m| m.lanes.len()), [1, 2, 2]);
    }

    fn stage(voice: i8) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
            .insert_resource(Run::new(0, Difficulty::Regular, false))
            .insert_resource(Save { voice, read_only: true, ..default() })
            .init_resource::<Duck>()
            .init_resource::<Announcer>()
            .add_message::<Say>()
            .add_systems(Update, announce);
        app.update();
        app
    }
    fn wait(app: &mut App, seconds: f32) {
        (0..(seconds * 10.0) as u32).for_each(|_| app.update());
    }
    fn say(app: &mut App, line: &str) {
        app.world_mut().write_message(Say::after_horn(line));
        app.update();
    }
    fn voices(app: &mut App) -> usize {
        app.world_mut().query::<&Speaking>().iter(app.world()).len()
    }
    fn words(app: &App) -> &'static str {
        app.world().resource::<Announcer>().words
    }

    #[test]
    fn a_new_line_cuts_off_the_one_before() {
        let mut app = stage(8);
        say(&mut app, "nib");
        assert!(words(&app).starts_with("Nibs."), "the words come first");
        assert_eq!(voices(&mut app), 0, "the horn is still loud");
        wait(&mut app, 3.0);
        assert_eq!(voices(&mut app), 1);
        say(&mut app, "veil");
        assert!(words(&app).starts_with("Veils."));
        assert_eq!(voices(&mut app), 0);
        for _ in 0..5 {
            say(&mut app, "drudge");
        }
        wait(&mut app, 3.0);
        assert_eq!(voices(&mut app), 1);
    }

    #[test]
    fn it_waits_while_the_game_is_paused() {
        let mut app = stage(8);
        say(&mut app, "nib");
        app.world_mut().resource_mut::<Run>().paused = true;
        wait(&mut app, 60.0);
        assert_eq!((voices(&mut app), words(&app).is_empty()), (0, false));
        app.world_mut().resource_mut::<Run>().paused = false;
        wait(&mut app, 3.0);
        assert_eq!(voices(&mut app), 1);
    }

    #[test]
    fn without_the_voice_the_words_are_still_shown() {
        let mut app = stage(0);
        say(&mut app, "cathedral");
        wait(&mut app, 4.0);
        assert_eq!((voices(&mut app), words(&app).is_empty()), (0, false));
        wait(&mut app, 6.0);
        assert!(words(&app).is_empty());
    }

    #[test]
    fn it_is_silent_when_the_map_is_over_and_in_the_menu() {
        for demo in [false, true] {
            let mut app = stage(8);
            say(&mut app, "nib");
            wait(&mut app, 3.0);
            let mut run = app.world_mut().resource_mut::<Run>();
            if demo { run.demo = true } else { run.phase = Phase::Lost }
            app.update();
            assert_eq!((voices(&mut app), words(&app)), (0, ""));
            say(&mut app, "veil");
            wait(&mut app, 3.0);
            assert_eq!((voices(&mut app), words(&app)), (0, ""));
        }
    }
}
