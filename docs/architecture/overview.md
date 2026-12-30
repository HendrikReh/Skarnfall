# How the game fits together

## Current application

The project builds one Rust binary. [main.rs](../../src/main.rs) owns startup, Bevy schedules, the window and application exit. The app looks for assets inside the Mac bundle first and falls back to the source assets during development.

| Owner | State and responsibility |
| --- | --- |
| [game](../../src/game.rs) | The current Run, phases, Action messages, launching waves, level replacement and rewards |
| [build](../../src/build.rs) | Selection, placement, purchases, upgrades, refunds and targeting controls |
| [world](../../src/world.rs) and [land](../../src/land.rs) | Field occupancy, road geometry, flight paths, terrain, lighting and camera |
| [bugs](../../src/bugs.rs) and [combat](../../src/combat.rs) | Movement, abilities, weapons, Hit messages, damage, death and bounties |
| [motion](../../src/motion.rs) | Drawing moving parts between two simulation ticks |
| [rig](../../src/rig.rs) and [fx](../../src/fx.rs) | Named model joints, meshes, short-lived effects and decals |
| [audio](../../src/audio.rs) and [voice](../../src/voice.rs) | Effect capacity, music levels, announcements and captions |
| [ui](../../src/ui.rs) and [about](../../src/about.rs) | UI tree, accessibility requests, report text and menus |
| [save](../../src/save.rs) and [storage](../../src/save/storage.rs) | Best results, unlocks, preferences, migration, recovery and disk writes |
| [aiming](../../src/combat/aiming.rs) | Logical yaw, pitch, launch points and mine geometry |
| [garrison](../../src/garrison.rs) | Shared placement strategy and the menu battle |
| [dev](../../src/dev.rs) | Source builds with the developer feature include offscreen rendering, bot actions, screenshots and recording |

A level transition removes root entities marked `Level`, replaces the field, relief and run, clears selection and requests a UI rebuild. Mark new level-owned roots accordingly. Bevy removes their children. Permanent records live outside the level.

AccessKit identifies buttons by their Bevy entities. The [settings system](../../src/ui/settings.rs) updates the existing controls when the save changes and initializes them on each new UI root. Keep volume, difficulty and motion changes on this path. Replacing the root would invalidate the control between successive assistive presses. Dialog and level changes still rebuild the tree.

## Target dependency direction

```mermaid
flowchart TD
    Game[skarnfall-game] --> Core[skarnfall-core]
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

The workspace split is planned after 0.4. The [replay host](../../src/game/harness.rs) already runs combat without a renderer using placeholder model handles. It still depends on Bevy assets and effects. Bot decisions still occur at frame boundaries and the forecast widget can extend the wave list. The [replay procedure](../development/replay.md) checks identical inputs across hosts during this migration.

## Migration rule

Move one responsibility at a time. Compare an unchanged scenario before and after the move. Keep corrections, changes to difficulty and mechanical moves independently reviewable. The old route can be removed once the new route handles the same scenarios and the graphical game is playable. See [the decision index](../decisions/README.md).
