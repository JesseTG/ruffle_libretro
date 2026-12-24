"""What the core draws."""

import tomllib
from pathlib import Path

import numpy as np
from PIL import Image

from ruffle import RuffleSession, ruffle_test


def test_matches_flash_player(tmp_path: Path) -> None:
    name = "visual/gradient_issue_9892"
    with Image.open(ruffle_test(name) / "output.expected.png") as image:
        expected = np.asarray(image.convert("RGB"), np.int16)

    with RuffleSession(name) as session:
        session.run()
        actual = session.screenshot()

    Image.fromarray(actual).save(tmp_path / "actual.png")  # Stays if the test fails.

    options = tomllib.loads((ruffle_test(name) / "test.toml").read_text("utf-8"))
    comparison = options["image_comparisons"]["output"]
    outliers = np.count_nonzero(np.abs(actual - expected) > comparison["tolerance"])
    assert outliers <= comparison["max_outliers"]
