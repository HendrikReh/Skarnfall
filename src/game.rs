//! Run state, player actions, wave flow and level loading.

use std::collections::HashMap;

use bevy::{prelude::*, window::PrimaryWindow};
use rand::Rng;

use crate::{
    audio::{Sfx, Sound},
    bugs::{Bug, spawn_bug},
    build::Selection,
    combat::{Strike, Tower},
    data::*,
    land::Relief,
    save::Save,
    ui::RebuildUi,
    voice::Say,
    world::{CameraRig, Field, Palette, build_level},
};

/// Everything that belongs to the current level and dies with it.
#[derive(Component)]
pub struct Level;

#[derive(Resource)]
pub struct Models(HashMap<&'static str, Handle<WorldAsset>>);

impl Models {
    pub fn scene(&self, name: &str) -> WorldAssetRoot {
        WorldAssetRoot(self.0.get(name).unwrap_or_else(|| panic!("no model {name}")).clone())
    }
    pub fn handles(&self) -> impl Iterator<Item = &Handle<WorldAsset>> {
        self.0.values()
    }
}

pub fn load_models(mut commands: Commands, server: Res<AssetServer>) {
    let props = [
        "beacon", "burrow", "prop_rock_a", "prop_rock_b", "prop_arch", "prop_columns", "prop_crystal", "prop_fan", "prop_bulb",
        "prop_ribs", "prop_spire", "prop_shroom", "prop_windpump", "prop_fence", "prop_crates", "prop_mast", "prop_lander", "militia", "missile", "shell",
    ];
    let all = props.into_iter().chain(TOWERS.iter().map(|t| t.model)).chain(BUGS.iter().map(|b| b.model));
    commands.insert_resource(Models(all.map(|n| (n, server.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{n}.glb"))))).collect()));
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    /// Waiting for the next wave; `None` means until the player calls it.
    Prep(Option<f32>),
    Fighting,
    Won,
    Lost,
}

pub struct Spawning {
    pub group: Group,
    pub left: u32,
    pub timer: f32,
}

#[derive(Resource)]
pub struct Run {
    /// Menu backdrop battle: nobody wins, nobody pays.
    pub demo: bool,
    pub map: usize,
    pub difficulty: Difficulty,
    pub ore: u32,
    pub beacon: i32,
    /// Waves already launched.
    pub wave: usize,
    pub waves: Vec<Wave>,
    pub phase: Phase,
    pub queue: Vec<Spawning>,
    pub endless: bool,
    pub kills: u32,
    pub earned: u32,
    pub time: f32,
    pub paused: bool,
    /// The About dialog is open. Only the menu has it.
    pub about: bool,
    pub speed: f32,
    pub strike_cd: f32,
    pub overclock_cd: f32,
    pub overclock: f32,
}

pub const STRIKE_COOLDOWN: f32 = 55.0;
pub const OVERCLOCK_COOLDOWN: f32 = 70.0;
pub const OVERCLOCK_TIME: f32 = 9.0;
const PREP: f32 = 16.0;

impl Run {
    pub fn new(map: usize, difficulty: Difficulty, demo: bool) -> Self {
        Self {
            demo,
            map,
            difficulty,
            ore: if demo { 100_000 } else { MAPS[map].start_ore },
            beacon: BEACON_HP,
            wave: if demo { 3 } else { 0 },
            waves: MAPS[map].waves(),
            phase: Phase::Prep(demo.then_some(3.0)),
            queue: vec![],
            endless: false,
            kills: 0,
            earned: 0,
            time: 0.0,
            paused: false,
            about: false,
            speed: 1.0,
            strike_cd: 0.0,
            overclock_cd: 0.0,
            overclock: 0.0,
        }
    }

    pub fn authored(&self) -> usize {
        MAPS[self.map].waves.len()
    }

    pub fn over(&self) -> bool {
        matches!(self.phase, Phase::Won | Phase::Lost)
    }

    pub fn next_wave(&mut self) -> &Wave {
        while self.waves.len() <= self.wave {
            let n = self.waves.len();
            self.waves.push(endless_wave(n, MAPS[self.map].lanes.len()));
        }
        &self.waves[self.wave]
    }

    pub fn hp_mult(&self, wave: usize) -> f32 {
        // Menu creatures are tough enough to parade past the title.
        let demo = if self.demo { 3.0 } else { 1.0 };
        demo * wave_hp(wave) * MAPS[self.map].hp_scale * self.difficulty.hp()
    }

    pub fn stars(&self) -> u8 {
        match self.beacon {
            b if b >= BEACON_HP => 3,
            b if b >= BEACON_HP / 2 => 2,
            b if b > 0 => 1,
            _ => 0,
        }
    }

    /// The first line on a map, while the player is still building.
    pub fn opening(map: usize) -> String {
        format!("map_{}", map + 1)
    }
    pub const ENDLESS: &str = "endless";

    /// The line for the wave that was just launched. Most waves have none: the last one, Cathedrals,
    /// and creatures this map has not seen yet.
    pub fn herald(&self) -> Option<String> {
        let (before, wave) = self.waves[..self.wave].split_last().map(|(w, b)| (b, w))?;
        let brings = |w: &Wave, kind| w.iter().any(|g| g.kind == kind);
        if self.wave == self.authored() {
            return Some(format!("last_{}", self.map + 1));
        }
        if brings(wave, BugKind::Cathedral) {
            return Some(BugKind::Cathedral.def().model.into());
        }
        let new: Vec<_> = BUGS.iter().filter(|b| brings(wave, b.kind) && !before.iter().any(|w| brings(w, b.kind))).map(|b| b.model).collect();
        (!new.is_empty()).then(|| new.join("_"))
    }

    fn launch(&mut self, sfx: &mut MessageWriter<Sfx>, say: &mut MessageWriter<Say>) {
        let wave = self.next_wave().clone();
        self.queue = wave.into_iter().map(|g| Spawning { left: g.count, timer: g.delay, group: g }).collect();
        self.wave += 1;
        self.phase = Phase::Fighting;
        sfx.write(Sfx::ui(Sound::Horn));
        if let Some(line) = self.herald().filter(|_| !self.demo) {
            say.write(Say::after_horn(line));
        }
    }
}

/// Everything the player can do, whether by click, key or test bot.
#[derive(Message, Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Play(usize),
    Menu,
    Retry,
    Quit,
    /// Open or close the About dialog.
    About(bool),
    /// Put the technical details from the About dialog on the clipboard.
    CopyReport,
    SetDifficulty(Difficulty),
    Pick(TowerKind),
    Cancel,
    Place(TowerKind, IVec2),
    Upgrade(Entity),
    Sell(Entity),
    CycleTarget(Entity),
    CallWave,
    Pause,
    Speed,
    ArmStrike,
    Strike(Vec3),
    Overclock,
    Endless,
    Music(i8),
    Effects(i8),
    Voice(i8),
}

/// Actions that need no assets or entities beyond the run itself.
#[allow(clippy::too_many_arguments)]
pub fn run_actions(
    mut actions: MessageReader<Action>,
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut save: ResMut<Save>,
    mut load: MessageWriter<LoadLevel>,
    mut sfx: MessageWriter<Sfx>,
    mut say: MessageWriter<Say>,
    mut ui: MessageWriter<RebuildUi>,
    mut selection: ResMut<Selection>,
    mut exit: MessageWriter<AppExit>,
) {
    for a in actions.read() {
        // Assistive presses reach the menu behind the dialog; the mouse does not.
        if run.about && *a != Action::About(false) {
            continue;
        }
        let live = !run.demo && !run.over();
        match *a {
            Action::Play(map) => {
                load.write(LoadLevel { map, demo: false });
            }
            Action::Retry => {
                load.write(LoadLevel { map: run.map, demo: false });
            }
            Action::Menu => {
                load.write(LoadLevel { map: run.map, demo: true });
            }
            Action::Quit => {
                exit.write(AppExit::Success);
            }
            Action::About(open) => {
                run.about = open && run.demo;
                ui.write(RebuildUi);
            }
            Action::SetDifficulty(d) => {
                save.difficulty = d;
                save.write();
                ui.write(RebuildUi);
            }
            Action::Music(d) => {
                save.music = (save.music + d).clamp(0, 10);
                save.write();
                ui.write(RebuildUi);
            }
            Action::Effects(d) => {
                save.effects = (save.effects + d).clamp(0, 10);
                save.write();
                ui.write(RebuildUi);
            }
            Action::Voice(d) => {
                save.voice = (save.voice + d).clamp(0, 10);
                save.write();
                ui.write(RebuildUi);
            }
            Action::Pause if live => {
                run.paused = !run.paused;
                ui.write(RebuildUi);
            }
            Action::Speed if live => {
                run.speed = if run.speed >= 3.0 { 1.0 } else { run.speed + 1.0 };
            }
            Action::CallWave if live && !run.paused => {
                if let Phase::Prep(t) = run.phase {
                    // Calling early pays for the seconds you skipped.
                    let bonus = t.map_or(0, |t| (t * 1.5) as u32);
                    run.ore += bonus;
                    run.earned += bonus;
                    run.launch(&mut sfx, &mut say);
                }
            }
            Action::Strike(p) if live && run.strike_cd <= 0.0 => {
                run.strike_cd = STRIKE_COOLDOWN;
                *selection = Selection::None;
                commands.spawn((Level, Strike::new(), Transform::from_translation(p)));
                sfx.write(Sfx::at(Sound::StrikeCharge, p));
            }
            Action::Overclock if live && run.overclock_cd <= 0.0 => {
                run.overclock_cd = OVERCLOCK_COOLDOWN;
                run.overclock = OVERCLOCK_TIME;
                sfx.write(Sfx::ui(Sound::Overclock));
            }
            Action::Endless if run.phase == Phase::Won => {
                run.endless = true;
                run.phase = Phase::Prep(Some(PREP));
                say.write(Say::soon(Run::ENDLESS));
                ui.write(RebuildUi);
            }
            _ => {}
        }
    }
}

#[derive(Message, Clone, Copy)]
pub struct LoadLevel {
    pub map: usize,
    pub demo: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn load_level(
    mut loads: MessageReader<LoadLevel>,
    mut commands: Commands,
    old: Query<Entity, (With<Level>, Without<ChildOf>)>,
    models: Res<Models>,
    save: Res<Save>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut palette: ResMut<Palette>,
    mut ui: MessageWriter<RebuildUi>,
    mut say: MessageWriter<Say>,
    mut selection: ResMut<Selection>,
    mut rig: ResMut<CameraRig>,
) {
    let Some(l) = loads.read().last().copied() else { return };
    for e in &old {
        commands.entity(e).despawn();
    }
    let mut field = Field::new(l.map);
    let relief = Relief::new(&field);
    build_level(&mut commands, &mut field, &relief, &models, &mut meshes, &mut materials, &mut images, &mut palette);
    commands.insert_resource(field);
    commands.insert_resource(relief);
    commands.insert_resource(Run::new(l.map, save.difficulty, l.demo));
    *selection = Selection::None;
    if !l.demo {
        let fresh = CameraRig::default();
        (rig.focus, rig.yaw, rig.dist) = (fresh.focus, fresh.yaw, fresh.dist);
        say.write(Say::soon(Run::opening(l.map)));
    }
    ui.write(RebuildUi);
}

/// Pausing and game speed act on virtual time, so everything simulated follows.
pub fn apply_speed(run: Res<Run>, mut time: ResMut<Time<Virtual>>) {
    let want = if run.demo || run.over() { 1.0 } else { run.speed };
    if time.relative_speed() != want {
        time.set_relative_speed(want);
    }
    let stop = run.paused || matches!(run.phase, Phase::Lost);
    if stop != time.is_paused() {
        if stop { time.pause() } else { time.unpause() }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn wave_flow(
    time: Res<Time>,
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut save: ResMut<Save>,
    field: Res<Field>,
    models: Res<Models>,
    bugs: Query<(), With<Bug>>,
    mut sfx: MessageWriter<Sfx>,
    mut say: MessageWriter<Say>,
    mut ui: MessageWriter<RebuildUi>,
) {
    let dt = time.delta_secs();
    if dt == 0.0 {
        return;
    }
    if !run.over() {
        run.time += dt;
    }
    run.strike_cd = (run.strike_cd - dt).max(0.0);
    run.overclock_cd = (run.overclock_cd - dt).max(0.0);
    run.overclock = (run.overclock - dt).max(0.0);

    match run.phase {
        Phase::Prep(Some(t)) if t <= dt => {
            if run.demo {
                run.wave = 3 + run.wave % 6;
            }
            run.launch(&mut sfx, &mut say);
        }
        Phase::Prep(Some(t)) => run.phase = Phase::Prep(Some(t - dt)),
        Phase::Fighting => {
            let wave = run.wave - 1;
            let hp = run.hp_mult(wave);
            let mut rng = rand::rng();
            for s in &mut run.queue {
                s.timer -= dt;
                while s.left > 0 && s.timer <= 0.0 {
                    s.left -= 1;
                    s.timer += s.group.gap.max(0.02);
                    let off = rng.random_range(-0.62..0.62);
                    spawn_bug(&mut commands, &models, &field, s.group.kind, s.group.lane, 0.0, off, hp);
                }
            }
            run.queue.retain(|s| s.left > 0);
            if run.queue.is_empty() && bugs.is_empty() {
                if run.demo {
                    run.phase = Phase::Prep(Some(2.0));
                    return;
                }
                let bonus = wave_bonus(wave);
                run.ore += bonus;
                run.earned += bonus;
                if run.wave == run.authored() && !run.endless {
                    run.phase = Phase::Won;
                    let (m, s) = (run.map, run.stars());
                    if s > save.stars[m] {
                        save.stars[m] = s;
                    }
                    save.write();
                    sfx.write(Sfx::ui(Sound::Victory));
                    ui.write(RebuildUi);
                } else {
                    run.phase = Phase::Prep(Some(PREP));
                    sfx.write(Sfx::ui(Sound::WaveClear));
                }
            }
        }
        _ => {}
    }
}

pub fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    run: Res<Run>,
    selection: Res<Selection>,
    towers: Query<(), With<Tower>>,
    mut out: MessageWriter<Action>,
) {
    if run.about && (keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::Enter)) {
        out.write(Action::About(false));
    }
    if run.demo || keys.pressed(KeyCode::SuperLeft) || keys.pressed(KeyCode::SuperRight) {
        return;
    }
    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];
    for (k, t) in digits.into_iter().zip(&TOWERS) {
        if keys.just_pressed(k) {
            out.write(Action::Pick(t.kind));
        }
    }
    for (k, a) in [
        (KeyCode::KeyN, Action::CallWave),
        (KeyCode::KeyF, Action::Speed),
        (KeyCode::Space, Action::Pause),
        (KeyCode::KeyQ, Action::ArmStrike),
        (KeyCode::KeyE, Action::Overclock),
    ] {
        if keys.just_pressed(k) {
            out.write(a);
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        out.write(if *selection == Selection::None { Action::Pause } else { Action::Cancel });
    }
    if mouse.just_pressed(MouseButton::Right) && *selection != Selection::None {
        out.write(Action::Cancel);
    }
    if let Selection::Tower(e) = *selection
        && towers.contains(e)
    {
        for (k, a) in [(KeyCode::KeyU, Action::Upgrade(e)), (KeyCode::KeyX, Action::Sell(e)), (KeyCode::KeyT, Action::CycleTarget(e))] {
            if keys.just_pressed(k) {
                out.write(a);
            }
        }
    }
}

/// Keep the interface readable from a small window up to full screen.
pub fn scale_ui(window: Single<&Window, With<PrimaryWindow>>, mut scale: ResMut<UiScale>) {
    let s = (window.width() / 1440.0).min(window.height() / 900.0).clamp(0.6, 2.2);
    if (scale.0 - s).abs() > 0.001 {
        scale.0 = s;
    }
}
