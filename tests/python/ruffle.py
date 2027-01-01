"""The core, as the tests use it."""

import logging
import math
import os
import struct
from collections.abc import Iterator
from dataclasses import replace
from pathlib import Path
from typing import Any, override

import numpy as np
from libretro import Session
from libretro.api.input import MouseState
from libretro.api.video import HardwareContext, retro_display_metadata
from libretro.ctypes import TypedPointer
from libretro.drivers.input import IterableInputDriver
from libretro.drivers.video import DEFAULT_DRIVER_MAP, ModernGlVideoDriver, MultiVideoDriver
from libretro.error import UnsupportedEnvCall

TRACE_PREFIX = "[ruffle_libretro::backend::log] "


def ruffle_test(name: str) -> Path:
    """Return the folder of one of Ruffle's own tests, such as ``avm1/trace``."""
    return Path(os.environ["RUFFLE_LIBRETRO_SWFS"], name)


def tag(code: int, body: bytes) -> bytes:
    """Return one of the tags that a movie consists of."""
    return struct.pack("<HI", code << 6 | 0x3F, len(body)) + body


GRAY = tag(9, bytes([128, 128, 128]))
"""Sets a background that neither black nor white blends into."""


def blank_movie(
    width: float = 550, height: float = 400, fps: float = 24, tags: bytes = b""
) -> bytearray:
    """Return a movie of one frame, which is silent and empty unless ``tags`` add to it."""
    # The stage is a rectangle in twentieths of a pixel. Each edge gets as many bits as the largest needs.
    edges = (0, round(width * 20), 0, round(height * 20))
    size = max(edges).bit_length() + 1
    bits = f"{size:05b}" + "".join(f"{edge:0{size}b}" for edge in edges)
    length = math.ceil(len(bits) / 8)
    stage = int(bits.ljust(length * 8, "0"), 2).to_bytes(length)

    show_frame, end = 1 << 6, 0
    body = stage + struct.pack("<HH", round(fps * 256), 1)
    body += tags + struct.pack("<HH", show_frame, end)
    return bytearray(struct.pack("<3sBI", b"FWS", 8, 8 + len(body)) + body)


class OpenGlDriver(ModernGlVideoDriver):
    """Shares its context with the core, as it fails to make the core one of its own."""

    @property
    @override
    def shared_context(self) -> bool:
        return False

    @shared_context.setter
    @override
    def shared_context(self, value: bool) -> None:
        if value:
            raise UnsupportedEnvCall("The core has to share this driver's context")


def frontend(
    *contexts: HardwareContext, preferred: HardwareContext | None = None
) -> MultiVideoDriver:
    """Return the video driver of a frontend that only has some of the hardware contexts."""
    drivers = {
        **DEFAULT_DRIVER_MAP,
        HardwareContext.OPENGL: OpenGlDriver,
        HardwareContext.OPENGL_CORE: OpenGlDriver,
    }
    offered = {context: drivers[context] for context in (HardwareContext.NONE, *contexts)}
    return MultiVideoDriver(offered, preferred)


class RuffleSession(Session):
    """The core, playing one of Ruffle's own tests or the contents of a movie."""

    mouse: MouseState
    """What the core sees the next time it asks. Moves and the wheel only count once."""

    display: tuple[int, int] | None
    """The display's size. Zeros if the frontend doesn't know it, and ``None`` if it can't tell."""

    def __init__(
        self,
        movie: str | bytearray | None,
        display: tuple[int, int] | None = (0, 0),
        **drivers: Any,
    ) -> None:
        self.mouse = MouseState()
        self.display = display
        content = ruffle_test(movie) / "test.swf" if isinstance(movie, str) else movie
        # By default, how much of a large movie loads in time depends on the computer's speed.
        options = {"ruffle_load_behavior": "blocking"} | drivers.pop("options", {})
        drivers = {
            "input": IterableInputDriver(self._poll_mouse),
            "options": options,
            "video": frontend(HardwareContext.VULKAN),
        } | drivers
        super().__init__(os.environ["RUFFLE_LIBRETRO_CORE"], content, **drivers)

    def _poll_mouse(self) -> Iterator[MouseState]:
        while True:
            state = self.mouse
            self.mouse = replace(state, x=0, y=0, wheel_up=False, wheel_down=False)
            yield state

    @override
    def _get_display_metadata(self, metadata: TypedPointer[retro_display_metadata]) -> bool:
        if self.display is None or not super()._get_display_metadata(metadata):
            return False

        metadata[0].geo.native_width, metadata[0].geo.native_height = self.display
        return True

    @override
    def run(self, frames: float = 1) -> None:
        """
        Run the core once, for as long as some number of the movie's frames take.

        With 0 frames, the movie gets its input but stays where it is.
        """
        av_info, frame_time = self.video.system_av_info, self.timing.frame_time_callback
        assert av_info is not None
        assert frame_time is not None

        # The session passes this on as the time since the last frame.
        frame_time.reference = math.ceil(frames * 1_000_000 / av_info.timing.fps)
        super().run()

    @property
    def traces(self) -> list[str]:
        """Everything the movie has passed to ``trace()``."""
        assert self.log is not None
        messages = [r.getMessage() for r in self.log.records if r.levelno == logging.INFO]
        return [m.removeprefix(TRACE_PREFIX) for m in messages if m.startswith(TRACE_PREFIX)]

    def screenshot(self) -> np.ndarray[tuple[int, int, int], np.dtype[np.uint8]]:
        """Return what's on screen as rows of RGB pixels."""
        shot = self.video.screenshot()
        assert shot is not None
        pixels = np.frombuffer(shot.data, np.uint8).reshape(shot.height, shot.width, 4)
        return pixels[:, :, :3]
