# 0005 · Cut the packages along the rules

**Proposed.** Tests, balance runs and tools need battles without a Mac window. As long as rules, models and saves shared one package, every rule could reach a renderer, and nothing but care kept it from doing so.

Keep three packages in one workspace. `skarnfall-core` holds the rules. The game and `skarnfall-sim` depend on it and not on each other. The game stays at the root of the repository, so assets, packaging and existing links keep their places.

- **Core uses Bevy's ECS, schedules, time and maths.** It takes the `bevy` package without default features. A single version covers all packages, and the systems run unchanged in both programs.
- **Core speaks in messages.** It asks for effects, sounds, speech and results to keep. A host may ignore them. The effect messages describe pictures, because the first step had to keep every picture as it was. Gameplay events can replace them later.
- **Recorded battles belong to core, behind a feature.** Both programs record or follow them with the same code. The packaged game leaves the feature out.
- **The game decides about records.** Core reports what a player has held out for. It never sees a save.

**Trade-off.** Some names exist twice, for example `combat` for the rules and `combat` for the models. A change to a weapon often touches both. Cargo combines the features of all packages in a workspace build, so each package also needs its own check. See [the structure](../architecture/overview.md) and [the checks](../development/testing.md).
