# Property testing and line coverage

## Replay a failure

Run the property checks with the normal release suite or on their own. The local recipes keep compiler output under the current checkout.

```sh
just properties-local
PROPTEST_CASES=512 PROPTEST_RNG_SEED=20261230 just properties-local
PROPTEST_CASES=0 just properties-local
```

Each property normally generates 48 cases with a fixed seed. The second command explores a different sequence. The last runs only persisted examples. Use a numeric seed and keep the same lockfile when reproducing a run. Changes to a strategy can change how a seed maps to an example.

The [gameplay tests](../../crates/core/src/properties.rs) exercise purchases, refunds, entity ownership across frames, damage credit, wave rewards, endless waves and generated terrain around authored routes. The game has its own check of the [selection](../../src/properties.rs). The [storage tests](../../src/save/storage/properties.rs) check independent bests, settings and profile round trips, version handling and rejection without partial application. Random-map generation is outside this baseline.

Proptest simplifies a failure by deleting actions and reducing values. It records the seed and minimized input under `tests/fixtures/properties/` in a file corresponding to the Rust module. Keep the seed with the fix. For a CI failure, copy the reported seed line into the indicated fixture and reproduce it locally. Keep a direct regression test for behaviour that must survive changes to the generation strategy.

The [order regression](../../tests/fixtures/properties/properties.txt) came from a disposable build with the stale-owner check removed. With 73 ore, buy a Muster Post, then sell and upgrade that same entity in the next frame. The correct balance is 55 ore. The altered build charged for an upgrade after the sale and left zero. The same seed reproduced that failure with new generation disabled.

## Measure the test suite

Use the LLVM tools that match the compiler. With rustup, run `rustup component add llvm-tools-preview`. On Apple silicon, the reporter also checks Homebrew LLVM. Set `LLVM_BIN` to a directory containing matching `llvm-cov` and `llvm-profdata` to choose another installation.

```sh
just coverage-local
```

The [reporter](../../tools/line_coverage.py) builds the test binaries of all three packages with the developer feature under the unoptimized coverage profile. Only these packages receive compiler instrumentation. Each run uses fresh raw profiles, merges them and waits for all tests to pass before writing `target/coverage-report/summary.md` and `target/coverage-report/lines.lcov`. The latter contains repository-relative paths and line hit counts. CI writes the table to the checks summary. Neither report is a frame-time benchmark.

Counts use individual LLVM line entries. A line counts once if any execution reached it. The total divides all covered lines by all measured lines. This measure cannot show which branches ran or whether assertions checked every outcome. The reporter skips dependency expansions, test modules and standalone test functions. Keep test attributes and closing braces of top-level items on their own lines. Register new application files and separate test files in the reporter. Missing mapped files or renamed section boundaries fail the check.

Most groups follow source files. The action consumers of core and the game are counted together. Combat covers the rules in core. The models, poses and health bars that the game adds belong to the scene group, as do terrain and camera. Developer tools include the simulator, recorder and state projections. A line in core counts when a test of core or of the game reached it. Graphical bot runs outside the test binary contribute no lines.

The sections below describe measurements from before the workspace split. They used other files and groups, so compare only within them.

## Initial measurement

The M4 Pro run used rustc 1.100.1 and LLVM 23.1.8 on macOS 27.3. All 75 instrumented tests passed, including three renderer-free replay fixtures. The table records the initial baseline. The current report can change as code and tests evolve.

| Subsystem | Covered lines | Measured lines | Coverage | Planning target |
| --- | ---: | ---: | ---: | ---: |
| Action validation | 126 | 145 | 86.9% | 80% |
| Combat and creatures | 591 | 895 | 66.0% | 85% |
| Developer tools | 467 | 745 | 62.7% | — |
| Generation and content | 387 | 409 | 94.6% | 85% |
| Interface and controls | 44 | 895 | 4.9% | — |
| Progress and migration | 317 | 346 | 91.6% | 90% |
| Run and wave transitions | 143 | 249 | 57.4% | 85% |
| Scene and effects | 228 | 909 | 25.1% | — |
| Sound and speech | 86 | 121 | 71.1% | — |
| Startup and demo | 18 | 239 | 7.5% | — |
| **Total** | **2,407** | **4,953** | **48.6%** | — |

The initial measurement highlighted gaps in combat and transitions. Planning targets do not block a build. Visual comparisons, audio quality and owner playtesting still require their own [release evidence](testing.md).

## Combat and creature encounters

All 87 tests passed in the developer coverage build after adding 12 renderer-free encounters. The same 895 application lines were measured in both runs. The new tests exercised 201 additional lines, putting the group 31 lines above the 761 needed to reach 85%.

| Source | Initially covered | Covered after encounters | Measured lines |
| --- | ---: | ---: | ---: |
| `combat.rs` | 375 | 432 | 487 |
| `combat/aiming.rs` | 48 | 50 | 51 |
| `bugs.rs` | 168 | 310 | 357 |
| **Combat and creatures** | **591 (66.0%)** | **792 (88.5%)** | **895** |

The [weapon encounters](../../crates/core/src/combat/encounters.rs) check Arc jump order, damage falloff and chain limits, Lance penetration, per-shot armour, aim selection and splash damage when a Sexton dives. A mine can still hit a buried Sexton while wire and lightning cannot.

The [creature encounters](../../crates/core/src/bugs/encounters.rs) check Sexton exposure, Chorister healing, Cathedral summons and death. The game checks [joint positions and health bars](../../src/bugs/encounters.rs). The Brooder scenario uses the game's fixed schedule. Two lethal hits pay one bounty. Five Nibs keep the wave alive until the tick after the last kill. A Brooder reaching the Beacon yields no bounty or offspring.

A disposable copy with five deliberate rule changes produced six expected failures. Removing the Arc tie-break changed the first jump because the test inserts enemies in reverse spawn order. The other changes let a ground Lance hit a flyer, let a Chorister heal the Cathedral, reduced the Brooder brood to four and kept a buried Sexton exposed. Both the aim and mine tests caught the Sexton change.

Across the whole crate the result rose from 2,407 to 2,628 of 4,953 lines (53.1%). The 103 remaining combat and creature lines include tunnel effects, tower upgrade visibility, Overclock effects and road scoring for the demo and bot. Joint transforms and health bar state can be checked without a renderer. Model attachment, visible motion, effects and readability still need [visual review](testing.md).

## Run and wave transitions

All 93 developer tests passed after adding six [transition scenarios](../../src/game/regression/transitions.rs). The reporter measured the same application lines before and after the change.

| Scope | Before | After | Measured lines |
| --- | ---: | ---: | ---: |
| Run and wave transitions | 143 (57.4%) | 236 (94.8%) | 249 |
| Action validation | 126 (86.9%) | 136 (93.8%) | 145 |
| Scene and effects | 244 (26.8%) | 738 (81.2%) | 909 |
| Whole crate | 2,628 (53.1%) | 3,226 (65.1%) | 4,953 |

The transition group gained 93 lines and exceeded the 85% target by 24 lines. The 13 untouched lines cover model loading and handle enumeration (6), the zero-delta return in wave flow (1) and window-dependent UI scaling (6). Action handling has its own row. The level loader builds terrain, meshes and textures during these tests, which accounts for much of the increase in scene coverage. The tests use inert model handles and never render a frame.

A disposable build with six deliberate changes triggered all six scenarios. They caught Quit passing through the About dialog, Escape pausing during placement, a missing upgrade shortcut, speech during the menu battle, extra combat ticks after defeat and an endless record one wave too high. The [testing guide](testing.md#exercise-run-transitions) describes the setup and the separate screen checks.

## Accessibility and controls

After adding the motion preference and exercising the [button tree](accessibility.md), all 99 developer tests passed. Interface and controls rose from 44 of 895 lines (4.9%) to 596 of 926 (64.4%). Across the crate the change was from 3,226 of 4,953 (65.1%) to 3,859 of 5,004 (77.1%). The denominators grew because this change added application code as well as tests.

A disposable build with five deliberate changes produced six expected failures. The tests caught retained focus on two screens, a hidden wave control accepting activation, Voice changing Music, impact shake with reduced motion and failure to save a motion-only change. The tests inspect AccessKit names and actions within the game. The [optional audio checks](accessibility.md#optional-controls-and-audio-checks) cover what a player actually hears.
