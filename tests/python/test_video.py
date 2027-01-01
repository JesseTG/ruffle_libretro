"""What the core draws."""

import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Event
from typing import Any

import numpy as np
import pytest
from libretro.api.input import MouseState
from libretro.api.video import HardwareContext
from libretro.api.video.vulkan import retro_hw_render_interface_vulkan
from libretro.drivers.video import ArrayVideoDriver, MultiVideoDriver
from PIL import Image

from avm1 import call, constant, get, script, trace
from ruffle import RuffleSession, blank_movie, ruffle_test

GRADIENTS = "visual/gradient_issue_9892"

TRIANGLE = blank_movie(
    tags=script(
        call("_root.beginFill", constant(0)),
        call("_root.lineTo", constant(100), constant(50)),
        call("_root.lineTo", constant(0), constant(100)),
        call("_root.endFill"),
        trace(get("_root._quality")),
    )
)
"""Draws a black triangle, and traces its quality."""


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


def test_matches_flash_player(video: MultiVideoDriver, tmp_path: Path) -> None:
    with Image.open(ruffle_test(GRADIENTS) / "output.expected.png") as image:
        expected = np.asarray(image.convert("RGB"), np.int16)

    with RuffleSession(GRADIENTS, video=video) as session:
        session.run()
        actual = session.screenshot()

    Image.fromarray(actual).save(tmp_path / "actual.png")  # Stays if the test fails.

    options = tomllib.loads((ruffle_test(GRADIENTS) / "test.toml").read_text("utf-8"))
    comparison = options["image_comparisons"]["output"]
    outliers = np.count_nonzero(np.abs(actual - expected) > comparison["tolerance"])
    # Some drivers run the shader for each sample, such as Apple's. That smooths more edges.
    assert outliers <= 1.25 * comparison["max_outliers"]


@pytest.mark.parametrize(
    "value", ["low", "medium", "high", "best", "8x8", "8x8linear", "16x16", "16x16linear"]
)
def test_quality(video: MultiVideoDriver, value: str) -> None:
    with RuffleSession(TRIANGLE, video=video, options={"ruffle_quality": value}) as session:
        session.run()

        # Flash Player doesn't tell movies whether a quality is linear.
        assert session.traces == [value.removesuffix("linear").upper()]
        assert session.screenshot().std() > 0


def test_quality_smooths_edges(video: MultiVideoDriver) -> None:
    with RuffleSession(TRIANGLE, video=video, options={"ruffle_quality": "low"}) as session:
        session.run()
        low = session.screenshot()
        session.options.variables["ruffle_quality"] = "high"
        session.run()
        high = session.screenshot()

    assert len(np.unique(low)) == 2  # Black and white
    assert len(np.unique(high)) > 2


def test_passes_validation(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capfd: pytest.CaptureFixture[str]
) -> None:
    settings = tmp_path / "vk_layer_settings.txt"
    settings.write_text(
        "khronos_validation.debug_action = VK_DBG_LAYER_ACTION_LOG_MSG\n"
        "khronos_validation.report_flags = error,info\n"
        # Naga breaks this rule in egui's shader, and wgpu mutes it too.
        # See https://github.com/gfx-rs/wgpu/issues/7696.
        "khronos_validation.message_id_filter = VUID-StandaloneSpirv-None-10684\n"
    )
    monkeypatch.setenv("VK_LAYER_SETTINGS_PATH", str(settings))
    monkeypatch.setenv("VK_INSTANCE_LAYERS", "VK_LAYER_KHRONOS_validation")

    with RuffleSession(GRADIENTS) as session:
        session.run()
        session.mouse = MouseState(x=1, y=1, right=True)  # Brings up the cursor and the menu.
        for resolution in ("1", "2"):
            session.options.variables["ruffle_resolution"] = resolution
            for _ in range(3):  # Long enough for the driver to be done with the last picture.
                session.run()
        session.options.variables["ruffle_resolution"] = "1"
        session.reset()
        for _ in range(3):
            session.run()

    output = capfd.readouterr().out
    if "Validation Information: " not in output:  # The layer always says what it checks.
        pytest.skip("Khronos's Vulkan validation layer isn't installed")

    assert "Validation Error: " not in output


def test_waits_for_the_frontends_queue(monkeypatch: pytest.MonkeyPatch) -> None:
    with RuffleSession("avm1/looping") as session:
        session.run()

        interface = session.video.hw_render_interface
        assert isinstance(interface, retro_hw_render_interface_vulkan)
        handle, lock, unlock = interface.handle, interface.lock_queue, interface.unlock_queue
        assert handle and lock and unlock

        locked, drew = Event(), Event()
        refresh = session.video.refresh

        def use_queue() -> bool:
            """Act like a frontend's video thread. Return whether the core drew meanwhile."""
            lock(handle)
            locked.set()
            drew_meanwhile = drew.wait(1)
            unlock(handle)
            return drew_meanwhile

        def note_refresh(*args: Any) -> None:
            drew.set()
            refresh(*args)

        monkeypatch.setattr(session.video, "refresh", note_refresh)
        with ThreadPoolExecutor() as pool:
            drew_meanwhile = pool.submit(use_queue)
            locked.wait()
            session.run()

        assert drew.is_set()
        assert not drew_meanwhile.result()


def test_shuts_down_without_its_context(video: MultiVideoDriver) -> None:
    with RuffleSession("avm1/looping", video=video) as session:
        session.run()
        session.video.destroy_hw_context()
        session.run()

        assert session.is_shutdown


def test_unloads_without_shutting_down(video: MultiVideoDriver) -> None:
    with RuffleSession("avm1/looping", video=video) as session:
        session.run()

    # RetroArch 1.22.2 would shut down the next movie instead of this one.
    assert not session.is_shutdown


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
        "[ruffle_libretro::backend::render::vulkan] VulkanContext::drop",
    ]
    assert [message for message in messages if message in order] == order
