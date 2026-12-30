"""Check a complete macOS survey and print the measurements as a Markdown table."""

import argparse
from pathlib import Path
import re

MAPS = ("Ochre Flats", "Pale Shelf", "The Undercroft")
LEVELS = ("Conscript", "Regular", "Veteran")
RESULT = re.compile(
    r"BOT RESULT map (\d+) (\w+): (Won|Lost) beacon (\d+) stars (\d+) earned (\d+)"
)
WAVE = re.compile(r"BOT wave\s+(\d+)/\d+ .*?\s+(\d+) fps \(worst (\d+) ms\)")


def measurement(path, map_index, level):
    log = path.read_text(errors="replace")
    results = RESULT.findall(log)
    if len(results) != 1 or results[0][:2] != (str(map_index), level):
        raise ValueError(f"{path} needs one matching result")
    waves = WAVE.findall(log)
    footprint = re.search(r"(\d+)\s+peak memory footprint", log)
    elapsed = re.search(r"([0-9.]+) real\s+", log)
    if len(waves) < 2 or not footprint or not elapsed:
        raise ValueError(f"{path} lacks timing or memory evidence")
    _, _, result, health, marks, earned = results[0]
    return (
        result,
        health,
        marks,
        earned,
        waves[-1][0],
        waves[0][2],
        max(int(w[2]) for w in waves[1:]),
        f"{int(footprint[1]) / 2**30:.2f}",
        f"{float(elapsed[1]):.1f}",
    )


def report(root, runs):
    rows = []
    for m, name in enumerate(MAPS):
        for d, level in enumerate(LEVELS):
            trials = [
                measurement(root / f"{trial}-{m}-{d}.log", m, level)
                for trial in range(1, runs + 1)
            ]
            values = [" / ".join(map(str, column)) for column in zip(*trials)]
            rows.append("| " + " | ".join([name, level, *values]) + " |")
    print("| Map | Difficulty | Result | Beacon | Marks | Ore earned | Last wave | First interval worst ms | Later worst ms | Peak GiB | Wall s |")
    print("| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    print("\n".join(rows))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", type=Path)
    parser.add_argument("runs", type=int, nargs="?", default=1, choices=range(1, 21))
    args = parser.parse_args()
    try:
        report(args.logs, args.runs)
    except (OSError, ValueError) as error:
        parser.error(str(error))
