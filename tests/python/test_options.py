"""The core's options."""

import time
from typing import override

import numpy as np
import pytest
from libretro.api.av import retro_system_av_info
from libretro.api.options import retro_core_option_v2_definition
from libretro.ctypes import TypedPointer

from avm1 import assign, constant, function, get, script, trace
from ruffle import RuffleSession, blank_movie


class StubbornSession(RuffleSession):
    """The core in a frontend that sticks to the sample rate it started with."""

    @override
    def _set_system_av_info(self, info: TypedPointer[retro_system_av_info]) -> bool:
        return False


def definitions() -> dict[bytes, retro_core_option_v2_definition]:
    with RuffleSession(None, content=None) as session:
        assert session.options is not None
        assert session.options.definitions is not None
        return dict(session.options.definitions)


def test_definitions() -> None:
    options = {key: (o.category_key, o.default_value) for key, o in definitions().items()}

    assert options == {
        b"ruffle_audio_sample_rate": (b"audio_settings", b"44100"),
        b"ruffle_autoplay": (b"video_settings", b"true"),
        b"ruffle_context_menu": (b"content_settings", b"enabled"),
        b"ruffle_file_access_policy": (b"content_settings", b"never"),
        b"ruffle_letterbox": (b"video_settings", b"fullscreen"),
        b"ruffle_load_behavior": (b"content_settings", b"streaming"),
        b"ruffle_max_execution_duration": (b"content_settings", b"15"),
        b"ruffle_quality": (b"video_settings", b"high"),
        b"ruffle_spoofed_url": (b"content_settings", b"none"),
        b"ruffle_web_browser_access": (b"content_settings", b"off"),
    }


@pytest.mark.xfail(reason="ruffle_spoofed_url has https_localhost twice")
def test_values() -> None:
    for key, option in definitions().items():
        values = [value.value for value in option.values if value.value]
        assert option.default_value in values, key
        assert len(values) == len(set(values)), key


@pytest.mark.parametrize(("value", "frames"), [("44100", 1470), ("48000", 1600)])
def test_audio_sample_rate(value: str, frames: int) -> None:
    options = {"ruffle_audio_sample_rate": value}
    with RuffleSession(blank_movie(fps=30), options=options) as session:
        session.run()

        av_info = session.video.system_av_info
        assert av_info is not None
        assert av_info.timing.sample_rate == int(value)
        assert len(session.audio.buffer) == frames * 2  # Two channels


@pytest.mark.parametrize(
    ("frontend", "sample_rate"), [(RuffleSession, 48000), (StubbornSession, 44100)]
)
def test_audio_sample_rate_after_reset(frontend: type[RuffleSession], sample_rate: int) -> None:
    with frontend("avm1/looping") as session:
        session.run()
        session.options.variables["ruffle_audio_sample_rate"] = "48000"
        session.reset()
        session.run()  # The core only asks for the new sample rate.
        before = len(session.audio.buffer)
        session.run()

        assert session.traces == ["1", "1"]
        assert session.core.get_system_av_info().timing.sample_rate == sample_rate
        assert len(session.audio.buffer) - before == sample_rate // 24 * 2  # Two channels


@pytest.mark.parametrize(("value", "traces"), [("true", ["1", "2"]), ("false", [])])
def test_autoplay(value: str, traces: list[str]) -> None:
    with RuffleSession("avm1/looping", options={"ruffle_autoplay": value}) as session:
        session.run()
        session.run()

        assert session.traces == traces


def test_autoplay_after_reset() -> None:
    with RuffleSession("avm1/looping", options={"ruffle_autoplay": "false"}) as session:
        session.run()
        session.options.variables["ruffle_autoplay"] = "true"
        session.run()
        assert session.traces == []

        session.reset()
        session.run()
        assert session.traces == ["1"]


@pytest.mark.parametrize("value", ["streaming", "blocking", "delayed"])
def test_load_behavior(value: str) -> None:
    with RuffleSession("avm1/looping", options={"ruffle_load_behavior": value}) as session:
        session.run()
        session.run()

        assert session.traces == ["1", "2"]


def test_letterbox() -> None:
    # The core rounds the stage's width up, which leaves half a pixel on each side.
    movie = blank_movie(width=10.6, height=10)
    with RuffleSession(movie, options={"ruffle_letterbox": "on"}) as session:
        session.run()
        letterboxed = session.screenshot()

        # This takes effect while the movie plays.
        session.options.variables["ruffle_letterbox"] = "off"
        session.run()
        full = session.screenshot()

    assert np.all(letterboxed[:, [0, -1]] < 255)
    assert np.all(full == 255)


def test_max_execution_duration() -> None:
    options = {"ruffle_max_execution_duration": "10"}
    with RuffleSession("avm1/timeout", options=options) as session:  # Never finishes a frame.
        start = time.monotonic()
        session.run()

        assert 10 <= time.monotonic() - start < 15


@pytest.mark.xfail(reason='"No Limit" is too large for the core, which falls back to 15 s')
def test_no_max_execution_duration() -> None:
    values = definitions()[b"ruffle_max_execution_duration"].values
    [no_limit] = [value.value for value in values if value.label == b"No Limit"]

    assert no_limit is not None
    assert int(no_limit) < 2**64  # The core parses it as a u64.


def test_quality_after_the_movie_sets_it() -> None:
    movie = blank_movie(
        tags=script(
            assign("_root._quality", constant("LOW")),
            assign("_root.onEnterFrame", function(trace(get("_root._quality")))),
        )
    )
    with RuffleSession(movie) as session:
        session.run()
        session.run()
        assert session.traces[-1] == "LOW"

        session.options.variables["ruffle_letterbox"] = "on"
        session.run()
        assert session.traces[-1] == "LOW"

        session.options.variables["ruffle_quality"] = "medium"
        session.run()
        assert session.traces[-1] == "MEDIUM"


@pytest.mark.xfail(reason="the core never reads ruffle_spoofed_url")
def test_spoofed_url() -> None:
    options = {"ruffle_spoofed_url": "https_localhost"}
    with RuffleSession("avm1/movieclip_default_state", options=options) as session:
        session.run()

        assert "_url = https://localhost" in session.traces
