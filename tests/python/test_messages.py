"""What the core shows on the screen."""

from libretro.api.log import LogLevel
from libretro.api.message import MessageTarget

from ruffle import RuffleSession


def test_context_lost() -> None:
    with RuffleSession("avm1/looping") as session:
        session.run()
        session.video.destroy_hw_context()
        session.run()

    assert session.message is not None
    [message] = session.message.message_exts
    assert message.msg == (
        b"Hardware context lost, and Ruffle can't reinitialize it.\nPlease reload the game."
    )
    assert message.level == LogLevel.ERROR
    assert message.target == MessageTarget.ALL
