//! Generated checks of what the game adds to the rules. The rules have their own in the core crate.
use crate::{
    build::{Selection, pick},
    game::harness,
};
use bevy::prelude::*;
use proptest::{
    collection::vec,
    prelude::*,
    test_runner::{FileFailurePersistence, RngSeed},
};
use skarnfall_core::{
    data::*,
    run::{Action, Run},
};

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

proptest! {
    #![proptest_config(config())]

    #[test]
    fn selection_respects_price_pause_and_strike_cooldown(
        tower in 0..TOWERS.len(), budget in 0..250u32, ready in any::<bool>(),
        actions in vec((any::<bool>(), 0..3u8), 1..20),
    ) {
        let kind = TOWERS[tower].kind;
        let mut app = harness::stage(0, Difficulty::Regular);
        app.add_systems(Update, pick);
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
}
