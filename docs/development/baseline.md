# Before the 0.4 combat changes

On 30 December 2026 the existing bot won six of nine games in each of two sweeps. The same three combinations lost both times. The loss wave on Veteran varied by up to four waves. A single win or loss hides that variation.

## Conditions

The source checkout was at `76dfac5` with the local difficulty-record work still uncommitted. The measurements used a preserved copy of the pre-change release executable. Retain the existing [menu](../screenshots/menu.png) and other screenshots as visual references. This is a working baseline, with no tagged artifact.

The test machine was an Apple M4 Pro with 64 GiB of memory running macOS 27.3. The local Rust toolchain was 1.100.1. Each difficulty ran three offscreen 1440 × 900 games concurrently with default rendering and the standard bot at requested 5× speed. Other builds and graphical checks overlapped some runs. The old simulation advanced once per frame. Gameplay randomness and action timing were uncontrolled.

## Outcomes

Each pair shows the first sweep followed by the second. Last wave means the final wave the bot reported. A loss on wave 15 means 14 completed waves.

| Map | Difficulty | Result | Beacon | Marks | Ore earned | Last wave |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Ochre Flats | Conscript | Won / Won | 20 / 20 | 3 / 3 | 2454 / 2454 | 12 / 12 |
| Ochre Flats | Regular | Won / Won | 20 / 20 | 3 / 3 | 2454 / 2454 | 12 / 12 |
| Ochre Flats | Veteran | Won / Won | 13 / 11 | 2 / 2 | 2386 / 2354 | 12 / 12 |
| Pale Shelf | Conscript | Won / Won | 18 / 19 | 2 / 2 | 3719 / 3728 | 14 / 14 |
| Pale Shelf | Regular | Won / Won | 15 / 17 | 2 / 2 | 3692 / 3710 | 14 / 14 |
| Pale Shelf | Veteran | Lost / Lost | 0 / 0 | 0 / 0 | 1717 / 2430 | 10 / 12 |
| The Undercroft | Conscript | Won / Won | 20 / 19 | 3 / 2 | 7516 / 7532 | 15 / 15 |
| The Undercroft | Regular | Lost / Lost | 0 / 0 | 0 / 0 | 6268 / 6268 | 15 / 15 |
| The Undercroft | Veteran | Lost / Lost | 0 / 0 | 0 / 0 | 6228 / 3246 | 15 / 11 |

The Undercroft on Regular reached the last wave in both trials. Earlier observations of a loss on wave 11 describe another run. Before tuning, repeat these cases after the simulation changes and ask the owner to play all three Regular maps. Check Veteran viability separately.

## Timing and memory

| Map | Difficulty | First interval worst ms | Later worst ms | Peak GiB | Wall s |
| --- | --- | ---: | ---: | ---: | ---: |
| Ochre Flats | Conscript | 12822 / 909 | 206 / 154 | 3.83 / 5.94 | 158.1 / 238.1 |
| Ochre Flats | Regular | 25357 / 1218 | 184 / 158 | 5.94 / 4.12 | 280.4 / 151.4 |
| Ochre Flats | Veteran | 1317 / 30950 | 254 / 519 | 4.24 / 4.23 | 206.3 / 227.2 |
| Pale Shelf | Conscript | 53451 / 1000 | 176 / 190 | 8.08 / 6.63 | 279.7 / 323.6 |
| Pale Shelf | Regular | 852 / 1244 | 183 / 239 | 6.94 / 4.87 | 312.9 / 209.7 |
| Pale Shelf | Veteran | 1300 / 1297 | 289 / 259 | 3.45 / 4.52 | 164.5 / 189.8 |
| The Undercroft | Conscript | 53090 / 921 | 233 / 221 | 8.35 / 6.72 | 313.8 / 361.5 |
| The Undercroft | Regular | 807 / 1330 | 200 / 191 | 6.97 / 5.88 | 345.6 / 241.7 |
| The Undercroft | Veteran | 1432 / 1018 | 260 / 215 | 5.80 / 4.56 | 288.1 / 180.5 |

The first interval includes startup and can contain long stalls. It does not measure time to first playable input. Later worst ms is the maximum reported frame time after that interval. Peak GiB is the per-process peak memory footprint from `/usr/bin/time -l`. Wall s covers the entire process. Neither a worst frame nor a per-wave average gives a percentile.

The data cannot establish the single-window frame budget, GPU memory growth, a base M1 result or a sustained bottleneck. Those need an isolated run, frame and tick distributions, explicit load markers and a repeated level-transition test. See [testing and profiling](testing.md).

## Regression evidence

The original release suite passed 38 tests. Adding four targeted scenarios to that implementation produced the following failures. All four scenarios passed after the fixes.

| Scenario | Observed before the fix | Expected |
| --- | --- | --- |
| Last queued creature on an empty road | Started the next preparation countdown | Keep fighting until the creature is resolved |
| Two sales of the same tower in one frame | 364 ore | 322 ore |
| Commands sent while paused | Changed ore and speed and started both abilities | Preserve the economy and combat state |
| Routine effects at reserved capacity | 57 active effects | 56 active effects |

See the [gameplay scenarios](../../src/game/regression.rs) and [sound capacity check](../../src/audio.rs). To compare later builds use `just balance 2` and retain the output locally with the build identity. The [report reader](../../tools/balance_report.py) checks for missing or mismatched results before writing a table.
