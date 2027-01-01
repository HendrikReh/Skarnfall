"""Build a reviewable inventory from the locked Apple silicon player graph."""
import hashlib
import json
import re
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TARGET = "aarch64-apple-darwin"


def player_graph(graph):
    """Keep normal and build edges, even when a test also uses the same crate.

    Packages of this workspace are Skarnfall itself. Their dependencies count, they do not.
    """
    root = graph["resolve"]["root"]
    nodes = {node["id"]: node for node in graph["resolve"]["nodes"]}
    seen = set()
    todo = [root]
    while todo:
        current = todo.pop()
        if current in seen:
            continue
        seen.add(current)
        for dependency in nodes[current]["deps"]:
            if any(edge["kind"] != "dev" for edge in dependency["dep_kinds"]):
                todo.append(dependency["pkg"])
    return seen - set(graph["workspace_members"])


def inventory(*, offline):
    graph = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", *(["--offline"] if offline else []), "--format-version", "1",
        "--filter-platform", TARGET, "--no-default-features",
    ], cwd=ROOT))
    ids = player_graph(graph)
    crates = [p for p in graph["packages"] if p["id"] in ids]
    if not crates:
        raise ValueError("empty player dependency graph")
    return sorted(crates, key=lambda p: (p["name"], p["version"]))


REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
UPSTREAM = ROOT / "tools/upstream"
KOKORO = "https://huggingface.co/hexgrad/Kokoro-82M/blob/f3ff3571791e39611d31c381e3a41a3af07b4987"
PRIMARY = ("licen", "copying", "copyright", "notice", "unlicense")


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate notice key: {key}")
        result[key] = value
    return result


def reviewed_inputs(folder=UPSTREAM):
    """Read only the exact, hash-checked files in the local review."""
    manifest = folder / "review.json"
    if folder.is_symlink() or manifest.is_symlink():
        raise ValueError("linked notice catalog")
    review = json.loads(manifest.read_bytes(), object_pairs_hook=unique_keys)
    if (not isinstance(review, dict) or not isinstance(review.get("texts"), dict)
            or not isinstance(review.get("reviews"), list)
            or not re.fullmatch(r"[a-f0-9]{64}", str(review.get("inventory_sha256")))):
        raise ValueError("invalid notice catalog")
    bodies = {}
    for name, digest in review["texts"].items():
        if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*\.txt", name):
            raise ValueError(f"invalid notice name: {name}")
        path = folder / name
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"missing or linked notice: {name}")
        raw = path.read_bytes()
        if not raw.strip() or hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError(f"notice hash mismatch: {name}")
        bodies[name] = raw.decode("utf-8")
    index = {}
    used = set()
    for entry in review["reviews"]:
        if not (isinstance(entry, dict)
                and isinstance(entry.get("crates"), dict) and entry["crates"]
                and isinstance(entry.get("files"), dict) and entry["files"]
                and isinstance(entry.get("supplement", False), bool)
                and isinstance(entry.get("basis", ""), str)
                and re.fullmatch(r"[a-f0-9]{40}", str(entry.get("revision")))
                and re.fullmatch(r"https://(?:github|gitlab)\.com/[\w.-]+/[\w.-]+", str(entry.get("repository")))):
            raise ValueError("invalid upstream review")
        for label in entry["crates"]:
            if label in index:
                raise ValueError(f"duplicate review: {label}")
            index[label] = entry
        for path, name in entry["files"].items():
            if (not path or path.startswith("/") or ".." in path.split("/")
                    or (":" in path and not path.startswith("https://"))
                    or not isinstance(name, str) or name not in bodies):
                raise ValueError(f"invalid upstream file: {path}")
            used.add(name)
    if not index or used != bodies.keys():
        raise ValueError("missing or unused upstream notice texts")
    return index, bodies, review["inventory_sha256"]


def reviewed_files(package, folder, label, entry, bodies):
    """An upstream grant applies only to the reviewed crate and VCS revision."""
    repo = (package.get("repository") or "").replace("http://github.com/", "https://github.com/").removesuffix(".git")
    vcs = folder / ".cargo_vcs_info.json"
    if vcs.is_symlink() or not vcs.is_file():
        raise ValueError(f"{label} missing revision")
    git = json.loads(vcs.read_bytes()).get("git", {})
    if (git.get("dirty") or git.get("sha1") != entry["revision"]
            or repo != entry["repository"] or package["license"] != entry["crates"][label]):
        raise ValueError(f"{label} upstream review mismatch")
    prefix = "/-/blob/" if repo.startswith("https://gitlab.com/") else "/blob/"
    for path, name in entry["files"].items():
        url = path if path.startswith("https://") else repo + prefix + entry["revision"] + "/" + path
        yield url, bodies[name]


def notices(crates, reviews=None, bodies=None):
    lines = [
        "Skarnfall third-party inventory for Apple silicon",
        "Includes build dependencies. Licence alternatives are reproduced for reference.",
        "",
        "Rust standard library (reference toolchain 1.100.1, COPYRIGHT-library.html)",
        "https://github.com/rust-lang/rust/tree/20ddd01716a87c0fcf06ae4752d85a4abc15bcdf/library",
        "Copyright (c) The Rust Project Contributors and Developers https://thanks.rust-lang.org",
        "Backtrace copyright (c) 2014 Alex Crichton",
        "MPMC copyright (c) 2019 The Crossbeam Project Developers",
        "MIT or Apache-2.0. See the licence texts below.",
        "Unicode data copyright (c) 1991-2024 Unicode, Inc. See UNICODE LICENSE V3 below.",
        "",
        "Speech recordings generated with hexgrad/Kokoro-82M v1.0 (Apache-2.0 weights).",
        "The recording script blends af_heart and bf_emma. No weights or generation tools ship.",
        "Reference model card and voice list (historical input checksums unavailable):",
        KOKORO + "/README.md", KOKORO + "/VOICES.md",
        "Kokoro credits StyleTTS 2 by Li et al. and identifies these training sources:",
        "Koniwa tnc (CC BY 3.0) https://github.com/koniwa/koniwa",
        "https://creativecommons.org/licenses/by/3.0/",
        "SIWIS (CC BY 4.0) https://datashare.ed.ac.uk/handle/10283/2353",
        "https://creativecommons.org/licenses/by/4.0/",
    ]
    texts = {}
    missing = []
    remaining = dict(reviews or {})

    def include(name, body):
        number = texts.setdefault(body, len(texts) + 1)
        lines.append(f"{name} [text {number}]")

    for package in crates:
        label = f"{package['name']} {package['version']}"
        if package["source"] != REGISTRY:
            raise ValueError(f"{label} needs explicit source review")
        folder = Path(package["manifest_path"]).parent
        files = sorted(p for p in folder.rglob("*")
                       if (p.name.lower().startswith(PRIMARY + ("authors", "credits"))
                           or "-license" in p.name.lower()) and p.suffix.lower() != ".rs")
        lines.extend(["", label, package["license"] or "See license file",
                      f"https://crates.io/crates/{package['name']}/{package['version']}"])
        entry = remaining.pop(label, None)
        if entry:
            if "basis" in entry:
                lines.append(entry["basis"])
            for source, body in reviewed_files(package, folder, label, entry, bodies):
                include(source, body)
        primary = any(p.parent == folder and p.name.lower().startswith(PRIMARY) for p in files)
        if not primary and (not entry or entry.get("supplement")):
            missing.append(label)
            lines.append("REVIEW REQUIRED - no top-level notice file")
        for path in files:
            if path.is_symlink() or not path.is_file() or not path.stat().st_size:
                raise ValueError(f"{label} invalid notice file")
            body = path.read_text(encoding="utf-8")
            if not body.strip():
                raise ValueError(f"{label} blank notice file")
            include(path.relative_to(folder), body)
    if remaining:
        raise ValueError("stale upstream reviews: " + ", ".join(sorted(remaining)))
    for body, number in texts.items():
        lines.extend(["", f"--- text {number} ---", body])
    return ("\n".join(lines) + "\n").encode(), missing


def player_notices(*, offline=True, strict=False):
    crates = inventory(offline=offline)
    reviews, bodies, expected = reviewed_inputs()
    body, missing = notices(crates, reviews, bodies)
    digest = hashlib.sha256(body).hexdigest()
    print(f"{len(crates)} player graph crates, {len(missing)} missing notices. SHA-256 {digest}")
    if strict:
        if missing:
            raise ValueError("missing upstream notice texts: " + ", ".join(missing))
        if digest != expected:
            raise ValueError("inventory changed since review")
    return body, missing
