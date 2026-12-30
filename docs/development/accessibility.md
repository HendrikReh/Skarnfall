# Accessibility and controls

## Supported interactions

| Context | Controls and behaviour |
| --- | --- |
| Main menu | Unlocked maps, difficulty, audio levels, Reduce motion, About and Quit have labelled buttons. Locked maps have no Play button. |
| About | Close and Copy for a Bug Report are the only active buttons. Enter or Escape dismisses the dialog. |
| Battle | 1–9 select a tower type. N calls a wave, F changes speed, Q arms Skyfire and E starts Overclock. Space pauses or resumes. Escape cancels a selection and otherwise toggles pause. |
| Selected tower | U upgrades, T cycles targeting where supported and X sells. Selling clears the selection. |
| Pause | Resume, Restart, Main menu, the three volume controls and Reduce motion remain available. The covered HUD cannot activate a second Resume control. |
| Results | A win offers Keep going and the next posting where available. A loss offers another attempt. Both offer Main menu. |
| Camera | W A S D or the arrow keys pan. Middle drag also pans. Right drag turns, and scrolling or pinching zooms. |
| Audio | Music, Effects and Voice each have ten steps above mute. The accessible name of each step button includes the current level. The active difficulty includes “selected” in its name. Captions remain available when Voice is zero. |

**Pointer requirements.** Selecting an existing tower, placing a tower and choosing the point for Skyfire require a mouse or trackpad. Shift-click places several towers. Turning and zooming the camera also need a pointing device. The game has no complete keyboard-only path through menus and combat. An assistive button press can select a tower type but cannot choose a map cell.

**Reduce motion** is a saved game preference, off by default. It freezes the menu simulation, stops the camera drifting, removes easing and impact shake, and stops the Beacon sweep. Changing it while paused keeps the battle paused. The player can still pan, turn and zoom. Gameplay movement, combat effects and captions continue during live play. See [settings compatibility](../architecture/persistence.md).

## Verification on Apple silicon

On macOS 27.3 the [UI tests](../../src/ui/accessibility.rs) build the real Bevy widget tree and send AccessKit click requests using entity IDs. They check names, hidden controls, stale requests, focus clearing, pause, independent levels, caption display and camera transforms. The [transition tests](../../src/game/regression/transitions.rs) exercise keyboard input and the fixed simulation. The [settings tests](../../src/save/storage.rs) load older settings and round-trip the motion preference in a temporary directory.

```sh
cargo test --release --locked ui::accessibility
cargo test --release --locked game::regression::transitions
cargo test --release --locked motion_defaults_off
cargo test --release --locked voice::
```

The [capture harness](testing.md#development-profiles-and-captures) can render the menu, About and pause at 1440 × 900. For a reduced-motion run use a fresh working directory, put `settings.json` in `target/skarnfall-profile` under that directory and run the developer binary with `SKARN_SAVE=1`. A minimal muted fixture is

```json
{"schema_version":1,"difficulty":"regular","music":0,"effects":0,"voice":0,"reduce_motion":true}
```

Use `SKARN_SHOTS=6,9` for two views of the menu. For About add `SKARN_UI=about`. For pause use `SKARN_BOT=0:1:1 SKARN_UI=pause SKARN_SHOTS=9`. Use a different `SKARN_TAG` for each run. Allow longer for slow starts.

### Observed results

The M4 Pro run on macOS 27.3 showed the motion control on the menu and pause screen. The menu settings sit on a dark panel to keep the labels readable over the scene. The 1440 × 900 captures showed both motion states, the About dialog and the paused HUD with a caption. In the reduced-motion run, the six-second frame had small shading differences. The nine-second frame and the 15- and 21-second frames from a repeat run were byte-identical. Allow the renderer to settle before comparing captures. After the [capture harness](testing.md#development-profiles-and-captures) began using the gameplay camera explicitly for shadow detail, the warning disappeared. The reduced-motion menu captures at 15 and 21 seconds were byte-identical to the pair taken immediately before the change on the same Mac.

## Native macOS button check

Run this from a trusted checkout in a logged-in Mac desktop session with the Swift toolchain and an Accessibility-authorized terminal. The check fails without that permission. It never prompts for access or toggles VoiceOver.

```sh
just package
just check-accessibility
```

The [Mac check](../../tools/check_accessibility.swift) verifies the package through the recipe, opens a visible player window and addresses only the process it started. Let it finish without interacting with that window. It uses a temporary home with all levels initially at zero, briefly sets Voice to one while paused, then restores zero. It closes the test player and removes the temporary profile on exit.

The check reads button names and sends native `AXPress` actions. It checks which maps are playable in a fresh profile, the selected difficulty, both motion states, About, battle, pause, volume and resume. It rejects exposed icons and extra controls in the dialogs. During settings changes it also checks that the original macOS elements still respond under their updated names.

### Native results on Apple silicon

On an M4 Pro with macOS 27.3, the earlier player invalidated the Voice down button even at zero and exposed eight unnamed images behind About. The updated local 0.3.2 player passed the native check. The original motion button worked in both directions. The original Voice controls reported zero, one and zero again while paused. About exposed only Close and Copy for a Bug Report. VoiceOver was off during this run.

## Manual VoiceOver and audio review

A successful native check does not tell us what VoiceOver speaks, where its cursor moves or how the mix sounds. Use a separate listening session.

With VoiceOver active, navigate the locked and unlocked maps, open About and check that the underlying controls cannot be pressed. Dismiss it and start a battle. Press the same volume button several times and check whether the cursor stays on it and VoiceOver speaks the new level. Check the selected difficulty, both motion states and focus when opening and closing a dialog. Pause, adjust each audio level and verify the other channels by ear. Mute Voice during an announcement and read the caption. Resume, lose and retry, then check the victory screen. Record the Mac model, system version, window size, spoken names, unexpected focus changes and any action requiring sighted assistance. Use the normal player build for listening because capture sessions mute the audio.

## Compare battle sound

Use the [battle mixer](../../tools/mix_audio.py) to compare the same sound events twice. Run the developer build from a trusted checkout. It mutes the live bot, records the effects at Effects 8 and the announcements at Voice 8, and leaves the player profile alone. Keep the log private because it can contain machine information.

```sh
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked --features developer
review=$(mktemp -d "$CARGO_TARGET_DIR/sound.XXXXXXXX")
env -i HOME="$review" PATH="$PATH" SKARN_BOT=2:1:3 SKARN_SOUNDLOG=1 "$CARGO_TARGET_DIR/release/skarnfall" > "$review/battle.log"
grep -E '^SFX .* (Horn|voice/[^ ]+|Breach|Dig|Mine|StrikeFire) ' "$review/battle.log"
just review-mix "$review/battle.log" 35 32
```

Choose the start and duration in real seconds from your log. Timing and pitch vary between sessions. The recipe uses uv, Python 3.12, NumPy and FFmpeg. It runs `just test-mix` and writes `target/audio-review/comparison.wav`. Save a copy before making another pair.

- A uses the logged levels. After one second of silence, B repeats the excerpt with the wave horn fading from 2.1 to 2.8 seconds, rifle and cannon down 2 dB and distant artillery down 3 dB. Speech, mines, the Sexton and Skyfire keep their original gain.
- Both halves share one attenuation and 10 ms fades at the cuts. The reported peaks and percentages above full scale describe the mix before attenuation. The ordinary command without `--compare` keeps the absolute level and clips out-of-range values when writing 16-bit samples.
- The reconstruction aligns the artillery loop with the log clock at full battle intensity. It includes tails from earlier events and stops the previous line when a new one starts. Music, changes in battle intensity, early speech cancellation and the device output path are absent. Confirm the result in normal play with music on.

Listen on Mac speakers and headphones at a consistent comfortable volume. Check whether the first words after the horn are clear, whether continuous fire or artillery gets tiring over a full 32-second loop, and whether Skyfire stands out while mines detonate and a Sexton surfaces. Record device, volume settings, timestamps and preferred changes separately for each cue. The trial affects only the review WAV. Changes to shipped sounds follow the [asset review procedure](../content/authoring.md).

## Measure playback headroom

Run `just headroom-local` for the locked player configuration. The [regression](../../src/audio/headroom.rs) reads the shipped Ogg files through Bevy’s decoder, applies pitch and volume with the same Rodio players and Bevy sinks as the game, and sums stereo samples in Rodio’s mixer. It runs without opening a device. Rodio is already a dependency of Bevy Audio. The direct dependency gives only tests access to the mixer.

The [fixture](../../tests/fixtures/audio/undercroft.txt) contains 85 cues from The Undercroft on Regular at 3×. The first window covers mines, Overclock, blasts, a surfacing Sexton and Skyfire. The second covers the horn, Overclock and a spoken warning. Each row gives the start in milliseconds, clip stem, camera gain and playback speed. Camera gain was recovered from the original three-decimal log by dividing the recorded effect level by 0.8 times its base volume. Speech uses the voice slider directly. The test reapplies the current [effect and track settings](../../src/audio.rs) and [speech levels](../../src/voice.rs).

The log lacks exact frame timing, loop start times and crossfades. The test uses the capture clock for loop phase, full fighting intensity for both continuous tracks and a 60 Hz music volume update. It includes the temporary music reduction from loud effects and speech. The listening comparison above retains its pre-trim cue levels and uses its own playback gain.

The meter counts channel samples outside ±1.0 and checks conversion through CPAL. A 32-bit floating-point output preserves those values. Converting to signed 16-bit audio saturates large peaks. A round-trip error above one quantisation step counts as a lost peak. The test Mac reported 48 kHz stereo float output. Device processing, physical distortion and listening comfort require separate checks.

### Undercroft results

Default levels are Music 6, Effects 8 and Voice 8. Maximum means all three at 10. Peaks below are absolute linear sample values, with 1.0 at full scale. Each pair shows the original peak followed by the peak with the shared playback gain of 0.5.

| Stereo rate | Log window | Default | Maximum |
| --- | --- | --- | --- |
| 44.1 kHz | 69–83 s | 1.463 → 0.732 | 1.847 → 0.923 |
| 44.1 kHz | 114–119 s | 1.060 → 0.530 | 1.323 → 0.662 |
| 48 kHz | 69–83 s | 1.309 → 0.655 | 1.642 → 0.821 |
| 48 kHz | 114–119 s | 1.162 → 0.581 | 1.443 → 0.722 |

Across these eight runs the signed 16-bit conversion lost 5,637 samples before the change and zero afterwards. The loudest overlap occurred around 80.35 seconds. The FFmpeg reconstruction uses different decoding, timing and tracks, so its peak times can differ. Use the player regression for output headroom and the comparison WAV for listening.

The shared gain leaves about 6 dB for overlap and keeps the relative channel levels intact. It applies at playback and when a sink’s volume changes. It lowers quiet sounds too. The regression checks these passages and the volume controls. Other combinations of camera distance, simultaneous sounds and loop phase can still produce higher peaks.
