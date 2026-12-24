"""Keys and typed text."""

import pytest

from replay import replay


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
