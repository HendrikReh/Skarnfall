"""Run Skarnfall's Rust test binary under LLVM and report application line coverage."""
from collections import defaultdict
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/coverage-report"
TEST_FILES = {"audio/headroom.rs", "motion/tests.rs", "ui/accessibility.rs", "combat/encounters.rs", "bugs/encounters.rs",
              "properties.rs", "save/storage/properties.rs", "game/regression.rs",
              "game/regression/trace.rs", "game/regression/transitions.rs", "dev/replay/tests.rs"}
GROUPS = {
    "Progress and migration": ("save.rs", "save/storage.rs"),
    "Combat and creatures": ("combat.rs", "combat/aiming.rs", "bugs.rs"),
    "Generation and content": ("data.rs", "world.rs", "land.rs"),
    "Run and wave transitions": ("game.rs",),
    "Interface and controls": ("ui.rs", "ui/settings.rs", "build.rs", "about.rs"),
    "Sound and speech": ("audio.rs", "voice.rs"),
    "Scene and effects": ("rig.rs", "fx.rs", "motion.rs"),
    "Startup and demo": ("main.rs", "garrison.rs"),
    "Developer tools": ("dev.rs", "dev/settings.rs", "dev/replay.rs",
                        "game/harness.rs", "game/snapshot.rs", "combat/snapshot.rs"),
}
BY_FILE = {name: group for group, names in GROUPS.items() for name in names}
ACTIONS = {"game.rs": "run_actions", "build.rs": "build_actions"}
SCENE_START = {"world.rs": "build_level", "land.rs": "cells"}


def llvm_tools():
    """Apple's system LLVM may be older than the toolchain used by rustc."""
    version = subprocess.check_output(["rustc", "-vV"], text=True)
    major = re.search(r"LLVM version: (\d+)", version)[1]
    lib = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip())
    candidates = [lib.parent / "bin", Path(f"/opt/homebrew/opt/llvm@{major}/bin"),
                  Path("/opt/homebrew/opt/llvm/bin")]
    if location := shutil.which("llvm-cov"):
        candidates.append(Path(location).parent)
    if override := os.environ.get("LLVM_BIN"):
        candidates = [Path(override)]
    for folder in candidates:
        pair = [folder / name for name in ("llvm-profdata", "llvm-cov")]
        if all(tool.is_file() and re.search(
            rf"version {major}\.", subprocess.check_output([tool, "--version"], text=True)
        ) for tool in pair):
            return pair
    raise ValueError(f"LLVM {major} tools required. Install llvm-tools-preview or set LLVM_BIN.")


def instrument():
    result = subprocess.run([
        "cargo", "rustc", "--profile", "coverage", "--locked", "--tests",
        "--message-format=json-render-diagnostics", "--", "-C", "instrument-coverage",
    ], cwd=ROOT, env=dict(os.environ, CARGO_TARGET_DIR=str(ROOT / "target")),
        check=True, stdout=subprocess.PIPE, text=True)
    binaries = [item["executable"] for item in map(json.loads, result.stdout.splitlines())
                if item.get("executable") and item["profile"]["test"]
                and item["target"]["name"] == "skarnfall"]
    if len(binaries) != 1:
        raise ValueError("expected one Skarnfall test binary")
    return binaries[0]


def collect():
    profdata, cov = llvm_tools()
    binary = instrument()
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        raw = Path(work) / "tests.profraw"
        merged = Path(work) / "tests.profdata"
        subprocess.run([binary], cwd=ROOT, env=dict(os.environ, LLVM_PROFILE_FILE=str(raw)), check=True)
        subprocess.run([profdata, "merge", "-sparse", raw, "-o", merged], check=True)
        return subprocess.check_output([cov, "export", "-format=lcov", "-skip-functions",
                                        f"-instr-profile={merged}", binary], cwd=ROOT, text=True)


def item_end(source, start):
    """Top-level functions and inline modules end at a left-aligned closing brace."""
    for line in range(start, len(source)):
        if source[line].rstrip() == "}":
            return line
    raise ValueError(f"cannot find item boundary at line {start + 1}")


def function_start(source, name):
    hits = [i for i, line in enumerate(source) if re.match(rf"^(?:pub )?fn {name}\(", line)]
    if len(hits) != 1:
        raise ValueError(f"update coverage mapping for {name}")
    return hits[0]


def classify(name, source):
    labels = [BY_FILE[name]] * len(source)
    if name in ACTIONS:
        start = function_start(source, ACTIONS[name])
        for i in range(start, item_end(source, start) + 1):
            labels[i] = "Action validation"
    if name in SCENE_START:
        for i in range(function_start(source, SCENE_START[name]), len(source)):
            labels[i] = "Scene and effects"
    for i, line in enumerate(source):
        if line not in ("#[test]", "#[cfg(test)]"):
            continue
        if source[i + 1].endswith(";"):
            continue  # External test modules are excluded by filename.
        if not re.match(r"^(?:mod |fn )", source[i + 1]):
            raise ValueError(f"unrecognized test item in {name} at line {i+1}")
        for j in range(i, item_end(source, i) + 1):
            labels[j] = None
    return labels


def parse_lcov(text, root):
    records = {}
    if not text.rstrip().endswith("end_of_record"):
        raise ValueError("incomplete LCOV export")
    for block in text.split("end_of_record"):
        if not block.strip():
            continue
        fields = block.strip().splitlines()
        if not fields[0].startswith("SF:"):
            raise ValueError("missing LCOV source path")
        path = (root / fields[0][3:]).resolve()
        if not path.is_relative_to(root / "src"):
            continue  # Skip macro expansions from dependencies.
        name = path.relative_to(root / "src").as_posix()
        if name in TEST_FILES:
            continue
        if name not in BY_FILE or name in records:
            raise ValueError(f"unmapped or duplicate coverage for {name}")
        labels = classify(name, path.read_text().splitlines())
        lines = {}
        measured = set()
        for field in fields:
            if field.startswith("DA:"):
                line, hits = map(int, field[3:].split(",")[:2])
                if not 1 <= line <= len(labels) or hits < 0 or line in measured:
                    raise ValueError(f"invalid line coverage in {name}")
                measured.add(line)
                if label := labels[line - 1]:
                    lines[line] = (label, hits)
        # LLVM's LF can count a line more than once for overlapping functions.
        # Only DA records identify individual source lines.
        if not lines or not any(field.startswith("LF:") for field in fields):
            raise ValueError(f"incomplete line counts for {name}")
        records[name] = lines
    return records


def render(records):
    if missing := BY_FILE.keys() - records.keys():
        raise ValueError(f"missing coverage for {sorted(missing)}")
    totals = defaultdict(list)
    lcov = []
    for name, lines in sorted(records.items()):
        lcov.append(f"SF:src/{name}")
        covered = 0
        for line, (label, hits) in sorted(lines.items()):
            totals[label].append(hits > 0)
            covered += hits > 0
            lcov.append(f"DA:{line},{hits}")
        lcov.extend([f"LF:{len(lines)}", f"LH:{covered}", "end_of_record"])
    if "Action validation" not in totals:
        raise ValueError("missing action coverage")
    summary = [
        "## Skarnfall Rust line coverage", "",
        "Developer test build. Test bodies and external macros are excluded. "
        "Visual quality, audio quality and accessibility require separate checks.", "",
        "| Subsystem | Covered | Measured | Coverage |", "| --- | ---: | ---: | ---: |",
    ]
    rows = sorted(totals.items()) + [("Total", [hit for hits in totals.values() for hit in hits])]
    for label, hits in rows:
        summary.append(f"| {label} | {sum(hits)} | {len(hits)} | {sum(hits)/len(hits):.1%} |")
    return "\n".join(summary) + "\n", "\n".join(lcov) + "\n"


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    summary, lcov = render(parse_lcov(collect(), ROOT))
    (OUT / "lines.lcov").write_text(lcov)
    (OUT / "summary.md").write_text(summary)
    print(summary, end="")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Coverage failed: {error}") from None
