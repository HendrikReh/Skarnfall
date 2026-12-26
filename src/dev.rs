//! Test harness, off unless asked for by environment variable. It draws into an image instead of a
//! window, because macOS does not draw windows that something else covers.
//!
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
//!   SKARN_SOUNDLOG=1                 print every sound as it would be played, for tools/mix_audio.py
//!   SKARN_SAVE=1                     use the real progress file (set HOME to a scratch folder first)

use bevy::{
    camera::RenderTarget,
    prelude::*,
    render::{render_resource::TextureFormat, view::screenshot::{Screenshot, save_to_disk}},
    window::{PresentMode, PrimaryWindow},
};

use crate::{
    build::Selection,
    combat::{Tower, coverage},
    data::*,
    game::{Action, LoadLevel, Models, Phase, Run},
    save::Save,
    world::{CameraRig, Field, MainCamera},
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
    started: bool,
    think: f32,
    wave: usize,
    frames: (u32, f32, f32),
    ended: Option<f32>,
    done_at: Option<f32>,
}

/// Point the game's camera at an off-screen image.
pub fn off_screen(mut dev: ResMut<Dev>, mut images: ResMut<Assets<Image>>, mut commands: Commands, cam: Single<Entity, With<MainCamera>>) {
    dev.canvas = images.add(Image::new_target_texture(1440, 900, TextureFormat::Rgba8UnormSrgb, None));
    commands.entity(*cam).insert((RenderTarget::Image(dev.canvas.clone().into()), IsDefaultUiCamera));
}

struct Film {
    wave: usize,
    delay: f32,
    frames: u32,
    shot: u32,
}
const FPS: f32 = 30.0;

impl Dev {
    pub fn filming(&self) -> bool {
        self.film.is_some()
    }
    pub fn from_env() -> Self {
        let bot = std::env::var("SKARN_BOT").ok().and_then(|s| {
            let v: Vec<f32> = s.split(':').filter_map(|p| p.parse().ok()).collect();
            Some((*v.first()? as usize, Difficulty::ALL[*v.get(1)? as usize], *v.get(2)?))
        });
        let list = std::env::var("SKARN_SHOTS").unwrap_or_default();
        let shots = list.split(',').filter_map(|p| p.parse().ok()).collect();
        let end_shots = list.split(',').filter_map(|p| p.strip_prefix('e')?.parse().ok()).collect();
        let nums = |k: &str| -> Vec<f32> { std::env::var(k).unwrap_or_default().split([':', ',']).filter_map(|p| p.parse().ok()).collect() };
        let film = nums("SKARN_FILM");
        let film = (film.len() == 3).then(|| Film { wave: film[0] as usize, delay: film[1], frames: (film[2] * FPS) as u32, shot: 0 });
        let (cam, bare) = (nums("SKARN_CAM"), std::env::var_os("SKARN_BARE").is_some());
        let var = |k| std::env::var(k).unwrap_or_default();
        let skip = nums("SKARN_SKIP");
        let plan = PLAN.into_iter().filter(|k| skip.iter().all(|s| TOWERS[*s as usize - 1].kind != *k)).collect();
        let set = nums("SKARN_SET").chunks_exact(4).map(|v| (TOWERS[v[0] as usize - 1].kind, IVec2::new(v[1] as i32, v[2] as i32), v[3] as usize)).collect();
        Self { bot, shots, end_shots, then: var("SKARN_THEN"), ui: var("SKARN_UI"), film, cam, bare, set, plan, hold: std::env::var_os("SKARN_HOLD").is_some(), log_sound: std::env::var_os("SKARN_SOUNDLOG").is_some(), ..default() }
    }
    pub fn active(&self) -> bool {
        self.bot.is_some() || !self.shots.is_empty() || !self.end_shots.is_empty()
    }
}

/// Where the bot (and the menu backdrop) likes to put things.
fn best_cell(field: &Field, k: TowerKind) -> Option<IVec2> {
    let d = k.def();
    let mut best = None;
    for x in 0..COLS {
        for y in 0..ROWS {
            let c = IVec2::new(x, y);
            if !field.can_place(k, c) {
                continue;
            }
            if k == TowerKind::Minefield {
                // Under a tunnel, well down the road, and spread out.
                let company = field.towers.keys().filter(|t| field.road.contains(t) && (**t - c).abs().max_element() <= 3).count() as f32;
                let s = if field.tunnels.contains(&c) { 10.0 } else { 0.0 } + coverage(field, c, 3.0, 0.0) * 0.2 - company * 4.0 - (x as f32 - COLS as f32 * 0.5).abs() * 0.1;
                if best.is_none_or(|(b, _)| s > b) {
                    best = Some((s, c));
                }
                continue;
            }
            if k == TowerKind::Barricade {
                // In the open, where as many guns as possible can use the time.
                let guns = field.towers.keys().filter(|t| !field.road.contains(t) && cell_center(**t).distance(cell_center(c)) < 7.0).count() as f32;
                let company = field.towers.keys().filter(|t| field.road.contains(t) && (**t - c).abs().max_element() <= 2).count() as f32;
                let s = guns + if field.tunnels.contains(&c) { 0.0 } else { 1.5 } - company * 5.0;
                if best.is_none_or(|(b, _)| s > b) {
                    best = Some((s, c));
                }
                continue;
            }
            // Covering road is good; sitting near friends is a little better.
            let friends = field.towers.keys().filter(|t| (**t - c).abs().max_element() <= 3).count() as f32;
            let s = coverage(field, c, d.range[0], d.min_range) + friends * 0.6 + x as f32 * 0.02;
            if best.is_none_or(|(b, _)| s > b) {
                best = Some((s, c));
            }
        }
    }
    best.map(|b| b.1)
}

const PLAN: [TowerKind; 20] = [
    TowerKind::Muster,
    TowerKind::Autocannon,
    TowerKind::Muster,
    TowerKind::Cryo,
    TowerKind::Mortar,
    TowerKind::Minefield,
    TowerKind::Autocannon,
    TowerKind::Arc,
    TowerKind::Skyhook,
    TowerKind::Lance,
    TowerKind::Barricade,
    TowerKind::Minefield,
    TowerKind::Mortar,
    TowerKind::Arc,
    TowerKind::Lance,
    TowerKind::Barricade,
    TowerKind::Cryo,
    TowerKind::Skyhook,
    TowerKind::Autocannon,
    TowerKind::Lance,
];

#[allow(clippy::too_many_arguments)]
pub fn bot(
    time: Res<Time<Real>>,
    mut dev: ResMut<Dev>,
    mut run: ResMut<Run>,
    field: Res<Field>,
    towers: Query<(Entity, &Tower)>,
    bugs: Query<(&crate::bugs::Bug, &Transform)>,
    mut save: ResMut<Save>,
    mut load: MessageWriter<LoadLevel>,
    mut out: MessageWriter<Action>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some((map, difficulty, speed)) = dev.bot else { return };
    if !dev.started {
        dev.started = true;
        save.difficulty = difficulty;
        window.present_mode = PresentMode::AutoNoVsync;
        load.write(LoadLevel { map, demo: false });
        return;
    }
    let now = time.elapsed_secs();
    if let Some(t) = dev.ended
        && now > t + 4.0
        && !dev.then.is_empty()
    {
        out.write(match std::mem::take(&mut dev.then).as_str() {
            "next" => Action::Play(run.map + 1),
            "retry" => Action::Retry,
            "endless" => Action::Endless,
            _ => Action::Menu,
        });
    }
    if run.demo {
        return;
    }
    let real = time.delta_secs();
    dev.frames.0 += 1;
    dev.frames.1 += real;
    dev.frames.2 = dev.frames.2.max(real);
    let rolling = dev.film.as_ref().is_some_and(|f| run.wave >= f.wave);
    run.speed = if rolling { 1.0 } else { speed };
    let speed = run.speed;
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
            dev.done_at = Some(now + dev.end_shots.last().map_or(2.0, |s| s + 6.0));
            let later: Vec<f32> = dev.end_shots.drain(..).map(|s| now + s).collect();
            dev.shots.extend(later);
            println!("BOT RESULT map {} {:?}: {:?} beacon {} stars {} earned {}", run.map, run.difficulty, run.phase, run.beacon, run.stars(), run.earned);
            let mut by: Vec<_> = towers.iter().map(|(_, t)| (t.dealt as u32, t.kills, t.def().name, t.level + 1, t.spent, t.held)).collect();
            by.sort_by(|a, b| b.cmp(a));
            for (d, k, n, l, s, h) in by {
                println!("    {n:16} L{l} damage {d:7} kills {k:4} per ore {:.1}{}", d as f32 / s as f32, if h > 0 { format!(" held {h}") } else { default() });
            }
        }
        if dev.shots.is_empty() && dev.done_at.is_some_and(|t| now > t) {
            exit.write(AppExit::Success);
        }
        return;
    }
    dev.think -= real * speed;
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
    let up = towers.iter().filter_map(|(e, t)| t.upgrade_cost().map(|c| (c, e))).min_by_key(|u| u.0);
    let want_up = n >= 4 && (n % 3 == 0 || n >= dev.plan.len()) && towers.iter().map(|(_, t)| t.level).sum::<usize>() < n;
    if let (true, Some((c, e))) = (want_up || n >= dev.plan.len(), up) {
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
        && let Some((_, t)) = bugs.iter().filter(|(b, _)| !b.def().flying && !b.under && b.remaining < reach).max_by(|a, b| a.0.hp.total_cmp(&b.0.hp))
    {
        out.write(Action::Strike(t.translation));
    }
    if !dev.hold && run.overclock_cd <= 0.0 && bugs.iter().len() > 10 {
        out.write(Action::Overclock);
    }
    if run.phase == Phase::Prep(None) && n >= 3 {
        out.write(Action::CallWave);
    }
}

pub fn shots(time: Res<Time<Real>>, mut dev: ResMut<Dev>, mut commands: Commands, mut exit: MessageWriter<AppExit>, towers: Query<(Entity, &Tower)>, mut selection: ResMut<Selection>, run: Res<Run>, mut act: MessageWriter<Action>, mut last: Local<f32>, mut n: Local<usize>) {
    let now = time.elapsed_secs();
    if run.demo && !run.about && dev.ui == "about" && now > 2.0 {
        act.write(Action::About(true));
    }
    if !run.demo {
        match dev.ui.as_str() {
            // `select` takes any tower, `select9` one of the ninth kind.
            s if s.starts_with("select") => {
                let kind = s[6..].parse::<usize>().ok().map(|n| TOWERS[n - 1].kind);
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
            let tag = std::env::var("SKARN_TAG").unwrap_or_else(|_| "shot".into());
            commands.spawn(Screenshot::image(dev.canvas.clone())).observe(save_to_disk(format!("shots/{tag}_{}.png", *n)));
            *n += 1;
            *last = now;
        }
    } else if *n > 0 && now > *last + 6.0 && dev.end_shots.is_empty() && dev.bot.is_none_or(|b| b.2 < 12.0) {
        exit.write(AppExit::Success);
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
    let canvas = dev.canvas.clone();
    let Some(f) = dev.film.as_mut().filter(|f| run.wave >= f.wave) else { return };
    f.delay -= 1.0 / FPS;
    if f.delay > 0.0 {
        return;
    }
    if f.shot < f.frames {
        let dir = format!("shots/film-{}", std::env::var("SKARN_TAG").unwrap_or_default());
        let _ = std::fs::create_dir_all(&dir);
        commands.spawn(Screenshot::image(canvas)).observe(save_to_disk(format!("{dir}/{:04}.png", f.shot)));
    } else if f.shot > f.frames + 90 {
        exit.write(AppExit::Success);
    }
    f.shot += 1;
}

/// A small garrison for the battle behind the menu.
pub fn stage_demo(run: Res<Run>, field: Res<Field>, models: Res<Models>, server: Res<AssetServer>, mut out: MessageWriter<Action>, mut placed: Local<(usize, usize)>, towers: Query<Entity, With<Tower>>) {
    if !run.demo {
        *placed = (usize::MAX, 0);
        return;
    }
    if placed.0 != run.map {
        *placed = (run.map, 0);
    }
    // One per frame, because each choice depends on the last one having landed.
    if placed.1 < 11 && towers.iter().len() == placed.1 && models.handles().all(|h| server.is_loaded_with_dependencies(h)) {
        let k = PLAN[placed.1];
        if let Some(c) = best_cell(&field, k) {
            out.write(Action::Place(k, c));
        }
        placed.1 += 1;
    } else if placed.1 >= 11 && placed.1 < 11 + towers.iter().len() {
        if let Some(e) = towers.iter().nth(placed.1 - 11) {
            out.write(Action::Upgrade(e));
        }
        placed.1 += 1;
    }
}
