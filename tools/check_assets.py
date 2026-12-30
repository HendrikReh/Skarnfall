"""Check reviewed runtime assets and the app icon without invoking any generators."""
import argparse
import hashlib
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "tools/assets.sha256"
TYPES = {
    "assets/models": (".glb", b"glTF"),
    "assets/icons": (".png", b"\x89PNG\r\n\x1a\n"),
    "assets/audio": (".ogg", b"OggS"),
    "assets/audio/voice": (".ogg", b"OggS"),
    "tools": (".png", b"\x89PNG\r\n\x1a\n"),
}


def files(folder):
    """Report every regular file and reject links, including links to directories."""
    if folder.is_symlink() or not folder.is_dir():
        raise ValueError(f"expected a real directory at {folder.name}")
    for path in sorted(folder.iterdir()):
        if path.is_symlink():
            raise ValueError(f"unexpected link {path.name}")
        if path.is_dir():
            yield from files(path)
        elif path.is_file():
            yield path
        else:
            raise ValueError(f"unexpected file type {path.name}")


def hashes(root):
    paths = [p for p in files(root / "assets") if p.name != ".DS_Store"]
    paths.append(root / "tools/icon.png")
    result = {}
    for path in paths:
        name = path.relative_to(root).as_posix()
        if path.is_symlink() or not re.fullmatch(r"[a-z0-9_]+[.][a-z]+", path.name):
            raise ValueError(f"invalid asset name or link {name}")
        suffix, header = TYPES.get(str(path.parent.relative_to(root)), ("", b""))
        if not suffix or path.suffix != suffix:
            raise ValueError(f"unexpected asset type {name}")
        data = path.read_bytes()
        if not data.startswith(header):
            raise ValueError(f"invalid asset header {name}")
        result[name] = hashlib.sha256(data).hexdigest()
    return result


def check(root=ROOT, manifest=MANIFEST):
    actual = hashes(root)
    expected = {}
    for line in manifest.read_text().splitlines():
        digest, name = line.split("  ", 1)
        if name in expected or not re.fullmatch("[0-9a-f]{64}", digest):
            raise ValueError(f"invalid asset manifest entry {name}")
        expected[name] = digest
    if actual != expected:
        names = sorted(k for k in actual.keys() | expected.keys() if actual.get(k) != expected.get(k))
        raise ValueError("missing, changed or unexpected assets: " + ", ".join(names))
    print(f"Verified {len(actual) - 1} runtime assets and the application icon.")
    return actual


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--print", action="store_true", help="print a proposed manifest for review")
    if parser.parse_args().print:
        for name, digest in sorted(hashes(ROOT).items()):
            print(f"{digest}  {name}")
    else:
        check()
