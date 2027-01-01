"""Keep renderers, windows, assets, sound and files out of the rules and the simulation."""
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PACKAGES = ("skarnfall-core", "skarnfall-sim")
BEVY = {"a11y", "animation", "asset", "audio", "camera", "clipboard", "core_pipeline", "gizmos", "gltf", "image",
        "light", "material", "mesh", "pbr", "picking", "post_process", "render", "scene", "shader", "sprite",
        "sprite_render", "text", "ui", "ui_render", "ui_widgets", "window", "winit", "world_serialization"}
OTHERS = {"accesskit", "cpal", "image", "naga", "objc2-metal", "rodio", "wgpu", "wgpu-core", "wgpu-hal", "winit"}
FORBIDDEN = {"bevy_" + name for name in BEVY} | OTHERS
OUTSIDE = re.compile(r"\bstd::(?:fs|env|net|process)\b|\bstd::\{[^}]*\b(?:fs|env|net|process)\b")
# Prints the comparison trace of a test when asked to by an environment variable.
TESTS = {"regression/trace.rs"}


def crates(tree):
    return {line.split()[0] for line in tree.splitlines() if line.strip()}


def unwanted(tree):
    return sorted(crates(tree) & FORBIDDEN)


def outside_world(folder):
    """Files of the rules that reach for the system instead of leaving that to their host."""
    return [name for path in sorted(folder.rglob("*.rs"))
            if (name := path.relative_to(folder).as_posix()) not in TESTS and OUTSIDE.search(path.read_text())]


def main():
    for package in PACKAGES:
        tree = subprocess.check_output([
            "cargo", "tree", "--locked", "--package", package, "--all-features", "--edges", "normal,build", "--prefix", "none",
        ], cwd=ROOT, text=True)
        if "bevy_ecs" not in crates(tree):
            raise ValueError(f"unexpected dependency tree for {package}")
        if found := unwanted(tree):
            raise ValueError(f"{package} depends on {', '.join(found)}")
        print(f"{package} has {len(crates(tree)) - 1} dependencies and no renderer, window, asset or audio crate.")
    if found := outside_world(ROOT / "crates/core/src"):
        raise ValueError(f"the rules use files, processes or the environment in {', '.join(found)}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Package check failed: {error}") from None
