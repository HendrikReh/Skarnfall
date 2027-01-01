# Replay verification

Use this check when changing simulation timing, build actions, aiming, model loading or map placement. It exercises a short prefix of a single authored battle. For a full difficulty survey see [testing and profiling](testing.md).

## Record and compare

From the checkout on a Mac with a graphical session, run

```sh
just replay-local
```

This builds the simulator and the developer executable, records the first 720 gameplay ticks of the Regular Ochre Flats bot at requested 3× speed and plays the captured input twice. The first playback uses the [simulator](../../crates/sim/src/main.rs), which has no renderer. The second uses the graphical app with an offscreen camera. The check requires a tower rig in both graphical runs and verifies that the simulator used none. A hidden window still requires the Mac graphics stack.

The verifier prints its private directory under `target/replays/`. It writes a compact `actions.json`, plus `record.log`, `headless.log` and `play.log`. Every invocation gets a fresh directory. Normal play records nothing. The verifier clears inherited developer variables and isolates the home directory. Neither recording nor playback changes player progress.

After building, try a different map or record your own actions.

```sh
python3 tools/replay.py --bot 2:1:5 --ticks 1800
python3 tools/replay.py --interactive --ticks 1800
python3 tools/replay.py --input tests/fixtures/replays/ordnance.json
```

For interactive recording, choose a map in the temporary profile, place a tower and play until recording ends automatically. The clock starts on entering the battle and includes preparation time. Pauses consume no simulation ticks. Finishing the authored battle ends the recording. Keep to one run. Quitting early, replacing the level or returning to the menu interrupts the check. The verifier stops an unresponsive process after ten minutes.

The [ordnance fixture](../../tests/fixtures/replays/ordnance.json) starts The Undercroft with a Skyhook, mortar, mines and wire. It changes aim in a second input batch on tick zero and uses Overclock and Skyfire. With an input file the verifier runs the two playback hosts and compares their results.

## Local fixture suite

For release acceptance, build once on the [release Mac](../decisions/0004-distribution.md#release-target) and compare the graphical and renderer-free hosts there. Record the revision, local changes, chip, macOS and toolchain versions.

```sh
CARGO_TARGET_DIR="$PWD/target" cargo build --release --locked -p skarnfall-sim
CARGO_TARGET_DIR="$PWD/target" cargo build --release --locked --features developer
python3 tools/replay.py --suite
```

The suite replays these Regular encounters with both hosts.

| Fixture | Ticks | What it exercises |
| --- | ---: | --- |
| [Ochre Flats](../../tests/fixtures/replays/ochre_flats.json) | 720 | Recorded bot at requested 3×, three placements and a wave launch |
| [Pale Shelf](../../tests/fixtures/replays/pale_shelf.json) | 1,440 | Recorded bot at requested 5×, two lanes, Overclock and Skyfire |
| [The Undercroft](../../tests/fixtures/replays/ordnance.json) | 540 | Two tick-zero input batches, missiles, shells, mines and wire |

Both hosts must agree on every tick of each fixture. The initial M4 Pro check on macOS 27.3 with rustc 1.100.1 matched all 2,700 ticks locally.

## Compare two Macs

This optional procedure checks portability. Use the same source files, fixtures, assets, build features and lockfile on both Macs. Record both environments and build the developer executable on each. Run the local fixture suite on the first Mac.

Copy the reviewed `ochre_flats/play.log`, `pale_shelf/play.log` and `ordnance/play.log` files from the printed directory, preserving those subdirectories. Only lines beginning with `tick `, `TRACE_RIG ` and `TRACE_INPUT ` are needed. On the second Mac run

```sh
python3 tools/replay.py --reference /path/to/replay-reference
```

This also compares the second Mac’s graphical result with the first Mac’s graphical log. Using the same Mac twice checks repeatability only.

For a separate recording, copy the reviewed action file and reference log to the other Mac. Substitute the directories printed by the tool.

```sh
python3 tools/replay.py --input /path/to/first-mac/actions.json
python3 tools/replay.py --compare /path/to/first-mac/record.log /path/to/second-mac/play.log
```

The comparator rejects incomplete logs and different input tapes before comparing state. A mismatch reports the first zero-based tick and a field path such as `state.bugs.23.hp`. Inspect the matching actions, then the previous tick. Creature keys identify spawn order. Tower keys are grid coordinates. Keep the two matching inputs and the smallest divergent example for diagnosis.

## What the recording means

The [recorder](../../crates/core/src/replay.rs) observes battle messages before their consumers. Placement, upgrade, sale, targeting, wave launch, Skyfire, Overclock and pause operations retain input order. Multiple frames before one tick remain separate batches so deferred world changes take effect between frames. Playback resolves each tower by cell in the receiving world. It uses the same build and run action handlers as play.

The [snapshot](../../crates/core/src/snapshot.rs) includes resources, phase, spawn queue, sampled random draws, enemy health and effects, tower cooldowns and aim, missiles, shells and strikes. The [combat projection](../../crates/core/src/combat/snapshot.rs) replaces transient entity references with cell coordinates and spawn numbers. Presentation, audio, preferences, permanent scores and camera position are excluded. This comparison checks observed fields for the supplied actions. It cannot certify every map, unobserved state or other machines.

## Format and limits

The developer feature of the game accepts `SKARN_TRACE=record` or `play`. The simulator takes `skarnfall-sim replay` and needs no setting. Recording retains input in memory and emits state rows and one final `TRACE_INPUT` record to stdout. Only explicit recording or playback enables this output. Playback consumes a single JSON action file on stdin. The recorder accepts 1–3,600 ticks through `SKARN_TRACE_TICKS` and defaults to 360 when called directly. The Python verifier defaults to 720. A tape may contain at most 4,096 actions and 512 KiB. Invalid configuration exits with code 2. Playback errors and comparison failures exit with code 1.

Version 1 identifies the simulation version, permanent map and difficulty IDs, authored map seed and tick count. Batches must be in nondecreasing tick order. Unknown versions, identities and invalid cell coordinates are rejected. Tower types use snake case, such as `minefield`. Bump the format for incompatible encoding changes and the simulation version for changed game rules. Keep this diagnostic format separate from saves and future resumable checkpoints.
