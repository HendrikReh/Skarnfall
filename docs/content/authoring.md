# Editing game content

The current source of authored rules is [data.rs](../../crates/core/src/data.rs). Typed RON definitions and generated maps are planned. Until the migration is complete, edit the existing tables and verify the corresponding guide and voice tests.

## Towers and creatures

A numerical balance change starts in `TOWERS` or `BUGS`. For a tower, review all three levels, damage per projectile, volley count, rate, targeting, minimum range and upgrade costs. Guide damage is per second. Barricades and Minefields have separate rules. A new mechanic also needs weapon or creature behaviour, HUD text, bot coverage and a test for invalid targets.

Keep model names in sync with [the rig reader](../../src/rig.rs). A renamed muzzle, mine, level or limb can affect gameplay or animation without preventing the asset from loading. Test upgrades, selling, airborne targets and a buried Sexton. Check interaction with Overclock and slowing effects.

## Authored maps

Every `MapDef` needs a permanent ID, title, terrain parameters, starting economy, ordered roads and waves. Keep the legacy import table frozen. Roads consist of axis-aligned segments and end at a common Beacon. Verify legal cells, air routes and worm exposure.

In `nib*12@0.5+3/1`, twelve Nibs enter the second lane at half-second intervals starting three seconds into the wave. Lanes count from zero. Separate simultaneous groups with spaces. Update map descriptions and final-wave announcements when changing the roster.

## Assets

| Output | Generator | Inputs to check |
| --- | --- | --- |
| Models | [build_models.py](../../tools/build_models.py) | Named joints, materials and scale |
| Icons | [render_icons.py](../../tools/render_icons.py) | Model framing, UI and bundle sizes |
| Effects and music | [build_audio.py](../../tools/build_audio.py) | Variants and names in the sound table |
| Speech | [build_voice.py](../../tools/build_voice.py) | LINES keys and recordings, model and voice provenance |

Use the [build commands](../../README.md#change-things) and regenerate only affected assets when possible. Keep required runtime outputs under assets and model weights outside the repository. Record generator, version, source, licence, parameters and output when changing an asset pipeline.

Run the locked release tests. The guide tests compare player tables with rules. The voice tests check announced combinations, numbers in the script and decodability of the recordings. Verify timing, appearance and mix in the actual game.

## Review an asset change

For effects, compare [matched battle excerpts](../development/accessibility.md#compare-battle-sound) before changing playback levels or regenerating recordings.

The [manifest](../../tools/assets.sha256) covers the runtime files and the PNG used to make the app icon. Run `python3 tools/check_assets.py` before packaging. The check compares names, file signatures and SHA-256 digests. It rejects links and unexpected files. Finder metadata is skipped when preparing the app. Rust tests check requested model and icon names, audio variants, looping tracks and spoken lines.

After reviewing new outputs, compare a proposed manifest with the current one.

```sh
mkdir -p target
python3 tools/check_assets.py --print > target/proposed-assets.sha256
diff -u tools/assets.sha256 target/proposed-assets.sha256
```

Check the changed files against the generator table above. Explain the origin, generation settings, tool versions and rights for each new input in the change. Only then replace the reviewed manifest with the proposal and run `just validate`. A matching digest identifies bytes. It cannot establish authorship or redistribution rights.

The existing scripts describe Blender 5.3, the NumPy sound generator and the optional Kokoro workflow. The [speech script](../../tools/build_voice.py) specifies Kokoro v1.0, Heart and Emma, the mix and the script source. The original weights and exact Python dependency versions are absent from this checkout. For a new recording, retain the upstream revision, weight checksums, environment versions and licence review alongside the production record. Keep the weights, Python environment and temporary recordings outside the runtime tree.
