"""Keys and typed text."""

import pytest
from libretro.api.input import Key, KeyModifier

from replay import replay
from ruffle import RuffleSession


@pytest.mark.parametrize(
    "name",
    [
        "avm1/button_key_events_special",
        "avm1/edittext_input_newlines",
        "avm1/edittext_input",
        "avm1/edittext_tab_focus",
        "avm1/key_isToggled",
        "avm1/tab_ordering_automatic_basic",
        "avm2/edittext_input_control",
        "avm2/edittext_selected_text",
        "avm2/focus_events_key_basic",
        "avm2/textfield_input_events",
        pytest.param(
            "avm2/key_input_80percent",
            marks=pytest.mark.xfail(reason="""Shift+' counts as ' instead of \""""),
        ),
        pytest.param(
            "avm2/key_input_numpad",
            marks=pytest.mark.xfail(reason="the numpad types digits without Num Lock"),
        ),
    ],
)
def test_replay(name: str) -> None:
    replay(name)


def test_clipboard() -> None:
    # The movie has a text field in focus, and traces what's in it once Escape is pressed.
    with RuffleSession("avm1/edittext_paste_empty") as session:
        session.run()

        for key, character, modifiers in [
            (Key.H, "h", KeyModifier.NONE),
            (Key.A, "\0", KeyModifier.CTRL),  # Select all
            (Key.X, "\0", KeyModifier.CTRL),  # Cut
            (Key.ESCAPE, "\0", KeyModifier.NONE),
            (Key.V, "\0", KeyModifier.CTRL),  # Paste
            (Key.V, "\0", KeyModifier.CTRL),
            (Key.ESCAPE, "\0", KeyModifier.NONE),
        ]:
            session.input.keyboard_event(True, key, character, modifiers)
            session.run()
            session.input.keyboard_event(False, key, character, modifiers)
            session.run()

    assert session.traces == ["Text: ''", "Text: 'hh'"]
