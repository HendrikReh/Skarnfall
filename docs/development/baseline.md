# Combat balance before and after the timing changes

Compare the [fixed-step results](#fixed-step-results) with the original survey below. Each survey covers all three maps at all three difficulties twice.

## Original survey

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

The Undercroft on Regular reached the last wave in both trials. Earlier observations of a loss on wave 11 describe another run.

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

See the [gameplay scenarios](../../crates/core/src/regression.rs) and [sound capacity check](../../src/audio.rs). To compare later builds use `just balance 2` and retain the output locally with the build identity. The [report reader](../../tools/balance_report.py) checks for missing or mismatched results before writing a table.

## Fixed-step results

The bot won six of nine games in each sweep. Every map and difficulty kept its original win or loss. All six Conscript games ended with a full Beacon, up from three in the original survey. Both Veteran runs on The Undercroft reached wave 15, where the original pair reached waves 15 and 11. Pale Shelf on Veteran still ended on waves 10 and 12, in reverse order.

On 31 December 2026 both sweeps used the same locked developer release build from `3bb7948` on the [release Mac](../decisions/0004-distribution.md#release-target). The hardware, macOS, compiler, rendering settings, concurrency and requested speed matched the [original conditions](#conditions). The simulation now runs at 60 ticks per game second. The standard bot makes decisions at frame boundaries, so separate games can take different actions. The paired values give sweep order within a build. They do not represent matched action traces.

| Map | Difficulty | Result | Beacon | Marks | Ore earned | Last wave |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Ochre Flats | Conscript | Won / Won | 20 / 20 | 3 / 3 | 2454 / 2454 | 12 / 12 |
| Ochre Flats | Regular | Won / Won | 20 / 20 | 3 / 3 | 2454 / 2454 | 12 / 12 |
| Ochre Flats | Veteran | Won / Won | 13 / 14 | 2 / 2 | 2421 / 2425 | 12 / 12 |
| Pale Shelf | Conscript | Won / Won | 20 / 20 | 3 / 3 | 3737 / 3737 | 14 / 14 |
| Pale Shelf | Regular | Won / Won | 17 / 17 | 2 / 2 | 3710 / 3710 | 14 / 14 |
| Pale Shelf | Veteran | Lost / Lost | 0 / 0 | 0 / 0 | 2498 / 1759 | 12 / 10 |
| The Undercroft | Conscript | Won / Won | 20 / 20 | 3 / 3 | 7536 / 7536 | 15 / 15 |
| The Undercroft | Regular | Lost / Lost | 0 / 0 | 0 / 0 | 6280 / 6280 | 15 / 15 |
| The Undercroft | Veteran | Lost / Lost | 0 / 0 | 0 / 0 | 6259 / 6267 | 15 / 15 |

### Where to play by hand

Play each map once on Regular, then check whether Veteran can be won. Record the wave, Beacon health, placements and ability use when a decision feels dull or unfair. The [wave definitions](../../crates/core/src/data.rs) give the formations. The survey logs show damage between wave starts and at the end of the game. A [follow-up](#what-reached-the-beacon) identified the creatures.

- **The Undercroft.** In all four Regular and Veteran losses, wave 11 took 17 Beacon points. Regular fell from 20 to 3 and Veteran from 19 to 2. Those totals held until defeat on wave 15. Check whether the player can answer a Cathedral on one road and 30 Nibs on the other, then prepare for the two Cathedrals on the final wave.
- **Pale Shelf.** Wave 4 accounted for all three points lost in both Regular wins. Check when the player can cover Veils and Drudges on opposite roads. On Veteran, damage on waves 4, 6 and 7 left just 8 and 5 points going into wave 8. Check whether the player can recover before wave 10.
- **Ochre Flats.** Both Regular wins were perfect. Check whether the opening still calls for meaningful decisions. On Veteran the bot lost one point on wave 6 and another six or five on wave 9.

Two trials per case describe this bot's play. The [owner's assessment](#owner-assessment) decided the 0.4 balance.

### What reached the Beacon

On 31 December 2026 a temporary build of `4ab9f4c` logged every creature that reached the Beacon. It ran six bot games at requested 5×, three at once, with no other source change. The logging is not part of the game. Health is what the creature had left.

| Map | Difficulty | Reached the Beacon |
| --- | --- | --- |
| Ochre Flats | Veteran | Wave 6 one Veil, wave 9 six Nibs |
| Pale Shelf | Regular | Wave 4 three Veils |
| Pale Shelf | Veteran, two runs | Wave 4 five Veils, wave 6 four Drudges, wave 7 a Drudge and two Choristers, wave 10 a Sexton and two Choristers, wave 12 three Nibs |
| The Undercroft | Regular | Wave 11 two Nibs and the Cathedral at 31% health, wave 15 a Cathedral at 17% |
| The Undercroft | Veteran | Wave 6 a Veil, wave 11 two Nibs, a Drudge and the Cathedral at 62% health, wave 15 a Cathedral at 57% |

A Cathedral takes 15 of the 20 Beacon points. In both Undercroft losses it came down the first road. None of the 30 Nibs on the second road got through on wave 11.

### Owner assessment

On 30 and 31 December 2026 the owner played by hand on the [release Mac](../decisions/0004-distribution.md#release-target). All three maps were won on Regular and felt fair, including The Undercroft, where the bot loses. Veteran felt hard but manageable. Ochre Flats was won there with a full Beacon. No Veteran win is recorded for Pale Shelf or The Undercroft, by hand or by the bot.

Waves and difficulty therefore stay unchanged in 0.4.

### Timing and memory after the changes

The columns use the [original definitions](#timing-and-memory). Three games ran together at each difficulty. Use a [separate frame test](testing.md#measure-one-mac) for the single-window budget.

| Map | Difficulty | First interval worst ms | Later worst ms | Peak GiB | Wall s |
| --- | --- | ---: | ---: | ---: | ---: |
| Ochre Flats | Conscript | 2948 / 231 | 155 / 176 | 6.16 / 6.15 | 150.8 / 142.7 |
| Ochre Flats | Regular | 538 / 218 | 90 / 91 | 6.34 / 6.36 | 161.6 / 162.3 |
| Ochre Flats | Veteran | 609 / 5543 | 144 / 139 | 7.07 / 6.64 | 195.3 / 195.0 |
| Pale Shelf | Conscript | 2989 / 235 | 208 / 178 | 6.53 / 6.91 | 210.0 / 199.7 |
| Pale Shelf | Regular | 2164 / 217 | 111 / 99 | 6.94 / 6.92 | 223.6 / 221.4 |
| Pale Shelf | Veteran | 533 / 222 | 118 / 194 | 7.36 / 5.99 | 202.0 / 150.9 |
| The Undercroft | Conscript | 2870 / 226 | 216 / 162 | 7.10 / 7.22 | 252.3 / 239.9 |
| The Undercroft | Regular | 470 / 212 | 159 / 98 | 7.26 / 7.25 | 254.8 / 253.6 |
| The Undercroft | Veteran | 474 / 213 | 182 / 166 | 7.85 / 7.77 | 276.4 / 267.9 |
