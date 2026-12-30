"""Offline checks for battle excerpts. Uses synthetic samples, no audio device."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest
import wave

import numpy as np

from mix_audio import Event, FRONT, SR, events, render, report, write


class MixTests(unittest.TestCase):
    def test_reads_real_log_format_without_treating_diagnostics_as_events(self):
        lines = ["BOT wave 1", "SFX 0.500 StrikeFire 1 0.344 1.000\n",
                 "SFX 1.000 voice/brooder_sexton 1 0.680 1.000\n"]
        self.assertEqual(list(events(lines)), [
            Event(SR // 2, "strikefire", 1, 0.344, 1),
            Event(SR, "voice/brooder_sexton", 1, 0.68, 1),
        ])

    def test_rejects_bad_names_and_invalid_resampling_before_decoding(self):
        for name, pitch in [("/outside", "1"), ("voice/../test", "1"), ("rifle", "0"),
                            ("rifle", "nan"), ("rifle", "0.001"), ("rifle", "2 trailing")]:
            with self.subTest(name=name, pitch=pitch), self.assertRaisesRegex(ValueError, "line 2"):
                list(events(["diagnostic", f"SFX 1.000 {name} 1 0.3 {pitch}"]))

    def test_excerpt_matches_full_battle_including_tails_and_loop_phase(self):
        sounds = {
            "rifle_2.ogg": np.array([[0, 1, 2, 1, 0], [1, 2, 1, 0, 0]]),
            "mine_1.ogg": np.ones((2, 3)),
            "front.ogg": np.array([[0, 1, 2], [2, 1, 0]]),
        }
        records = [Event(1, "rifle", 2, 0.3, 0.75), Event(6, "mine", 1, 0.5, 1)]
        a, b, _ = render(records, sounds.__getitem__, 0, 12, compare=True)
        for start in range(9):
            original, trial, _ = render(records, sounds.__getitem__, start, 4, compare=True)
            np.testing.assert_array_equal(original, a[:, start:start + 4])
            np.testing.assert_array_equal(trial, b[:, start:start + 4])
        np.testing.assert_allclose(a[:, 4], np.array([1.75, 0.75]) * 0.3 + FRONT)
        np.testing.assert_allclose(b[:, 7], [0.5 + FRONT * 10 ** (-3 / 20)] * 2)

    def test_new_voice_displaces_the_previous_line_without_cutting_effects(self):
        records = [Event(0, "voice/map_3", 1, 0.4, 1), Event(1, "mine", 2, 0.1, 1),
                   Event(3, "voice/nib", 1, 0.7, 1)]
        sounds = {name: np.ones((2, 6)) for name in ("voice/map_3.ogg", "mine_2.ogg", "voice/nib.ogg")}
        original, trial, counts = render(records, sounds.get, 2, 4, compare=True)
        np.testing.assert_allclose(original[0], [0.5, 0.8, 0.8, 0.8])
        np.testing.assert_array_equal(original, trial)
        self.assertEqual(counts["mine"], 1)

    def test_trial_changes_the_horn_tail_without_boosting_skyfire(self):
        records = [Event(0, "horn", 1, 0.5, 1), Event(3 * SR, "strikefire", 1, 1, 1)]
        sounds = {"horn_1.ogg": np.ones((2, 4 * SR)), "strikefire_1.ogg": np.ones((2, SR))}
        original, trial, _ = render(records, sounds.get, 2 * SR, 2 * SR, compare=True)
        np.testing.assert_allclose(original[0, [0, SR - 1, SR]], [0.5, 0.5, 1.5])
        np.testing.assert_allclose(trial[0, [0, SR - 1, SR]], [0.5, 0, 1])

    def test_comparison_has_one_shared_attenuation_and_a_second_of_silence(self):
        original = np.array([[2.0, 0.2], [-2.0, 0.2]])
        with tempfile.TemporaryDirectory() as folder, contextlib.redirect_stdout(io.StringIO()):
            path = Path(folder) / "comparison.wav"
            write(path, original, original / 2)
            with wave.open(str(path)) as stream:
                self.assertEqual((stream.getnchannels(), stream.getframerate()), (2, SR))
                data = np.frombuffer(stream.readframes(stream.getnframes()), "<i2").reshape(-1, 2)
        self.assertEqual(len(data), SR + 4)
        self.assertFalse(data[2:-2].any())
        np.testing.assert_allclose(data[0] / 32767, [0.8, -0.8], atol=1/32767)
        np.testing.assert_allclose(data[-2] / 32767, [0.4, -0.4], atol=1/32767)

    def test_review_edges_fade_to_zero_without_altering_plain_render(self):
        original = np.full((2, SR), 0.25)
        with tempfile.TemporaryDirectory() as folder, contextlib.redirect_stdout(io.StringIO()):
            path = Path(folder) / "excerpt.wav"
            write(path, original, original)
            with wave.open(str(path)) as stream:
                pair = np.frombuffer(stream.readframes(3 * SR), "<i2").reshape(-1, 2)
            write(path, original, None)
            with wave.open(str(path)) as stream:
                raw = np.frombuffer(stream.readframes(SR), "<i2").reshape(-1, 2)
        self.assertFalse(pair[[0, SR - 1, 2 * SR, -1]].any())
        np.testing.assert_array_equal(pair[:SR], pair[2 * SR:])
        np.testing.assert_array_equal(raw, np.full_like(raw, 8191))
        np.testing.assert_array_equal(pair[SR // 2], raw[SR // 2])

    def test_silence_and_no_front_track(self):
        original, trial, _ = render([], {}.get, 0, 4)
        self.assertIsNone(trial)
        with np.errstate(all="raise"), contextlib.redirect_stdout(io.StringIO()) as text:
            report("Empty", original)
        self.assertIn("peak 0.000", text.getvalue())


if __name__ == "__main__":
    unittest.main()
