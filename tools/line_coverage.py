"""Run the test binaries of Skarnfall's packages under LLVM and report line coverage of their sources."""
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
CORE = "crates/core/src/"
TEST_FILES = {
    "src/audio/headroom.rs", "src/bugs/encounters.rs", "src/combat/tests.rs", "src/fx/tests.rs", "src/guide.rs",
    "src/game/harness.rs", "src/game/regression.rs", "src/game/regression/attached.rs",
    "src/game/regression/transitions.rs", "src/motion/tests.rs", "src/properties.rs",
    "src/save/storage/properties.rs", "src/ui/accessibility.rs",
    CORE + "bugs/encounters.rs", CORE + "combat/encounters.rs", CORE + "properties.rs", CORE + "regression.rs",
    CORE + "regression/trace.rs", CORE + "replay/tests.rs",
}
GROUPS = {
    "Progress and migration": ("src/save.rs", "src/save/storage.rs"),
    "Combat and creatures": (CORE + "combat.rs", CORE + "combat/aiming.rs", CORE + "bugs.rs", CORE + "build.rs"),
    "Generation and content": (CORE + "data.rs", CORE + "field.rs"),
    "Run and wave transitions": (CORE + "run.rs", CORE + "cues.rs", CORE + "lib.rs", "src/game.rs"),
    "Interface and controls": ("src/ui.rs", "src/ui/settings.rs", "src/build.rs", "src/about.rs"),
    "Sound and speech": ("src/audio.rs", "src/voice.rs"),
    "Scene and effects": ("src/world.rs", "src/land.rs", "src/rig.rs", "src/fx.rs", "src/motion.rs",
                          "src/bugs.rs", "src/combat.rs"),
    "Startup and demo": ("src/main.rs", "src/garrison.rs", CORE + "garrison.rs"),
    "Developer tools": ("src/dev.rs", "src/dev/settings.rs", "src/dev/replay.rs", "crates/sim/src/main.rs",
                        CORE + "replay.rs", CORE + "snapshot.rs", CORE + "combat/snapshot.rs"),
}
BY_FILE = {name: group for group, names in GROUPS.items() for name in names}
ACTIONS = {CORE + "run.rs": ("run_actions",), CORE + "build.rs": ("build_actions",),
           "src/game.rs": ("menu_actions",), "src/build.rs": ("pick", "settle")}
PACKAGES = {"skarnfall", "skarnfall_core", "skarnfall-sim"}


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
    # Cargo calls this wrapper for the packages of the workspace only, so Bevy stays uninstrumented.
    wrapper = OUT / "instrumented-rustc"
    wrapper.write_text('#!/bin/sh\nexec "$@" -C instrument-coverage\n')
    wrapper.chmod(0o755)
    result = subprocess.run([
        "cargo", "test", "--workspace", "--tests", "--no-run", "--profile", "coverage", "--locked",
        "--message-format=json-render-diagnostics",
    ], cwd=ROOT, env=dict(os.environ, CARGO_TARGET_DIR=str(ROOT / "target"),
                          RUSTC_WORKSPACE_WRAPPER=str(wrapper)),
        check=True, stdout=subprocess.PIPE, text=True)
    binaries = {item["target"]["name"]: item["executable"]
                for item in map(json.loads, result.stdout.splitlines())
                if item.get("executable") and item["profile"]["test"]}
    if binaries.keys() != PACKAGES:
        raise ValueError(f"expected one test binary for each package, got {sorted(binaries)}")
    return sorted(binaries.values())


def collect():
    profdata, cov = llvm_tools()
    binaries = instrument()
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        merged = Path(work) / "tests.profdata"
        raw = []
        for i, binary in enumerate(binaries):
            raw.append(Path(work) / f"tests-{i}.profraw")
            subprocess.run([binary], cwd=ROOT, env=dict(os.environ, LLVM_PROFILE_FILE=str(raw[-1])), check=True)
        subprocess.run([profdata, "merge", "-sparse", *raw, "-o", merged], check=True)
        objects = [part for binary in binaries[1:] for part in ("-object", binary)]
        return subprocess.check_output([cov, "export", "-format=lcov", "-skip-functions",
                                        f"-instr-profile={merged}", binaries[0], *objects], cwd=ROOT, text=True)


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
    for action in ACTIONS.get(name, ()):
        start = function_start(source, action)
        for i in range(start, item_end(source, start) + 1):
            labels[i] = "Action validation"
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
        if not any(path.is_relative_to(root / folder) for folder in ("src", "crates")):
            continue  # Skip macro expansions from dependencies.
        name = path.relative_to(root).as_posix()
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
        lcov.append(f"SF:{name}")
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
