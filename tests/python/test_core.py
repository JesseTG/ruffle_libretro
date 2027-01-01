"""Loading the core and its movies."""

import os
import sys
import tomllib
from pathlib import Path

import pytest
from libretro import Core

from avm1 import call, constant, script
from ruffle import RuffleSession, blank_movie


def test_system_info() -> None:
    manifest = Path(__file__).parents[2] / "Cargo.toml"
    version: str = tomllib.loads(manifest.read_text("utf-8"))["package"]["version"]

    info = Core(os.environ["RUFFLE_LIBRETRO_CORE"]).get_system_info()

    assert info.library_name == b"Ruffle"
    assert info.library_version == version.encode()
    assert info.valid_extensions == b"swf"
    assert not info.need_fullpath
    assert not info.block_extract


@pytest.mark.parametrize("content", [b"", b"This isn't a movie."], ids=["empty", "text"])
def test_rejects_other_files(content: bytes) -> None:
    with (
        pytest.raises(RuntimeError, match="Failed to load game"),
        RuffleSession(bytearray(content)),
    ):
        pass


def test_rejects_no_content() -> None:
    with RuffleSession(None, content=None) as session:
        assert not session.core.load_game(None)


@pytest.mark.parametrize(
    ("width", "height", "fps"),
    [(550, 400, 24), (1920, 1080, 60), (320, 240, 23.9765625), (1, 1, 120)],
)
def test_av_info(width: int, height: int, fps: float) -> None:
    with RuffleSession(blank_movie(width, height, fps)) as session:
        av_info = session.video.system_av_info
        assert av_info is not None
        session.run()
        shot = session.screenshot()

    geometry, timing = av_info.geometry, av_info.timing
    assert (geometry.base_width, geometry.base_height) == (width, height)
    assert (geometry.max_width, geometry.max_height) == (4096, 4096)  # Room for any resolution.
    assert geometry.aspect_ratio == pytest.approx(width / height)
    assert (timing.fps, timing.sample_rate) == (fps, 44100)
    assert shot.shape == (height, width, 3)


@pytest.mark.xfail(reason="the core always asks for 1/60 s")
def test_frame_time_reference() -> None:
    with RuffleSession(blank_movie(fps=24)) as session:
        callback = session.timing.frame_time_callback
        assert callback is not None
        assert callback.reference == pytest.approx(1_000_000 / 24, abs=1)


def test_plays_at_the_movies_pace() -> None:
    with RuffleSession("avm1/looping") as session:
        for _ in range(6):
            session.run(0.5)

        assert session.traces == ["1", "2", "1"]


def test_reset() -> None:
    with RuffleSession("avm1/looping") as session:
        session.run()
        session.reset()
        session.run()

        assert session.traces == ["1", "1"]


@pytest.mark.parametrize(("command", "quits"), [("quit", True), ("fullscreen", False)])
def test_fscommand(command: str, quits: bool) -> None:
    # A movie's fscommand() compiles to a URL like this.
    ask = call("_root.getURL", constant(f"FSCommand:{command}"))

    with RuffleSession(blank_movie(tags=script(ask))) as session:
        session.run()

        assert session.is_shutdown == quits


def test_reset_after_a_panic() -> None:
    # Ruffle's own runner expects this movie to panic too.
    with RuffleSession("from_gnash/misc-ming.all/get_frame_number_test") as session:
        for _ in range(6):
            session.run()
        start = session.traces[0]

        assert session.log is not None
        if not any("panicked" in record.getMessage() for record in session.log.records):
            pytest.skip("this movie only makes debug builds panic")

        session.reset()
        for _ in range(6):
            session.run()  # Leaves the block if the core has already shut down.

    # The first player had some traces left, which it finished on its way out.
    assert session.traces.count(start) == 2


def test_loads_again() -> None:
    for _ in range(2):
        with RuffleSession("avm1/looping") as session:
            session.run()
            session.run()

            assert session.traces == ["1", "2"]


@pytest.mark.skipif(sys.platform != "linux", reason="this is about Linux")
def test_loads_without_a_display(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("DISPLAY", raising=False)
    monkeypatch.delenv("WAYLAND_DISPLAY", raising=False)

    with RuffleSession("avm1/looping") as session:
        session.run()
