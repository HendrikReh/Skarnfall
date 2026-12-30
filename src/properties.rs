//! Generated checks use the same action and hit consumers as the running game.
use crate::{
    bugs::Bug,
    build::{Selection, build_actions},
    combat::{Hit, Tower, apply_hits},
    data::*,
    game::{Action, Phase, Run, harness, run_actions, wave_flow},
    save::Save,
    world::Field,
};
use bevy::prelude::*;
use proptest::{
    collection::vec,
    prelude::*,
    test_runner::{FileFailurePersistence, RngSeed},
};
use std::sync::OnceLock;

pub(crate) fn config() -> ProptestConfig {
    ProptestConfig {
        cases: 48,
        rng_seed: RngSeed::Fixed(0x5ca4_fa11),
        max_shrink_iters: 4096,
        failure_persistence: Some(Box::new(FileFailurePersistence::SourceParallel(
            "tests/fixtures/properties",
        ))),
        ..ProptestConfig::default()
    }
}

#[derive(Clone, Copy, Debug)]
enum Order {
    Buy,
    Upgrade,
    Sell,
    Outside,
}

fn order() -> impl Strategy<Value = Order> {
    prop_oneof![3 => Just(Order::Buy), 3 => Just(Order::Upgrade), 2 => Just(Order::Sell), 1 => Just(Order::Outside)]
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn ore_and_ownership_follow_the_order_ledger(
        tower in 0..TOWERS.len(),
        budget in 0..=1200u32,
        frames in vec((0..5u8, vec(order(), 1..6)), 1..12),
    ) {
        let kind = TOWERS[tower].kind;
        let costs = kind.def().cost;
        let mut app = harness::stage(0, Difficulty::Regular);
        app.add_systems(Update, build_actions);
        app.world_mut().resource_mut::<Run>().ore = budget;
        let field = app.world().resource::<Field>();
        let cell = (0..COLS * ROWS).map(|i| IVec2::new(i % COLS, i / COLS))
            .find(|&c| field.can_place(kind, c)).expect("a legal cell");
        let (mut ore, mut level) = (budget, None::<usize>);
        for (pause, batch) in frames {
            let paused = pause == 0;
            let world = app.world_mut();
            world.resource_mut::<Run>().paused = paused;
            // All references from this frame address its original owner. A replacement
            // tower cannot be upgraded or sold with an old entity handle.
            let id = world.resource::<Field>().towers.get(&cell).copied().unwrap_or(Entity::PLACEHOLDER);
            let mut addressable = level.is_some();
            for order in batch {
                world.write_message(match order {
                    Order::Buy => Action::Place(kind, cell),
                    Order::Outside => Action::Place(kind, IVec2::NEG_ONE),
                    Order::Upgrade => Action::Upgrade(id),
                    Order::Sell => Action::Sell(id),
                });
                if paused { continue; }
                match (order, level) {
                    (Order::Buy, None) if ore >= costs[0] => {
                        ore -= costs[0];
                        level = Some(0);
                    }
                    (Order::Upgrade, Some(i)) if addressable && i < 2 && ore >= costs[i+1] => {
                        ore -= costs[i+1];
                        level = Some(i+1);
                    }
                    (Order::Sell, Some(i)) if addressable => {
                        // The guide promises 70% of the entire investment, rounded down.
                        ore += costs[..=i].iter().sum::<u32>() * 7 / 10;
                        level = None;
                        addressable = false;
                    }
                    _ => {}
                }
            }
            app.update();
            let world = app.world_mut();
            prop_assert_eq!(world.resource::<Run>().ore, ore);
            let owner = world.resource::<Field>().towers.get(&cell).copied();
            let live = world.query::<(Entity, &Tower)>().iter(world).collect::<Vec<_>>();
            prop_assert_eq!(live.len(), usize::from(level.is_some()));
            prop_assert_eq!(owner, live.first().map(|(e, _)| *e));
            if let Some(i) = level {
                let t = live[0].1;
                prop_assert_eq!((t.cell, t.kind, t.level, t.spent), (cell, kind, i, costs[..=i].iter().sum::<u32>()));
            }
        }
    }

    #[test]
    fn a_completed_map_can_start_endless_only_once(
        map in 0..MAPS.len(), difficulty in 0..Difficulty::ALL.len(),
        beacon in 1..=BEACON_HP, attempts in 1..=6usize,
    ) {
        let d = Difficulty::ALL[difficulty];
        let mut app = harness::stage(map, d);
        app.add_systems(Update, (run_actions, wave_flow).chain());
        let last = MAPS[map].waves.len();
        {
            let mut run = app.world_mut().resource_mut::<Run>();
            run.wave = last;
            run.phase = Phase::Fighting;
            run.beacon = beacon;
        }
        app.update();
        let cleared = app.world().resource::<Run>();
        prop_assert_eq!(cleared.phase, Phase::Won);
        let marks = 1 + u8::from(beacon >= BEACON_HP / 2) + u8::from(beacon == BEACON_HP);
        prop_assert_eq!(app.world().resource::<Save>().best(map, d), (marks, 0));
        let initial = cleared.ore;
        for _ in 0..attempts {
            app.world_mut().write_message(Action::Endless);
            app.world_mut().write_message(Action::CallWave);
        }
        app.update();
        let run = app.world().resource::<Run>();
        prop_assert_eq!((run.endless, run.phase, run.wave), (true, Phase::Fighting, last + 1));
        // The guide promises 1.5 ore for each of the 16 seconds skipped.
        prop_assert_eq!(run.ore, initial + 24);
        prop_assert_eq!(app.world().resource::<Save>().best(map, d), (marks, 0));
    }

    #[test]
    fn selection_respects_price_pause_and_strike_cooldown(
        tower in 0..TOWERS.len(), budget in 0..250u32, ready in any::<bool>(),
        actions in vec((any::<bool>(), 0..3u8), 1..20),
    ) {
        let kind = TOWERS[tower].kind;
        let mut app = harness::stage(0, Difficulty::Regular);
        app.add_systems(Update, build_actions);
        app.world_mut().resource_mut::<Run>().ore = budget;
        app.world_mut().resource_mut::<Run>().strike_cd = if ready { 0.0 } else { 1.0 };
        let mut expected = Selection::None;
        for (paused, choice) in actions {
            app.world_mut().resource_mut::<Run>().paused = paused;
            let (action, select) = match choice {
                0 => (Action::Pick(kind), (budget >= kind.def().cost[0]).then_some(Selection::Placing(kind))),
                1 => (Action::ArmStrike, ready.then_some(Selection::Strike)),
                _ => (Action::Cancel, None),
            };
            if action == Action::Cancel {
                expected = Selection::None;
            } else if let Some(new) = select.filter(|_| !paused) {
                expected = if expected == new { Selection::None } else { new };
            }
            app.world_mut().write_message(action);
            app.update();
            prop_assert_eq!(*app.world().resource::<Selection>(), expected);
            prop_assert_eq!(app.world().resource::<Run>().ore, budget);
        }
    }

    #[test]
    fn only_effective_damage_and_one_kill_are_credited(
        species in 0..BUGS.len(),
        buried in any::<bool>(),
        shots in vec((0..=1000u16, 0..=4u8, any::<bool>(), any::<bool>()), 1..30),
    ) {
        let mut app = App::new();
        app.add_message::<Hit>().add_systems(Update, apply_hits);
        let mut bug = Bug::new(BUGS[species].kind, 0, 0.0, 0.0, 1.0);
        let under = buried && bug.kind == BugKind::Sexton;
        bug.under = under;
        let initial = bug.hp;
        let target = app.world_mut().spawn(bug).id();
        let sources = [IVec2::ZERO, IVec2::X].map(|cell| app.world_mut().spawn(Tower::new(TowerKind::Muster, cell)).id());
        let mut hp = initial;
        let mut credit = [0.0f32; 2];
        let mut kills = [0u32; 2];
        for (amount, quarter, mine, second) in shots {
            let source = usize::from(second);
            let amount = f32::from(amount);
            let pierce = f32::from(quarter) / 4.0;
            app.world_mut().write_message(Hit {target, amount, pierce, slow: 0.0, source: Some(sources[source]), mine});
            if hp > 0.0 && (!under || mine) {
                let absorbed = (BUGS[species].armor * (1.0 - pierce)).min(amount * 0.85);
                let damage = (amount - absorbed).min(hp);
                hp -= damage;
                credit[source] += damage;
                kills[source] += u32::from(hp == 0.0);
            }
        }
        app.update();
        let remaining = app.world().get::<Bug>(target).unwrap().hp;
        prop_assert!((0.0..=initial).contains(&remaining));
        prop_assert!((remaining - hp).abs() < 0.001);
        let mut total = remaining;
        for (i, id) in sources.into_iter().enumerate() {
            let t = app.world().get::<Tower>(id).unwrap();
            prop_assert_eq!(t.kills, kills[i]);
            prop_assert!((t.dealt - credit[i]).abs() < 0.001);
            total += t.dealt;
        }
        prop_assert!((total - initial).abs() < 0.001);
    }

    #[test]
    fn generated_waves_use_valid_lanes_and_spawn_times(map in 0..MAPS.len(), wave in 15..=10000usize) {
        let lanes = MAPS[map].lanes.len();
        let groups = endless_wave(wave, lanes);
        prop_assert!(!groups.is_empty());
        prop_assert_eq!(groups.iter().any(|g| g.kind == BugKind::Cathedral), (wave + 1) % 5 == 0);
        for group in groups {
            prop_assert!(group.count > 0 && group.lane < lanes);
            prop_assert!(group.delay >= 0.0 && group.gap > 0.0);
            prop_assert!((group.delay + group.gap * group.count as f32).is_finite());
        }
        prop_assert!(wave_hp(wave).is_finite() && wave_hp(wave) > wave_hp(wave - 1));
    }

    #[test]
    fn routes_stay_continuous_and_clear_of_generated_terrain(
        map in 0..MAPS.len(), second in any::<bool>(), flight in any::<bool>(),
        start in -100..1100i32, step in 0..=200i32,
    ) {
        static FIELDS: OnceLock<Vec<Field>> = OnceLock::new();
        let field = &FIELDS.get_or_init(|| (0..MAPS.len()).map(Field::new).collect())[map];
        let routes = if flight { &field.air } else { &field.lanes };
        let route = &routes[usize::from(second) % routes.len()];
        let distance = start as f32 / 1000.0 * route.len;
        let delta = step as f32 / 10.0;
        let (point, heading) = route.sample(distance);
        let (next, _) = route.sample(distance + delta);
        prop_assert!(heading.is_normalized());
        prop_assert!(point.distance(next) <= delta + 0.001);
        prop_assert!(route.distance(point.xz()) < 0.001);
        for feature in &field.features {
            if !flight || feature.h > 0.0 {
                prop_assert!(point.xz().distance(feature.at) > feature.r);
            }
        }
    }
}
