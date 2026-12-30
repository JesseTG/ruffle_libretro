"""The frontend's language, as movies see it."""

import pytest
from libretro.api.user import Language
from libretro.drivers.user import DefaultUserDriver

from ruffle import RuffleSession, blank_movie, tag

TRACE_LANGUAGE = tag(
    12,
    b"\x96\x1e\0\0System.capabilities.language\0"  # Push, with the size of what follows
    b"\x1c\x26\0",  # GetVariable, Trace, End
)


@pytest.mark.parametrize(
    ("language", "code"),
    [
        (Language.FRENCH, "fr"),
        (Language.CHINESE_TRADITIONAL, "zh-TW"),
        (Language.NORWEGIAN, "no"),
        pytest.param(
            Language.CZECH, "cs", marks=pytest.mark.xfail(reason="Ruffle takes Czech for English")
        ),
    ],
)
def test_language(language: Language, code: str) -> None:
    user = DefaultUserDriver(language=language)
    with RuffleSession(blank_movie(tags=TRACE_LANGUAGE), user=user) as session:
        session.run()

        assert session.traces == [code]


def test_english_if_the_frontend_has_no_language() -> None:
    with RuffleSession(blank_movie(tags=TRACE_LANGUAGE), user=None) as session:
        session.run()

        assert session.traces == ["en"]


def test_language_after_reset() -> None:
    with RuffleSession(blank_movie(tags=TRACE_LANGUAGE)) as session:
        session.run()
        session.user.language = Language.FRENCH
        session.reset()
        session.run()

        assert session.traces == ["en", "fr"]
