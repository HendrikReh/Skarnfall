# How the game fits together

## Current application

The Cargo workspace has three packages. The game stays at the root of the repository, next to its assets.

| Package | Contents |
| --- | --- |
| [skarnfall-core](../../crates/core/src/lib.rs) | The rules, orders and the fixed tick. No window, renderer, asset, sound or file |
| [skarnfall](../../src/main.rs) | The Mac game. Input, models, interface, sound, saves and developer tools |
| [skarnfall-sim](../../crates/sim/src/main.rs) | A command that follows a recorded battle without a renderer |

Both programs depend on core. They do not depend on each other. [check_packages.py](../../tools/check_packages.py) fails when a renderer, window, asset or audio crate enters the dependency tree of core or the simulator, or when a rule opens a file.

[main.rs](../../src/main.rs) owns startup, Bevy schedules, the window and application exit. The app looks for assets inside the Mac bundle first and falls back to the source assets during development.

### Rules in core

| Owner | State and responsibility |
| --- | --- |
| [run](../../crates/core/src/run.rs) | The current Run, phases, Action messages, launching waves and rewards |
| [build](../../crates/core/src/build.rs) | Placement, purchases, upgrades, refunds and targeting controls |
| [field](../../crates/core/src/field.rs) | Field occupancy, road geometry, flight paths, blocking rocks and the height of the ground |
| [bugs](../../crates/core/src/bugs.rs) and [combat](../../crates/core/src/combat.rs) | Movement, abilities, weapons, Hit messages, damage, death and bounties |
| [aiming](../../crates/core/src/combat/aiming.rs) | Logical yaw, pitch, launch points and mine geometry |
| [data](../../crates/core/src/data.rs) | Every number, map, wave and announcement |
| [garrison](../../crates/core/src/garrison.rs) | Placement strategy of the menu battle and the bot |
| [cues](../../crates/core/src/cues.rs) | What the rules tell a host to show, play, say and keep |
| [replay](../../crates/core/src/replay.rs) and [snapshot](../../crates/core/src/snapshot.rs) | Recorded orders and comparable state, behind the `replay` feature |

### The game around them

| Owner | State and responsibility |
| --- | --- |
| [game](../../src/game.rs) | Models, level replacement, menu orders, keyboard, game speed and handing results to the save |
| [build](../../src/build.rs) | Selection, pointer, placement preview and range |
| [world](../../src/world.rs) and [land](../../src/land.rs) | Terrain, scenery, lighting and camera |
| [bugs](../../src/bugs.rs) and [combat](../../src/combat.rs) | Models and poses of creatures, towers, mines, wire and Skyfire, and health bars |
| [motion](../../src/motion.rs) | Drawing moving parts between two simulation ticks |
| [rig](../../src/rig.rs) and [fx](../../src/fx.rs) | Named model joints, meshes, short-lived effects and decals |
| [audio](../../src/audio.rs) and [voice](../../src/voice.rs) | Effect capacity, music levels, announcements and captions |
| [ui](../../src/ui.rs) and [about](../../src/about.rs) | UI tree, accessibility requests, report text and menus |
| [save](../../src/save.rs) and [storage](../../src/save/storage.rs) | Best results, unlocks, preferences, migration, recovery and disk writes |
| [garrison](../../src/garrison.rs) | Building the towers of the menu battle |
| [dev](../../src/dev.rs) | Source builds with the developer feature include offscreen rendering, bot actions, screenshots and recording |

### How the game attaches

The rules spawn creatures, towers and projectiles without a model. Observers in the game add the scene as soon as one appears. At the end of each tick the `Tick::Show` systems bring models into the position the rules decided on. No rule waits for them or reads what they write.

Core asks for effects, sounds and speech with messages. A shot names its tower and barrel, and the game looks up the muzzle of the loaded model. Orders that were carried out come back as `Done`, which lets go of the selection. `Held` hands over a result, and the game decides whether it is a new best.

A level transition removes root entities marked `Level`, replaces the field, relief and run, clears selection and requests a UI rebuild. Mark new level-owned roots accordingly. Bevy removes their children. Permanent records live outside the level.

AccessKit identifies buttons by their Bevy entities. The [settings system](../../src/ui/settings.rs) updates the existing controls when the save changes and initializes them on each new UI root. Keep volume, difficulty and motion changes on this path. Replacing the root would invalidate the control between successive assistive presses. Dialog and level changes still rebuild the tree.

## Target dependency direction

```mermaid
flowchart TD
    Game[skarnfall] --> Core[skarnfall-core]
    Sim[skarnfall-sim] --> Core
    Authored[Authored RON] --> Validator[Content validation]
    Generator[Versioned generator] --> Validator
    Validator --> Map[Owned runtime map]
    Map --> Core
    Core --> State[Gameplay state and events]
    State --> Visual[Rendering, interface and audio]
    State --> Report[Replay comparison and balance reports]
```

Arrows from game and sim to core are crate dependencies. The remaining arrows show data flow. The simulation owns positions, timing, aiming and logical projectiles. Each host supplies validated actions. The game host owns the filesystem, audio, input devices, presentation and accessibility. The simulation runner supplies scripted or bot input and produces local reports.

Still open. The [simulator](../../crates/sim/src/main.rs) replays recorded battles and has no bot of its own. Bot decisions occur at frame boundaries and the forecast widget can extend the wave list. The effect messages describe pictures rather than gameplay events. The [replay procedure](../development/replay.md) checks identical inputs across hosts during this migration. [Decision 0005](../decisions/0005-packages.md) explains where the boundaries lie.

## Migration rule

Move one responsibility at a time. Compare an unchanged scenario before and after the move. Keep corrections, changes to difficulty and mechanical moves independently reviewable. The old route can be removed once the new route handles the same scenarios and the graphical game is playable. See [the decision index](../decisions/README.md).
