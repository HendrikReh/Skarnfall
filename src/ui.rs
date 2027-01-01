//! Menu, HUD, build bar, tower panel and end screens.

#[cfg(test)]
mod accessibility;
pub mod settings;

use accesskit::{Node as AxNode, Role};
use bevy::{
    a11y::{AccessibilityNode, ActionRequest},
    clipboard::Clipboard,
    input_focus::InputFocus,
    picking::hover::Hovered,
    prelude::*,
    render::renderer::RenderAdapterInfo,
    ui::Pressed,
    ui_widgets::{Activate, Button},
};

use skarnfall_core::{
    combat::{Aim, Tower},
    cues::{Sfx, Sound},
    data::*,
    run::{Action, OVERCLOCK_COOLDOWN, Phase, Run, STRIKE_COOLDOWN},
};

use crate::{about, build::Selection, save::Save, voice::Announcer};

const INK: Color = Color::srgba(0.050, 0.066, 0.070, 0.93);
const INK_2: Color = Color::srgba(0.105, 0.130, 0.135, 0.96);
const INK_3: Color = Color::srgba(0.165, 0.200, 0.205, 1.0);
const LINE: Color = Color::srgba(0.93, 0.87, 0.74, 0.16);
const CREAM: Color = Color::srgb(0.95, 0.90, 0.79);
const MUTED: Color = Color::srgb(0.66, 0.66, 0.60);
const ORANGE: Color = Color::srgb(0.96, 0.42, 0.13);
const ORANGE_HI: Color = Color::srgb(1.0, 0.54, 0.24);
const TEAL: Color = Color::srgb(0.30, 0.76, 0.70);
const GOLD: Color = Color::srgb(1.0, 0.76, 0.32);
const RED: Color = Color::srgb(0.98, 0.32, 0.22);

#[derive(Message)]
pub struct RebuildUi;

#[derive(Resource, Default)]
pub struct PointerOverUi(pub bool);

#[derive(Component)]
pub struct UiRoot;

#[derive(Component)]
pub struct Modal;

/// Swallows clicks so they do not reach the battlefield.
#[derive(Component)]
pub struct Panel;

#[derive(Component)]
pub struct Act(Action);

/// Button colours: resting, hovered.
#[derive(Component)]
pub struct Skin(Color, Color);

/// Text that follows the run.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Live {
    Ore,
    Beacon,
    Wave,
    Status,
    Call,
    Speed,
    Pause,
    StrikeTime,
    OverclockTime,
    TowerStats,
    Bulletin,
}

#[derive(Component)]
pub struct Card(TowerKind);
#[derive(Component)]
pub struct CardCost(TowerKind);
#[derive(Component)]
pub struct Pip(i32);
#[derive(Component)]
pub struct CooldownFill(bool);
#[derive(Component)]
pub struct CallButton;
#[derive(Component)]
pub struct Forecast;
#[derive(Component)]
pub struct Caption;
#[derive(Component)]
pub struct Tooltip;
#[derive(Component)]
pub struct TowerPanel;

// ---------------------------------------------------------------- helpers

fn head(size: f32) -> TextFont {
    TextFont { font: FontSource::families("'DIN Condensed', 'Avenir Next Condensed', sans-serif"), font_size: FontSize::Px(size), weight: FontWeight(700), ..default() }
}
fn body(size: f32) -> TextFont {
    TextFont { font: FontSource::families("'Avenir Next', 'Helvetica Neue', sans-serif"), font_size: FontSize::Px(size), weight: FontWeight(500), ..default() }
}
fn bold(size: f32) -> TextFont {
    TextFont { weight: FontWeight(700), ..body(size) }
}
fn text(s: impl Into<String>, font: TextFont, color: Color) -> impl Bundle {
    (Text::new(s), font, TextColor(color), Pickable::IGNORE)
}
fn row(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: px(gap), ..default() }
}
fn col(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: px(gap), ..default() }
}
fn panel(node: Node) -> impl Bundle {
    (
        Panel,
        Hovered::default(),
        Node { border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(6)), ..node },
        BackgroundColor(INK),
        BorderColor::all(LINE),
        BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.45), px(0), px(6), px(0), px(18)),
    )
}
fn button(action: Action, mut node: Node, rest: Color, hot: Color) -> impl Bundle {
    if node.justify_content == JustifyContent::Default {
        node.justify_content = JustifyContent::Center;
    }
    // Spoken by VoiceOver, and lets it press the button.
    let mut ax = AxNode::new(Role::Button);
    ax.set_label(spoken(action));
    ax.add_action(accesskit::Action::Click);
    (
        Button,
        AccessibilityNode(ax),
        Act(action),
        Hovered::default(),
        Skin(rest, hot),
        Node { align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(5)), ..node },
        BackgroundColor(rest),
        BorderColor::all(LINE),
    )
}
fn spoken(a: Action) -> String {
    match a {
        Action::Play(m) => format!("Play {}", MAPS[m].name),
        Action::Menu => "Main menu".into(),
        Action::Retry => "Restart map".into(),
        Action::Quit => "Quit".into(),
        Action::About(open) => if open { "About Skarnfall" } else { "Close" }.into(),
        Action::CopyReport => "Copy for a Bug Report".into(),
        Action::SetDifficulty(d) => format!("Difficulty {}", d.name()),
        Action::Pick(k) => format!("Build {}, {} ore", k.def().name, k.def().cost[0]),
        Action::Upgrade(_) => "Upgrade tower".into(),
        Action::Sell(_) => "Sell tower".into(),
        Action::CycleTarget(_) => "Change target".into(),
        Action::CallWave => "Start next wave".into(),
        Action::Pause => "Pause or resume".into(),
        Action::Speed => "Game speed".into(),
        Action::ArmStrike => "Aim Skyfire".into(),
        Action::Overclock => "Overclock".into(),
        Action::Endless => "Keep going".into(),
        Action::Music(d) => format!("Music {}", if d > 0 { "up" } else { "down" }),
        Action::Effects(d) => format!("Effects {}", if d > 0 { "up" } else { "down" }),
        Action::Voice(d) => format!("Voice {}", if d > 0 { "up" } else { "down" }),
        Action::ReduceMotion(on) => if on { "Turn on Reduce motion" } else { "Turn off Reduce motion" }.into(),
        Action::Cancel | Action::Place(..) | Action::Strike(_) => "Button".into(),
    }
}
fn icon(server: &AssetServer, name: &str, size: f32) -> impl Bundle {
    // Bevy otherwise exposes a nameless image alongside the controls.
    let mut ax = AxNode::new(Role::Image);
    ax.set_hidden();
    (AccessibilityNode(ax), ImageNode::new(server.load(format!("icons/{name}.png"))), Node { width: px(size), height: px(size), flex_shrink: 0.0, ..default() }, Pickable::IGNORE)
}
fn pad(h: f32, v: f32) -> UiRect {
    UiRect::axes(px(h), px(v))
}
fn wide(p: &mut ChildSpawnerCommands, label: &str, a: Action, main: bool) {
    let (c, h, t) = if main { (ORANGE, ORANGE_HI, Color::srgb(0.10, 0.05, 0.02)) } else { (INK_2, INK_3, CREAM) };
    p.spawn(button(a, Node { padding: pad(26.0, 11.0), min_width: px(150), ..default() }, c, h)).with_child(text(label, bold(17.0), t));
}
fn stars(p: &mut ChildSpawnerCommands, n: u8, size: f32) {
    p.spawn(row(size * 0.62)).with_children(|p| {
        for i in 0..3 {
            // Small enamel lozenges, lit when earned.
            p.spawn((
                Node { width: px(size), height: px(size), border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(2)), ..default() },
                UiTransform::from_rotation(Rot2::degrees(45.0)),
                BackgroundColor(if i < n { GOLD } else { Color::NONE }),
                BorderColor::all(if i < n { GOLD } else { LINE }),
            ));
        }
    });
}

/// The best results on a map, one line per difficulty. The chosen one stands out.
fn results(p: &mut ChildSpawnerCommands, save: &Save, map: usize) {
    p.spawn((Pickable::IGNORE, Node { flex_shrink: 0.0, ..col(5.0) })).with_children(|p| {
        for d in Difficulty::ALL {
            p.spawn((Pickable::IGNORE, row(0.0))).with_children(|p| {
                p.spawn((Pickable::IGNORE, Node { width: px(76), ..default() })).with_child((settings::ResultLine(d), text(d.name(), bold(13.0), MUTED)));
                let (marks, wave) = save.best(map, d);
                stars(p, marks, 11.0);
                p.spawn((Pickable::IGNORE, Node { width: px(80), justify_content: JustifyContent::FlexEnd, ..default() }))
                    .with_child((settings::ResultLine(d), text(if wave > 0 { format!("endless {wave}") } else { String::new() }, body(13.0), MUTED)));
            });
        }
    });
}

// ---------------------------------------------------------------- build / rebuild

/// A pause and the end of a battle, or going on after it, change the whole screen.
pub fn watch_run(run: Res<Run>, mut last: Local<(bool, bool)>, mut out: MessageWriter<RebuildUi>) {
    let now = (run.paused, run.over());
    if *last != now {
        *last = now;
        out.write(RebuildUi);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn rebuild(mut msgs: MessageReader<RebuildUi>, mut commands: Commands, old: Query<Entity, With<UiRoot>>, run: Res<Run>, save: Res<Save>, storage: Res<crate::save::Storage>, server: Res<AssetServer>, graphics: Option<Res<RenderAdapterInfo>>) {
    if msgs.is_empty() {
        return;
    }
    msgs.clear();
    for e in &old {
        commands.entity(e).despawn();
    }
    let mut root = commands.spawn((UiRoot, Pickable::IGNORE, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }));
    root.with_children(|p| {
        if let Some(message) = storage.notice() {
            p.spawn((
                Node { position_type: PositionType::Absolute, top: px(if run.demo { 12.0 } else { 100.0 }), left: px(if run.demo { 72.0 } else { 18.0 }), padding: pad(12.0, 6.0), ..default() },
                GlobalZIndex(20), Pickable::IGNORE, BackgroundColor(INK),
            )).with_child(text(message, bold(15.0), GOLD));
        }
        if run.demo {
            menu(p, &save, &server);
            if run.about {
                about_dialog(p, graphics.as_deref());
            }
        } else {
            hud(p, &run, &server);
            if run.over() {
                ending(p, &run, &save);
            } else if run.paused {
                pause(p);
            }
        }
    });
}

fn menu(p: &mut ChildSpawnerCommands, save: &Save, server: &AssetServer) {
    // A dark wash on the left keeps the text readable over the live battle.
    p.spawn((
        Pickable::IGNORE,
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        BackgroundGradient::from(LinearGradient {
            angle: LinearGradient::TO_RIGHT,
            stops: vec![
                ColorStop::new(Color::srgba(0.03, 0.04, 0.045, 0.94), percent(0)),
                ColorStop::new(Color::srgba(0.03, 0.04, 0.045, 0.78), percent(36)),
                ColorStop::new(Color::srgba(0.03, 0.04, 0.045, 0.0), percent(72)),
            ],
            ..default()
        }),
    ));
    p.spawn((
        Pickable::IGNORE,
        Node { position_type: PositionType::Absolute, left: px(72), top: px(56), bottom: px(48), width: px(610), justify_content: JustifyContent::SpaceBetween, ..col(18.0) },
    ))
    .with_children(|p| {
        p.spawn(col(0.0)).with_children(|p| {
            p.spawn(text("SKARNFALL", head(148.0), CREAM));
            p.spawn((Node { width: px(528), height: px(6), margin: UiRect::top(px(-26)), ..default() }, BackgroundColor(ORANGE)));
            p.spawn((Node { margin: UiRect::top(px(14)), max_width: px(560), ..default() },)).with_child(text(
                "The Skarn want the light. You are the budget the Compact set aside to stop them.",
                body(19.0),
                CREAM,
            ));
        });
        p.spawn(col(10.0)).with_children(|p| {
            for (i, m) in MAPS.iter().enumerate() {
                let open = save.unlocked(i);
                let node = Node { width: percent(100), padding: pad(20.0, 14.0), justify_content: JustifyContent::SpaceBetween, column_gap: px(18), ..default() };
                let fill = |p: &mut ChildSpawnerCommands| {
                    p.spawn((Pickable::IGNORE, Node { flex_shrink: 1.0, ..col(2.0) })).with_children(|p| {
                        p.spawn((Pickable::IGNORE, Node { align_items: AlignItems::Baseline, ..row(12.0) })).with_children(|p| {
                            p.spawn(text(m.name, head(34.0), if open { CREAM } else { MUTED }));
                            p.spawn(text(format!("{}, {} waves", m.place, m.waves.len()), body(14.0), MUTED));
                        });
                        let brief = if open { m.brief.to_string() } else { format!("Hold {} to be posted here.", MAPS[i - 1].name) };
                        p.spawn(text(brief, body(14.0), MUTED));
                    });
                    if open {
                        results(p, save, i);
                    }
                };
                if open {
                    p.spawn(button(Action::Play(i), node, INK, INK_3)).with_children(fill);
                } else {
                    p.spawn((Node { border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(5)), align_items: AlignItems::Center, ..node }, BackgroundColor(INK.with_alpha(0.55)), BorderColor::all(LINE))).with_children(fill);
                }
            }
        });
        p.spawn(panel(Node { align_items: AlignItems::FlexEnd, justify_content: JustifyContent::SpaceBetween, width: percent(100), padding: pad(12.0, 10.0), ..row(12.0) })).with_children(|p| {
            p.spawn(col(8.0)).with_children(|p| {
                p.spawn(text("Difficulty", body(14.0), MUTED));
                settings::difficulties(p);
                settings::motion(p);
            });
            p.spawn(col(6.0)).with_children(|p| {
                settings::volumes(p);
            });
            p.spawn(col(6.0)).with_children(|p| {
                for (a, label) in [(Action::About(true), "About"), (Action::Quit, "Quit")] {
                    p.spawn(button(a, Node { padding: pad(12.0, 5.0), ..default() }, INK_2, INK_3)).with_child(text(label, bold(15.0), CREAM));
                }
            });
        });
    });
    // Field guide along the right edge.
    p.spawn((Pickable::IGNORE, Node { position_type: PositionType::Absolute, right: px(28), bottom: px(28), ..row(0.0) })).with_children(|p| {
        p.spawn(panel(Node { padding: pad(14.0, 10.0), ..col(3.0) })).with_children(|p| {
            p.spawn(text("Know your visitors", bold(14.0), CREAM));
            for b in &BUGS {
                p.spawn(row(8.0)).with_children(|p| {
                    p.spawn(icon(server, b.model, 34.0));
                    p.spawn((Pickable::IGNORE, Node { width: px(76), ..default() })).with_child(text(b.name, bold(13.0), b.glow));
                    p.spawn(text(b.note, body(13.0), MUTED));
                });
            }
        });
    });
}

fn hud(p: &mut ChildSpawnerCommands, run: &Run, server: &AssetServer) {
    // Top left: what you have.
    p.spawn((Pickable::IGNORE, Node { position_type: PositionType::Absolute, left: px(18), top: px(16), ..default() })).with_children(|p| {
        p.spawn(panel(Node { padding: pad(14.0, 9.0), ..row(20.0) })).with_children(|p| {
            p.spawn(row(9.0)).with_children(|p| {
                p.spawn(icon(server, "beacon", 40.0));
                p.spawn(col(4.0)).with_children(|p| {
                    p.spawn((text("", bold(17.0), CREAM), Live::Beacon));
                    p.spawn(row(2.0)).with_children(|p| {
                        for i in 0..BEACON_HP {
                            p.spawn((Pip(i), Node { width: px(6), height: px(9), border_radius: BorderRadius::all(px(1)), ..default() }, BackgroundColor(ORANGE)));
                        }
                    });
                });
            });
            p.spawn((Node { width: px(1), height: px(36), ..default() }, BackgroundColor(LINE)));
            p.spawn(row(7.0)).with_children(|p| {
                p.spawn(icon(server, "ore", 38.0));
                p.spawn(col(0.0)).with_children(|p| {
                    p.spawn((text("", head(33.0), GOLD), Live::Ore));
                    p.spawn(text("ore", body(12.0), MUTED));
                });
            });
        });
    });

    // Top centre: the wave, and what the announcer says about it.
    p.spawn((Pickable::IGNORE, Node { position_type: PositionType::Absolute, top: px(16), width: percent(100), align_items: AlignItems::Center, ..col(8.0) })).with_children(|p| {
        p.spawn(panel(Node { padding: pad(16.0, 9.0), ..row(18.0) })).with_children(|p| {
            p.spawn((Pickable::IGNORE, Node { min_width: px(118), ..col(0.0) })).with_children(|p| {
                p.spawn((text("", head(28.0), CREAM), Live::Wave));
                p.spawn((text("", body(13.0), MUTED), Live::Status));
            });
            p.spawn((Forecast, Pickable::IGNORE, Node { min_width: px(130), ..row(10.0) }));
            p.spawn((CallButton, button(Action::CallWave, Node { padding: pad(16.0, 9.0), min_width: px(128), ..default() }, ORANGE, ORANGE_HI)))
                .with_child((text("", bold(15.0), Color::srgb(0.10, 0.05, 0.02)), Live::Call));
        });
        p.spawn((
            Caption,
            Pickable::IGNORE,
            Node { display: Display::None, max_width: px(660), padding: pad(18.0, 8.0), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(6)), ..default() },
            BackgroundColor(INK),
            BorderColor::all(LINE),
        ))
        .with_child(text("", bold(17.0), CREAM));
    });

    // Top right: time.
    p.spawn((Pickable::IGNORE, Node { position_type: PositionType::Absolute, right: px(18), top: px(16), ..row(8.0) })).with_children(|p| {
        for (a, l, w) in [(Action::Speed, Live::Speed, 62.0), (Action::Pause, Live::Pause, 84.0)] {
            p.spawn((Panel, button(a, Node { width: px(w), height: px(42), ..default() }, INK, INK_3))).with_child((text("", bold(15.0), CREAM), l));
        }
    });

    p.spawn((TowerPanel, Pickable::IGNORE, Node { position_type: PositionType::Absolute, right: px(18), top: px(104), ..default() }));

    // Bottom: build bar, abilities, bulletin.
    p.spawn((
        Pickable::IGNORE,
        Node { position_type: PositionType::Absolute, bottom: px(0), width: percent(100), align_items: AlignItems::Center, ..col(8.0) },
    ))
    .with_children(|p| {
        p.spawn((Tooltip, Pickable::IGNORE, Node { width: px(560), ..default() }));
        p.spawn((Pickable::IGNORE, Node { align_items: AlignItems::Stretch, ..row(12.0) })).with_children(|p| {
            p.spawn(panel(Node { padding: UiRect::all(px(8)), ..row(6.0) })).with_children(|p| {
                for (i, t) in TOWERS.iter().enumerate() {
                    p.spawn((Card(t.kind), button(Action::Pick(t.kind), Node { width: px(104), padding: pad(4.0, 6.0), ..col(1.0) }, INK_2, INK_3))).with_children(|p| {
                        p.spawn((Pickable::IGNORE, Node { position_type: PositionType::Absolute, left: px(7), top: px(4), ..default() })).with_child(text(format!("{}", i + 1), bold(12.0), MUTED));
                        p.spawn(icon(server, t.model, 58.0));
                        p.spawn(text(t.name.split(' ').next().unwrap_or(t.name).to_string(), bold(13.0), CREAM));
                        p.spawn((text(format!("{}", t.cost[0]), bold(14.0), GOLD), CardCost(t.kind)));
                    });
                }
            });
            p.spawn(panel(Node { padding: UiRect::all(px(8)), ..row(6.0) })).with_children(|p| {
                for (strike, a, ic, name, key, live) in [
                    (true, Action::ArmStrike, "icon_strike", "Skyfire", "Q", Live::StrikeTime),
                    (false, Action::Overclock, "icon_overclock", "Overclock", "E", Live::OverclockTime),
                ] {
                    p.spawn(button(a, Node { width: px(96), padding: pad(4.0, 6.0), overflow: Overflow::clip(), ..col(1.0) }, INK_2, INK_3)).with_children(|p| {
                        p.spawn((CooldownFill(strike), Pickable::IGNORE, Node { position_type: PositionType::Absolute, left: px(0), bottom: px(0), width: percent(100), height: percent(0), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.62)), ZIndex(1)));
                        p.spawn((Pickable::IGNORE, Node { position_type: PositionType::Absolute, left: px(7), top: px(4), ..default() })).with_child(text(key, bold(12.0), MUTED));
                        p.spawn(icon(server, ic, 58.0));
                        p.spawn(text(name, bold(13.0), CREAM));
                        p.spawn((text("", bold(14.0), TEAL), live, ZIndex(2)));
                    });
                }
            });
        });
        p.spawn((Pickable::IGNORE, Node { width: percent(100), height: px(27), justify_content: JustifyContent::Center, ..row(10.0) }, BackgroundColor(INK))).with_children(|p| {
            p.spawn(text("Civic bulletin", bold(13.0), ORANGE));
            p.spawn((text("", body(13.0), CREAM), Live::Bulletin));
        });
    });
    let _ = run;
}

fn overlay(p: &mut ChildSpawnerCommands, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Modal,
        Panel,
        Hovered::default(),
        GlobalZIndex(10),
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        BackgroundColor(Color::srgba(0.02, 0.03, 0.035, 0.62)),
    ))
    .with_children(|p| {
        // Solid, because the menu behind it has text of its own.
        p.spawn(panel(Node { padding: pad(44.0, 34.0), width: px(620), ..col(18.0) })).insert(BackgroundColor(INK.with_alpha(1.0))).with_children(f);
    });
}

fn about_dialog(p: &mut ChildSpawnerCommands, graphics: Option<&RenderAdapterInfo>) {
    overlay(p, |p| {
        p.spawn(col(2.0)).with_children(|p| {
            p.spawn(text("SKARNFALL", head(72.0), CREAM));
            p.spawn(text(format!("Version {}", about::VERSION), bold(17.0), GOLD)).insert(Node { margin: UiRect::top(px(-14)), ..default() });
            p.spawn(text(about::TAGLINE, body(17.0), CREAM));
        });
        p.spawn(col(5.0)).with_children(|p| {
            for (k, v) in about::facts(graphics) {
                p.spawn(row(10.0)).with_children(|p| {
                    p.spawn(Node { width: px(104), flex_shrink: 0.0, ..default() }).with_child(text(k, body(14.0), MUTED));
                    p.spawn(text(v, bold(14.0), CREAM));
                });
            }
        });
        p.spawn(col(2.0)).with_children(|p| {
            p.spawn(text(about::COPYRIGHT, bold(14.0), CREAM));
            p.spawn(text(about::LICENCE, body(13.0), CREAM));
            p.spawn(text(about::THANKS, body(13.0), MUTED));
        });
        p.spawn(row(10.0)).with_children(|p| {
            wide(p, "Close", Action::About(false), true);
            // A fixed width, because the label changes once it has copied.
            p.spawn(button(Action::CopyReport, Node { padding: pad(0.0, 11.0), width: px(250), ..default() }, INK_2, INK_3))
                .with_child(text(spoken(Action::CopyReport), bold(17.0), CREAM));
        });
    });
}

fn ending(p: &mut ChildSpawnerCommands, run: &Run, save: &Save) {
    let won = run.phase == Phase::Won;
    overlay(p, |p| {
        p.spawn(col(2.0)).with_children(|p| {
            p.spawn(text(if won { "THE LIGHT HOLDS" } else { "THE LIGHT IS OUT" }, head(72.0), if won { GOLD } else { RED }));
            let line = match (won, run.stars()) {
                (true, 3) => "Not a scratch on the Beacon. The Compact has taken full credit.",
                (true, 2) => "The Beacon stands. The paint will need looking at.",
                (true, _) => "The Beacon stands, in the sense that it has not finished falling.",
                _ => "The Department of Certainty will describe this as a relocation.",
            };
            p.spawn(text(line, body(17.0), CREAM));
        });
        p.spawn(row(18.0)).with_children(|p| {
            if won {
                stars(p, run.stars(), 26.0);
            }
            p.spawn(col(3.0)).with_children(|p| {
                for (line, improved) in best_lines(run, save) {
                    p.spawn(text(line, bold(16.0), if improved { GOLD } else { MUTED }));
                }
            });
        });
        p.spawn(row(34.0)).with_children(|p| {
            let mins = format!("{}:{:02}", run.time as u32 / 60, run.time as u32 % 60);
            for (k, v) in [("Waves held", if won { run.wave } else { run.wave.saturating_sub(1) }.to_string()), ("Skarn killed", run.kills.to_string()), ("Ore earned", run.earned.to_string()), ("Time", mins)] {
                p.spawn(col(0.0)).with_children(|p| {
                    p.spawn(text(v, head(36.0), CREAM));
                    p.spawn(text(k, body(13.0), MUTED));
                });
            }
        });
        p.spawn(row(10.0)).with_children(|p| {
            if won && run.map + 1 < MAPS.len() {
                wide(p, "Next posting", Action::Play(run.map + 1), true);
            }
            if won {
                wide(p, "Keep going", Action::Endless, run.map + 1 == MAPS.len());
            } else {
                wide(p, "Try again", Action::Retry, true);
            }
            wide(p, "Main menu", Action::Menu, false);
        });
    });
}

/// Both lifetime results, even on a failed attempt. Each highlight belongs to its own mode.
fn best_lines(run: &Run, save: &Save) -> [(String, bool); 2] {
    let name = run.difficulty.name();
    let (marks, wave) = save.best(run.map, run.difficulty);
    let won = run.phase == Phase::Won;
    let new_marks = won && run.record;
    let new_wave = run.endless && run.record;
    let title = if new_marks { "New best" } else { "Best" };
    let endless = match wave {
        0 => "Endless · No record yet".to_owned(),
        _ if new_wave => format!("Endless · New record · Wave {wave}"),
        _ => format!("Endless · Wave {wave}"),
    };
    [(format!("{title} on {name} · {marks} of 3 marks"), new_marks), (endless, new_wave)]
}

#[test]
fn endings_show_both_bests_and_highlight_only_the_improvement() {
    let mut run = Run::new(1, Difficulty::Veteran, false);
    let mut save = Save::default();
    run.phase = Phase::Lost;
    assert!(best_lines(&run, &save)[1].0.contains("No record"));
    save.keep_marks(1, run.difficulty, 2);
    save.keep_endless(1, run.difficulty, 16);
    for (phase, endless, record, flags) in [
        (Phase::Lost, false, false, [false, false]),
        (Phase::Won, false, true, [true, false]),
        (Phase::Won, false, false, [false, false]),
        (Phase::Lost, true, true, [false, true]),
        (Phase::Lost, true, false, [false, false]),
    ] {
        (run.phase, run.endless, run.record) = (phase, endless, record);
        let lines = best_lines(&run, &save);
        assert!(lines[0].0.contains("2 of 3") && lines[1].0.contains("Wave 16"));
        assert_eq!(lines.map(|(_, improved)| improved), flags);
    }
}

fn pause(p: &mut ChildSpawnerCommands) {
    overlay(p, |p| {
        p.spawn(text("AT EASE", head(64.0), CREAM));
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexStart, ..row(30.0) }).with_children(|p| {
            p.spawn(col(5.0)).with_children(|p| {
                for (k, d) in [
                    ("1 to 9", "choose a tower"),
                    ("Click / Shift-click", "build one / build several"),
                    ("U, T, X", "upgrade, change target, sell"),
                    ("Q, E", "Skyfire, Overclock"),
                    ("N, F, Space", "next wave, speed, pause"),
                    ("W A S D, scroll", "move and zoom"),
                    ("Right-drag", "turn the view"),
                ] {
                    p.spawn(row(10.0)).with_children(|p| {
                        p.spawn(Node { width: px(128), flex_shrink: 0.0, ..default() }).with_child(text(k, bold(13.0), GOLD));
                        p.spawn(text(d, body(13.0), CREAM));
                    });
                }
            });
            p.spawn(col(8.0)).with_children(|p| {
                settings::volumes(p);
                settings::motion(p);
            });
        });
        p.spawn(row(10.0)).with_children(|p| {
            wide(p, "Resume", Action::Pause, true);
            wide(p, "Restart", Action::Retry, false);
            wide(p, "Main menu", Action::Menu, false);
        });
    });
}

// ---------------------------------------------------------------- behaviour

/// AccessKit can address a button even when another panel covers it. Recheck
/// new buttons after each rebuild, and the wave button when its display changes.
#[allow(clippy::type_complexity)]
pub fn sync_buttons(
    parents: Query<&ChildOf>,
    overlays: Query<(), With<Modal>>,
    mut buttons: Query<(Entity, &Act, &Node, &mut AccessibilityNode), Or<(Added<Act>, (With<CallButton>, Changed<Node>))>>,
) {
    for (id, act, node, mut ax) in &mut buttons {
        let covered = !overlays.is_empty() && !parents.iter_ancestors(id).any(|p| overlays.contains(p));
        if covered || node.display == Display::None {
            ax.set_hidden();
            ax.remove_action(accesskit::Action::Click);
            continue;
        }
        ax.clear_hidden();
        ax.add_action(accesskit::Action::Click);
        if act.0 == Action::Pause {
            ax.set_label(if overlays.is_empty() { "Pause" } else { "Resume" });
        }
    }
}

pub fn on_activate(ev: On<Activate>, acts: Query<(&Act, &AccessibilityNode)>, mut out: MessageWriter<Action>, mut sfx: MessageWriter<Sfx>) {
    if let Ok((a, ax)) = acts.get(ev.entity) && !ax.is_hidden() {
        out.write(a.0);
        // Picking and arming decide for themselves whether to click or refuse.
        if !matches!(a.0, Action::Pick(_) | Action::ArmStrike | Action::Upgrade(_) | Action::Sell(_) | Action::CycleTarget(_)) {
            sfx.write(Sfx::ui(Sound::Click));
        }
    }
}

/// "Copy for a Bug Report" in the About dialog. The button itself says how it went.
pub fn copy_report(
    mut actions: MessageReader<Action>,
    graphics: Option<Res<RenderAdapterInfo>>,
    mut clipboard: ResMut<Clipboard>,
    mut buttons: Query<(&Act, &Children, &mut AccessibilityNode)>,
    mut labels: Query<&mut Text>,
) {
    if actions.read().filter(|a| **a == Action::CopyReport).count() == 0 {
        return;
    }
    let done = match clipboard.set_text(about::report(graphics.as_deref())) {
        Ok(()) => "Copied",
        Err(e) => {
            warn!("the bug report did not reach the clipboard: {e}");
            "Could not copy"
        }
    };
    for (_, children, mut ax) in buttons.iter_mut().filter(|(a, ..)| a.0 == Action::CopyReport) {
        ax.set_label(done);
        for c in children {
            if let Ok(mut label) = labels.get_mut(*c) {
                label.0 = done.into();
            }
        }
    }
}

/// Presses that arrive through macOS accessibility rather than the mouse.
pub fn assistive_press(mut reqs: MessageReader<ActionRequest>, buttons: Query<(), With<Act>>, mut commands: Commands) {
    for r in reqs.read() {
        if r.0.target_tree == accesskit::TreeId::ROOT && r.0.action == accesskit::Action::Click
            && let Some(entity) = Entity::try_from_bits(r.0.target_node.0)
            && buttons.contains(entity)
        {
            commands.trigger(Activate { entity });
        }
    }
}

/// Clicked buttons must not keep focus, or Space would press them again.
pub fn drop_focus(mut focus: ResMut<InputFocus>) {
    if focus.get().is_some() {
        focus.clear();
    }
}

#[allow(clippy::type_complexity, reason = "Bevy injects system parameters and query filters from this signature")]
pub fn pointer_over_ui(panels: Query<&Hovered, Or<(With<Panel>, With<Button>)>>, mut over: ResMut<PointerOverUi>) {
    over.0 = panels.iter().any(|h| h.get());
}

#[allow(clippy::type_complexity, reason = "Bevy injects system parameters and query filters from this signature")]
pub fn skin_buttons(selection: Res<Selection>, mut q: Query<(&Hovered, Has<Pressed>, &Skin, &Act, &mut BackgroundColor, &mut BorderColor)>) {
    for (h, pressed, skin, act, mut bg, mut border) in &mut q {
        let on = match (act.0, *selection) {
            (Action::Pick(k), Selection::Placing(s)) => k == s,
            (Action::ArmStrike, Selection::Strike) => true,
            _ => false,
        };
        let want = if pressed { skin.0.mix(&Color::BLACK, 0.25) } else if h.get() || on { skin.1 } else { skin.0 };
        bg.set_if_neq(BackgroundColor(want));
        border.set_if_neq(BorderColor::all(if on { ORANGE } else if h.get() { CREAM.with_alpha(0.5) } else { LINE }));
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn live_text(
    run: Res<Run>,
    time: Res<Time<Real>>,
    selection: Res<Selection>,
    towers: Query<&Tower>,
    mut texts: Query<(&Live, &mut Text, &mut TextColor), Without<CardCost>>,
    mut costs: Query<(&CardCost, &mut TextColor)>,
    mut pips: Query<(&Pip, &mut BackgroundColor)>,
    mut fills: Query<(&CooldownFill, &mut Node), Without<CallButton>>,
    mut call: Query<&mut Node, With<CallButton>>,
) {
    if run.demo {
        return;
    }
    // Sextons in this wave or the next.
    let current = if run.phase == Phase::Fighting { run.wave.saturating_sub(1) } else { run.wave };
    let worms = run.waves.iter().skip(current).take(2).flatten().any(|g| g.kind == BugKind::Sexton);
    let ready = |cd: f32| if cd > 0.0 { format!("{}s", cd.ceil() as u32) } else { "Ready".into() };
    for (l, mut t, mut c) in &mut texts {
        let s = match l {
            Live::Ore => run.ore.to_string(),
            Live::Beacon => {
                let want = if run.beacon * 3 <= BEACON_HP { RED } else { CREAM };
                c.set_if_neq(TextColor(want));
                format!("Beacon {}", run.beacon)
            }
            Live::Wave if run.wave == 0 => "Stand by".into(),
            Live::Wave if run.endless => format!("Wave {}", run.wave),
            Live::Wave => format!("Wave {} of {}", run.wave, run.authored()),
            Live::Status => match run.phase {
                Phase::Prep(None) => "Build, then sound the horn".into(),
                Phase::Prep(Some(t)) => format!("Next wave in {}s", t.ceil() as u32),
                Phase::Fighting => "Contact".into(),
                Phase::Won => "Held".into(),
                Phase::Lost => "Lost".into(),
            },
            Live::Call => match run.phase {
                Phase::Prep(Some(t)) if t >= 1.0 => format!("Call early  +{}", (t * 1.5) as u32),
                _ => "Start wave".into(),
            },
            Live::Speed => format!("{}×", run.speed as u32),
            Live::Pause => if run.paused { "Resume" } else { "Pause" }.into(),
            Live::StrikeTime => ready(run.strike_cd),
            Live::OverclockTime => {
                if run.overclock > 0.0 {
                    format!("On {}s", run.overclock.ceil() as u32)
                } else {
                    ready(run.overclock_cd)
                }
            }
            Live::TowerStats => match *selection {
                Selection::Tower(e) => towers.get(e).map_or(String::new(), |t| match t.kind {
                    TowerKind::Barricade => format!("{} {} held back", t.held, if t.held == 1 { "creature" } else { "creatures" }),
                    _ => format!("{} {}, {} damage dealt", t.kills, if t.kills == 1 { "kill" } else { "kills" }, t.dealt as u32),
                }),
                _ => String::new(),
            },
            Live::Bulletin if worms && !run.over() && !towers.iter().any(|t| t.kind == TowerKind::Minefield) => {
                "Tremors reported. Lay a Minefield on the road: nothing else reaches a Sexton underground.".into()
            }
            Live::Bulletin => {
                let i = (time.elapsed_secs() / 13.0) as usize;
                // Walk the list with a stride so runs do not all start the same way.
                BULLETINS[(i * 7 + run.map * 5) % BULLETINS.len()].into()
            }
        };
        if t.0 != s {
            t.0 = s;
        }
    }
    for (k, mut c) in &mut costs {
        c.set_if_neq(TextColor(if run.ore >= k.0.def().cost[0] { GOLD } else { RED }));
    }
    for (p, mut b) in &mut pips {
        let lit = p.0 < run.beacon;
        b.set_if_neq(BackgroundColor(if !lit { INK_3 } else if run.beacon * 3 <= BEACON_HP { RED } else { ORANGE }));
    }
    for (f, mut n) in &mut fills {
        let k = if f.0 { run.strike_cd / STRIKE_COOLDOWN } else { run.overclock_cd / OVERCLOCK_COOLDOWN };
        let h = percent(k * 100.0);
        if n.height != h {
            n.height = h;
        }
    }
    for mut n in &mut call {
        let d = if matches!(run.phase, Phase::Prep(_)) { Display::Flex } else { Display::None };
        if n.display != d {
            n.display = d;
        }
    }
}

/// The announcer's words, for everyone who plays without sound.
pub fn caption(now: Res<Announcer>, mut boxes: Query<(&mut Node, &Children), With<Caption>>, mut texts: Query<&mut Text>) {
    for (mut node, kids) in &mut boxes {
        let d = if now.words.is_empty() { Display::None } else { Display::Flex };
        if node.display != d {
            node.display = d;
        }
        for k in kids {
            if let Ok(mut t) = texts.get_mut(*k)
                && t.0 != now.words
            {
                t.0 = now.words.into();
            }
        }
    }
}

/// What the next wave (or the current one) contains.
pub fn forecast(mut run: ResMut<Run>, server: Res<AssetServer>, mut commands: Commands, q: Query<(Entity, Option<&Children>), With<Forecast>>, mut shown: Local<Option<(usize, usize)>>) {
    let Ok((e, kids)) = q.single() else {
        *shown = None;
        return;
    };
    let fighting = run.phase == Phase::Fighting;
    let key = (run.map, run.wave * 2 + fighting as usize);
    if *shown == Some(key) && kids.is_some() {
        return;
    }
    *shown = Some(key);
    let r = run.bypass_change_detection();
    let wave = if fighting { r.waves[r.wave - 1].clone() } else { r.next_wave().clone() };
    commands.entity(e).despawn_children().with_children(|p| {
        for b in &BUGS {
            let n: u32 = wave.iter().filter(|g| g.kind == b.kind).map(|g| g.count).sum();
            if n > 0 {
                p.spawn((Pickable::IGNORE, Node { align_items: AlignItems::Center, ..col(0.0) })).with_children(|p| {
                    p.spawn(icon(&server, b.model, 36.0));
                    p.spawn(text(format!("{n}"), bold(13.0), CREAM));
                });
            }
        }
    });
}

/// One line of a tower's figures. An upgrade that leaves a figure as it was does not announce it.
fn stat(p: &mut ChildSpawnerCommands, k: &str, v: String, next: Option<String>) {
    let next = next.filter(|n| *n != v);
    p.spawn((Pickable::IGNORE, Node { justify_content: JustifyContent::SpaceBetween, width: percent(100), ..row(10.0) })).with_children(|p| {
        p.spawn(text(k, body(14.0), MUTED));
        p.spawn(row(7.0)).with_children(|p| {
            p.spawn(text(v, bold(14.0), CREAM));
            if let Some(n) = next {
                p.spawn(text(format!("to {n}"), bold(14.0), TEAL));
            }
        });
    });
}

pub fn volley(k: TowerKind) -> f32 {
    match k {
        TowerKind::Muster => 3.0,
        TowerKind::Skyhook => 2.0,
        _ => 1.0,
    }
}

pub fn tooltip(q: Query<(Entity, Option<&Children>), With<Tooltip>>, cards: Query<(&Card, &Hovered)>, selection: Res<Selection>, mut commands: Commands, mut shown: Local<Option<TowerKind>>) {
    let Ok((e, kids)) = q.single() else {
        *shown = None;
        return;
    };
    let hovered = cards.iter().find(|(_, h)| h.get()).map(|(c, _)| c.0);
    let want = hovered.or(match *selection {
        Selection::Placing(k) => Some(k),
        _ => None,
    });
    if want == *shown && (want.is_some() == kids.is_some_and(|k| !k.is_empty())) {
        return;
    }
    *shown = want;
    let mut ec = commands.entity(e);
    ec.despawn_children();
    let Some(k) = want else { return };
    let d = k.def();
    ec.with_children(|p| {
        p.spawn((
            Pickable::IGNORE,
            Node { width: percent(100), padding: pad(16.0, 11.0), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(6)), justify_content: JustifyContent::SpaceBetween, ..row(22.0) },
            BackgroundColor(INK),
            BorderColor::all(LINE),
        ))
        .with_children(|p| {
            p.spawn((Pickable::IGNORE, Node { flex_shrink: 1.0, ..col(2.0) })).with_children(|p| {
                p.spawn(text(d.name, head(27.0), CREAM));
                p.spawn(text(d.blurb, body(14.0), MUTED));
            });
            p.spawn((Pickable::IGNORE, Node { width: px(172), flex_shrink: 0.0, ..col(1.0) })).with_children(|p| {
                if k == TowerKind::Barricade {
                    stat(p, "Slows by", format!("{:.0}%", SNAG[0][0] * 100.0), None);
                } else {
                    stat(p, "Damage", format!("{:.0}/s", d.damage[0] * d.rate[0] * volley(k)), None);
                }
                stat(p, "Range", format!("{:.0} m", d.range[0] * 4.0), None);
                stat(p, if k == TowerKind::Barricade { "Holds" } else { "Hits" }, match k {
                    TowerKind::Minefield => "Ground, burrowed",
                    _ if d.air => "Ground, air",
                    _ => "Ground",
                }
                .into(), None);
            });
        });
    });
}

pub fn tower_panel(
    q: Query<(Entity, Option<&Children>), With<TowerPanel>>,
    selection: Res<Selection>,
    towers: Query<&Tower>,
    run: Res<Run>,
    mut commands: Commands,
    mut shown: Local<Option<(Entity, usize, Aim, bool)>>,
) {
    let Ok((e, kids)) = q.single() else {
        *shown = None;
        return;
    };
    let sel = match *selection {
        Selection::Tower(t) => towers.get(t).ok().map(|tw| (t, tw)),
        _ => None,
    };
    let key = sel.map(|(t, tw)| (t, tw.level, tw.aim, tw.upgrade_cost().is_some_and(|c| run.ore >= c)));
    if key == *shown && (key.is_some() == kids.is_some_and(|k| !k.is_empty())) {
        return;
    }
    *shown = key;
    let mut ec = commands.entity(e);
    ec.despawn_children();
    let Some((id, t)) = sel else { return };
    let (d, l) = (t.def(), t.level);
    let more = l < 2;
    ec.with_children(|p| {
        p.spawn(panel(Node { width: px(286), padding: pad(18.0, 15.0), ..col(10.0) })).with_children(|p| {
            p.spawn(col(1.0)).with_children(|p| {
                p.spawn(text(d.name, head(32.0), CREAM));
                p.spawn((text("", body(13.0), MUTED), Live::TowerStats));
            });
            p.spawn(row(4.0)).with_children(|p| {
                for i in 0..3 {
                    p.spawn((Node { width: px(80), height: px(5), border_radius: BorderRadius::all(px(2)), ..default() }, BackgroundColor(if i <= l { ORANGE } else { INK_3 })));
                }
            });
            p.spawn(col(3.0)).with_children(|p| {
                let dps = |l: usize| format!("{:.0}/s", d.damage[l] * d.rate[l] * volley(d.kind));
                if d.kind == TowerKind::Barricade {
                    for (w, who) in ["Slows by", "Bulwarks by", "Cathedrals by"].into_iter().enumerate() {
                        let s = |l: usize| if SNAG[l][w] > 0.0 { format!("{:.0}%", SNAG[l][w] * 100.0) } else { "nothing".into() };
                        stat(p, who, s(l), (more && SNAG[l + 1][w] > SNAG[l][w]).then(|| s(l + 1)));
                    }
                } else {
                    stat(p, "Damage", dps(l), more.then(|| dps(l + 1)));
                }
                let r = |l: usize| format!("{:.0} m", d.range[l] * 4.0);
                stat(p, "Range", r(l), more.then(|| r(l + 1)));
                if d.kind == TowerKind::Cryo {
                    let s = |l: usize| format!("{:.0}%", CRYO_SLOW[l] * 100.0);
                    stat(p, "Slow", s(l), more.then(|| s(l + 1)));
                }
                if d.kind == TowerKind::Minefield {
                    let s = |l: usize| MINES[l].to_string();
                    stat(p, "Mines", s(l), more.then(|| s(l + 1)));
                    let s = |l: usize| format!("{:.1} s", 1.0 / d.rate[l]);
                    stat(p, "New mine every", s(l), more.then(|| s(l + 1)));
                }
                if d.kind == TowerKind::Arc {
                    let s = |l: usize| ARC_JUMPS[l].to_string();
                    stat(p, "Targets", s(l), more.then(|| s(l + 1)));
                }
            });
            let full = |v: f32| Node { width: percent(100), padding: pad(12.0, v), justify_content: JustifyContent::SpaceBetween, ..default() };
            if d.kind.aims() {
                p.spawn(button(Action::CycleTarget(id), full(8.0), INK_2, INK_3)).with_children(|p| {
                    p.spawn(text("Target", body(14.0), MUTED));
                    p.spawn(text(t.aim.name(), bold(14.0), CREAM));
                });
            }
            match t.upgrade_cost() {
                Some(c) => {
                    let can = run.ore >= c;
                    let (rest, hot, ink) = if can { (ORANGE, ORANGE_HI, Color::srgb(0.10, 0.05, 0.02)) } else { (INK_2, INK_2, MUTED) };
                    p.spawn(button(Action::Upgrade(id), full(11.0), rest, hot)).with_children(|p| {
                        p.spawn(text("Upgrade", bold(16.0), ink));
                        p.spawn(text(format!("{c} ore"), bold(16.0), if can { ink } else { RED }));
                    });
                }
                None => {
                    p.spawn(text("Fully upgraded", bold(14.0), TEAL));
                }
            }
            p.spawn(button(Action::Sell(id), full(8.0), INK_2, INK_3)).with_children(|p| {
                p.spawn(text("Sell", body(14.0), CREAM));
                p.spawn(text(format!("+{} ore", t.refund()), bold(14.0), GOLD));
            });
        });
    });
}
