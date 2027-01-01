//! Placing, upgrading, aiming and selling towers.

use bevy::prelude::*;

use crate::{
    combat::Tower,
    cues::{Done, Effects, Glow, Sfx, Sound},
    field::Field,
    run::{Action, Level, Run},
};

#[allow(clippy::too_many_arguments)]
pub fn build_actions(
    mut actions: MessageReader<Action>,
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut field: ResMut<Field>,
    mut towers: Query<&mut Tower>,
    mut done: MessageWriter<Done>,
    mut sfx: MessageWriter<Sfx>,
    mut fx: Effects,
) {
    for a in actions.read() {
        if run.over() || run.paused {
            continue;
        }
        // A sale removes the cell immediately. ECS despawning is deferred, so later
        // messages can still see the old entity, even if its cell was reused.
        if let Action::Sell(e) | Action::Upgrade(e) | Action::CycleTarget(e) = *a
            && !towers.get(e).is_ok_and(|t| field.towers.get(&t.cell) == Some(&e))
        {
            continue;
        }
        match *a {
            Action::Place(k, c) => {
                let cost = k.def().cost[0];
                if !field.can_place(k, c) || run.ore < cost {
                    sfx.write(Sfx::ui(Sound::Deny));
                    continue;
                }
                run.ore -= cost;
                let p = field.spot(k, c);
                let e = commands.spawn((Level, Tower::new(k, c), Transform::from_translation(p).with_rotation(field.facing(k, c)).with_scale(Vec3::splat(0.2)))).id();
                field.towers.insert(c, e);
                fx.smoke(p + Vec3::Y * 0.15, 7, 0.55, Glow::Dust);
                fx.shock(p, 1.7, Glow::Fire);
                if !run.demo {
                    sfx.write(Sfx::at(Sound::Build, p));
                }
            }
            Action::Upgrade(e) => {
                let Ok(mut t) = towers.get_mut(e) else { continue };
                match t.upgrade_cost() {
                    Some(cost) if run.ore >= cost => {
                        run.ore -= cost;
                        t.spent += cost;
                        t.level += 1;
                        t.born = 0.12;
                        let p = field.spot(t.kind, t.cell);
                        fx.shock(p, 2.0, Glow::Green);
                        fx.burst(p + Vec3::Y, Glow::Tracer, 14, 5.0);
                        if !run.demo {
                            sfx.write(Sfx::at(Sound::Upgrade, p));
                        }
                    }
                    _ => {
                        sfx.write(Sfx::ui(Sound::Deny));
                        continue;
                    }
                }
            }
            Action::Sell(e) => {
                let Ok(t) = towers.get(e) else { continue };
                run.ore += t.refund();
                field.towers.remove(&t.cell);
                let p = field.spot(t.kind, t.cell);
                fx.smoke(p + Vec3::Y * 0.3, 9, 0.6, Glow::Dust);
                fx.burst(p + Vec3::Y * 0.5, Glow::Shell, 8, 4.0);
                sfx.write(Sfx::at(Sound::Sell, p));
                commands.entity(e).despawn();
            }
            Action::CycleTarget(e) => {
                let Ok(mut t) = towers.get_mut(e) else { continue };
                if !t.kind.aims() {
                    continue;
                }
                t.aim = t.aim.next();
                sfx.write(Sfx::ui(Sound::Click));
            }
            _ => continue,
        }
        done.write(Done(*a));
    }
}
