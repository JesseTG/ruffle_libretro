"""The mouse cursor, which the core draws over the movie."""

import struct
from itertools import combinations

import numpy as np
from libretro.api.input import Key, KeyModifier, MouseState

from ruffle import RuffleSession, blank_movie, tag

GRAY = tag(9, bytes([128, 128, 128]))
"""A background that neither the black nor the white of a cursor blends into."""


def _push(value: bytes) -> bytes:
    return struct.pack("<BH", 0x96, len(value)) + value


_HIDE = (
    _push(b"\x07" + struct.pack("<i", 0))  # No arguments
    + _push(b"\0Mouse\0")
    + b"\x1c"  # GetVariable
    + _push(b"\0hide\0")
    + b"\x52\x17"  # CallMethod, Pop
)

HIDE_ON_CLICK = tag(
    12,
    _push(b"\0_root\0")
    + b"\x1c"  # GetVariable
    + _push(b"\0onMouseDown\0")
    + struct.pack("<BHxHH", 0x9B, 5, 0, len(_HIDE))  # DefineFunction, with no name or parameters
    + _HIDE
    + b"\x4f\0",  # SetMember, End
)
"""Sets ``_root.onMouseDown`` to a function that calls ``Mouse.hide()``."""


def test_stays_hidden_until_the_mouse_moves() -> None:
    with RuffleSession(blank_movie(tags=GRAY)) as session:
        session.run()
        session.run()
        blank = session.screenshot()
        assert (blank == blank[0, 0]).all()

        session.mouse = MouseState(x=100, y=50)
        session.run()

        assert not np.array_equal(session.screenshot(), blank)


def test_points_at_the_mouse() -> None:
    with RuffleSession(blank_movie(tags=GRAY)) as session:
        session.run()
        blank = session.screenshot()
        session.mouse = MouseState(x=100, y=50)
        session.run()
        drawn = (session.screenshot() != blank).any(axis=2)

    # The arrow's tip is its top left corner.
    assert drawn[50, 100]
    assert not drawn[:50].any()
    assert not drawn[:, :100].any()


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
