//! What the game adds around a battle: models, levels, menus, results, the keyboard and the pace of time.

#[cfg(test)]
pub(crate) mod harness;

use std::collections::HashMap;

use bevy::{prelude::*, window::PrimaryWindow};
use skarnfall_core::{
    combat::Tower,
    cues::{Feat, Held, Say},
    data::*,
    field::Field,
    run::{Action, Level, Phase, Run},
};

use crate::{
    build::Selection,
    land::Relief,
    save::Save,
    ui::RebuildUi,
    world::{CameraRig, Palette, Scrub, build_level},
};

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

fn model_names() -> impl Iterator<Item = &'static str> {
    let props = [
        "beacon", "burrow", "prop_rock_a", "prop_rock_b", "prop_arch", "prop_columns", "prop_crystal", "prop_fan", "prop_bulb",
        "prop_ribs", "prop_spire", "prop_shroom", "prop_windpump", "prop_fence", "prop_crates", "prop_mast", "prop_lander", "militia", "missile", "shell",
    ];
    props.into_iter().chain(TOWERS.iter().map(|t| t.model)).chain(BUGS.iter().map(|b| b.model))
}

#[test]
fn required_models_and_icons_exist() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    for name in model_names() {
        assert!(assets.join(format!("models/{name}.glb")).is_file(), "missing model {name}");
    }
    let names = ["ore", "beacon", "icon_overclock", "icon_strike"].into_iter()
        .chain(TOWERS.iter().map(|t| t.model)).chain(BUGS.iter().map(|b| b.model));
    for name in names {
        assert!(assets.join(format!("icons/{name}.png")).is_file(), "missing icon {name}");
    }
}

pub fn load_models(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(Models(model_names().map(|n| (n, server.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{n}.glb"))))).collect()));
}

#[derive(Message, Clone, Copy)]
pub struct LoadLevel {
    pub map: usize,
    pub demo: bool,
}

/// Orders from the menus and settings.
pub fn menu_actions(mut actions: MessageReader<Action>, mut run: ResMut<Run>, mut save: ResMut<Save>, mut load: MessageWriter<LoadLevel>, mut ui: MessageWriter<RebuildUi>, mut exit: MessageWriter<AppExit>) {
    for a in actions.read() {
        // Assistive presses reach the menu behind the dialog; the mouse does not.
        if run.about && *a != Action::About(false) {
            continue;
        }
        match *a {
            Action::Play(map) if save.unlocked(map) => {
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
            }
            Action::Music(d) => {
                save.music = (save.music + d).clamp(0, 10);
            }
            Action::Effects(d) => {
                save.effects = (save.effects + d).clamp(0, 10);
            }
            Action::Voice(d) => {
                save.voice = (save.voice + d).clamp(0, 10);
            }
            Action::ReduceMotion(on) if run.demo || run.paused => {
                save.reduce_motion = on;
            }
            _ => {}
        }
    }
}

/// Keeps what the player has held out for, in the tick that decided it.
pub fn keep_results(mut held: MessageReader<Held>, mut run: ResMut<Run>, mut save: ResMut<Save>) {
    for h in held.read() {
        let better = match h.feat {
            Feat::Marks(marks) => save.keep_marks(h.map, h.difficulty, marks),
            Feat::Waves(waves) => save.keep_endless(h.map, h.difficulty, waves),
        };
        run.record |= better;
    }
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
    mut scrub: ResMut<Scrub>,
    mut ui: MessageWriter<RebuildUi>,
    mut say: MessageWriter<Say>,
    mut selection: ResMut<Selection>,
    mut rig: ResMut<CameraRig>,
) {
    let Some(l) = loads.read().filter(|l| l.map < MAPS.len()).last().copied() else { return };
    for e in &old {
        commands.entity(e).despawn();
    }
    let field = Field::new(l.map);
    let relief = Relief::new(&field);
    build_level(&mut commands, &field, &mut scrub, &relief, &models, &mut meshes, &mut materials, &mut images, &mut palette);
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
pub fn apply_speed(run: Res<Run>, save: Res<Save>, mut time: ResMut<Time<Virtual>>) {
    let want = if run.demo || run.over() { 1.0 } else { run.speed };
    if time.relative_speed() != want {
        time.set_relative_speed(want);
    }
    let stop = run.paused || matches!(run.phase, Phase::Lost) || (run.demo && save.reduce_motion);
    if stop != time.is_paused() {
        if stop { time.pause() } else { time.unpause() }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The next wave is dead.
    fn hold(app: &mut App) {
        let mut run = app.world_mut().resource_mut::<Run>();
        run.next_wave();
        run.wave += 1;
        if let Some(result) = run.clear() {
            app.world_mut().write_message(result);
        }
        app.update();
    }

    fn run(app: &mut App) -> Mut<'_, Run> {
        app.world_mut().resource_mut()
    }

    fn kept(app: &App) -> (&Save, bool) {
        (app.world().resource(), app.world().resource::<Run>().record)
    }

    #[test]
    fn a_win_and_every_endless_wave_are_kept_right_away() {
        let mut app = harness::stage(1, Difficulty::Veteran);
        app.add_systems(Update, keep_results);
        run(&mut app).beacon = 12;
        while run(&mut app).phase != Phase::Won {
            let (save, record) = kept(&app);
            assert_eq!((save.stars, record), ([[0; 3]; 3], false), "nothing is kept before the last wave");
            hold(&mut app);
        }
        let (save, record) = kept(&app);
        assert_eq!((app.world().resource::<Run>().wave, record), (14, true));
        assert_eq!((save.stars, save.endless), ([[0; 3], [0, 0, 2], [0; 3]], [[0; 3]; 3]), "on this map and difficulty only");

        // What "Keep going" does.
        let mut r = run(&mut app);
        (r.endless, r.record, r.phase) = (true, false, Phase::Prep(None));
        hold(&mut app);
        hold(&mut app);
        let (save, record) = kept(&app);
        assert_eq!((save.endless, record), ([[0; 3], [0, 0, 16], [0; 3]], true));

        // The next time, it is a record only once it goes further.
        app.insert_resource(Run::new(1, Difficulty::Veteran, false));
        let mut r = run(&mut app);
        (r.wave, r.endless) = (14, true);
        hold(&mut app);
        hold(&mut app);
        let (save, record) = kept(&app);
        assert_eq!((save.endless[1][2], record), (16, false));
        hold(&mut app);
        let (save, record) = kept(&app);
        assert_eq!((save.endless[1][2], record), (17, true));
    }
}

#[cfg(test)]
pub(crate) mod regression;
