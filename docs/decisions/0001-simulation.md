# 0001 · Keep Bevy and separate the simulation clock

**Accepted.** Rendering frequency limited weapon throughput and made accelerated balance runs hardware-sensitive. Catching up individual weapon timers would leave movement, delayed spawns and projectile interactions dependent on frame boundaries.

Use Bevy ECS with 60 gameplay ticks per game second. Advance more ticks at higher speed. Under load allow real-time progress to slow. Keep presentation interpolation and quality adjustments independent. With the same simulation version, seeds and actions, the graphical and renderer-free hosts should agree on the local Mac across frame schedules. See the [release target decision](0004-distribution.md#release-target).

The migration keeps gameplay data independent of model joints and separates gameplay random streams from cosmetics. A headless host and the game share systems. A compact action trace stays in memory unless explicitly exported. Separate versions govern simulation, replays and generator output.

**Trade-off.** More ticks increase CPU work, especially in the accelerated bot. Profile before adding spatial indexes, pooling or parallel resolution. Revisit tick rate if benchmark evidence requires it, then measure balance and version any changed rules. See [verification](../development/testing.md).
