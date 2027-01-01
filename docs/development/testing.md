# Testing and profiling

Compare the [original survey](baseline.md#original-survey) with the [fixed-step results](baseline.md#fixed-step-results) for all nine cases. The report includes wave observations for the next playtest.

## Reproduce first

```sh
cargo test --workspace --locked --release regression
cargo test --workspace --locked --release encounters::
cargo test --locked --release save::
cargo test --locked --release guide::
cargo test --locked --release voice::
```

`cargo test` alone runs the game's own tests. Add `--workspace` for all three packages or `-p skarnfall-core` for the rules. `just test-packages` tests each package on its own, because Cargo combines their features in a workspace build. It also checks that no renderer has reached core or the simulator.

The wave test deliberately starts with an empty world and one queued spawn. The sale test sends two messages in the same frame. The timing test compares Frostline damage after 180 ticks at 30, 60 and 120 FPS and irregular intervals at 1×, 3×, 5× and 12×. Slow frames can consume less virtual time than requested. Compare equal simulation ticks.

The [combat encounters](coverage.md#combat-and-creature-encounters) use stationary formations to isolate weapon rules and a fixed-step battle to verify Brooder rewards and wave timing. The [attached battle](../../src/game/regression/attached.rs) runs the same orders with and without the game's models, effects and camera and compares the state after every tick.

Storage tests use isolated directories and historical fixtures. Include read failures, unknown versions, backup corruption and failed writes when changing the format. No test should need a player's home directory.

For graphical recording and playback without a renderer, see [Replay verification](replay.md).

## Exercise run transitions

```sh
cargo test --locked --release game::regression::transitions
cargo test --locked --release --no-default-features game::regression::transitions
```

The [six scenarios](../../src/game/regression/transitions.rs) use a read-only in-memory profile, a manual clock and the game's fixed simulation. Keyboard input, action readers, level loading and virtual speed run in order before the fixed loop. The tests check blocked menu actions, map selection, tower ownership, pause, defeat at 3×, retry, victory, endless records and leaving a paused battle. The Quit check observes the exit request without invoking process shutdown.

To reach a result quickly the wave fixture shortens spawn delays and sends lethal hits. The game still spawns the creatures, credits each bounty, checks for survivors and awards the wave bonus. The fixture skips earlier waves and cannot establish map balance.

For a separate visual check, open and dismiss About, lose a battle, retry, win, choose Keep going, pause and return to the menu. Check the visible dialog, focus, HUD, selected tower, camera reset and record labels against the [release evidence](#release-evidence). Use the [coverage report](coverage.md#run-and-wave-transitions) for the remaining untested paths.

## Compare a scripted encounter

The [encounter test](../../crates/core/src/regression/trace.rs) uses the first 360 ticks of Ochre Flats on Regular. It starts a wave and buys a Frostline, uses Overclock, upgrades, changes aim, calls Skyfire and sells the tower. It injects actions before fixed ticks and compares snapshots after combat. It checks the reference at 1× against faster, slower and irregular frame schedules.

```sh
just trace-local
cp -f target/encounter.txt target/encounter-first.txt
just trace-local
diff -u target/encounter-first.txt target/encounter.txt
```

The test holds snapshots in memory. The explicit recipe writes a local text file. Compare the same revision, lockfile, toolchain and scenario. The first changed row gives the tick number, starting at zero. Inspect the action, queue, next spawn draw, tower totals, enemy positions and resources for that tick. A matching file covers this scenario in core, without a tower model. Use the graphical check as well to exercise the model loader.

## Reproduce a bot result

The default source build enables the `developer` feature. The player package omits it. Clear inherited developer variables before running the bot. Run one isolated case or the nine-case survey.

```sh
cargo build --release --locked
SKARN_BOT=2:1:5 ./target/release/skarnfall
./tools/balance.sh
```

Run `just balance 2` for two sweeps. The script prints the temporary output directory, waits for each process, and requires one result per case. Rebuild the table with `python3 tools/balance_report.py <log-directory> 2`. Each column lists the observations in sweep order. The first interval includes startup work. Later worst frames and peak process memory are separate measurements.

Map and difficulty indices begin at zero. The first example runs The Undercroft on Regular at 5×. The survey runs three graphical processes per difficulty. It measures the current bot under load. It cannot certify frame times on a single playable window or estimate human win probabilities. Record the build, machine, rendering preset, speed, concurrency, map and bot configuration. Separate startup from steady-state frames and repeat cases.

### Development profiles and captures

Normal bot and capture runs do not read or write player saves. With `SKARN_SAVE=1`, test files live in `target/skarnfall-profile/` under the current directory. Use a fresh scratch directory to keep the fixtures separate. Capture mode mutes all three volumes. Scratch settings can therefore differ from the original. Ordinary play still uses Application Support.

```sh
cargo build --release --locked
bin="$PWD/target/release/skarnfall"
fixture="$PWD/tests/fixtures/saves/records.txt"
scratch=$(mktemp -d)
(
    cd "$scratch" || exit 1
    mkdir -p shots target/skarnfall-profile
    cp -f "$fixture" target/skarnfall-profile/progress.txt
    SKARN_SAVE=1 SKARN_BOT=0:0:12 SKARN_SHOTS=e1,e5 SKARN_THEN=menu SKARN_TAG=best "$bin"
)
```

Look for the two bests in `shots/best_0.png` and the menu in `shots/best_1.png` under the scratch directory. A tag may contain up to 64 ASCII letters, digits, hyphens or underscores. Invalid settings exit with code 2 before opening the game. A capture write error returns code 1. Once the harness requests exit, it waits up to 90 more seconds of the capture clock for pending callbacks. A timeout also returns code 1. Choose a later timestamp for a settled scene if startup is slow. Use a trusted, private working directory for captures. See [settings](../../src/dev/settings.rs) for limits and [the harness](../../src/dev.rs) for the control list.

The [offscreen setup](../../src/dev.rs) uses the gameplay camera for the 1440 × 900 image, UI and shadow detail. Bevy normally looks for a window camera when choosing shadow detail for point and spot lights. The harness explicitly marks the gameplay camera with `ShadowLodOrigin` because it renders into an image. If a capture changes, check the render log and repeat the [reduced-motion menu check](accessibility.md#verification-on-apple-silicon) after the scene settles. Byte equality on one Mac does not guarantee identical rendering on another GPU.

### Balance evidence

For balance changes compare strategies on identical seeds, placements and reaction budgets. Report effective damage, uptime, slowing and support contributions, economics and the outcome when a tower is excluded. Preserve the failing seed and earliest divergent tick. Human playtesting determines whether a challenge is satisfying.

## Performance targets

Measure the [release Mac](../decisions/0004-distribution.md#release-target) at 1440 × 900. Aim for 60 FPS through 3× late waves, p95 frame time at most 16.7 ms and p95 simulation tick at most 2 ms. The future headless runner targets at least 20×. Investigate a sustained regression above 10% under matched conditions.

Record p50, p95, p99 and worst frames separately. Profile a dense battle, active Sextons, area damage and simultaneous projectiles. After warm-up, repeat 100 level transitions and track memory, entities, meshes, images, materials and sounds. Separate retained caches from continuing growth.

### Measure one Mac

Use a native Apple silicon shell and Python 3.9 or later in a logged-in desktop session. Start with a trusted source snapshot and record the revision. Close other games and let competing builds finish when possible. Run

```sh
just mac-frames
```

The [frame runner](../../tools/mac_frames.py) checks the asset manifest and builds the locked developer executable. It runs one standard bot on Ochre Flats, Regular, at requested 3×. The game renders to a 1440 × 900 offscreen image with the HUD, default graphics and muted audio. The runner uses a fresh temporary home under `target/frames-*/`, clears inherited developer settings and stops the game after 20 minutes if it fails to exit.

Keep `bot.log` private. Review `report.json` before sharing. It records chip, memory, macOS, compiler, scenario and a digest over the Rust sources, Cargo manifest, lockfile and checked asset manifest. The `shadow_lod_warning` field records whether Bevy logged a missing shadow origin. Check that field before comparing runs. Use separate results for each machine. For a comparison, repeat each case under similar load and check the digest, compiler, outcome and wave range. The bot decides at frame boundaries, so even the same map can produce different battles. Use [replay verification](replay.md#local-fixture-suite) for tick comparisons.

The developer-only `SKARN_FRAMELOG=1` option collects up to 262,144 real frame intervals in memory and prints one JSON array at battle end. Each pair gives the wave at the start of the interval and elapsed nanoseconds. Wave zero covers initial preparation. Waves include the preparation time before the next launch. The runner requires consecutive waves through wave 12. It omits wave zero and wave one as warm-up and also reports waves 10–12 separately. FPS is frame count divided by total elapsed seconds. Percentiles use the nearest rank among individual intervals. The over-budget count includes only intervals strictly longer than 16.7 ms.

This measures game-loop pacing. It excludes visible display presentation and does not measure GPU execution or fixed-tick duration. Test the [packaged player](../operations/releases.md#inspect-the-signed-app) separately on the same Mac. Record the OS, chip and memory, launch outcome, visible stutter and any graphical or audio issues alongside the report.

### Local frame timing rehearsal

An M4 Pro with 64 GiB on macOS 27.3 ran one Ochre Flats battle with rustc 1.100.1. The bot won with 20 Beacon health. The run excluded 441 warm-up frames, including a 19.3-second startup interval. A compiler was active during part of the run and the offscreen renderer warned that it lacked a `ShadowLodOrigin`.

| Waves | Frames | FPS | p50 ms | p95 ms | p99 ms | Worst ms | Over 16.7 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2–12 | 10,329 | 47.38 | 16.577 | 49.254 | 83.411 | 252.645 | 5,125 (49.6%) |
| 10–12 | 2,410 | 34.63 | 25.678 | 58.781 | 96.729 | 228.922 | 1,830 (75.9%) |

A second run after setting the shadow origin explicitly completed all 12 waves without the warning. The bot again won with 20 Beacon health. Waves 2–12 averaged 12.75 FPS with a p95 of 159.727 ms. Waves 10–12 averaged 26.18 FPS with a p95 of 112.946 ms. Of 1,960 late frames, 1,582 exceeded 16.7 ms.

The project builds had finished before the second run. Compiler or linker processes appeared in 29 of 32 samples taken ten seconds apart. Both runs missed the late-wave budget. The load varied too much to attribute the difference to the camera change. Repeat with the machine idle before comparing builds or choosing graphics settings. These results cover neither an M1 nor macOS 13.

## Release evidence

Use one approved screenshot per UI or landscape state. Fix camera, game time and scene inputs. Review differences with tolerance for hardware variation. Verify the three regular maps and Veteran viability with the owner before final tuning.

Run the [three recorded encounters](replay.md#local-fixture-suite) on the release Mac and compare the two playback modes. The [property testing and line coverage guide](coverage.md) explains the measured baseline and planning targets. Review missed behaviour alongside the numbers.
