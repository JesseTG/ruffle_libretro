"""What the core plays."""

import struct
from array import array
from ctypes import c_float
from typing import override

import numpy as np
import pytest
from libretro.api.audio import retro_audio_sample_batch_float_t, retro_audio_sample_float_callback
from libretro.ctypes import TypedPointer

from ruffle import RuffleSession, blank_movie, tag


class FloatSession(RuffleSession):
    """The core in a frontend that takes samples as floats, which libretro.py's drivers can't yet."""

    def __init__(self, movie: str | bytearray) -> None:
        super().__init__(movie)
        self.floats = array("f")
        self._batch = retro_audio_sample_batch_float_t(self._sample_batch_float)

    @override
    def _get_audio_sample_batch_float(
        self, callback: TypedPointer[retro_audio_sample_float_callback]
    ) -> bool:
        callback[0].batch = self._batch
        return True

    def _sample_batch_float(self, data: TypedPointer[c_float], frames: int) -> int:
        self.floats.extend(data[: frames * 2])  # Two channels
        return frames


def loud_movie() -> bytearray:
    """Return a movie that plays a sound twice at once, though it's as loud as can be already."""
    samples = struct.pack("<hh", 32767, -32768) * 44100
    pcm_16_bit_stereo_44100_hz = 0x3F
    define_sound = struct.pack("<HBI", 1, pcm_16_bit_stereo_44100_hz, 44100) + samples
    start_sound = struct.pack("<HB", 1, 0)
    return blank_movie(tags=tag(14, define_sound) + tag(15, start_sound) * 2)


def test_sound() -> None:
    with RuffleSession("avm2/audio_computespectrum") as session:
        for _ in range(10):
            session.run()

        samples = np.asarray(session.audio.buffer, np.int32)

    assert np.abs(samples).max() > 1000


def test_float_sound() -> None:
    movie = "avm2/audio_computespectrum"
    with RuffleSession(movie) as session:
        for _ in range(10):
            session.run()

        ints = np.asarray(session.audio.buffer)

    with FloatSession(movie) as session:
        for _ in range(10):
            session.run()

        assert not session.audio.buffer  # The core has to stick to one format.
        floats = np.asarray(session.floats)

    assert floats * 32768 == pytest.approx(ints, abs=0.5)


def test_loud_sounds() -> None:
    with RuffleSession(loud_movie()) as session:
        session.run()
        session.run()

        assert session.audio.buffer[-2:].tolist() == [32767, -32768]


def test_loud_float_sounds() -> None:
    with FloatSession(loud_movie()) as session:
        session.run()
        session.run()

        assert session.floats[-2:].tolist() == [1, -1]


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
