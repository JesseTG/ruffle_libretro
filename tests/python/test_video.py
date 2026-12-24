"""What the core draws."""

import tomllib
from pathlib import Path

import numpy as np
import pytest
from libretro.api.video import HardwareContext
from libretro.drivers.video import ArrayVideoDriver
from PIL import Image

from ruffle import RuffleSession, ruffle_test

GRADIENTS = "visual/gradient_issue_9892"


def test_uses_vulkan() -> None:
    with RuffleSession("avm1/looping") as session:
        session.run()

        assert session.video.active_context == HardwareContext.VULKAN


def test_needs_a_gpu() -> None:
    with (
        pytest.raises(RuntimeError, match="Failed to load game"),
        RuffleSession("avm1/looping", video=ArrayVideoDriver()),
    ):
        pass


def test_matches_flash_player(tmp_path: Path) -> None:
    with Image.open(ruffle_test(GRADIENTS) / "output.expected.png") as image:
        expected = np.asarray(image.convert("RGB"), np.int16)

    with RuffleSession(GRADIENTS) as session:
        session.run()
        actual = session.screenshot()

    Image.fromarray(actual).save(tmp_path / "actual.png")  # Stays if the test fails.

    options = tomllib.loads((ruffle_test(GRADIENTS) / "test.toml").read_text("utf-8"))
    comparison = options["image_comparisons"]["output"]
    outliers = np.count_nonzero(np.abs(actual - expected) > comparison["tolerance"])
    assert outliers <= comparison["max_outliers"]


@pytest.mark.parametrize("value", ["0", "2", "4"])
def test_msaa(value: str) -> None:
    with RuffleSession(GRADIENTS, options={"ruffle_msaa": value}) as session:
        session.run()

        assert session.screenshot().std() > 0


def test_shuts_down_without_its_context() -> None:
    with RuffleSession("avm1/looping") as session:
        session.run()
        session.video.destroy_hw_context()
        session.run()  # Leaves the block if the core has already shut down.

    assert session.is_shutdown
