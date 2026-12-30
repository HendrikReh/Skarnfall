# Saving and recovering progress

The player directory is `~/Library/Application Support/Skarnfall/`. Quit the game before restoring or moving files. Make a separate copy of the whole folder first.

| Path | Meaning |
| --- | --- |
| `profile.json` | Schema 1. Best marks and highest completed endless wave per map and difficulty |
| `settings.json` | Schema 1. Selected difficulty, music, effects and voice levels, and the optional `reduce_motion` boolean |
| `backups/profile.json`, `backups/settings.json` | Previous valid document when replacing an existing file |
| `backups/*.damaged` | Damaged primary retained when restoring from a good backup |
| `progress.txt` | Original legacy file retained during import |

A profile row is keyed by a permanent map ID and a permanent difficulty ID. A minimal example is

```json
{
  "schema_version": 1,
  "records": {
    "ochre_flats": {
      "regular": { "marks": 3, "endless_best": 27 }
    }
  }
}
```

A missing record means zero. A mark on any difficulty unlocks the following authored map. Display names may change. Never assign a released ID to different content. Retired entries survive the next write.

## Load and write policy

Each document is handled independently. An existing JSON file takes precedence. A missing or damaged file can recover from its matching backup. A missing file with no backup can import the retained text file. Frozen legacy positions map the first three maps and difficulties to their original identities. Before difficulty-specific marks, all results belong to Conscript. Voice defaults to the old effects level when absent. Reduce motion defaults to off when an older settings file omits the field. Changing only this preference writes the settings document independently of the records.

The storage system compares the observed in-memory state each frame. It writes only changed or pending documents, checks for intervening file changes, flushes a sibling temporary file and renames it into place. A failed operation stays pending for a retry after five real seconds and at orderly application exit. This is a per-file guarantee. Two running copies do not merge results.

## Recovery

- **Backup recovered.** Review the recovered scores. Keep the damaged original if a newer record appears to be missing.
- **File protected.** Check permissions, file type and game version. A newer schema needs a compatible build. Keep the original and restore a known good copy only after closing the application.
- **Write failed.** Check disk space and close other running copies. Keep this session open while fixing a transient error. A changed file on disk requires manual reconciliation.
- **Start over.** Move the entire folder aside, including old text and backups, then launch the game. Removing just one JSON file can trigger recovery.

Use [legacy fixtures](../../tests/fixtures/saves/) for migration tests. Add a fixture for every released schema. Compare loaded gameplay values and inspect both primary and backup after a failure.

## Planned checkpoint

0.5 introduces a single replaceable checkpoint for authored, generated and endless play. Save between-wave choices and the exact pre-launch state, including RNG. Restore interrupted combat at wave start. Confirm replacement and invalidate the checkpoint on defeat. Preserve incompatible originals. Profile migration remains independent of simulation compatibility. See [ADR 0003](../decisions/0003-progress.md).
