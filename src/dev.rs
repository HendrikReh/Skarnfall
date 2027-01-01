//! Test harness, off unless asked for by environment variable. It draws into an image instead of a
//! window, because macOS does not draw windows that something else covers.
//!
//!   SKARN_TRACE=record|play         export a battle prefix or replay JSON from stdin
//!   SKARN_TRACE_TICKS=360           number of ticks to record (1..3600)
//!   SKARN_BOT=map:difficulty:speed   play a map automatically and print the result (0..2 : 0..2 : 1..12)
//!   SKARN_SHOTS=3,10,25              save the picture to shots/ at these real seconds, then quit
//!                                    e2 means two seconds after the map is won or lost
//!   SKARN_UI=select|select9|place|mines|wire|strike|pause|about   put the interface in a state worth photographing
//!   SKARN_THEN=menu|next|retry|endless   what the bot presses 4 s after the map ends
//!   SKARN_FILM=wave:delay:seconds    from that wave on, save 30 frames per second to shots/film-<tag>/
//!   SKARN_CAM=x,z,yaw,distance[,turn]   fixed camera, turning by `turn` radians per second
//!   SKARN_HOLD=1                     the bot leaves Skyfire and Overclock alone
//!   SKARN_SET=9:4:3:2,1:7:5:1        the bot builds only this: number of the tower, cell, level
//!   SKARN_SKIP=9                     the bot does without this tower, to see what it is worth
//!   SKARN_BARE=1                     hide the interface
//!   SKARN_FRAMELOG=1                 report real frame intervals by wave at the end of a bot run
//!   SKARN_SOUNDLOG=1                 log cues before the shared output trim for tools/mix_audio.py
//!   SKARN_SAVE=1                     use target/skarnfall-profile for a save test

pub(crate) mod replay;
mod settings;

use bevy::{
    camera::{RenderTarget, ShadowLodOrigin},
    prelude::*,
    render::{render_resource::TextureFormat, view::screenshot::{Screenshot, ScreenshotCaptured}},
    window::{PresentMode, PrimaryWindow},
};

use skarnfall_core::{
    bugs::Bug,
    combat::Tower,
    data::*,
    field::Field,
    garrison::{PLAN, best_cell},
    run::{Action, Phase, Run},
};

use crate::{
    build::Selection,
    game::LoadLevel,
    save::Save,
    world::{CameraRig, MainCamera},
};

#[derive(Resource, Default)]
pub struct Dev {
    bot: Option<(usize, Difficulty, f32)>,
    shots: Vec<f32>,
    /// Shots counted from the end of the map.
    end_shots: Vec<f32>,
    then: String,
    ui: String,
    film: Option<Film>,
    cam: Vec<f32>,
    bare: bool,
    hold: bool,
    set: Vec<(TowerKind, IVec2, usize)>,
    plan: Vec<TowerKind>,
    canvas: Handle<Image>,
    pub log_sound: bool,
    pub scratch: bool,
    tag: String,
    started: bool,
    think: f32,
    wave: usize,
    frames: (u32, f32, f32),
    frame_log: Option<Vec<(usize, u64)>>,
    ended: Option<f32>,
    done_at: Option<f32>,
    // Stills and film can request the same target in the same frame.
    capture_entity: Option<Entity>,
    pending_images: usize,
    waiting_since: Option<f32>,
}

/// Point the game's camera at an off-screen image.
pub fn off_screen(mut dev: ResMut<Dev>, mut images: ResMut<Assets<Image>>, mut commands: Commands, cam: Single<Entity, With<MainCamera>>, mut window: Single<&mut Window, With<PrimaryWindow>>) {
    window.present_mode = PresentMode::AutoNoVsync;
    dev.canvas = images.add(Image::new_target_texture(1440, 900, TextureFormat::Rgba8UnormSrgb, None));
    // An image target leaves Bevy without its usual window camera for shadow detail.
    commands.entity(*cam).insert((RenderTarget::Image(dev.canvas.clone().into()), IsDefaultUiCamera, ShadowLodOrigin));
}

struct Film {
    wave: usize,
    delay: f32,
    frames: u32,
    shot: u32,
}
const FPS: f32 = 30.0;

fn write_image(image: &Image, path: &std::path::Path) -> std::io::Result<()> {
    use std::{fs, io};
    let dir = path.parent().expect("captures have a directory");
    for folder in [std::path::Path::new("shots"), dir] {
        match fs::symlink_metadata(folder) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(io::Error::other("expected a capture directory")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir(folder)?,
            Err(error) => return Err(error),
        }
    }
    if fs::symlink_metadata(path).is_ok_and(|meta| !meta.is_file()) {
        return Err(io::Error::other("expected a regular image file"));
    }
    // Like Bevy's 8-bit writer, discard the brightness stored in the alpha channel.
    image.clone().try_into_dynamic().map_err(io::Error::other)?.to_rgb8().save(path).map_err(io::Error::other)
}

impl Dev {
    fn capture(&mut self, commands: &mut Commands, path: String) {
        let entity = *self.capture_entity.get_or_insert_with(|| commands.spawn(Screenshot::image(self.canvas.clone())).id());
        self.pending_images += 1;
        commands.entity(entity).observe(move |event: On<ScreenshotCaptured>, mut dev: ResMut<Dev>, mut exit: MessageWriter<AppExit>| {
            if let Err(error) = write_image(&event.image, std::path::Path::new(&path)) {
                eprintln!("Capture failed for {path}: {error}");
                exit.write(AppExit::error());
            }
            dev.pending_images -= 1;
        });
    }

    fn finish_capture(&mut self, now: f32) -> Option<AppExit> {
        if self.pending_images == 0 {
            return Some(AppExit::Success);
        }
        let since = *self.waiting_since.get_or_insert(now);
        if now - since >= 90.0 {
            eprintln!("Capture timed out waiting for {} images", self.pending_images);
            return Some(AppExit::error());
        }
        None
    }

    fn finish_time(&self, now: f32) -> f32 {
        let minimum = if self.then.is_empty() { 2.0 } else { 6.0 };
        now + self.end_shots.iter().map(|delay| delay + 6.0).fold(minimum, f32::max)
    }

    fn continuation(&mut self, now: f32, run: &Run) -> Option<Action> {
        if self.then.is_empty() || now < self.ended? + 4.0 {
            return None;
        }
        // Keep the new scene alive for at least two seconds even after a long frame.
        self.done_at = Some(self.done_at.unwrap_or(now).max(now + 2.0));
        match std::mem::take(&mut self.then).as_str() {
            "next" if run.phase == Phase::Won && run.map + 1 < MAPS.len() => Some(Action::Play(run.map + 1)),
            "retry" => Some(Action::Retry),
            "endless" if run.phase == Phase::Won => Some(Action::Endless),
            "menu" => Some(Action::Menu),
            _ => None,
        }
    }

    pub fn filming(&self) -> bool {
        self.film.is_some()
    }
    pub fn active(&self) -> bool {
        self.bot.is_some() || !self.shots.is_empty() || !self.end_shots.is_empty()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn bot(
    time: Res<Time<Real>>,
    virtual_time: Res<Time<Virtual>>,
    mut dev: ResMut<Dev>,
    mut run: ResMut<Run>,
    field: Res<Field>,
    towers: Query<(Entity, &Tower)>,
    bugs: Query<(&Bug, &Transform)>,
    mut save: ResMut<Save>,
    mut load: MessageWriter<LoadLevel>,
    mut out: MessageWriter<Action>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some((map, difficulty, speed)) = dev.bot else { return };
    if !dev.started {
        dev.started = true;
        save.difficulty = difficulty;
        load.write(LoadLevel { map, demo: false });
        return;
    }
    let now = time.elapsed_secs();
    if let Some(action) = dev.continuation(now, &run) {
        out.write(action);
        return;
    }
    if dev.done_at.is_some_and(|t| now >= t) && dev.shots.is_empty() {
        if let Some(result) = dev.finish_capture(now) {
            exit.write(result);
        }
        return;
    }
    if run.demo {
        return;
    }
    // This interval belongs to the preceding frame. Keep the final battle
    // interval and exclude the ending screen. Avoid per-frame logging I/O.
    let previous_wave = dev.wave;
    if let Some(samples) = &mut dev.frame_log {
        if samples.len() >= 262_144 {
            eprintln!("Frame sample limit reached");
            exit.write(AppExit::error());
            return;
        }
        samples.push((previous_wave, time.delta().as_nanos() as u64));
    }
    let real = time.delta_secs();
    dev.frames.0 += 1;
    dev.frames.1 += real;
    dev.frames.2 = dev.frames.2.max(real);
    let rolling = dev.film.as_ref().is_some_and(|f| run.wave >= f.wave);
    run.speed = if rolling { 1.0 } else { speed };
    if run.wave != dev.wave || (run.over() && dev.done_at.is_none()) {
        dev.wave = run.wave;
        println!(
            "BOT wave {:2}/{} beacon {:2} ore {:4} towers {:2} kills {:4} t={:4.0}s  {:.0} fps (worst {:.0} ms)",
            run.wave, run.authored(), run.beacon, run.ore, towers.iter().len(), run.kills, run.time,
            dev.frames.0 as f32 / dev.frames.1, dev.frames.2 * 1000.0
        );
        dev.frames = default();
    }
    if run.over() {
        if dev.done_at.is_none() {
            dev.ended = Some(now);
            // Leave time for the last picture to reach the disk.
            dev.done_at = Some(dev.finish_time(now));
            let later: Vec<f32> = dev.end_shots.drain(..).map(|s| now + s).collect();
            dev.shots.extend(later);
            dev.shots.sort_by(f32::total_cmp);
            println!("BOT RESULT map {} {:?}: {:?} beacon {} stars {} earned {}", run.map, run.difficulty, run.phase, run.beacon, run.stars(), run.earned);
            if let Some(samples) = dev.frame_log.take() {
                println!("BOT FRAMES {}", serde_json::to_string(&samples).expect("integer frame samples"));
            }
            let mut by: Vec<_> = towers.iter().map(|(_, t)| (t.dealt as u32, t.kills, t.def().name, t.level + 1, t.spent, t.held)).collect();
            by.sort_by(|a, b| b.cmp(a));
            for (d, k, n, l, s, h) in by {
                println!("    {n:16} L{l} damage {d:7} kills {k:4} per ore {:.1}{}", d as f32 / s as f32, if h > 0 { format!(" held {h}") } else { default() });
            }
        }
        return;
    }
    dev.think -= virtual_time.delta_secs();
    if dev.think > 0.0 {
        return;
    }
    dev.think = 0.6;
    let n = towers.iter().len();
    if !dev.set.is_empty() {
        run.ore = run.ore.max(9999);
        for &(k, c, level) in &dev.set {
            match field.towers.get(&c).and_then(|e| towers.get(*e).ok()) {
                None => _ = out.write(Action::Place(k, c)),
                Some((e, t)) if t.level + 1 < level => _ = out.write(Action::Upgrade(e)),
                _ => {}
            }
        }
        if run.phase == Phase::Prep(None) {
            out.write(Action::CallWave);
        }
        return;
    }
    // Expand along the plan, upgrading what exists every few towers.
    let up = towers.iter().filter_map(|(e, t)| t.upgrade_cost().map(|c| (c, t.cell.to_array(), e))).min_by_key(|u| (u.0, u.1));
    let want_up = n >= 4 && (n.is_multiple_of(3) || n >= dev.plan.len()) && towers.iter().map(|(_, t)| t.level).sum::<usize>() < n;
    if let (true, Some((c, _, e))) = (want_up || n >= dev.plan.len(), up) {
        if run.ore >= c {
            out.write(Action::Upgrade(e));
        }
    } else if n < dev.plan.len() {
        let k = dev.plan[n];
        if run.ore >= k.def().cost[0]
            && let Some(c) = best_cell(&field, k)
        {
            println!("BOT builds {} at {} {}", k.def().name, cell_center(c).x, cell_center(c).z);
            out.write(Action::Place(k, c));
        }
    }
    // On film, Skyfire comes three seconds in, wherever the strongest creature is.
    let reach = match &dev.film {
        Some(f) if rolling => if f.shot as f32 > 3.0 * FPS { f32::MAX } else { 0.0 },
        _ => 26.0,
    };
    if !dev.hold
        && run.strike_cd <= 0.0
        && let Some((_, t)) = bugs.iter().filter(|(b, _)| !b.def().flying && !b.under && b.remaining < reach).max_by(|a, b| a.0.hp.total_cmp(&b.0.hp).then_with(|| b.0.order.cmp(&a.0.order)))
    {
        out.write(Action::Strike(t.translation));
    }
    if !dev.hold && run.overclock_cd <= 0.0 && bugs.iter().len() > 10 {
        out.write(Action::Overclock);
    }
    if run.phase == Phase::Prep(None) && (n >= 3 || n >= dev.plan.len() || run.time >= 10.0) {
        out.write(Action::CallWave);
    }
}

#[allow(clippy::too_many_arguments, reason = "Bevy injects system parameters and query filters from this signature")]
pub fn shots(time: Res<Time<Real>>, mut dev: ResMut<Dev>, mut commands: Commands, mut exit: MessageWriter<AppExit>, towers: Query<(Entity, &Tower)>, mut selection: ResMut<Selection>, run: Res<Run>, mut act: MessageWriter<Action>, mut last: Local<f32>, mut n: Local<usize>) {
    let now = time.elapsed_secs();
    dev.capture_entity = None;
    if run.demo && !run.about && dev.ui == "about" && now > 2.0 {
        act.write(Action::About(true));
    }
    if !run.demo {
        match dev.ui.as_str() {
            // `select` takes any tower, `select9` one of the ninth kind.
            s if s.starts_with("select") => {
                let kind = settings::tower(&s[6..]);
                if let (Selection::None, Some((e, _))) = (*selection, towers.iter().find(|(_, t)| kind.is_none_or(|k| t.kind == k))) {
                    *selection = Selection::Tower(e);
                }
            }
            "place" => *selection = Selection::Placing(TowerKind::Autocannon),
            "mines" => *selection = Selection::Placing(TowerKind::Minefield),
            "wire" => *selection = Selection::Placing(TowerKind::Barricade),
            "strike" => *selection = Selection::Strike,
            "pause" if now > 5.0 && !run.paused => {
                act.write(Action::Pause);
            }
            _ => {}
        }
    }
    if let Some(&t) = dev.shots.first() {
        if now >= t {
            dev.shots.remove(0);
            let path = format!("shots/{}_{}.png", dev.tag, *n);
            dev.capture(&mut commands, path);
            *n += 1;
            *last = now;
        }
    } else if dev.then.is_empty() && dev.done_at.is_none() && *n > 0 && now > *last + 6.0 && dev.end_shots.is_empty() && (dev.ui == "pause" || dev.bot.is_none_or(|b| b.2 < 12.0))
        && let Some(result) = dev.finish_capture(now)
    {
        exit.write(result);
    }
}

/// Camera, bare view and film frames. Runs last, after the game has placed its own camera.
pub fn film(mut dev: ResMut<Dev>, run: Res<Run>, time: Res<Time<Real>>, mut rig: ResMut<CameraRig>, mut roots: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>, mut commands: Commands, mut exit: MessageWriter<AppExit>) {
    if dev.bare {
        roots.iter_mut().for_each(|mut v| *v = Visibility::Hidden);
    }
    if run.demo {
        return;
    }
    if let [x, z, yaw, dist, ..] = dev.cam[..] {
        let turn = dev.cam.get(4).copied().unwrap_or(0.0);
        if dev.film.as_ref().is_some_and(|f| run.wave >= f.wave) {
            dev.cam[2] += turn * time.delta_secs();
        }
        (rig.focus, rig.yaw, rig.dist) = (Vec3::new(x, 0.0, z), yaw, dist);
    }
    let dev = &mut *dev;
    let Some(f) = dev.film.as_mut().filter(|f| run.wave >= f.wave) else { return };
    f.delay -= 1.0 / FPS;
    if f.delay > 0.0 {
        return;
    }
    let index = f.shot;
    f.shot += 1;
    if index < f.frames {
        let path = format!("shots/film-{}/{index:04}.png", dev.tag);
        dev.capture(&mut commands, path);
    } else if index > f.frames + 90 && let Some(result) = dev.finish_capture(time.elapsed_secs()) {
        exit.write(result);
    }
}

#[test]
fn offscreen_shadows_and_ui_follow_the_gameplay_camera() {
    let mut app = App::new();
    app.init_resource::<Dev>()
        .init_resource::<Assets<Image>>()
        .add_systems(Startup, crate::world::spawn_camera)
        .add_systems(PostStartup, off_screen);
    app.world_mut().spawn((PrimaryWindow, Window::default()));
    app.update();

    let world = app.world_mut();
    let camera = world.query_filtered::<Entity, With<MainCamera>>().single(world).unwrap();
    let origin = world.query_filtered::<Entity, With<ShadowLodOrigin>>().single(world).unwrap();
    assert_eq!(origin, camera);
    assert!(world.get::<IsDefaultUiCamera>(camera).is_some());
    let canvas = &world.resource::<Dev>().canvas;
    assert_eq!(world.get::<RenderTarget>(camera).unwrap().as_image(), Some(canvas));
    assert_eq!(world.resource::<Assets<Image>>().get(canvas).unwrap().size(), UVec2::new(1440, 900));
}

#[test]
fn captures_wait_for_writes_and_fail_if_the_renderer_never_answers() {
    let mut dev = Dev { pending_images: 2, ..default() };
    assert!(dev.finish_capture(11.0).is_none());
    dev.pending_images -= 1;
    assert!(dev.finish_capture(35.0).is_none());
    assert!(matches!(dev.finish_capture(101.0), Some(AppExit::Error(_))));
    dev.pending_images -= 1;
    assert_eq!(dev.finish_capture(35.0), Some(AppExit::Success));
}

#[test]
fn bot_continuations_run_once_before_exit() {
    let mut run = Run::new(0, Difficulty::Regular, false);
    run.phase = Phase::Won;
    for (request, expected) in [
        ("next", Action::Play(1)), ("retry", Action::Retry),
        ("endless", Action::Endless), ("menu", Action::Menu),
    ] {
        let mut dev = Dev { ended: Some(10.0), then: request.into(), ..default() };
        dev.done_at = Some(dev.finish_time(10.0));
        assert_eq!(dev.done_at, Some(16.0));
        assert_eq!(dev.continuation(13.9, &run), None);
        assert_eq!(dev.continuation(14.0, &run), Some(expected));
        assert_eq!(dev.continuation(14.5, &run), None);
    }
    let mut dev = Dev { ended: Some(10.0), then: "next".into(), ..default() };
    run.map = MAPS.len() - 1;
    assert_eq!(dev.continuation(14.0, &run), None);
    run.phase = Phase::Lost;
    dev.then = "endless".into();
    assert_eq!(dev.continuation(14.0, &run), None);
    assert_eq!(Dev::default().finish_time(10.0), 12.0);
}
