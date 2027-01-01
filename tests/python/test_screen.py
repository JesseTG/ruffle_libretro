"""How the movie fits the screen."""

import numpy as np
import pytest
from libretro.api.video import HardwareContext
from libretro.drivers.video import FrameBufferSpecial, MultiVideoDriver

from avm1 import assign, call, constant, function, get, script, trace
from ruffle import GRAY, RuffleSession, blank_movie, frontend


def box_movie(*statements: bytes) -> bytearray:
    """Return a movie with a white box of 330x240 in the middle of a gray stage of 550x400."""
    box = (
        call("_root.beginFill", constant(0xFFFFFF)),
        call("_root.moveTo", constant(110), constant(80)),
        call("_root.lineTo", constant(440), constant(80)),
        call("_root.lineTo", constant(440), constant(320)),
        call("_root.lineTo", constant(110), constant(320)),
        call("_root.endFill"),
    )
    return blank_movie(tags=GRAY + script(*box, *statements))


BOX = box_movie()


class ScreenSession(RuffleSession):
    """The core, and what the frontend knows about its picture."""

    @property
    def base_size(self) -> tuple[int, int]:
        assert self.geometry is not None
        return self.geometry.base_width, self.geometry.base_height

    @property
    def aspect_ratio(self) -> float:
        assert self.geometry is not None
        return self.geometry.aspect_ratio

    @property
    def size(self) -> tuple[int, int]:
        height, width, _ = self.screenshot().shape
        return width, height

    @property
    def box(self) -> tuple[int, int, int, int]:
        """The left, top, right, and bottom edges of the white box."""
        white = (self.screenshot() > 192).all(axis=2)
        columns, rows = np.flatnonzero(white.any(axis=0)), np.flatnonzero(white.any(axis=1))
        return int(columns[0]), int(rows[0]), int(columns[-1]) + 1, int(rows[-1]) + 1


@pytest.mark.parametrize("scale", [1, 3])
def test_resolution(video: MultiVideoDriver, scale: int) -> None:
    options = {"ruffle_resolution": str(scale)}
    with ScreenSession(BOX, video=video, options=options) as session:
        session.run()

        assert session.base_size == (550, 400)
        assert session.size == (550 * scale, 400 * scale)
        assert session.box == (110 * scale, 80 * scale, 440 * scale, 320 * scale)


def test_resolution_has_a_limit(video: MultiVideoDriver) -> None:
    movie = blank_movie(width=1000, height=10)
    with ScreenSession(movie, video=video, options={"ruffle_resolution": "8"}) as session:
        session.run()

        assert session.size == (4096, 41)


@pytest.mark.parametrize(
    ("display", "size"),
    [
        pytest.param(None, (550, 400), id="refused"),
        pytest.param((0, 0), (550, 400), id="unknown"),
        pytest.param((1100, 1000), (1100, 800), id="known"),
    ],
)
def test_matches_the_display(
    video: MultiVideoDriver, display: tuple[int, int] | None, size: tuple[int, int]
) -> None:
    with ScreenSession(BOX, display, video=video) as session:
        session.run()

        assert session.base_size == (550, 400)
        assert session.size == size


def test_matches_a_display_that_shows_up_later(video: MultiVideoDriver) -> None:
    with ScreenSession(BOX, video=video) as session:
        session.run()
        session.display = (1100, 800)
        session.run()

        assert session.size == (1100, 800)


def test_only_asks_again_on_reset_if_refused() -> None:
    with ScreenSession(BOX, display=None) as session:
        session.run()
        session.display = (1100, 800)
        session.run()
        assert session.size == (550, 400)

        session.reset()
        session.run()
        assert session.size == (1100, 800)


def test_resolution_during_the_movie(video: MultiVideoDriver) -> None:
    with ScreenSession("avm1/looping", video=video) as session:
        width, height = session.base_size
        for scale in (1, 3, 2, 1):
            session.options.variables["ruffle_resolution"] = str(scale)
            session.run()
            assert session.size == (width * scale, height * scale)

        assert session.traces == ["1", "2", "1", "2"]


def test_resolution_after_reset(video: MultiVideoDriver) -> None:
    with ScreenSession(BOX, video=video) as session:
        session.run()
        session.options.variables["ruffle_resolution"] = "2"
        session.reset()
        session.run()

        assert session.box == (220, 160, 880, 640)


def test_leaves_nothing_around_a_smaller_picture() -> None:
    opengl = frontend(HardwareContext.OPENGL_CORE)
    with ScreenSession(BOX, video=opengl, options={"ruffle_resolution": "2"}) as session:
        session.run()
        session.options.variables["ruffle_resolution"] = "1"
        session.run()

        # Shows as much of the framebuffer as the larger picture took.
        session.video.refresh(FrameBufferSpecial.HARDWARE, 1100, 800, 0)
        shot = session.screenshot()

    assert shot[:400, :550].all()
    assert not shot[400:].any()
    assert not shot[:, 550:].any()


@pytest.mark.parametrize(
    ("value", "width", "height"),
    [
        ("movie", 550, 400),
        ("display", 956, 400),
        ("4:3", 550, 413),
        ("16:10", 640, 400),
        ("16:9", 711, 400),
        ("21:9", 933, 400),
    ],
)
def test_aspect_ratio(value: str, width: int, height: int) -> None:
    options = {"ruffle_aspect_ratio": value, "ruffle_resolution": "1"}
    with ScreenSession(BOX, display=(3440, 1440), options=options) as session:
        session.run()

        assert session.base_size == session.size == (width, height)
        assert session.aspect_ratio == pytest.approx(width / height, rel=0.002)
        left, top, right, bottom = session.box
        assert (left + right, top + bottom) == pytest.approx((width, height), abs=1)


def test_aspect_ratio_during_the_movie() -> None:
    with ScreenSession("avm1/looping") as session:
        session.run()
        session.options.variables["ruffle_aspect_ratio"] = "16:9"
        session.run()

        assert session.aspect_ratio == pytest.approx(16 / 9)
        assert session.size == session.base_size
        assert session.traces == ["1", "2"]


@pytest.mark.parametrize(
    ("value", "name", "width", "box"),
    [
        ("show_all", "showAll", "550", (190, 80, 520, 320)),
        ("no_border", "noBorder", "550", (142, 45, 569, 355)),
        ("exact_fit", "exactFit", "550", (142, 80, 569, 320)),
        ("no_scale", "noScale", "711", (190, 80, 520, 320)),
    ],
)
def test_scale_mode(value: str, name: str, width: str, box: tuple[int, ...]) -> None:
    movie = box_movie(trace(get("Stage.scaleMode")), trace(get("Stage.width")))
    options = {"ruffle_aspect_ratio": "16:9", "ruffle_scale_mode": value}
    with ScreenSession(movie, options=options) as session:
        session.run()

        assert session.traces == [name, width]
        assert session.box == pytest.approx(box, abs=1)


def test_no_scale_follows_the_resolution() -> None:
    options = {"ruffle_resolution": "2", "ruffle_scale_mode": "no_scale"}
    with ScreenSession(box_movie(trace(get("Stage.width"))), options=options) as session:
        session.run()

        assert session.traces == ["550"]
        assert session.box == (220, 160, 880, 640)


@pytest.mark.parametrize(
    ("value", "wide", "tall"),
    [
        ("center", 125, 200),
        ("top", 125, 0),
        ("bottom", 125, 400),
        ("left", 0, 200),
        ("right", 250, 200),
        ("top_left", 0, 0),
        ("top_right", 250, 0),
        ("bottom_left", 0, 400),
        ("bottom_right", 250, 400),
    ],
)
def test_align(value: str, wide: int, tall: int) -> None:
    options = {"ruffle_align": value, "ruffle_aspect_ratio": "display", "ruffle_resolution": "1"}
    with ScreenSession(BOX, options=options) as session:
        session.display = (1600, 800)
        session.run()
        assert session.size == (800, 400)
        assert session.box == (110 + wide, 80, 440 + wide, 320)

        session.display = (1100, 1600)
        session.run()
        assert session.size == (550, 800)
        assert session.box == (110, 80 + tall, 440, 320 + tall)


@pytest.mark.parametrize(
    ("option", "member", "choice", "overrides"),
    [
        (
            "ruffle_scale_mode",
            "Stage.scaleMode",
            "noBorder",
            {"exact_fit": "exactFit", "show_all": "showAll"},
        ),
        ("ruffle_align", "Stage.align", "L", {"right": "R", "top": "T"}),
    ],
)
def test_overrides_the_movies_choice(
    option: str, member: str, choice: str, overrides: dict[str, str]
) -> None:
    choose = assign(member, constant(choice))
    # The movie chooses again in every frame, which must not undo an override.
    movie = blank_movie(
        tags=script(
            choose,
            assign("_root.onEnterFrame", function(trace(get(member)), choose)),
        )
    )
    with RuffleSession(movie) as session:
        session.run()
        for value in ("movie", *overrides, "movie"):
            session.options.variables[option] = value
            session.run()
            session.run()

        expected = (choice, *overrides.values(), choice)
        assert session.traces == [name for name in expected for _ in range(2)]

        # A movie that starts with the option set can't choose at all.
        session.options.variables[option] = next(iter(overrides))
        session.reset()
        session.run()
        session.run()

        assert session.traces[-1] == next(iter(overrides.values()))
