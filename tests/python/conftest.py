"""Applies to every test."""

import os

import pytest
from libretro.api.video import HardwareContext
from libretro.drivers.video import MultiVideoDriver

from ruffle import frontend

# The core reads this once per process. Logging everything triples a test's time,
# and setting up Vulkan takes hundreds of lines to describe.
os.environ.setdefault("RUST_LOG", "info,ruffle_libretro::backend::render=warn")

# For the assertion outside of the test modules.
pytest.register_assert_rewrite("replay")

IGNORED = 77


@pytest.fixture(
    params=[HardwareContext.VULKAN, HardwareContext.OPENGL_CORE], ids=["vulkan", "opengl"]
)
def video(request: pytest.FixtureRequest) -> MultiVideoDriver:
    """Run the test once with each of the core's renderers."""
    return frontend(request.param)


def pytest_sessionfinish(session: pytest.Session, exitstatus: int) -> None:
    """Let ``tests/pytest.rs`` know if its case was skipped, or failed as expected."""
    reporter = session.config.pluginmanager.getplugin("terminalreporter")
    assert isinstance(reporter, pytest.TerminalReporter)

    outcomes = reporter.stats.keys() & {"passed", "skipped", "xfailed"}
    if exitstatus == pytest.ExitCode.OK and outcomes and "passed" not in outcomes:
        session.exitstatus = IGNORED
