"""Run one 1440 × 900 offscreen battle and report frame intervals on Apple silicon."""
import hashlib
import json
from pathlib import Path
import platform
import re
import subprocess
import tempfile

from check_assets import ROOT, check

LAST_WAVE = 12
TARGET = ROOT / "target"
BOT = "0:1:3"


def summary(intervals):
    """Use nearest ranks and calculate throughput from the entire elapsed time."""
    values = sorted(intervals)
    n = len(values)
    elapsed = sum(values)
    if not n or not elapsed:
        raise ValueError("missing timed frames")
    result = {"frames": n, "seconds": round(elapsed / 1e9, 3),
              "fps": round(n * 1e9 / elapsed, 2), "worst_ms": round(values[-1] / 1e6, 3),
              "over_16_7_ms": sum(ns > 16_700_000 for ns in values)}
    for p in (50, 95, 99):
        result[f"p{p}_ms"] = round(values[(n * p - 1) // 100] / 1e6, 3)
    return result


def analyse(lines):
    result = None
    samples = None
    shadow_lod_warning = False
    for line in lines:
        if "ShadowLodOrigin" in line and "WARN" in line:
            shadow_lod_warning = True
        if line.startswith("BOT RESULT "):
            match = re.fullmatch(
                r"BOT RESULT map 0 Regular: (Won|Lost) beacon \d+ stars \d+ earned \d+",
                line.rstrip(),
            )
            if result or not match:
                raise ValueError("expected one Ochre Flats Regular result")
            result = match[1]
        if line.startswith("BOT FRAMES "):
            if samples is not None or not result:
                raise ValueError("unexpected frame footer")
            samples = json.loads(line[len("BOT FRAMES "):])
    if not result or not isinstance(samples, list) or not 1 <= len(samples) <= 262144:
        raise ValueError("incomplete frame run")
    previous = -1
    for sample in samples:
        if (not isinstance(sample, list) or len(sample) != 2
                or any(type(v) is not int for v in sample)
                or not max(previous, 0) <= sample[0] <= previous + 1
                or not 0 < sample[1] < 2**64):
            raise ValueError("invalid or out-of-order frame sample")
        previous = sample[0]
    if previous != LAST_WAVE:
        raise ValueError(f"expected all {LAST_WAVE} waves, reached {previous}")
    return {
        "outcome": result,
        "shadow_lod_warning": shadow_lod_warning,
        "warmup_frames_excluded": sum(wave < 2 for wave, _ in samples),
        "waves_2_12": summary(ns for wave, ns in samples if wave >= 2),
        "waves_10_12": summary(ns for wave, ns in samples if wave >= 10),
    }


def source_id():
    # Capture local code changes even in a source snapshot without Git metadata.
    digest = hashlib.sha256()
    for path in [ROOT / "Cargo.toml", ROOT / "Cargo.lock", ROOT / "tools/assets.sha256",
                 *sorted((ROOT / "src").rglob("*.rs")),
                 *sorted((ROOT / "crates").rglob("*.rs")), *sorted((ROOT / "crates").rglob("*.toml"))]:
        digest.update(path.relative_to(ROOT).as_posix().encode() + b"\0")
        digest.update(hashlib.sha256(path.read_bytes()).digest())
    return digest.hexdigest()


def output(*args):
    return subprocess.check_output(args, text=True, timeout=30).strip()


def main():
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        raise ValueError("use a native Apple silicon shell and Python")
    check()
    report = {
        "chip": output("sysctl", "-n", "machdep.cpu.brand_string"),
        "ram_bytes": int(output("sysctl", "-n", "hw.memsize")),
        "macos": output("sw_vers", "-productVersion"),
        "rustc": output("rustc", "--version"),
        "source_sha256": source_id(),
        "scenario": "Ochre Flats, Regular, standard bot, 3x, 1440x900 offscreen, muted",
    }
    subprocess.run(["cargo", "build", "--release", "--locked", "--features", "developer",
                    "--target-dir", TARGET], cwd=ROOT, check=True)
    folder = Path(tempfile.mkdtemp(prefix="frames-", dir=TARGET))
    print(f"Running one battle. Private diagnostics in {folder}", flush=True)
    with (folder / "bot.log").open("xb") as log:
        subprocess.run([TARGET / "release/skarnfall"], cwd=folder, check=True, timeout=1200,
                       env={"HOME": str(folder), "PATH": "/usr/bin:/bin",
                            "SKARN_BOT": BOT, "SKARN_FRAMELOG": "1"},
                       stdout=log, stderr=subprocess.STDOUT)
    with (folder / "bot.log").open(errors="replace") as log:
        report.update(analyse(log))
    if report["source_sha256"] != source_id():
        raise ValueError("source changed during measurement")
    data = json.dumps(report, indent=2, allow_nan=False)
    (folder / "report.json").write_text(data + "\n")
    print(data)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise SystemExit(f"Frame check failed: {error}") from None
