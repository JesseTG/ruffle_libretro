"""Shared objects, which are Flash's save data."""

from pathlib import Path

from libretro.drivers.path import ExplicitPathDriver

from ruffle import RuffleSession, ruffle_test

NAME = "avm1/shared_object"
"""Saves a shared object if there is none. Otherwise, it traces what's inside."""


def play(path: ExplicitPathDriver | None) -> list[str]:
    with RuffleSession(NAME, path=path) as session:
        session.run()
        return session.traces


def expected(file: str) -> list[str]:
    return (ruffle_test(NAME) / file).read_text("utf-8").splitlines()


def test_keeps_save_data(tmp_path: Path) -> None:
    path = ExplicitPathDriver(save=tmp_path)

    assert play(path) == expected("output1.txt")

    saved = tmp_path / "SharedObjects/#localhost/RuffleTest.sol"
    assert [file for file in tmp_path.rglob("*") if file.is_file()] == [saved]
    assert saved.read_bytes() == (ruffle_test(NAME) / "RuffleTest.sol").read_bytes()

    assert play(path) == expected("output2.txt")


def test_keeps_save_data_after_reset(tmp_path: Path) -> None:
    with RuffleSession(NAME, path=ExplicitPathDriver(save=tmp_path)) as session:
        session.run()
        session.reset()
        session.run()

        assert session.traces == expected("output1.txt") + expected("output2.txt")


def test_forgets_save_data_without_a_directory() -> None:
    assert play(None) == expected("output1.txt")
    assert play(None) == expected("output1.txt")
