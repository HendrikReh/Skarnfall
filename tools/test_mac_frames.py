"""Checks for the single-battle timing report, without requiring a Mac or GPU."""
import json
import unittest

from mac_frames import analyse, summary

RESULT = "BOT RESULT map 0 Regular: Won beacon 20 stars 3 earned 2454\n"


def footer(samples):
    return "BOT FRAMES " + json.dumps(samples) + "\n"


class FrameTests(unittest.TestCase):
    def test_nearest_rank_and_throughput_use_actual_intervals(self):
        stats = summary(i * 1_000_000 for i in range(1, 101))
        self.assertEqual(stats, {"frames": 100, "seconds": 5.05, "fps": 19.8,
                                 "p50_ms": 50, "p95_ms": 95, "p99_ms": 99, "worst_ms": 100, "over_16_7_ms": 84})
        self.assertEqual(summary([16_700_000, 16_700_001])["over_16_7_ms"], 1)
        self.assertEqual(summary([10_000_000, 30_000_000])["fps"], 50)

    def test_warmup_and_late_waves_are_separate(self):
        samples = [[i, 1_000_000_000 if i < 2 else i * 1_000_000] for i in range(13)]
        data = analyse(["other diagnostics\n", RESULT, footer(samples)])
        self.assertEqual(data["warmup_frames_excluded"], 2)
        self.assertEqual(data["waves_2_12"]["frames"], 11)
        self.assertEqual(data["waves_2_12"]["worst_ms"], 12)
        self.assertEqual(data["waves_10_12"]["frames"], 3)
        self.assertEqual(data["waves_10_12"]["p50_ms"], 11)

    def test_shadow_warning_is_reported_without_copying_private_diagnostics(self):
        rows = [RESULT, footer([[wave, 1000] for wave in range(13)])]
        self.assertFalse(analyse(rows)["shadow_lod_warning"])
        warning = "\x1b[33m WARN\x1b[0m bevy_light: no entity has `ShadowLodOrigin`, private details"
        report = analyse([warning, *rows])
        self.assertTrue(report["shadow_lod_warning"])
        self.assertNotIn("private details", json.dumps(report))

    def test_partial_or_mixed_runs_do_not_produce_results(self):
        samples = [[i, 1000] for i in range(13)]
        good = footer(samples)
        for lines in ([], [RESULT], [good], [good, RESULT], [RESULT, good, good],
                      [RESULT, RESULT, good], [RESULT.replace("Regular", "Veteran"), good],
                      [RESULT.split("beacon")[0], good], [RESULT, footer(samples[1:])],
                      [RESULT, footer(samples[:-1])], [RESULT, footer(samples[:4] + samples[5:])],
                      [RESULT, footer(samples + [[11, 1000]])], [RESULT, footer([])]):
            with self.assertRaises(ValueError):
                analyse(lines)

    def test_reject_invalid_samples(self):
        for sample in ([0], [-1, 1000], ["0", 1000], [0, 0], [0, -1], [True, 123], [0, True],
                       [0, 0.1], [0, 2**64], None):
            with self.assertRaisesRegex(ValueError, "invalid"):
                analyse([RESULT, footer([sample])])


if __name__ == "__main__":
    unittest.main()
