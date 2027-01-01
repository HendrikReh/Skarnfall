# Skarnfall: Hold the Beacon

**[Project page](https://hendrikreh.github.io/Skarnfall/)** · **[Player’s guide](https://hendrikreh.github.io/Skarnfall/guide.html)** · **[Help](https://hendrikreh.github.io/Skarnfall/help.html)** · **[What’s new](https://github.com/HendrikReh/Skarnfall/releases)**

A 3D tower defence game for Apple silicon Macs, written in Rust with [Bevy](https://bevy.org) 0.20.

The Skarn grow crystal ore on their backs and cannot leave a light alone. You run the garrison around a lighthouse, on
whatever budget the Compact had left over. Nine towers, eight kinds of creature, three maps with 41 waves, and endless
waves after that.

![The Undercroft: a Cathedral, a huge creature with glowing crystals, walks towards the towers](docs/screenshots/undercroft.png)

| Ochre Flats | Pale Shelf |
| --- | --- |
| ![One road between layered cliffs in an orange desert; a Sexton, a huge worm, crawls behind an armoured Bulwark](docs/screenshots/ochre-flats.png) | ![Two roads across a blue ice field, with Sextons diving and surfacing on one and two armoured Bulwarks on the other](docs/screenshots/pale-shelf.png) |
| **Menu** | **Tower panel** |
| ![Main menu with three maps, difficulty, volume and an overview of the creatures](docs/screenshots/menu.png) | ![A selected tower with its range, damage, target, upgrade and selling price](docs/screenshots/tower-panel.png) |

Every model comes from a Blender script, every sound effect and both music tracks are synthesized. The announcer was recorded
with the open speech model [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M). The game plays offline, has no account and
sends nothing.

## Install

There is no ready-made download. You need a Mac with Apple silicon, Apple’s command line tools
(`xcode-select --install`) and Rust 1.97.1 or newer from [rustup.rs](https://rustup.rs). Packaging uses Python 3.9 or newer with its standard library. Blender is only needed to change
the models or sounds.

```bash
git clone https://github.com/HendrikReh/Skarnfall.git
cd Skarnfall
./tools/package.sh
open dist/Skarnfall.app
```

The first build compiles the Bevy engine and takes several minutes. Move `dist/Skarnfall.app` to your applications if you
want to keep it. The app is signed for the Mac that built it, not notarized by Apple.

Developed and tested on macOS 27.3 with an M4 Pro.

## Play

| Input | Does |
| --- | --- |
| 1 to 9, or the build bar | Choose a tower; click to place it, Shift-click to place several. Minefields and Barricades go on the road, everything else beside it |
| Click a tower | Select it: U upgrades, T changes the target, X sells |
| Q | Skyfire, a strike from orbit that you aim |
| E | Overclock, every tower fires faster for 9 seconds |
| N / F / Space | Next wave / game speed / pause |
| W A S D or arrows, scroll or pinch, right-drag | Move, zoom, turn |

Hold a map to unlock the next one. An untouched Beacon earns all three marks, on each of the three difficulties. After a win
you can keep going into endless waves and try to beat your record. Towers, creatures, difficulty and advice are in the
[player’s guide](https://hendrikreh.github.io/Skarnfall/guide.html).

The main menu and pause screen have separate Music, Effects and Voice controls. Captions stay visible when Voice is off.
Turn on **Reduce motion** to stop the menu battle, camera drift, shake, easing and the sweeping Beacon light. You can still
move the camera and play at the chosen speed. Tower placement, tower selection and Skyfire targeting need a pointer.
See [accessibility and controls](docs/development/accessibility.md) for tested inputs and limitations.

Progress and preferences live in `~/Library/Application Support/Skarnfall/`. The game imports existing
`progress.txt` files and keeps the originals. See [save recovery](docs/architecture/persistence.md) for details.

Something does not work, or you have an idea? Open an [issue](https://github.com/HendrikReh/Skarnfall/issues). **About** in the
main menu has a button that copies the version, your macOS version and your graphics chip for it.

## Change things

Read the [engineering guide](docs/README.md), [contribution workflow](CONTRIBUTING.md),
[privacy policy](SECURITY.md) and [changelog](CHANGELOG.md).

| Path | What |
| --- | --- |
| `crates/core/src/data.rs` | Every tower, creature, map, wave, announcement and joke. Waves are written like `nib*12@0.5+3/1`: 12 nibs, 0.5 s apart, after 3 s, on the second road (roads count from 0) |
| `crates/core/` | The rules: orders, waves, roads, weapons, creatures and the fixed tick. It knows no window, model or sound |
| `crates/sim/` | Follows a recorded battle without a window |
| `src/combat.rs`, `src/bugs.rs` | How towers, weapons and creatures look and move |
| `src/motion.rs` | Draws what combat moves evenly at any refresh rate |
| `src/land.rs` | Hills, cliffs, table mountains, basins and what drifts through the air |
| `src/world.rs` | Terrain, scenery, light, camera |
| `src/audio.rs`, `src/voice.rs` | Sounds and music, and the announcer |
| `src/ui.rs` | Menu and controls on screen |
| `src/garrison.rs`, `src/dev.rs` | Menu garrison, test bot, screenshots and films |
| `tools/build_models.py` | Models |
| `tools/render_icons.py` | Interface icons and the app icon |
| `tools/build_audio.py` | Sounds, the distant front and music (needs ffmpeg) |
| `tools/build_voice.py` | The announcer’s recordings (needs Python 3.12, Kokoro and ffmpeg) |
| `tools/mix_audio.py` | Mixes a logged battle to one file, to check the sound without playing (needs numpy and ffmpeg) |
| `pages/` | Project page, player’s guide and help. A push to `main` that changes them publishes them |
| `.beads/issues.jsonl` | Curated public task history. Local work uses Beads. `bd bootstrap` loads it into [Beads](https://github.com/gastownhall/beads) |

`cargo run --release` starts the game from the source. The three scripts for models, icons and audio run inside Blender 5.3:

```bash
Blender -b --factory-startup -P tools/build_models.py -- assets/models
Blender -b --factory-startup -P tools/render_icons.py -- assets/icons tools/icon.png
Blender -b --factory-startup -P tools/build_audio.py -- assets/audio
```

Add names to rebuild only some of them, for example `-- assets/models sexton tower_mines`.

The announcer’s words are in `LINES` in `crates/core/src/data.rs`, because the game also shows them on screen. After changing them, record
them again with a Python that has Kokoro. What else it needs is at the top of the script:

```bash
python tools/build_voice.py <model folder> assets/audio/voice
```

## Test

```bash
cargo test --workspace --locked --release
```

The tests cover the rules, the save file, the announcer’s recordings and the numbers in the player’s guide, so a changed
tower also needs a changed guide. `tools/balance.sh` lets a bot play all nine combinations of map and difficulty and prints how each one ended.

The bot can also take pictures without opening a window. This plays the second map on Regular at four times the speed and
saves two pictures to `shots/`:

```bash
SKARN_BOT=1:1:4 SKARN_SHOTS=30,60 cargo run --release
```

Source builds include the `developer` feature. The [Mac package](tools/package.sh) disables it.
See [capture and test profiles](docs/development/testing.md) and the option list in [src/dev.rs](src/dev.rs).

## Licence

© 2026 Hendrik Reh. The source is public, and the game is free for noncommercial use under the
[PolyForm Noncommercial License 1.0.0](LICENSE.md). You may play it, read it, change it and share it, with or without your
changes, as long as nobody makes money with it. Pass the licence and its "Required Notice" line on with every copy. This
covers everything in this repository: code, models, pictures, sounds, music, recordings and texts.

The speech model behind the announcer, [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) by hexgrad, is licensed under
Apache 2.0. The model itself is not part of this repository or the game, only the recordings made with it are.

Bevy and the other libraries the build downloads have their own licences. The files `AGENTS.md` and `CLAUDE.md` and the
folders `.agents`, `.beads`, `.claude`, `.codex` and `.cursor` come from the issue tracker
[Beads](https://github.com/gastownhall/beads) and are under its MIT licence, apart from the task list `.beads/issues.jsonl`.
