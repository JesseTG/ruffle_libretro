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


def test_keeps_its_image_after_a_panic(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("RUST_LOG", "ruffle_libretro=debug")

    # Ruffle's own runner expects this movie to panic too.
    with RuffleSession("from_gnash/misc-ming.all/get_frame_number_test") as session:
        for _ in range(10):
            session.run()  # Leaves the block if the core has already shut down.

    assert session.log is not None
    messages = [record.getMessage() for record in session.log.records]
    if not any("panicked" in message for message in messages):
        pytest.skip("this movie only makes debug builds panic")

    # The frontend can draw the image until it has the core destroy the context.
    order = [
        "[ruffle_libretro::core::core] The player panicked earlier, core will now exit.",
        "[ruffle_libretro::core::core] Core::on_hw_context_destroyed()",
        "[ruffle_libretro::backend::render::vulkan] VulkanWgpuRenderBackend::drop",
    ]
    assert [message for message in messages if message in order] == order
