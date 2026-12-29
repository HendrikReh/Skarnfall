//! Skarnfall: Hold the Beacon. A tower defence game for Apple silicon Macs.

mod about;
mod audio;
mod bugs;
mod build;
mod combat;
mod data;
mod dev;
mod fx;
mod game;
mod land;
mod rig;
mod save;
mod ui;
mod voice;
mod world;

use bevy::{asset::AssetPlugin, light::DirectionalLightShadowMap, prelude::*, time::TimeUpdateStrategy, window::WindowResolution};

use game::{LoadLevel, Run};

/// Inside a .app bundle assets live in Contents/Resources; during development, next to Cargo.toml.
fn asset_dir() -> String {
    let bundled = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("Resources/assets")));
    match bundled {
        Some(p) if p.is_dir() => p.to_string_lossy().into_owned(),
        _ => concat!(env!("CARGO_MANIFEST_DIR"), "/assets").into(),
    }
}

fn main() {
    let dev = dev::Dev::from_env();
    let testing = dev.active();
    let save = match (testing, std::env::var_os("SKARN_SAVE")) {
        (false, _) => save::Save::load(),
        (true, Some(_)) => save::Save { music: 0, effects: 0, voice: 0, ..save::Save::load() },
        (true, None) => save::Save { stars: [1; 3], music: 0, effects: 0, voice: 0, read_only: true, ..default() },
    };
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
    .insert_resource(dev)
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
        (world::spawn_camera, game::load_models, bugs::load_bars, fx::load_fx, build::load_build, combat::load_strike, audio::load_audio, open_menu),
    )
    // Input and rules first, then the simulation, then everything that only shows it.
    .add_systems(
        Update,
        (
            (ui::drop_focus, ui::assistive_press, ui::pointer_over_ui, build::track_hover, game::keyboard, build::click_world, dev::bot, dev::stage_demo).chain(),
            (build::build_actions, game::run_actions, ui::copy_report, game::load_level, game::apply_speed).chain(),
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
            )
                .chain(),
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
            (ui::rebuild, ui::forecast, ui::tooltip, ui::tower_panel, ui::live_text, ui::caption, ui::skin_buttons, game::scale_ui, dev::shots, dev::film).chain(),
        )
            .chain(),
    );
    if testing {
        app.add_systems(PostStartup, dev::off_screen);
    }
    if app.world().resource::<dev::Dev>().filming() {
        // A fixed step keeps the film smooth however long each frame takes to save.
        app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 30.0)));
    }
    app.add_systems(Last, leave);
    app.run();
}

/// Quit at once. Bevy's orderly shutdown can lock up on macOS: the main thread waits for the render
/// thread, which waits for the main thread when it is just changing the window's surface. Progress is
/// written to disk whenever it changes, so there is nothing left to save here.
fn leave(mut exits: MessageReader<AppExit>) {
    match exits.read().next() {
        Some(AppExit::Error(code)) => std::process::exit(code.get().into()),
        Some(AppExit::Success) => std::process::exit(0),
        None => {}
    }
}

fn open_menu(mut load: MessageWriter<LoadLevel>) {
    load.write(LoadLevel { map: 0, demo: true });
}
