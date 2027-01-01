# Simulation and combat

## Follow a frame

1. Before the fixed loop, keyboard, mouse, accessibility and developer input produce actions. The menu, selection, build and run systems read the same messages. Each owns a distinct set of operations. Core carries out the [build](../../crates/core/src/build.rs) and [run](../../crates/core/src/run.rs) orders. The [game](../../src/game.rs) handles menus, settings and the selection, replaces the level and sets the pace of virtual time.
2. Bevy runs zero or more 60 Hz ticks. Each tick advances wave flow, movement, creature abilities, barricades, weapon fire, projectiles, Skyfire, hit resolution, death and removal of the dead in order. Then the game plays the requested effects, poses towers and falling bodies and keeps results. A paused or lost run skips the whole tick.
3. After the last tick, everything combat moves is drawn between its last two positions. [Drawing between ticks](#drawing-between-ticks) explains the rules.
4. Per-frame systems animate models, update the camera, play effects and speech, persist changes and refresh the HUD. Speech uses real seconds so fast-forward keeps the words intelligible.

At 3× on a 30 FPS display, a frame typically spans six gameplay ticks. An overclocked Frostline needs 12.8 attacks per game second. The old once-per-frame loop allowed at most ten in this case. [The timing scenario](../../crates/core/src/regression.rs) holds an enemy at the entrance and compares actual damage over the same simulated interval.

## Drawing between ticks

A display rarely shows a frame exactly when a tick ends. At 120 Hz every second frame has no tick at all. [motion](../../src/motion.rs) therefore keeps the last two transforms of every moving part and draws the point between them that matches the time left over in the fixed clock. The picture is up to one tick, or 17 ms, behind the simulation.

- `record` runs last in `Tick::Show`, at the end of a tick, and stores the transform.
- `blend` runs after the tick loop and writes the drawn transform. It holds the last picture while the run is paused or lost.
- `restore` runs in `PreUpdate` of the next frame and puts the simulated transform back. Input, the bot and the ticks never read a drawn position.

The game makes creatures, towers, shells and missiles require the `Motion` component. The rig adds it to the joints that turn with a tower. The Skyfire column requires it too. Add it to anything else a tick moves. Per-frame systems that read `Bug.dist` or the gait to pose a model must use `Bug::drawn`. The Sexton's breach effects compare its drawn position in two successive frames, so each breach plays once at every display speed.

A bend consists of short straight pieces. Using each piece's heading to draw a creature beside the centre line would snap it sideways at every joint. During `blend`, [`draw_offset`](../../src/motion.rs) takes the heading from a quarter unit behind the drawn distance to a quarter unit ahead. It places the creature on its side of the road or flight path and keeps the blended height. The Sexton keeps its separate exposed-body position. Combat and replays still use the original segment heading and position.

The [motion tests](../../src/motion/tests.rs) check drawn positions at 60, 120 and 144 Hz, 30 FPS and an uneven pace. They follow two Nibs through opposite turns in The Undercroft and check the position restored before each tick.

## Invariants worth testing

**A spawn is a promise.** Bevy queues structural changes. A wave can clear only when the queue and live enemy query are both empty on entry to the fighting tick. The last spawn therefore receives an opportunity to enter the world. Check the delayed Sexton in Ochre Flats wave five.

**A sale takes effect immediately.** The field maps each cell to its current tower. After a sale the entity may still exist until deferred commands run. Any further action must match the current owner of that cell.

**A hit has one owner.** The hit processor checks target eligibility and resistance, applies slow and damage, and credits the source. Reaping grants the bounty and handles offspring. A buried Sexton can be hit by mines. Check the exposed body when evaluating wire.

**A result belongs to a completed wave.** Run.wave counts launches. A loss during wave 16 normally means 15 waves held. Marks are awarded on the authored win. The endless record advances only after clearing an additional wave.

**A level owns its scene.** The loader takes the last valid load request, retires old `Level` roots and their descendants, clears the selection and replaces the field, relief and run. The profile survives. A retry restarts the map's spawn sequence and resumes virtual time after defeat. The [transition tests](../../src/game/regression/transitions.rs) exercise this boundary through the pre-tick schedule.

## Randomness and ties

A new run seeds the spawn sequence from the authored map seed. Each Skyhook Battery has a separate launch sequence keyed by map seed and cell. Rebuilding at the same cell restarts that sequence. Particles, sound variation and dying animations can draw freely without advancing either gameplay stream. These sequences depend on the locked random library and simulation version.

Every enemy gets a run-local order when it enters the world, including offspring. A tied aim score, lightning distance, mine trigger or bot Skyfire choice favours the earlier spawn. Equal barricade grips use distance and then cell coordinates. The bot uses cell coordinates for equally priced upgrades. Tests vary the order of enemy insertion, allocate extra entities and consume random values between ticks.

## Scene-independent combat

Field construction determines the position of blocking rocks. Drawing the scene uses those positions and continues the original scenery random sequence. A renderer-free map therefore offers the same building cells. The height of the ground also comes from the [field](../../crates/core/src/field.rs), because creatures climb and shells land on it. The relief that the game draws adds the detail.

Tower orientation advances on fixed ticks, including before model joints are available. The rig follows that orientation when it loads. Mines use the six authored offsets. Shells, missiles and lance penetration use logical launch points. Other visual effects can still follow model muzzles. Update [the logical geometry](../../crates/core/src/combat/aiming.rs) alongside model edits that intentionally change firing positions. Towers resolve in cell order to keep competing hits independent of rig attachment.

## Replay contract

For a fixed simulation version, seed, content, initial state and tick-indexed legal actions, compare state at the same tick. Include the spawn queue, RNG state, cooldowns, active effects, tower identities, creature health and position, rewards and phase. Use stable IDs and a canonical ordering. Exclude audio, lighting, particles, window state and raw ECS handles.

The fixed step addresses timing. It does not by itself establish cross-Mac determinism. The seed tests cover spawn values, target choice and launch velocity. The [scripted encounter](../development/testing.md) compares five frame schedules. The [development recorder](../development/replay.md) captures actual input batches and compares selected battle state after each tick in the game and in the simulator. It samples the next value of each gameplay random stream. It does not serialize the entire generator state. Use the [local fixture suite](../development/replay.md#local-fixture-suite) for release acceptance. Only claim portability for configurations tested separately.
