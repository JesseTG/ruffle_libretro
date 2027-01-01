"""The menu that a right click opens."""

from collections.abc import Callable, Iterator

import numpy as np
import pytest
from libretro.api.input import Key, KeyModifier, MouseState

from avm1 import assign, call, constant, function, get, new, script, trace
from ruffle import GRAY, RuffleSession, blank_movie

ITEMS = script(
    assign("_root.menu", new("ContextMenu")),
    *(
        call(
            "_root.menu.customItems.push",
            new(
                "ContextMenuItem",
                constant(name),
                function(trace(constant(name))),
                constant(False),  # No separator
                constant(enabled),
            ),
        )
        for name, enabled in [("disabled", False), ("enabled", True)]
    ),
)
"""Adds two items to the end of the menu. Each traces its name if it's picked."""

LISTENER = script(
    assign("listener", new("Object")),
    *(
        assign(f"listener.{event}", function(trace(constant(event))))
        for event in ("onKeyDown", "onKeyUp", "onMouseDown", "onMouseMove", "onMouseUp")
    ),
    call("Key.addListener", get("listener")),
    call("Mouse.addListener", get("listener")),
)
"""Traces the name of every event that the movie gets."""


class MenuSession(RuffleSession):
    """The core, with a mouse that goes where it's told."""

    position = (0, 0)

    def move(self, x: int, y: int, *, left: bool = False) -> None:
        old_x, old_y = self.position
        self.position = (x, y)
        self.mouse = MouseState(x=x - old_x, y=y - old_y, left=left)
        self.run()

    def click(self, x: int, y: int, *, right: bool = False) -> None:
        self.move(x, y)
        self.mouse = MouseState(left=not right, right=right)
        self.run()
        self.mouse = MouseState()
        self.run(5)  # Long enough for a menu to fade in.

    def open_menu(self, x: int, y: int) -> np.ndarray[tuple[int, int], np.dtype[np.bool_]]:
        """Right-click somewhere, and return which pixels change."""
        self.move(x, y)
        before = self.screenshot()
        self.click(x, y, right=True)
        return (self.screenshot() != before).any(axis=2)

    def click_items(self, x: int, y: int, until: Callable[[], object] = lambda: False) -> None:
        """Click down the menu that a right click opens, until something happens or it ends."""
        for row in np.flatnonzero(self.open_menu(x, y).any(axis=1))[::5]:
            self.click(x, y, right=True)  # Does nothing if the menu is still open.
            self.click(x + 20, int(row))
            if until():
                break

    def press(self, key: Key) -> None:
        for down in (True, False):
            self.input.keyboard_event(down, key, "\0", KeyModifier.NONE)
            self.run()


@pytest.fixture
def session() -> Iterator[MenuSession]:
    with MenuSession(blank_movie(tags=GRAY + ITEMS)) as session:
        session.run()
        yield session


def test_opens_at_the_mouse(session: MenuSession) -> None:
    drawn = session.open_menu(100, 50)

    assert drawn.any()
    assert not drawn[:50].any()
    assert not drawn[:, :100].any()


@pytest.mark.parametrize(("x", "y"), [(530, 100), (100, 380), (530, 380)])
def test_stays_on_the_stage(session: MenuSession, x: int, y: int) -> None:
    whole = session.open_menu(100, 100)
    session.press(Key.ESCAPE)
    drawn = session.open_menu(x, y)

    for axis in (0, 1):
        assert np.count_nonzero(drawn.any(axis)) == np.count_nonzero(whole.any(axis))


def test_grows_with_the_resolution(session: MenuSession) -> None:
    small = session.open_menu(100, 50)
    session.press(Key.ESCAPE)
    session.options.variables["ruffle_resolution"] = "2"
    large = session.open_menu(100, 50)

    for axis in (0, 1):
        twice = 2 * np.count_nonzero(small.any(axis))
        assert np.count_nonzero(large.any(axis)) == pytest.approx(twice, abs=2)

    rows = np.flatnonzero(large.any(axis=1))
    session.click(120, int(rows[-40]) // 2)  # The last item, past the menu's shadow.
    assert session.traces == ["enabled"]


def test_moves_to_a_right_click_elsewhere(session: MenuSession) -> None:
    rows = np.flatnonzero(session.open_menu(300, 200).any(axis=1))
    expected = session.screenshot()
    session.press(Key.ESCAPE)

    session.open_menu(100, 50)
    session.click(300, 200, right=True)
    assert np.array_equal(session.screenshot(), expected)

    session.click(320, int(rows[-20]))  # The last item, past the menu's shadow.
    assert session.traces == ["enabled"]


def test_closes_on_a_click_elsewhere(session: MenuSession) -> None:
    session.move(400, 300)
    before = session.screenshot()
    assert session.open_menu(100, 50).any()
    session.click(400, 300)

    assert np.array_equal(session.screenshot(), before)


def test_closes_on_escape(session: MenuSession) -> None:
    session.move(100, 50)
    before = session.screenshot()
    assert session.open_menu(100, 50).any()
    session.press(Key.ESCAPE)

    assert np.array_equal(session.screenshot(), before)


def test_closes_on_reset(session: MenuSession) -> None:
    before = session.screenshot()  # Without the cursor, as the mouse hasn't moved yet.
    assert session.open_menu(100, 50).any()
    session.reset()
    session.run()

    assert np.array_equal(session.screenshot(), before)


def test_runs_the_items_that_are_enabled(session: MenuSession) -> None:
    session.click_items(100, 50)

    assert set(session.traces) == {"enabled"}


def test_quality_is_a_core_option() -> None:
    with MenuSession(blank_movie(tags=script(trace(get("_root._quality"))))) as session:
        session.run()
        variables = session.options.variables
        session.click_items(100, 50, until=lambda: variables["ruffle_quality"] == b"low")
        session.reset()
        session.run()

    assert session.traces == ["HIGH", "LOW"]


def test_pastes_what_the_movie_copied() -> None:
    movie = blank_movie(
        tags=script(
            call("_root.createTextField", constant("field"), *map(constant, (1, 0, 0, 550, 400))),
            assign("_root.field.type", constant("input")),
            assign("_root.field.onChanged", function(trace(get("_root.field.text")))),
            call("System.setClipboard", constant("text")),
        )
    )
    with MenuSession(movie) as session:
        session.run()
        session.click(100, 50)  # Puts the field in focus.
        session.click_items(100, 50, until=lambda: session.traces)

    assert session.traces == ["text"]


def test_keeps_input_from_the_movie() -> None:
    with MenuSession(blank_movie(tags=LISTENER)) as session:
        session.run()
        session.input.keyboard_event(True, Key.A, "a", KeyModifier.NONE)
        session.open_menu(100, 50)
        before = len(session.traces)

        session.move(120, 70)
        session.move(300, 300, left=True)  # A drag, so the menu stays open.
        session.move(400, 300)
        session.input.keyboard_event(True, Key.B, "b", KeyModifier.NONE)
        session.run()
        assert session.traces[before:] == []

        session.input.keyboard_event(False, Key.A, "a", KeyModifier.NONE)
        session.press(Key.ESCAPE)
        session.click(400, 300)

    # The first is for A. Escape only closes the menu.
    events = ["onKeyUp", "onMouseMove", "onMouseDown", "onMouseUp"]
    assert session.traces[before:] == events


def test_keeps_the_release_until_it_closes() -> None:
    with MenuSession("avm2/mouse_click_events") as session:
        session.run()
        session.click(90, 10, right=True)  # Only the stage is here.
        assert session.traces == []
        session.press(Key.ESCAPE)

    [release] = session.traces
    assert release.startswith("Event rightMouseUp at stage")


def test_stays_closed_if_the_movie_handles_the_click() -> None:
    with MenuSession("avm2/mouse_click_events") as session:
        session.run()

        assert not session.open_menu(10, 10).any()
        assert any(t.startswith("Event rightClick at A") for t in session.traces)


@pytest.mark.parametrize(
    ("tags", "options"),
    [
        pytest.param(b"", {"ruffle_context_menu": "disabled"}, id="option"),
        pytest.param(script(assign("Stage.showMenu", constant(False))), {}, id="movie"),
    ],
)
def test_stays_closed_if_disabled(tags: bytes, options: dict[str, str]) -> None:
    with MenuSession(blank_movie(tags=GRAY + tags), options=options) as session:
        session.run()

        assert not session.open_menu(100, 50).any()


def roll_wheel(session: MenuSession) -> None:
    session.mouse = MouseState(wheel_down=True)
    session.run()


def drag(session: MenuSession) -> None:
    session.move(100, 50)
    session.move(100, 50, left=True)
    session.move(100, 10, left=True)
    session.move(100, 10)


@pytest.mark.parametrize("scroll", [roll_wheel, drag])
def test_scrolls_on_a_small_stage(scroll: Callable[[MenuSession], None]) -> None:
    with MenuSession(blank_movie(width=200, height=60, tags=ITEMS)) as session:
        session.run()
        session.open_menu(100, 30)
        for _ in range(10):
            scroll(session)
        session.click(100, 50)  # The last item, unless the menu didn't scroll.

    assert session.traces == ["enabled"]
