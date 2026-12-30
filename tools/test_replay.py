"""Check that the replay comparison cannot pass on missing evidence."""
import json
from pathlib import Path
import tempfile
import unittest

from replay import compare, read_trace


class ComparisonTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.left = Path(folder.name) / "record.log"
        self.right = Path(folder.name) / "play.log"

    @staticmethod
    def trace(path, health, seed=11):
        with path.open("w") as stream:
            for tick, hp in enumerate(health):
                state = {"run": {}, "bugs": {"23": {"hp": hp}}}
                print("tick", tick, json.dumps(state), file=stream)
            print("TRACE_RIG true", file=stream)
            print("TRACE_INPUT", json.dumps({"seed": seed, "ticks": len(health)}), file=stream)

    def test_equal_totals_do_not_hide_an_earlier_difference(self):
        self.trace(self.left, [40, 35, 20, 0])
        self.trace(self.right, [40, 36, 22, 0])
        with self.assertRaisesRegex(ValueError, r"tick 1: state\.bugs\.23\.hp expected 35, got 36"):
            compare(self.left, self.right)

    def test_incomplete_or_reordered_rows_cannot_pass(self):
        self.trace(self.left, [40, 35])
        original = self.left.read_text()
        for bad in ["", original.split("TRACE_INPUT")[0], original.replace("tick 0", "tick 1"),
                    original.replace('"ticks": 2', '"ticks": 3')]:
            self.right.write_text(bad)
            with self.assertRaises(ValueError):
                read_trace(self.right)

    def test_renderer_free_log_cannot_stand_in_for_graphical_reference(self):
        self.trace(self.left, [40, 35])
        self.trace(self.right, [40, 35])
        self.left.write_text(self.left.read_text().replace("TRACE_RIG true", "TRACE_RIG false"))
        with self.assertRaisesRegex(ValueError, "loaded tower"):
            compare(self.left, self.right, graphical_reference=True)

    def test_the_same_states_from_different_inputs_are_incomparable(self):
        self.trace(self.left, [40, 35])
        self.trace(self.right, [40, 35], seed=29)
        with self.assertRaisesRegex(ValueError, "different inputs"):
            compare(self.left, self.right)


if __name__ == "__main__":
    unittest.main()
