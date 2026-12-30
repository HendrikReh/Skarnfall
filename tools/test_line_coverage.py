"""Check coverage aggregation with small LCOV examples."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from line_coverage import BY_FILE, ROOT, TEST_FILES, classify, parse_lcov, render


class CoverageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        src = self.root / "src"
        src.mkdir()
        (src / "game.rs").write_text(
            "pub fn run_actions(\n) {\n    spend();\n}\n"
            "#[test]\nfn check() {\n    spend();\n}\n"
            "fn score() {\n    finish();\n}\n"
            "#[cfg(test)]\nmod tests {\n    fn setup() {}\n}\n"
        )
        self.sample = "SF:src/game.rs\nDA:3,2\nDA:7,3\nDA:10,0\nDA:14,3\nLF:5\nLH:4\nend_of_record\n"

    def test_every_rust_file_is_classified_before_instrumentation(self):
        src = ROOT / "src"
        files = {path.relative_to(src).as_posix() for path in src.rglob("*.rs")}
        self.assertEqual(files, BY_FILE.keys() | TEST_FILES)
        self.assertFalse(BY_FILE.keys() & TEST_FILES)
        self.assertEqual(BY_FILE["motion.rs"], "Scene and effects")
        self.assertIn("motion/tests.rs", TEST_FILES)

    def test_scopes_exclude_tests_and_dependency_macros(self):
        other = "SF:src/properties.rs\nDA:1,20\nend_of_record\nSF:external.rs\nDA:5,1\nend_of_record\n"
        for name in ("audio/headroom.rs", "bugs/encounters.rs", "combat/encounters.rs", "game/regression/transitions.rs", "ui/accessibility.rs"):
            other += f"SF:src/{name}\nDA:9,8\nend_of_record\n"
        records = parse_lcov(other + self.sample, self.root)
        self.assertEqual(records, {"game.rs": {
            3: ("Action validation", 2), 10: ("Run and wave transitions", 0),
        }})

    def test_render_uses_actual_line_counts_and_relative_names(self):
        records = parse_lcov(self.sample, self.root)
        records["fx.rs"] = {1: ("Scene and effects", 3), 2: ("Scene and effects", 4)}
        with patch("line_coverage.BY_FILE", {"game.rs": "", "fx.rs": ""}):
            summary, lcov = render(records)
        self.assertIn("| Total | 3 | 4 | 75.0% |", summary)
        self.assertIn("SF:src/game.rs", lcov)
        self.assertIn("LF:2\nLH:1", lcov)
        self.assertNotIn(str(self.root), lcov)

    def test_missing_or_unrecognized_files_and_bad_lines_fail(self):
        with self.assertRaisesRegex(ValueError, "missing coverage"):
            render(parse_lcov(self.sample, self.root))
        for bad in [self.sample[:-9], self.sample * 2, self.sample.replace("game.rs", "extra.rs"),
                    self.sample.replace("DA:3", "DA:10"), self.sample.replace("DA:3", "DA:600")]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse_lcov(bad, self.root)

    def test_scene_construction_is_separate_from_map_rules(self):
        labels = classify("world.rs", [
            "impl Field {", "}", "pub fn build_level() {", "}", "#[cfg(test)]", "mod tests;",
        ])
        self.assertEqual(labels[0], "Generation and content")
        self.assertEqual(labels[2], "Scene and effects")
        with self.assertRaisesRegex(ValueError, "update coverage mapping"):
            classify("world.rs", ["pub fn renamed() {", "}"])


if __name__ == "__main__":
    unittest.main()
