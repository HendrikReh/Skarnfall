"""Prepare and inspect local Skarnfall release artifacts. Never publish them."""
import argparse
import hashlib
from pathlib import Path
import plistlib
import re
import shutil
import stat
import subprocess
import tempfile
import zipfile

from check_assets import ROOT, check, files
from notices import player_notices, reviewed_inputs

DIST = ROOT / "dist"
APP = DIST / "Skarnfall.app"
EXE = "Contents/MacOS/Skarnfall"
RES = "Contents/Resources/"
SOURCE_FILES = {
    "Cargo.toml", "Cargo.lock", "README.md", "CHANGELOG.md", "SECURITY.md",
    "CONTRIBUTING.md", "LICENSE.md", "justfile", ".gitignore",
    "tools/check_accessibility.swift", "tools/reference/requirements.txt", "tools/reference/page.html",
    "tools/reference/search.js", "tools/reference/reference.css",
}
SOURCE_TYPES = {
    "src": {".rs"}, "crates": {".rs", ".toml"}, "docs": {".md", ".png"}, "tests": {".json", ".txt"},
    "pages": {".html", ".js", ".css", ".svg", ".png", ".webp", ".mp4"},
    "tools": {".py", ".sh"},
}


def scan(name, data):
    # Split the path markers so this checker can be included in a source release.
    lower = data.lower()
    for prefix in (b"users", b"volumes", b"home", b"private/var/folders"):
        if b"/" + prefix + b"/" in lower:
            raise ValueError(f"{name} contains a local path")
    if re.search(rb"-----begin (?:[a-z0-9 ]+ )?private key-----", lower):
        raise ValueError(f"{name} contains a private key marker")
    if re.search(rb"star" rb"ship[\s_-]*troopers", lower):
        raise ValueError(f"{name} contains a legacy project name")


def prepare():
    assets = check()
    resources = APP / "Contents/Resources"
    for name in assets:
        if name.startswith("assets/"):
            dest = resources / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, dest)
    shutil.copyfile(ROOT / "LICENSE.md", resources / "LICENSE.md")
    # A fresh player build may not have cached the dev manifests Cargo metadata needs.
    body, _ = player_notices(offline=False)
    (resources / "THIRD-PARTY.txt").write_bytes(body)


def check_macos_minimum(declared, build_info):
    """The executable must run at or below the advertised macOS floor."""
    if declared != "13.0":
        raise ValueError("expected LSMinimumSystemVersion 13.0")
    platforms = re.findall(r"^\s*platform\s+(\S+)\s*$", build_info, re.M)
    versions = re.findall(r"^\s*minos\s+(\S+)\s*$", build_info, re.M)
    if (platforms != ["MACOS"] or len(versions) != 1
            or not re.fullmatch(r"[0-9]+(?:\.[0-9]+){1,2}", versions[0])):
        raise ValueError("expected a single macOS deployment target")
    components = tuple(map(int, versions[0].split(".")))
    if components > (13, 0, 0):
        raise ValueError(f"executable requires macOS {versions[0]}, bundle declares {declared}")
    print(f"macOS minimum {declared} in bundle, {versions[0]} in executable.")


def verify_bundle(app, *, distribution=False):
    assets = check()
    paths = {p.relative_to(app).as_posix(): p for p in files(app)}
    expected = {EXE, "Contents/Info.plist", "Contents/_CodeSignature/CodeResources",
                RES + "LICENSE.md", RES + "THIRD-PARTY.txt", RES + "Credits.html",
                RES + "Skarnfall.icns"}
    expected.update(RES + name for name in assets if name.startswith("assets/"))
    if expected != paths.keys():
        raise ValueError(f"unexpected or missing bundle files: {sorted(expected ^ paths.keys())}")
    for name, path in paths.items():
        data = path.read_bytes()
        if not data:
            raise ValueError(f"empty {name}")
        scan(name, data)
        if name == EXE and b"SKARN_" in data:
            raise ValueError("developer controls in player")
        if name.startswith(RES + "assets/") and hashlib.sha256(data).hexdigest() != assets[name[len(RES):]]:
            raise ValueError(f"changed packaged asset {name}")
    plist = plistlib.loads(paths["Contents/Info.plist"].read_bytes())
    version = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
    if (plist.get("CFBundleExecutable") != "Skarnfall"
            or plist.get("CFBundleIdentifier") != "local.skarnfall.game"
            or any(plist.get(k) != version for k in ("CFBundleVersion", "CFBundleShortVersionString"))):
        raise ValueError("unexpected bundle identity or version")
    if paths[RES + "LICENSE.md"].read_bytes() != (ROOT / "LICENSE.md").read_bytes():
        raise ValueError("project license mismatch")
    credits = paths[RES + "Credits.html"].read_text()
    if not all(word in credits for word in ("Kokoro-82M", "Bevy", "PolyForm", "THIRD-PARTY.txt")):
        raise ValueError("incomplete credits")
    notices, _ = player_notices(strict=distribution)
    if paths[RES + "THIRD-PARTY.txt"].read_bytes() != notices:
        raise ValueError("packaged notices differ from locked dependencies")
    if subprocess.check_output(["lipo", "-archs", paths[EXE]], text=True).strip() != "arm64":
        raise ValueError("expected Apple silicon executable")
    check_macos_minimum(plist.get("LSMinimumSystemVersion"), subprocess.check_output(
        ["xcrun", "vtool", "-show-build", paths[EXE]], text=True))
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    print(f"Verified signed local {version} bundle with {len(paths)} files.")
    return {"Skarnfall.app/" + name: p for name, p in paths.items()}


def source_files(snapshot):
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT)

    if not snapshot and git("status", "--porcelain", "--untracked-files=all"):
        raise ValueError("candidate requires a clean checkout. Use snapshot for a local rehearsal")
    assets = check()
    required = SOURCE_FILES | assets.keys() | {"tools/assets.sha256", "pages/.nojekyll"}
    _, texts, _ = reviewed_inputs()
    required.add("tools/upstream/review.json")
    required.update("tools/upstream/" + name for name in texts)
    extra = ["--others", "--exclude-standard"] if snapshot else []
    paths = {}
    for raw in git("ls-files", "-z", "--cached", *extra).split(b"\0"):
        if not raw:
            continue
        name = raw.decode()
        relative = Path(name)
        if name not in required:
            if relative.parts[0] not in SOURCE_TYPES:
                continue
            if (relative.suffix not in SOURCE_TYPES[relative.parts[0]]
                    or any(p.startswith(".") for p in relative.parts)):
                raise ValueError(f"unreviewed source file {name}")
        path = ROOT / relative
        if not path.is_file() or path.resolve() != path:
            raise ValueError(f"missing or linked source file {name}")
        scan(name, raw)
        data = path.read_bytes()
        if path.suffix in {".rs", ".md", ".py", ".sh", ".swift", ".html", ".json", ".txt"}:
            if re.search(rb"[\w.+-]+@[\w.-]+\.[a-zA-Z]{2,}", data):
                raise ValueError(f"{name} contains an email address requiring review")
        scan(name, data)
        paths[name] = path
    if missing := required - paths.keys():
        raise ValueError(f"missing source files: {sorted(missing)}")
    return paths


def archive(destination, paths):
    destination.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
        output = Path(temp) / destination.name
        with zipfile.ZipFile(output, "x", zipfile.ZIP_DEFLATED) as z:
            for name, path in sorted(paths.items()):
                z.write(path, name)
        with zipfile.ZipFile(output) as z:
            if z.namelist() != sorted(paths):
                raise ValueError("archive file set changed")
            for entry in z.infolist():
                path = paths[entry.filename]
                mode = entry.external_attr >> 16
                if (not stat.S_ISREG(mode) or mode != path.stat().st_mode
                        or z.read(entry) != path.read_bytes()):
                    raise ValueError(f"archive mismatch {entry.filename}")
        output.replace(destination)
    print(f"{len(paths)} files in {destination.name}, SHA-256 {hashlib.sha256(destination.read_bytes()).hexdigest()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("prepare", "verify", "notices", "archive", "source", "snapshot"))
    action = parser.parse_args().action
    if action == "prepare":
        prepare()
    elif action in ("source", "snapshot"):
        archive(DIST / f"Skarnfall-{action}.zip", source_files(action == "snapshot"))
    else:
        paths = verify_bundle(APP, distribution=action == "notices")
        if action == "archive":
            archive(DIST / "Skarnfall-local.zip", paths)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Release check failed: {error}") from None
