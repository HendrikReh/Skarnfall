# 0003 · Preserve earned progress across releases

**Accepted.** Earlier saves indexed three maps by position. Separate permanent JSON profiles, JSON settings and a future checkpoint so that an incompatible game in progress cannot invalidate lifetime marks. Use stable IDs and independent schema versions. Keep legacy fixtures and originals. Use atomic replacement, previous good copies and visible failure reporting.

Keep one resumable game. Persist its original challenge identity and first-attempt status. A crash or restart continues that attempt. Defeat or explicit abandonment finalizes it. Later runs are practice. An unfinished daily retains its original date even when a new one becomes available.

**Trade-off.** JSON and backups use more disk space than a small binary file. Human-readable recovery is valuable for local support. Keep old results indefinitely. Resume simulations and replay actions only with compatible rules. Consider binary replay storage only after measuring export size. See [recovery](../architecture/persistence.md).
