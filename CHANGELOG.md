# Skarnfall changes

## Unreleased

### Development

The rules moved into their own package, `skarnfall-core`. The game draws, plays and saves around it. A second program, `skarnfall-sim`, follows recorded battles without a renderer and replaces `SKARN_TRACE=headless`. Battles, saves and balance are unchanged. See [how the game fits together](docs/architecture/overview.md).

## 0.4.0

Towers, creatures, waves and difficulty keep their values from 0.3.2.

### Added

- Reduce motion in the main menu and pause screen stops the menu battle, automatic camera movement, impact shake and Beacon sweep. The game remembers the setting.
- The announcer speaks at key moments. Captions remain visible when the voice is muted.
- Each map remembers marks and the highest completed endless wave on each difficulty. Both bests appear on the end screen.

### Fixed

- Buttons behind an overlay and the hidden wave button no longer accept assistive presses. Volume buttons include the current level in their accessible names. Changing volume, motion or difficulty keeps the same accessibility controls available for repeated presses. The selected difficulty is labelled and decorative icons no longer appear as unnamed images.
- A final creature arriving on an empty road now keeps the wave active.
- Selling a tower twice in one frame pays a single refund. Pausing prevents tower changes, speed changes and combat abilities.
- Routine sounds leave room for alerts during busy battles.
- Playback is about 6 dB quieter across all channels to leave room for overlapping sounds. Music, effects and voice retain their relative levels and saved settings.
- Combat advances in fixed steps so a slow frame can include multiple attacks. Creatures, turrets and projectiles still move evenly on screens of any refresh rate.
- Creatures on the outside of a bend turn smoothly instead of hopping sideways.
- Towers can aim before their model loads. The same logical launch points and blocked cells apply at every display speed.
- Spawn offsets and missile launches use separate seeded sequences. Equally ranked targets favour the earlier spawn.

### Development

Source builds can record a bounded encounter, replay the same actions without a window and report the first differing tick and field. See [replay verification](docs/development/replay.md).
The Mac package omits bot and recording controls. Source captures with `SKARN_SAVE=1` now write to `target/skarnfall-profile` in the working directory. See the [test instructions](docs/development/testing.md).

Generated tests check tower transactions, combat, wave generation and save recovery boundaries. See [property testing and line coverage](docs/development/coverage.md) for repeatable cases and the subsystem report.

Packaging now checks the runtime asset manifest, removes build paths from the player executable and includes [reviewed upstream notices and speech credits](docs/operations/notices.md). The release check rejects missing notices and changes to the reviewed inventory. The [release procedure](docs/operations/releases.md) explains the separate checks for local builds and public downloads.

### Save compatibility

The game imports legacy marks into Conscript when the original difficulty is unknown. Previous unlocks stay available. Settings and records now use separate files with recovery copies. The original text file stays in place. See [save recovery](docs/architecture/persistence.md).

For earlier published versions see [GitHub Releases](https://github.com/HendrikReh/Skarnfall/releases).
