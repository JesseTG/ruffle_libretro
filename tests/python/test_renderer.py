"""How the core picks a renderer, and how it copes with the context that it gets."""

import sys
from collections.abc import Callable
from functools import partial
from typing import Any, override

import numpy as np
import pytest
from libretro.api.log import LogLevel
from libretro.api.video import HardwareContext
from libretro.drivers.video import (
    ArrayVideoDriver,
    FrameBufferSpecial,
    MultiVideoDriver,
    UnsupportedContextError,
    VideoDriver,
)

from ruffle import OpenGlDriver, RuffleSession, frontend

VULKAN = HardwareContext.VULKAN
OPENGL = HardwareContext.OPENGL
OPENGL_CORE = HardwareContext.OPENGL_CORE
OPENGL_ES = HardwareContext.OPENGLES3

GRADIENTS = "visual/gradient_issue_9892"


def name(value: Any) -> str | None:
    """Name a context in a test's ID, as pytest would use its number."""
    return value.name if isinstance(value, HardwareContext) else None


def play(renderer: str, video: MultiVideoDriver) -> RuffleSession:
    return RuffleSession("avm1/looping", video=video, options={"ruffle_renderer": renderer})


def only_opengl(driver: Callable[[], OpenGlDriver]) -> MultiVideoDriver:
    return MultiVideoDriver({HardwareContext.NONE: ArrayVideoDriver, OPENGL_CORE: driver})


@pytest.mark.parametrize(
    ("renderer", "preferred", "expected"),
    [
        ("auto", None, VULKAN),
        ("auto", VULKAN, VULKAN),
        ("auto", OPENGL_CORE, OPENGL_CORE),
        ("vulkan", OPENGL_CORE, VULKAN),
        ("opengl", VULKAN, OPENGL_CORE),
    ],
    ids=name,
)
def test_choice(
    renderer: str, preferred: HardwareContext | None, expected: HardwareContext
) -> None:
    with play(renderer, frontend(VULKAN, OPENGL_CORE, preferred=preferred)) as session:
        session.run()

        assert session.video.active_context == expected


@pytest.mark.parametrize(
    ("renderer", "offered", "warns"),
    [("auto", OPENGL_CORE, False), ("vulkan", OPENGL_CORE, True), ("opengl", VULKAN, True)],
    ids=name,
)
def test_substitute(renderer: str, offered: HardwareContext, warns: bool) -> None:
    with play(renderer, frontend(offered)) as session:
        session.run()

        assert session.video.active_context == offered
        assert session.message is not None
        levels = [message.level for message in session.message.message_exts]
        assert levels == ([LogLevel.WARNING] if warns else [])


@pytest.mark.parametrize(
    ("renderer", "preferred", "expected"),
    [
        ("auto", None, [VULKAN, OPENGL_CORE, OPENGL, OPENGL_ES]),
        # A frontend on OpenGL ES may also say that it prefers OpenGL.
        ("auto", OPENGL, [OPENGL, OPENGL_CORE, OPENGL_ES, VULKAN]),
        ("vulkan", OPENGL, [VULKAN, OPENGL, OPENGL_CORE, OPENGL_ES]),
        ("opengl", VULKAN, [OPENGL_CORE, OPENGL, OPENGL_ES, VULKAN]),
    ],
    ids=name,
)
def test_tries_everything(
    renderer: str, preferred: HardwareContext | None, expected: list[HardwareContext]
) -> None:
    requests: list[HardwareContext] = []

    def refuse(context: HardwareContext) -> VideoDriver:
        requests.append(context)
        raise UnsupportedContextError(f"No {context!r}")

    drivers = {context: partial(refuse, context) for context in HardwareContext}
    video = MultiVideoDriver({**drivers, HardwareContext.NONE: ArrayVideoDriver}, preferred)
    with pytest.raises(RuntimeError, match="Failed to load game"), play(renderer, video):
        pass

    if sys.platform == "darwin":  # Its compatibility contexts are too old.
        expected = [context for context in expected if context != OPENGL]
    assert requests == expected


@pytest.mark.parametrize("context", [OPENGL_CORE, OPENGL], ids=name)
def test_keeps_drawing_with_opengl(context: HardwareContext) -> None:
    if sys.platform == "darwin" and context == OPENGL:
        pytest.skip("macOS's compatibility contexts are too old")

    for _ in range(2):  # Two games
        with RuffleSession(GRADIENTS, video=frontend(context)) as session:
            session.run()
            before = session.screenshot().astype(np.int16)
            session.reset()
            session.run()

            assert before.std() > 0
            # Apple's renderer doesn't always round the same way.
            np.testing.assert_allclose(session.screenshot(), before, rtol=0, atol=2)


@pytest.mark.parametrize("version", [(3, 3), (4, 1)])
def test_draws_with_an_old_context_or_refuses_it(version: tuple[int, int]) -> None:
    # Some systems give the core a newer one. wgpu can draw all black on these two,
    # see https://github.com/gfx-rs/wgpu/issues/11427.
    video = only_opengl(partial(OpenGlDriver, gl_version=version))
    with RuffleSession(GRADIENTS, video=video) as session:
        session.run()  # Leaves the block if the core has already shut down.

        assert session.screenshot().std() > 0
        return

    assert session.message is not None
    [message] = session.message.message_exts
    assert message.level == LogLevel.ERROR


def test_leaves_a_new_context_alone() -> None:
    class CarelessDriver(OpenGlDriver):
        """Replaces its context without telling the core."""

        @override
        def destroy_hw_context(self) -> None:
            pass

    with play("auto", only_opengl(CarelessDriver)) as session:
        session.run()
        session.video.reinit()

        # The core's objects are gone, and their names are this driver's now.
        for _ in range(2):  # Each frame warns of the OpenGL errors from the last.
            session.video.refresh(FrameBufferSpecial.HARDWARE, 550, 400, 0)

    assert session.is_shutdown
