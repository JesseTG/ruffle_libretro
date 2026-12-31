"""A tiny assembler for ActionScript 1 and 2, for what no movie of Ruffle's does."""

import struct

from ruffle import tag

_GET_VARIABLE, _SET_VARIABLE = b"\x1c", b"\x1d"
_GET_MEMBER, _SET_MEMBER = b"\x4e", b"\x4f"
_NEW_OBJECT, _CALL_METHOD = b"\x40", b"\x52"
_POP, _TRACE = b"\x17", b"\x26"


def script(*statements: bytes) -> bytes:
    """Return the tag that has a frame run some statements."""
    return tag(12, b"".join(statements) + b"\0")


# These return an expression, which leaves its value on the stack.


def constant(value: str | bool | int) -> bytes:
    match value:
        case str():
            body = b"\0" + value.encode() + b"\0"
        case bool():
            body = struct.pack("<B?", 5, value)
        case int():
            body = struct.pack("<Bi", 7, value)
    return struct.pack("<BH", 0x96, len(body)) + body


def get(path: str) -> bytes:
    """Evaluate a path, such as ``_root.menu``."""
    variable, *members = path.split(".")
    value = constant(variable) + _GET_VARIABLE
    return value + b"".join(constant(member) + _GET_MEMBER for member in members)


def new(name: str, *arguments: bytes) -> bytes:
    return _pass(arguments) + constant(name) + _NEW_OBJECT


def function(*statements: bytes) -> bytes:
    """Return a function without a name or parameters."""
    body = b"".join(statements)
    return struct.pack("<BHxHH", 0x9B, 5, 0, len(body)) + body


# These return a statement, which leaves nothing on the stack.


def assign(path: str, value: bytes) -> bytes:
    owner, _, name = path.rpartition(".")
    if owner:
        return get(owner) + constant(name) + value + _SET_MEMBER
    return constant(name) + value + _SET_VARIABLE


def call(path: str, *arguments: bytes) -> bytes:
    """Call a method, such as ``Mouse.hide``."""
    owner, _, name = path.rpartition(".")
    return _pass(arguments) + get(owner) + constant(name) + _CALL_METHOD + _POP


def trace(value: bytes) -> bytes:
    return value + _TRACE


def _pass(arguments: tuple[bytes, ...]) -> bytes:
    return b"".join(reversed(arguments)) + constant(len(arguments))
