"""The mouse."""

import pytest
from libretro.api.input import MouseState

from replay import replay
from ruffle import RuffleSession


@pytest.mark.parametrize(
    "name",
    [
        "avm1/drag_drop",
        "avm1/focus_mouse",
        "avm1/mouse_events",
        "avm1/mouse_pos",
        "avm2/focus_events_mouse_basic",
        "avm2/mouse_click_events",
        pytest.param(
            "avm1/button_goto",
            marks=pytest.mark.xfail(reason="the movie only hears of a move in the next frame"),
        ),
        pytest.param(
            "avm2/mouse_wheel_events",
            marks=pytest.mark.xfail(reason="the core doesn't tell the movie about the wheel"),
        ),
    ],
)
def test_replay(name: str) -> None:
    replay(name)


def test_clicks_land_at_another_resolution() -> None:
    replay("avm2/mouse_click_events", {"ruffle_resolution": "2"})


@pytest.mark.parametrize("resolution", ["1", "2"])
def test_stays_on_the_stage(resolution: str) -> None:
    options = {"ruffle_resolution": resolution}
    with RuffleSession("avm1/mouse_pos", options=options) as session:  # Traces where the mouse is.
        for x, y, position in [
            (9999, 9999, "550 400"),
            (-10, -20, "540 380"),
            (-9999, -9999, "0 0"),
            (30, 20, "30 20"),
        ]:
            session.mouse = MouseState(x=x, y=y)
            session.run()
            session.run()  # The move arrives a frame late.

            assert f"_root {position}" == [t for t in session.traces if "_root" in t][-1]
