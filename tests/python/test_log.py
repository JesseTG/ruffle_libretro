"""What the core logs."""

import logging

import pytest

from ruffle import TRACE_PREFIX, RuffleSession


def records(session: RuffleSession) -> list[tuple[int, str]]:
    assert session.log is not None
    return [(record.levelno, record.getMessage()) for record in session.log.records]


def test_trace() -> None:
    with RuffleSession("avm1/trace") as session:
        session.run()

        assert session.traces == ['// "a\\rb"', "a\nb", '// "a\\r\\nb"', "a\n\nb"]


def test_warning() -> None:
    with RuffleSession("avm1/uncaught_exception") as session:
        session.run()

        assert (logging.WARNING, f"{TRACE_PREFIX}Uncaught exception, Oh no!") in records(session)


def test_error() -> None:
    session = RuffleSession(bytearray(b"This isn't a movie."))
    with pytest.raises(RuntimeError), session:
        pass

    # A backtrace follows if RUST_BACKTRACE is set.
    message = "[ruffle_libretro::core::core] Failed to load game: Failed to load SWF"
    first_lines = [(level, text.partition("\n")[0]) for level, text in records(session)]
    assert (logging.ERROR, message) in first_lines


def test_logs_a_panic_once_after_loading_again() -> None:
    with RuffleSession("avm1/looping"):
        pass

    # Ruffle's own runner expects this movie to panic too.
    with RuffleSession("from_gnash/misc-ming.all/get_frame_number_test") as session:
        for _ in range(6):
            session.run()  # Leaves the block if the core has already shut down.

    panics = [text for _, text in records(session) if "panicked at " in text]
    if not panics:
        pytest.skip("this movie only makes debug builds panic")

    assert len(panics) == 1


def test_rust_log(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("RUST_LOG", "ruffle_libretro::backend::log=info")

    with RuffleSession("avm1/looping") as session:
        session.run()

        # libretro-core logs how it finds a hardware context, whatever RUST_LOG says.
        messages = [r for r in records(session) if not r[1].startswith("libretro wrapper: ")]
        assert messages == [(logging.INFO, f"{TRACE_PREFIX}1")]


def test_logs_everything_by_default(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("RUST_LOG")

    with RuffleSession("avm1/looping") as session:
        session.run()

        assert logging.DEBUG in {level for level, _ in records(session)}


def test_uses_stderr_without_a_log_interface(capfd: pytest.CaptureFixture[str]) -> None:
    with RuffleSession("avm1/looping", log=None) as session:
        session.run()

    assert f"{TRACE_PREFIX}1" in capfd.readouterr().err.splitlines()
