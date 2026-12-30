//! Skarnfall: Hold the Beacon. A tower defence game for Apple silicon Macs.

#![forbid(unsafe_code)]

mod about;
mod audio;
mod bugs;
mod build;
mod combat;
mod data;
#[cfg(feature = "developer")]
mod dev;
mod garrison;
mod fx;
mod game;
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

use game::{LoadLevel, Run};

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
    let session = dev::replay::Session::from_env(&dev).unwrap_or_else(|error| {
        eprintln!("Invalid trace configuration: {error}");
        std::process::exit(2)
    });
    #[cfg(feature = "developer")]
    if session.as_ref().is_some_and(dev::replay::Session::headless) {
        if !session.unwrap().run_headless() {
            std::process::exit(1);
        }
        return;
    }
    #[cfg(feature = "developer")]
    let playback = session.as_ref().and_then(dev::replay::Session::playback);
    #[cfg(not(feature = "developer"))]
    let playback: Option<(usize, data::Difficulty)> = None;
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
    .insert_resource(world::Field::new(0))
    .init_resource::<land::Relief>()
    .init_resource::<world::Palette>()
    .init_resource::<world::CameraRig>()
    .init_resource::<build::Selection>()
    .init_resource::<build::Hover>()
    .init_resource::<ui::PointerOverUi>()
    .init_resource::<audio::Duck>()
    .init_resource::<voice::Announcer>()
    .add_message::<game::Action>()
    .add_message::<LoadLevel>()
    .add_message::<ui::RebuildUi>()
    .add_message::<audio::Sfx>()
    .add_message::<voice::Say>()
    .add_message::<combat::Hit>()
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
            (build::build_actions, game::run_actions, ui::copy_report).chain().run_if(move || !replaying),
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
            (save::persist, ui::rebuild, ui::forecast, ui::tooltip, ui::tower_panel, ui::live_text, ui::sync_buttons, ui::settings::sync, ui::caption, ui::skin_buttons, game::scale_ui,
                #[cfg(feature = "developer")]
                dev::shots,
                #[cfg(feature = "developer")]
                dev::film).chain(),
        )
            .chain(),
    );
    install_simulation(&mut app);
    #[cfg(feature = "developer")]
    {
        if testing {
            app.add_systems(PostStartup, dev::off_screen);
        }
        if dev.filming() {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 30.0)));
        }
        if let Some(session) = session {
            session.install(&mut app);
        }
        app.insert_resource(dev);
    }
    app.add_systems(Last, leave);
    app.run();
}

/// Combat receives the same delta at 1× and 3×. A defeat also stops any
/// remaining catch-up ticks in this frame, before virtual time is paused.
/// What the ticks move is drawn in between them, see `motion`.
fn install_simulation(app: &mut App) {
    app.insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<motion::Blend>()
        .add_systems(PreUpdate, motion::restore)
        .add_systems(RunFixedMainLoop, motion::blend.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop))
        .add_systems(
            FixedUpdate,
            (
                game::wave_flow,
                bugs::move_bugs,
                bugs::bug_specials,
                combat::barricades,
                combat::towers_fire,
                combat::projectiles,
                combat::strikes,
                combat::apply_hits,
                bugs::reap,
                bugs::dying,
                motion::record,
            )
                .chain()
                .run_if(|run: Res<Run>| !run.paused && run.phase != game::Phase::Lost),
        );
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
