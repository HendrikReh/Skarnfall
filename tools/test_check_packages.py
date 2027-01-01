"""The package check has to notice what it is there for."""
from pathlib import Path
import tempfile
import unittest

from check_packages import outside_world, unwanted


class PackageTests(unittest.TestCase):
    def test_a_renderer_anywhere_in_the_tree_is_found(self):
        tree = "skarnfall-core v0.4.0 (/checkout)\nbevy v0.20.1\nbevy_ecs v0.20.1 (*)\n"
        self.assertEqual(unwanted(tree), [])
        self.assertEqual(unwanted(tree + "bevy_render v0.20.1\nwgpu v29.0.0\n"), ["bevy_render", "wgpu"])

    def test_rules_that_open_files_are_found(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "regression").mkdir()
            for name, text in {
                "bugs.rs": "use std::time::Duration;\n",
                "data.rs": 'let maps = std::fs::read("maps");\n',
                "run.rs": "use std::{env, time::Duration};\n",
                "regression/trace.rs": 'std::env::var_os("SKARN_PRINT_TRACE");\n',
            }.items():
                (root / name).write_text(text)
            self.assertEqual(outside_world(root), ["data.rs", "run.rs"])


if __name__ == "__main__":
    unittest.main()
