"""The mouse cursor, which the core draws over the movie."""

from itertools import combinations

import numpy as np
import pytest
from libretro.api.input import Key, KeyModifier, MouseState
from libretro.drivers.video import MultiVideoDriver

from avm1 import assign, call, function, script
from ruffle import GRAY, RuffleSession, blank_movie

HIDE_ON_CLICK = script(assign("_root.onMouseDown", function(call("Mouse.hide"))))


def test_stays_hidden_until_the_mouse_moves() -> None:
    with RuffleSession(blank_movie(tags=GRAY)) as session:
        session.run()
        session.run()
        blank = session.screenshot()
        assert (blank == blank[0, 0]).all()

        session.mouse = MouseState(x=100, y=50)
        session.run()

        assert not np.array_equal(session.screenshot(), blank)


@pytest.mark.parametrize("scale", [1, 2])
def test_points_at_the_mouse(video: MultiVideoDriver, scale: int) -> None:
    movie, options = blank_movie(tags=GRAY), {"ruffle_resolution": str(scale)}
    with RuffleSession(movie, video=video, options=options) as session:
        session.run()
        blank = session.screenshot()
        session.mouse = MouseState(x=100, y=50)
        session.run()
        drawn = (session.screenshot() != blank).any(axis=2)

    # The arrow's tip is its top left corner.
    assert drawn[50 * scale, 100 * scale]
    assert not drawn[: 50 * scale].any()
    assert not drawn[:, : 100 * scale].any()


def test_stays_in_sight_at_the_far_corner() -> None:
    with RuffleSession(blank_movie(tags=GRAY)) as session:
        session.run()
        blank = session.screenshot()
        session.mouse = MouseState(x=9999, y=9999)  # The core stops it one pixel past the last.
        session.run()

        assert not np.array_equal(session.screenshot(), blank)


def test_leaves_no_trail() -> None:
    with RuffleSession(blank_movie(tags=GRAY)) as session:
        session.run()
        blank = session.screenshot()
        session.mouse = MouseState(x=100, y=50)
        session.run()
        session.mouse = MouseState(x=200, y=100)
        session.run()
        drawn = (session.screenshot() != blank).any(axis=2)

    assert drawn[150, 300]
    assert not drawn[:150].any()
    assert not drawn[:, :300].any()


def test_hides_when_the_movie_says_so() -> None:
    with RuffleSession(blank_movie(tags=GRAY + HIDE_ON_CLICK)) as session:
        session.run()
        blank = session.screenshot()
        session.mouse = MouseState(x=100, y=50)
        session.run()
        shown = session.screenshot()
        session.mouse = MouseState(left=True)
        session.run(0)  # The movie stays as it is, so the cursor's absence is all that's new.
        hidden = session.screenshot()

    assert not np.array_equal(shown, blank)
    assert np.array_equal(hidden, blank)


def test_takes_the_shape_that_the_movie_asks_for() -> None:
    # The movie sets Mouse.cursor when a digit is pressed: arrow, button, I-beam, hand.
    with RuffleSession("avm2/flash_ui_mouse_cursor") as session:
        session.run()
        shots = [session.screenshot()]
        session.mouse = MouseState(x=300, y=300)  # Away from what the movie draws.

        for digit in "1234":
            session.input.keyboard_event(True, Key(ord(digit)), digit, KeyModifier.NONE)
            session.run()
            session.input.keyboard_event(False, Key(ord(digit)), digit, KeyModifier.NONE)
            session.run()
            shots.append(session.screenshot())

    for one, other in combinations(shots, 2):
        assert not np.array_equal(one, other)
