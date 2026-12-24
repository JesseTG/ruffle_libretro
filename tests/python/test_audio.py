"""What the core plays."""

import numpy as np
import pytest

from ruffle import RuffleSession, blank_movie


def test_sound() -> None:
    with RuffleSession("avm2/audio_computespectrum") as session:
        for _ in range(10):
            session.run()

        samples = np.asarray(session.audio.buffer, np.int32)

    assert np.abs(samples).max() > 1000


def test_silence() -> None:
    with RuffleSession(blank_movie()) as session:
        for _ in range(10):
            session.run()

        assert session.audio.buffer
        assert not any(session.audio.buffer)


@pytest.mark.parametrize(
    "fps",
    [
        12,
        24,
        30,
        60,
        120,
        pytest.param(
            23.9765625,
            marks=pytest.mark.xfail(reason="the core drops the frame rate's fraction"),
        ),
        pytest.param(
            5,
            marks=pytest.mark.xfail(reason="the core has no room for more than 4096 frames"),
        ),
    ],
)
def test_amount(fps: float) -> None:
    with RuffleSession(blank_movie(fps=fps)) as session:
        for _ in range(10):
            session.run()

        frames = len(session.audio.buffer) / 2  # Two channels
        assert frames == pytest.approx(10 * 44100 / fps, abs=10)
