"""TEMPORARY: draws some movies with different MoltenVK settings, to find out why ARM64 Macs draw nothing."""

import os
import re
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image

MOVIES = ["visual/gradient_issue_9892", "visual/simple_shapes/winding_rule"]
FRAMES = 4
VALIDATION = {
    "MTL_DEBUG_LAYER": "1",
    "MTL_DEBUG_LAYER_ERROR_MODE": "nslog",
    "MTL_DEBUG_LAYER_WARNING_MODE": "nslog",
    "MTL_SHADER_VALIDATION": "1",
}
HEAP, ARGS = "MVK_CONFIG_USE_MTLHEAP", "MVK_CONFIG_USE_METAL_ARGUMENT_BUFFERS"
VARIANTS: dict[str, dict[str, str]] = {
    "default": {},
    "no-heaps": {HEAP: "0"},
    "no-args": {ARGS: "0"},
    "no-heaps-no-args": {HEAP: "0", ARGS: "0"},
    "semaphores-0": {"MVK_CONFIG_VK_SEMAPHORE_SUPPORT_STYLE": "0"},
    "semaphores-3": {"MVK_CONFIG_VK_SEMAPHORE_SUPPORT_STYLE": "3"},
    "prefill-1": {"MVK_CONFIG_PREFILL_METAL_COMMAND_BUFFERS": "1"},
    "validation": VALIDATION,
    "validation-no-heaps": VALIDATION | {HEAP: "0"},
}


def draw(movie: str, name: str) -> None:
    sys.path.insert(0, str(Path(__file__).parents[1] / "tests/python"))
    from ruffle import RuffleSession, ruffle_test

    out = Path("diagnosis")
    out.mkdir(exist_ok=True)
    with Image.open(ruffle_test(movie) / "output.expected.png") as image:
        expected = np.asarray(image.convert("RGB"), np.int16)
    with RuffleSession(movie) as session:
        for frame in range(1, FRAMES + 1):
            session.run()
            actual = session.screenshot()
            wrong = np.mean(np.abs(actual - expected).max(axis=2) > 8) if actual.shape == expected.shape else -1
            colors = len(np.unique(actual.reshape(-1, 3), axis=0))
            print(f"RESULT {name:<32} {movie:<36} frame {frame}: {colors:>6} colors, {wrong:7.2%} wrong")
            Image.fromarray(actual).save(out / f"{name}-{movie.replace('/', '_')}-{frame}.png")


def main() -> None:
    drivers = {"": os.environ.get("VK_DRIVER_FILES")} | {
        f"moltenvk-{path.name}-": str(next(path.rglob("MoltenVK_icd.json"))) for path in sorted(Path(sys.argv[1]).glob("*"))
    }
    for prefix, driver in drivers.items():
        for name, variables in VARIANTS.items():
            if prefix and name not in ("default", "no-heaps"):
                continue
            for movie in MOVIES:
                env = os.environ | variables | ({"VK_DRIVER_FILES": driver} if driver else {})
                command = [sys.executable, __file__, "--draw", movie, prefix + name]
                try:
                    run = subprocess.run(command, env=env, capture_output=True, text=True, errors="replace", timeout=120)
                except subprocess.TimeoutExpired:
                    print(f"RESULT {prefix + name:<32} {movie:<36} timed out")
                    continue
                Path("diagnosis").mkdir(exist_ok=True)
                Path("diagnosis", f"{prefix + name}-{movie.replace('/', '_')}.log").write_text(run.stdout + run.stderr, "utf-8")
                results = [line for line in run.stdout.splitlines() if line.startswith("RESULT")]
                print("\n".join(results) or f"RESULT {prefix + name:<32} {movie:<36} exit {run.returncode}: {run.stderr[-600:]}", flush=True)
                notes = {line for line in run.stderr.splitlines() if re.search(r"validation|assert|error|hazard|invalid", line, re.I)}
                for note in sorted(notes)[:12]:
                    print("   ", note[:300], flush=True)


if sys.argv[1] == "--draw":
    draw(*sys.argv[2:])
else:
    main()
