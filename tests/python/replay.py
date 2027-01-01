"""
Replays Ruffle's own tests in the core, the way Ruffle's test runner does.

In Ruffle's repository, ``tests/framework/src/runner.rs`` is the runner
and ``tests/input-format/src/format.rs`` has the events.
"""

import json
import tomllib
from collections.abc import Mapping
from dataclasses import replace
from itertools import takewhile
from typing import Any

from libretro.api.input import Key, KeyModifier

from ruffle import RuffleSession, ruffle_test

type Event = dict[str, Any]

# The other keys have the same name in libretro.py.
KEYS = {
    "ArrowDown": Key.DOWN,
    "ArrowLeft": Key.LEFT,
    "ArrowRight": Key.RIGHT,
    "ArrowUp": Key.UP,
    "Enter": Key.RETURN,
    "LeftAlt": Key.LALT,
    "LeftControl": Key.LCTRL,
    "LeftShift": Key.LSHIFT,
    "NumpadDelete": Key.KP_PERIOD,
    "NumpadDown": Key.KP2,
    "NumpadEnd": Key.KP1,
    "NumpadHome": Key.KP7,
    "NumpadInsert": Key.KP0,
    "NumpadLeft": Key.KP4,
    "NumpadPageDown": Key.KP3,
    "NumpadPageUp": Key.KP9,
    "NumpadRight": Key.KP6,
    "NumpadUp": Key.KP8,
    "RightControl": Key.RCTRL,
    "RightShift": Key.RSHIFT,
    "ScrollLock": Key.SCROLLOCK,
}

NUMPAD = {str(digit): Key[f"KP{digit}"] for digit in range(10)} | {
    "*": Key.KP_MULTIPLY,
    "+": Key.KP_PLUS,
    "-": Key.KP_MINUS,
    ".": Key.KP_PERIOD,
    "/": Key.KP_DIVIDE,
}

MODIFIERS = {
    Key.LALT: KeyModifier.ALT,
    Key.LCTRL: KeyModifier.CTRL,
    Key.RCTRL: KeyModifier.CTRL,
    Key.LSHIFT: KeyModifier.SHIFT,
    Key.RSHIFT: KeyModifier.SHIFT,
}

# What the keys do in a text field.
EDITS = {
    "Backspace": (Key.BACKSPACE, KeyModifier.NONE),
    "Delete": (Key.DELETE, KeyModifier.NONE),
    "Enter": (Key.RETURN, KeyModifier.NONE),
    "MoveLeft": (Key.LEFT, KeyModifier.NONE),
    "MoveLeftLine": (Key.HOME, KeyModifier.NONE),
    "MoveRight": (Key.RIGHT, KeyModifier.NONE),
    "MoveRightDocument": (Key.END, KeyModifier.CTRL),
    "MoveRightLine": (Key.END, KeyModifier.NONE),
    "SelectAll": (Key.A, KeyModifier.CTRL),
    "SelectLeft": (Key.LEFT, KeyModifier.SHIFT),
    "SelectRight": (Key.RIGHT, KeyModifier.SHIFT),
}

SHIFTED, UNSHIFTED = '~!@#$%^&*()_+{}|:"<>?', "`1234567890-=[]\\;',./"


def replay(name: str, options: Mapping[str, str] = {}) -> None:
    """Play one of Ruffle's own tests in the core, and check what it traces."""
    folder = ruffle_test(name)
    ticks: int = tomllib.loads((folder / "test.toml").read_text("utf-8"))["num_ticks"]
    events = iter(json.loads((folder / "input.json").read_text("utf-8")))

    # Ruffle's test runner has no context menu.
    with RuffleSession(name, options={"ruffle_context_menu": "disabled", **options}) as session:
        user = _User(session)
        for _ in range(ticks):
            session.run()
            for event in takewhile(lambda event: event["type"] != "Wait", events):
                user.do(event)

    # A movie that quits leaves the block early. Ruffle's runner stops there too, and still compares.
    # A panic also shuts the core down, and mustn't pass.
    assert session.log is not None
    assert not any("panicked" in record.getMessage() for record in session.log.records)
    actual = _lines("\n".join(session.traces))
    assert actual == _lines((folder / "output.txt").read_text("utf-8"))


def _lines(text: str) -> list[str]:
    """Split some text into lines, without the blank ones and trailing spaces that the log leaves out."""
    return [line.rstrip() for line in text.splitlines() if line.strip()]


class _User:
    """Does what the events say, one at a time."""

    def __init__(self, session: RuffleSession) -> None:
        self.session = session
        self.position = (0, 0)
        self.held = KeyModifier.NONE
        self.implied: list[Event] = []
        """The events that the core makes out of the last key by itself."""

    def do(self, event: Event) -> None:
        if event in self.implied:
            self.implied.remove(event)
            return

        if "pos" in event:
            self.move(*event["pos"])

        match event:
            case {"type": "MouseMove"}:
                pass
            case {"type": "MouseDown" | "MouseUp" as kind, "btn": str(button)}:
                pressed = {button.lower(): kind == "MouseDown"}
                self.session.mouse = replace(self.session.mouse, **pressed)
            case {"type": "MouseWheel", "lines": int(lines) | float(lines)}:
                # libretro only has a direction.
                self.session.mouse = replace(
                    self.session.mouse, wheel_up=lines > 0, wheel_down=lines < 0
                )
            case {"type": "KeyDown" | "KeyUp" as kind, "key": key}:
                self.key(kind == "KeyDown", key)
            case {"type": "TextInput", "codepoint": str(character)}:
                self.press(Key.UNKNOWN, character=character)
            case {"type": "TextControl", "code": str(code)}:
                self.press(*EDITS[code])
            case _:
                raise ValueError(f"libretro has no equivalent of {event}")

        self.session.run(0)

    def move(self, x: float, y: float) -> None:
        if x % 1 or y % 1:
            raise ValueError(f"libretro has no equivalent of a fractional position, {x}, {y}")

        old_x, old_y = self.position
        self.position = (int(x), int(y))
        self.session.mouse = replace(self.session.mouse, x=int(x) - old_x, y=int(y) - old_y)

    def key(self, down: bool, name: str | dict[str, str]) -> None:
        character, modifiers = "\0", KeyModifier.NONE
        match name:
            case {"Char": character}:
                if character in SHIFTED or character.isupper():
                    modifiers = KeyModifier.SHIFT
                key = Key(ord(character.lower().translate(str.maketrans(SHIFTED, UNSHIFTED))))
            case {"Numpad": character}:
                key, modifiers = NUMPAD[character], KeyModifier.NUMLOCK
            case "Space":
                key, character = Key.SPACE, " "
            case str():
                key = KEYS.get(name) or Key[name.upper()]
            case _:
                raise ValueError(f"libretro has no equivalent of the key {name}")

        if modifier := MODIFIERS.get(key):
            self.held = self.held | modifier if down else self.held & ~modifier

        self.session.input.keyboard_event(down, key, character, self.held | modifiers)
        self.implied = [
            {"type": "TextInput", "codepoint": character},
            *(
                {"type": "TextControl", "code": code}
                for code, edit in EDITS.items()
                if edit == (key, self.held)
            ),
        ]

    def press(
        self, key: Key, modifiers: KeyModifier = KeyModifier.NONE, character: str = "\0"
    ) -> None:
        self.session.input.keyboard_event(True, key, character, self.held | modifiers)
        self.session.run(0)
        self.session.input.keyboard_event(False, key, character, self.held | modifiers)
