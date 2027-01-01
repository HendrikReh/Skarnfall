//! Skarnfall: Hold the Beacon. A tower defence game for Apple silicon Macs.

#![forbid(unsafe_code)]

mod about;
mod audio;
mod bugs;
mod build;
mod combat;
#[cfg(feature = "developer")]
mod dev;
mod fx;
mod game;
mod garrison;
#[cfg(test)]
mod guide;
mod land;
mod motion;
#[cfg(test)]
mod properties;
mod rig;
mod save;
mod ui;
mod voice;
mod world;

use bevy::{asset::AssetPlugin, light::DirectionalLightShadowMap, prelude::*, window::WindowResolution};
use skarnfall_core::{Rules, Tick, build::build_actions, field::Field, run::{Run, run_actions}};

use game::LoadLevel;

/// Inside a .app bundle assets live in Contents/Resources; during development, next to Cargo.toml.
fn asset_dir() -> String {
    let bundled = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("Resources/assets")));
    match bundled {
        Some(p) if p.is_dir() => p.to_string_lossy().into_owned(),
        #[cfg(feature = "developer")]
        _ => concat!(env!("CARGO_MANIFEST_DIR"), "/assets").into(),
        // Bevy resolves relative paths against the runtime manifest or executable directory.
        #[cfg(not(feature = "developer"))]
        _ => "assets".into(),
    }
}

fn main() {
    #[cfg(feature = "developer")]
    let dev = dev::Dev::from_env().unwrap_or_else(|name| {
        eprintln!("Invalid developer setting {name}");
        std::process::exit(2)
    });
    #[cfg(feature = "developer")]
    let session = dev::replay::from_env(&dev).unwrap_or_else(|error| {
        eprintln!("Invalid trace configuration: {error}");
        std::process::exit(2)
    });
    #[cfg(feature = "developer")]
    let playback = session.as_ref().filter(|s| s.is_playback()).map(|s| s.tape().identity().expect("validated tape"));
    #[cfg(not(feature = "developer"))]
    let playback: Option<(usize, skarnfall_core::data::Difficulty)> = None;
    let replaying = playback.is_some();
    #[cfg(feature = "developer")]
    let (testing, save, storage) = if dev.active() || session.is_some() {
        let (mut save, storage) = if dev.scratch {
            save::Storage::open(std::path::Path::new("target/skarnfall-profile"))
        } else {
            (save::Save { stars: [[1, 0, 0]; 3], read_only: true, ..default() }, save::Storage::disabled())
        };
        let hidden = dev.active() || replaying;
        if hidden {
            (save.music, save.effects, save.voice) = (0, 0, 0);
        }
        if let Some((_, level)) = playback {
            save.difficulty = level;
        }
        (hidden, save, storage)
    } else {
        let (save, storage) = save::Storage::load();
        (false, save, storage)
    };
    #[cfg(not(feature = "developer"))]
    let (testing, (save, storage)) = (false, save::Storage::load());
    let run = Run::new(0, save.difficulty, true);

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin { file_path: asset_dir(), ..default() })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Skarnfall".into(),
                    visible: !testing,
                    resolution: WindowResolution::new(1440, 900),
                    ..default()
                }),
                ..default()
            }),
    )
    .insert_resource(ClearColor(Color::BLACK))
    .insert_resource(DirectionalLightShadowMap { size: 4096 })
    .insert_resource(storage)
    .insert_resource(save)
    .insert_resource(run)
    .insert_resource(Field::new(0))
    .init_resource::<land::Relief>()
    .init_resource::<world::Palette>()
    .init_resource::<world::Scrub>()
    .init_resource::<world::CameraRig>()
    .init_resource::<build::Selection>()
    .init_resource::<build::Hover>()
    .init_resource::<ui::PointerOverUi>()
    .init_resource::<audio::Duck>()
    .init_resource::<voice::Announcer>()
    .add_message::<LoadLevel>()
    .add_message::<ui::RebuildUi>()
    .add_observer(rig::attach_rig)
    .add_observer(ui::on_activate)
    .add_systems(
        Startup,
        (world::spawn_camera, game::load_models, bugs::load_bars, fx::load_fx, build::load_build, combat::load_strike, audio::load_audio,
            move |mut load: MessageWriter<LoadLevel>| {
                load.write(LoadLevel { map: playback.map_or(0, |p| p.0), demo: !replaying });
            }),
    )
    // Collect input once per displayed frame, before Bevy consumes its fixed steps.
    .add_systems(
        RunFixedMainLoop,
        (
            (ui::drop_focus, ui::assistive_press, ui::pointer_over_ui, build::track_hover, game::keyboard, build::click_world,
                #[cfg(feature = "developer")]
                dev::bot,
                garrison::stage_demo).chain().run_if(move || !replaying),
            (game::menu_actions, build::pick, build_actions, run_actions, build::settle, ui::copy_report).chain().run_if(move || !replaying),
            fx::play_effects,
            game::load_level,
            game::apply_speed,
        ).chain().in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
    )
    .add_systems(
        Update,
        (
            (
                bugs::animate_bugs,
                bugs::animate_worms,
                bugs::worm_signs,
                bugs::health_bars,
                combat::show_upgrades,
                combat::show_mines,
                combat::overclock_fx,
                fx::animate_fx,
                world::sweep_beacon,
                land::drift,
                world::light_camera,
                world::drive_camera,
                build::draw_selection,
                audio::play_sfx,
                voice::announce,
                audio::mix_music,
            )
                .chain(),
            (save::persist, ui::watch_run, ui::rebuild, ui::forecast, ui::tooltip, ui::tower_panel, ui::live_text, ui::sync_buttons, ui::settings::sync, ui::caption, ui::skin_buttons, game::scale_ui,
                #[cfg(feature = "developer")]
                dev::shots,
                #[cfg(feature = "developer")]
                dev::film).chain(),
        )
            .chain(),
    );
    app.add_plugins(Rules);
    show_battle(&mut app);
    #[cfg(feature = "developer")]
    {
        if testing {
            app.add_systems(PostStartup, dev::off_screen);
        }
        if dev.filming() {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 30.0)));
        }
        if let Some(session) = session {
            dev::replay::install(session, &mut app);
        }
        app.insert_resource(dev);
    }
    app.add_systems(Last, leave);
    app.run();
}

/// Dresses what the rules create, and poses it at the end of every tick.
/// What the ticks move is drawn in between them, see `motion`.
fn show_battle(app: &mut App) {
    app.init_resource::<motion::Blend>()
        .add_observer(bugs::dress)
        .add_observer(bugs::start_tumble)
        .add_observer(combat::dress_tower)
        .add_observer(combat::dress_shell)
        .add_observer(combat::dress_missile)
        .add_systems(PreUpdate, motion::restore)
        .add_systems(RunFixedMainLoop, motion::blend.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop))
        .add_systems(
            FixedUpdate,
            (fx::play_effects, combat::pose_towers, combat::strike_columns, bugs::tumble, game::keep_results, motion::record).chain().in_set(Tick::Show),
        );
    motion::follow_ticks(app);
}

/// Quit at once. Bevy's orderly shutdown can lock up on macOS: the main thread waits for the render
/// thread, which waits for the main thread when it is just changing the window's surface. Retry any pending write before leaving.
fn leave(mut exits: MessageReader<AppExit>, save: Res<save::Save>, mut storage: ResMut<save::Storage>) {
    if exits.is_empty() { return; }
    storage.flush(&save, f64::INFINITY);
    match exits.read().next() {
        Some(AppExit::Error(code)) => std::process::exit(code.get().into()),
        Some(AppExit::Success) => std::process::exit(0),
        None => {}
    }
}
