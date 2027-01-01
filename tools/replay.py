"""Record and verify an opt-in Skarnfall development replay on one or more Macs."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
LIMIT = 512 * 1024
CASES = ("ochre_flats", "pale_shelf", "ordnance")


def difference(left, right, path="state"):
    """Return one deterministic leaf-level difference without dumping a battle."""
    if type(left) is type(right):
        if isinstance(left, dict):
            for key in sorted(left.keys() | right.keys()):
                if key not in left or key not in right:
                    return f"{path}.{key} missing on {'left' if key not in left else 'right'}"
                changed = difference(left[key], right[key], f"{path}.{key}")
                if changed:
                    return changed
            return None
        if isinstance(left, list):
            for i, (a, b) in enumerate(zip(left, right)):
                changed = difference(a, b, f"{path}[{i}]")
                if changed:
                    return changed
            return difference(len(left), len(right), path + ".length")
        if left == right:
            return None
    return f"{path} expected {str(left)[:100]}, got {str(right)[:100]}"


def read_trace(path):
    """Validate the footer and every tick before treating a run as evidence."""
    count = 0
    tape = None
    seen = None
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            if line.startswith("tick "):
                prefix = f"tick {count} "
                if not line.startswith(prefix) or tape is not None:
                    raise ValueError(f"{path} expected tick {count}")
                state = json.loads(line[len(prefix):])
                if not isinstance(state, dict) or "run" not in state:
                    raise ValueError(f"{path} invalid state at tick {count}")
                count += 1
            if line.startswith("TRACE_RIG "):
                seen = json.loads(line.split(" ", 1)[1])
            if line.startswith("TRACE_INPUT "):
                if tape is not None:
                    raise ValueError(f"{path} duplicate footer")
                tape = json.loads(line.split(" ", 1)[1])
    if not isinstance(tape, dict) or count == 0 or count != tape.get("ticks") or type(seen) is not bool:
        raise ValueError(f"{path} incomplete trace ({count} rows)")
    return tape, seen


def states(path):
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            if line.startswith("tick "):
                yield json.loads(line.split(" ", 2)[2])


def compare(left, right, *, graphical_reference=False):
    expected, seen = read_trace(left)
    if graphical_reference and not seen:
        raise ValueError(f"{left} reference did not exercise a loaded tower")
    actual, _ = read_trace(right)
    mismatch = difference(expected, actual, "input")
    if mismatch:
        raise ValueError(f"different inputs: {mismatch}")
    for tick, (a, b) in enumerate(zip(states(left), states(right))):
        mismatch = difference(a, b)
        if mismatch:
            raise ValueError(f"{right.name} first difference at tick {tick}: {mismatch}")
    label = "Reference" if graphical_reference else left.name
    print(f"{label} and {right.name} agree for {expected['ticks']} ticks.")


def run(args, folder, mode, tape=b""):
    path = folder / f"{mode}.log"
    env = {k: v for k, v in os.environ.items() if not k.startswith("SKARN_")}
    command = [args.bin.resolve()]
    if mode == "headless":
        # The simulation package follows the same tape without a renderer.
        command = [args.sim.resolve(), "replay"]
    else:
        env["SKARN_TRACE"] = mode
    env["HOME"] = str(folder)
    if mode == "record":
        env["SKARN_TRACE_TICKS"] = str(args.ticks)
        if not args.interactive:
            env["SKARN_BOT"] = args.bot
    print(f"Running {mode}", flush=True)
    with path.open("xb") as stream:
        subprocess.run(
            command, cwd=folder, env=env, input=tape,
            stdout=stream, check=True, timeout=600,
        )
    recorded, seen = read_trace(path)
    if mode == "headless" and seen:
        raise ValueError("unexpected tower rig in renderer-free playback")
    if mode != "headless" and not seen:
        raise ValueError(f"{path} did not exercise a loaded tower. Record a longer encounter.")
    return path, recorded


def playback(args, folder, source, reference=None):
    with source.open("rb") as stream:
        tape = stream.read(LIMIT + 1)
    if len(tape) > LIMIT:
        raise ValueError("input exceeds 512 KiB")
    headless, _ = run(args, folder, "headless", tape)
    graphical, _ = run(args, folder, "play", tape)
    compare(headless, graphical)
    if reference:
        compare(reference, graphical, graphical_reference=True)


def verify(args):
    if args.compare:
        compare(*args.compare)
        return
    root = ROOT / "target" / "replays"
    root.mkdir(exist_ok=True, parents=True)
    folder = Path(tempfile.mkdtemp(dir=root))
    print(f"Evidence in {folder}", flush=True)
    if args.suite or args.reference:
        for case in CASES:
            print(f"Checking {case}", flush=True)
            source = ROOT / "tests" / "fixtures" / "replays" / f"{case}.json"
            reference = args.reference / case / "play.log" if args.reference else None
            (folder / case).mkdir()
            playback(args, folder / case, source, reference)
    elif args.input:
        playback(args, folder, args.input)
    else:
        reference, data = run(args, folder, "record")
        source = folder / "actions.json"
        source.write_text(json.dumps(data, separators=(",", ":"), allow_nan=False))
        playback(args, folder, source, reference)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--suite", action="store_true", help="replay all three map fixtures")
    source.add_argument("--reference", type=Path, help="run the suite against a prior suite directory")
    source.add_argument("--input", type=Path, help="replay an existing actions.json")
    source.add_argument("--compare", type=Path, nargs=2, help="compare two complete logs")
    source.add_argument("--interactive", action="store_true", help="record a visible game")
    source.add_argument("--bot", default="0:1:3", help="map:difficulty:speed")
    parser.add_argument("--ticks", type=int, default=720)
    parser.add_argument("--bin", type=Path, default=ROOT / "target/release/skarnfall", help="the game, with developer tools")
    parser.add_argument("--sim", type=Path, default=ROOT / "target/release/skarnfall-sim", help="the simulation without a renderer")
    try:
        verify(parser.parse_args())
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"Replay check failed: {error}\n")
