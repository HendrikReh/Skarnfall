//! Refresh settings in place so repeated accessibility presses keep their target.
use super::*;

#[derive(Component)]
pub(crate) struct ResultLine(pub Difficulty);

#[derive(Component, Clone, Copy)]
pub(crate) enum Channel {
    Music,
    Effects,
    Voice,
}

impl Channel {
    fn level(self, save: &Save) -> i8 {
        match self {
            Self::Music => save.music,
            Self::Effects => save.effects,
            Self::Voice => save.voice,
        }
    }
}

#[derive(Component)]
pub(crate) struct Segment(Channel, i8);

pub(super) fn volumes(p: &mut ChildSpawnerCommands) {
    for channel in [Channel::Music, Channel::Effects, Channel::Voice] {
        let (label, action): (_, fn(i8) -> Action) = match channel {
            Channel::Music => ("Music", Action::Music),
            Channel::Effects => ("Effects", Action::Effects),
            Channel::Voice => ("Voice", Action::Voice),
        };
        p.spawn(row(8.0)).with_children(|p| {
            p.spawn(Node {
                width: px(50),
                ..default()
            })
            .with_child(text(label, body(14.0), MUTED));
            for (s, d) in [("−", -1), ("+", 1)] {
                if d == 1 {
                    p.spawn(row(3.0)).with_children(|p| {
                        for i in 0..10 {
                            p.spawn((
                                Segment(channel, i),
                                Node {
                                    width: px(5),
                                    height: px(14),
                                    border_radius: BorderRadius::all(px(1)),
                                    ..default()
                                },
                                BackgroundColor(INK_3),
                            ));
                        }
                    });
                }
                p.spawn((
                    channel,
                    button(
                        action(d),
                        Node {
                            width: px(28),
                            height: px(26),
                            ..default()
                        },
                        INK_2,
                        INK_3,
                    ),
                ))
                .with_child(text(s, bold(15.0), CREAM));
            }
        });
    }
}

pub(super) fn motion(p: &mut ChildSpawnerCommands) {
    p.spawn(button(
        Action::ReduceMotion(true),
        Node {
            padding: pad(12.0, 5.0),
            ..default()
        },
        INK_2,
        INK_3,
    ))
    .with_child(text("", bold(14.0), CREAM));
}

pub(super) fn difficulties(p: &mut ChildSpawnerCommands) {
    p.spawn(row(6.0)).with_children(|p| {
        for d in Difficulty::ALL {
            p.spawn(button(
                Action::SetDifficulty(d),
                Node {
                    padding: pad(12.0, 8.0),
                    ..default()
                },
                INK_2,
                INK_3,
            ))
            .with_child(text(d.name(), bold(15.0), CREAM));
        }
    });
}

#[allow(clippy::type_complexity)]
pub fn sync(
    save: Res<Save>,
    roots: Query<(), Added<UiRoot>>,
    mut segments: Query<(&Segment, &mut BackgroundColor)>,
    mut lines: Query<(&ResultLine, &mut TextColor)>,
    mut buttons: Query<(
        &mut Act,
        &mut Skin,
        &mut AccessibilityNode,
        &Children,
        Option<&Channel>,
    )>,
    mut labels: Query<(&mut Text, &mut TextColor), Without<ResultLine>>,
) {
    if !save.is_changed() && roots.is_empty() {
        return;
    }
    for (Segment(channel, index), mut color) in &mut segments {
        color.set_if_neq(BackgroundColor(if *index < channel.level(&save) {
            TEAL
        } else {
            INK_3
        }));
    }
    for (line, mut color) in &mut lines {
        color.set_if_neq(TextColor(if line.0 == save.difficulty {
            CREAM
        } else {
            MUTED
        }));
    }
    for (mut act, mut skin, mut ax, children, channel) in &mut buttons {
        if let Some(channel) = channel {
            ax.set_label(format!("{}, {} of 10", spoken(act.0), channel.level(&save)));
            continue;
        }
        match act.0 {
            Action::ReduceMotion(_) => {
                act.0 = Action::ReduceMotion(!save.reduce_motion);
                ax.set_label(spoken(act.0));
                if let Ok((mut label, _)) = labels.get_mut(children[0]) {
                    label.0 = if save.reduce_motion {
                        "Reduce motion · On"
                    } else {
                        "Reduce motion · Off"
                    }
                    .into();
                }
            }
            Action::SetDifficulty(d) => {
                let on = d == save.difficulty;
                *skin = if on {
                    Skin(TEAL, TEAL)
                } else {
                    Skin(INK_2, INK_3)
                };
                ax.set_label(if on {
                    format!("{}, selected", spoken(act.0))
                } else {
                    spoken(act.0)
                });
                if let Ok((_, mut color)) = labels.get_mut(children[0]) {
                    color.0 = if on {
                        Color::srgb(0.03, 0.09, 0.09)
                    } else {
                        CREAM
                    };
                }
            }
            _ => {}
        }
    }
}
