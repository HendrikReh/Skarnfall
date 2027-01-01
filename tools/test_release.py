"""Regression checks for the local release boundary."""
import contextlib
import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from check_assets import check, hashes
from notices import REGISTRY, notices, player_graph, player_notices, reviewed_inputs
from release import archive, check_macos_minimum, scan, source_files, verify_bundle


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.icon = self.root / "tools/icon.png"
        self.icon.parent.mkdir()
        self.icon.write_bytes(b"\x89PNG\r\n\x1a\nicon")
        self.asset = self.root / "assets/models/beacon.glb"
        self.asset.parent.mkdir(parents=True)
        self.asset.write_bytes(b"glTFbeacon")
        self.manifest = self.root / "tools/assets.sha256"
        self.manifest.write_text("".join(f"{h}  {p}\n" for p, h in hashes(self.root).items()))

    def test_asset_checks_reject_changes_additions_and_deletions(self):
        with contextlib.redirect_stdout(io.StringIO()):
            check(self.root, self.manifest)
        self.icon.write_bytes(self.icon.read_bytes() + b"changed")
        with self.assertRaisesRegex(ValueError, "icon.png"):
            check(self.root, self.manifest)
        self.asset.unlink()
        with self.assertRaisesRegex(ValueError, "beacon.glb"):
            check(self.root, self.manifest)
        self.asset.with_name("weights.pt").write_bytes(b"private")
        with self.assertRaisesRegex(ValueError, "weights.pt"):
            check(self.root, self.manifest)

    def test_asset_links_are_not_followed(self):
        (self.asset.parent / "other.glb").symlink_to(self.asset)
        with self.assertRaisesRegex(ValueError, "link"):
            check(self.root, self.manifest)

    def test_invalid_or_duplicate_manifest(self):
        good = self.manifest.read_text()
        for bad in [good + good, "xyz  tools/icon.png\n"]:
            self.manifest.write_text(bad)
            with self.assertRaisesRegex(ValueError, "invalid asset manifest"):
                check(self.root, self.manifest)

    def test_scan_checks_binary_content_without_echoing_private_data(self):
        for marker in [b"/" + b"Users" + b"/", b"/" + b"Volumes" + b"/",
                       b"star" + b"ship troopers", b"-----BEGIN " + b"PRIVATE KEY-----"]:
            with self.assertRaises(ValueError) as error:
                scan("exe", b"\x00\xff" + marker + b"secret")
            self.assertNotIn("secret", str(error.exception))

    def test_player_executable_must_support_the_advertised_macos_minimum(self):
        info = "    platform MACOS\n       minos 11.0\n         sdk 27.3\n"
        for version in ("11.0", "13.0", "13.0.0"):
            with contextlib.redirect_stdout(io.StringIO()):
                check_macos_minimum("13.0", info.replace("11.0", version))
        for version in ("13.0.1", "13.1", "14.0", "13.0x", "13"):
            with self.assertRaises(ValueError):
                check_macos_minimum("13.0", info.replace("11.0", version))
        for bad in ("", info + info, info.replace("MACOS", "IOS"), "sdk 13.0"):
            with self.assertRaises(ValueError):
                check_macos_minimum("13.0", bad)
        for declared in (None, "14.0", "11.0", 13):
            with self.assertRaises(ValueError):
                check_macos_minimum(declared, info)

    def test_untracked_files_prevent_candidate_creation(self):
        with patch("release.subprocess.check_output", return_value=b"?? unreviewed\n"):
            with self.assertRaisesRegex(ValueError, "clean checkout"):
                source_files(False)

    def test_unexpected_bundle_file_fails_before_signature_check(self):
        with patch("release.check", return_value={}):
            with self.assertRaisesRegex(ValueError, "unexpected or missing bundle files"):
                verify_bundle(self.root)

    def test_player_inventory_excludes_test_only_subtrees(self):
        def node(name, *deps):
            return {"id": name, "deps": [
                {"pkg": dest, "dep_kinds": [{"kind": kind} for kind in kinds]}
                for dest, *kinds in deps
            ]}

        nodes = [
            node("game", ("tests", "dev"), ("compiler", "build"), ("engine", None), ("rules", None)),
            node("tests", ("shrinker", None), ("common", None)),
            node("compiler", ("common", "dev", None)),
            node("engine"), node("common"), node("shrinker"),
            node("rules", ("dice", None), ("shrinker", "dev")), node("dice"),
            node("simulator", ("rules", None), ("terminal", None)), node("terminal"),
        ]
        graph = {"resolve": {"root": "game", "nodes": nodes},
                 "workspace_members": ["game", "rules", "simulator"]}
        self.assertEqual(player_graph(graph), {"compiler", "common", "engine", "dice"})

    def test_nested_notice_does_not_cover_parent(self):
        info = {"name": "example", "version": "1.0", "license": "MIT",
                "manifest_path": str(self.root / "Cargo.toml"),
                "source": "registry+https://github.com/rust-lang/crates.io-index"}
        (self.asset.parent / "LICENSE").write_text("Example notice")
        (self.asset.parent / "FiraMono-LICENSE").write_text("Font licence")
        (self.root / "AUTHORS").write_text("Credits")
        (self.root / "license.rs").write_text("Rust code")
        body, missing = notices([info])
        self.assertIn(b"assets/models/LICENSE", body)
        self.assertIn(b"Font licence", body)
        self.assertIn(b"Credits", body)
        self.assertNotIn(b"Rust code", body)
        self.assertEqual(missing, ["example 1.0"])
        (self.root / "LICENSE").write_text("Example notice")
        body, missing = notices([info])
        self.assertEqual(missing, [])
        self.assertEqual(body.count(b"Example notice"), 1)
        with self.assertRaisesRegex(ValueError, "source review"):
            notices([dict(info, source=None)])

    def test_zip_contains_only_selected_files_and_preserves_execute_bit(self):
        path = self.root / "local.zip"
        self.asset.chmod(0o755)
        with contextlib.redirect_stdout(io.StringIO()):
            archive(path, {"included": self.asset})
        with zipfile.ZipFile(path) as output:
            self.assertEqual(output.namelist(), ["included"])
            self.assertEqual(output.read("included"), self.asset.read_bytes())
            self.assertTrue(output.getinfo("included").external_attr >> 16 & 0o100)


class NoticeReviewTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.crate = self.root / "crate"
        self.crate.mkdir()
        self.info = {"name": "example", "version": "1.0", "license": "MIT", "source": REGISTRY,
                     "repository": "http://github.com/example/crate.git",
                     "manifest_path": str(self.crate / "Cargo.toml")}
        self.vcs = self.crate / ".cargo_vcs_info.json"
        self.vcs.write_text(json.dumps({"git": {"sha1": "a" * 40}}))
        self.text = self.root / "grant.txt"
        self.text.write_bytes(b"Example grant")
        self.entry = {"repository": "https://github.com/example/crate", "revision": "a" * 40,
                      "crates": {"example 1.0": "MIT"}, "files": {"LICENSE": self.text.name}}
        self.catalog = {"inventory_sha256": "0" * 64, "reviews": [self.entry],
                        "texts": {self.text.name: hashlib.sha256(self.text.read_bytes()).hexdigest()}}
        self.manifest = self.root / "review.json"
        self.manifest.write_text(json.dumps(self.catalog))

    def test_checked_in_catalog_is_self_contained(self):
        index, bodies, _ = reviewed_inputs()
        self.assertTrue(index and bodies)

    def test_review_matches_only_the_published_revision_and_terms(self):
        index, bodies, _ = reviewed_inputs(self.root)
        body, missing = notices([self.info], index, bodies)
        self.assertFalse(missing)
        self.assertIn(b"https://github.com/example/crate/blob/" + b"a" * 40 + b"/LICENSE", body)
        self.assertIn(b"Example grant", body)
        for change in ({"repository": None}, {"license": "ISC"}, {"repository": "https://gitlab.com/a/b"}):
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, "mismatch"):
                notices([dict(self.info, **change)], index, bodies)
        with self.assertRaisesRegex(ValueError, "stale"):
            notices([dict(self.info, version="1.1")], index, bodies)
        for git in ({"sha1": "b" * 40}, {"sha1": "a" * 40, "dirty": True}):
            self.vcs.write_text(json.dumps({"git": git}))
            with self.assertRaisesRegex(ValueError, "mismatch"):
                notices([self.info], index, bodies)
        self.vcs.unlink()
        with self.assertRaisesRegex(ValueError, "missing revision"):
            notices([self.info], index, bodies)

    def test_supplement_never_replaces_primary_notice(self):
        self.entry.update(supplement=True, repository="https://gitlab.com/example/crate")
        self.manifest.write_text(json.dumps(self.catalog))
        index, bodies, _ = reviewed_inputs(self.root)
        info = dict(self.info, repository=self.entry["repository"])
        body, missing = notices([info], index, bodies)
        self.assertIn(b"https://gitlab.com/example/crate/-/blob/", body)
        self.assertEqual(missing, ["example 1.0"])

    def test_catalog_rejects_changed_or_linked_text(self):
        self.text.write_bytes(b"Changed")
        with self.assertRaisesRegex(ValueError, "hash mismatch"):
            reviewed_inputs(self.root)
        self.text.unlink()
        self.text.symlink_to(self.manifest)
        with self.assertRaisesRegex(ValueError, "linked notice"):
            reviewed_inputs(self.root)

    def test_catalog_rejects_duplicates_and_unsafe_paths(self):
        for catalog, reason in [
            (dict(self.catalog, reviews=[self.entry, self.entry]), "duplicate review"),
            (dict(self.catalog, texts={"../grant.txt": "0" * 64}), "invalid notice name"),
            (dict(self.catalog, inventory_sha256=""), "invalid notice catalog"),
        ]:
            self.manifest.write_text(json.dumps(catalog))
            with self.assertRaisesRegex(ValueError, reason):
                reviewed_inputs(self.root)
        self.manifest.write_text('{"texts": {}, "texts": {}}')
        with self.assertRaisesRegex(ValueError, "duplicate notice key"):
            reviewed_inputs(self.root)

    def test_strict_check_requires_complete_and_unchanged_inventory(self):
        with patch("notices.inventory", return_value=[self.info]), \
                patch("notices.reviewed_inputs", return_value=({}, {}, "0" * 64)) as inputs, \
                contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(ValueError, "missing upstream"):
                player_notices(strict=True)
            primary = self.crate / "LICENSE"
            primary.write_text("Original")
            body, _ = player_notices()
            inputs.return_value = ({}, {}, hashlib.sha256(body).hexdigest())
            self.assertEqual(player_notices(strict=True), (body, []))
            primary.write_text("Different")
            with self.assertRaisesRegex(ValueError, "changed since review"):
                player_notices(strict=True)


if __name__ == "__main__":
    unittest.main()
