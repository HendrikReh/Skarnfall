"""Regression checks for the public inputs, search index and local artifact."""
import json
from pathlib import Path
import tempfile
import unittest

from build_reference import (
    ASSETS, PAGES, ROOT, TEMPLATE, build, check_text, destination, output, render, validate,
)


class ReferenceTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.guide = self.root / "docs/README.md"
        self.guide.parent.mkdir()
        self.guide.write_text("# Guide\n\n## First section\n\nA searchable phrase.")

    def test_build_uses_only_selected_inputs(self):
        for name in [TEMPLATE, *ASSETS.values()]:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes((ROOT / name).read_bytes())
        for name in PAGES:
            path = self.root / name
            if path != self.guide:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("# Another chapter")
        self.guide.with_name("draft.md").write_text("# Hidden draft")
        (self.root / "pages/index.html").write_text("Private player experiment")
        files = build(self.root)
        self.assertEqual(set(files), {*PAGES.values(), *ASSETS, "sections.js"})
        self.assertNotIn("Hidden draft", "".join(files.values()))
        self.assertNotIn("Private player experiment", "".join(files.values()))
        records = json.loads(files["sections.js"].removeprefix("const sections = ").removesuffix(";\n"))
        self.assertEqual({row["url"].split("#")[0] for row in records}, set(PAGES.values()))
        self.assertTrue(any("searchable phrase" in row["text"] and
                            row["url"] == "index.html#first-section" for row in records))

    def test_rewrites_reviewed_links_and_preserves_code(self):
        (self.root / "SECURITY.md").write_text("# Security")
        (self.root / "src").mkdir()
        (self.root / "src/game.rs").write_text("private sentinel")
        self.guide.write_text(
            "# Guide\n\n[policy](../SECURITY.md#security) and [game](../src/game.rs)\n\n"
            "<script>ignored()</script>\n\n" + chr(96) * 3 + "sh\njust test-local\n" + chr(96) * 3)
        html, sections = render(self.root, "docs/README.md")
        self.assertIn('href="security.html#security"', html)
        self.assertIn("/blob/main/src/game.rs", html)
        self.assertNotIn("private sentinel", html)
        self.assertNotIn("<script>", html)
        self.assertIn("just test-local", sections[0]["text"])

    def test_rejects_unreviewed_paths_links_and_images(self):
        self.guide.with_name("draft.md").write_text("Draft")
        for href in ["draft.md", "../../escape", "//example.org", "file:///tmp/x", "http://example.org"]:
            with self.subTest(href=href), self.assertRaises(ValueError):
                destination(self.root, "docs/README.md", href)
        self.guide.write_text("# Guide\n\n![draft](example.png)")
        with self.assertRaisesRegex(ValueError, "image"):
            render(self.root, "docs/README.md")
        self.guide.unlink()
        self.guide.symlink_to("draft.md")
        with self.assertRaisesRegex(ValueError, "linked input"):
            render(self.root, "docs/README.md")

    def test_reports_private_markers_without_echoing_content(self):
        for value in ["%2FUsers%2F", "/Vol" + "umes/", ".beads/", ".git/config", "file:///tmp/",
                      "owner&#64;example.org", "ghp_" + "x" * 24, "skarnfall-abc.1"]:
            with self.subTest(value=value):
                with self.assertRaises(ValueError) as error:
                    check_text("sections.js", value + " sentinel")
                self.assertNotIn("sentinel", str(error.exception))

    def test_missing_targets_and_duplicate_anchors_fail(self):
        for html in ['<a href="missing.html">', '<a href="#missing">', '<img src="absent.png">',
                     '<h2 id="x"></h2><h2 id="x"></h2>']:
            with self.subTest(html=html), self.assertRaises(ValueError):
                validate({"index.html": html}, [])
        with self.assertRaisesRegex(ValueError, "broken reference"):
            validate({"index.html": "<h1>Title</h1>"}, [{"url": "index.html#missing"}])

    def test_exact_output_check_is_read_only(self):
        folder = self.root / "out"
        files = {"index.html": "guide", "sections.js": "index"}
        output(folder, files)
        output(folder, files, check=True)
        index = folder / "sections.js"
        index.write_text("changed")
        with self.assertRaisesRegex(ValueError, "stale"):
            output(folder, files, check=True)
        self.assertEqual(index.read_text(), "changed")
        index.unlink()
        index.symlink_to(self.guide)
        with self.assertRaisesRegex(ValueError, "unexpected file"):
            output(folder, files)
        index.unlink()
        (folder / "draft.txt").write_text("draft")
        with self.assertRaisesRegex(ValueError, "unexpected file"):
            output(folder, files)


if __name__ == "__main__":
    unittest.main()
