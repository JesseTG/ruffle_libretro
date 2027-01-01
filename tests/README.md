# Tests

`cargo test` runs the unit tests in [`src`](../src), then the pytest cases in [`python`](python).
Those play movies in the core with [libretro.py](https://github.com/JesseTG/libretro.py).
Most of the movies are Ruffle's own tests, from Cargo's checkout of Ruffle.

[`pytest.rs`](pytest.rs) makes each pytest case a test of its own, so filters, `--release`, and `--features` work as usual:

```sh
cargo test                                  # Everything
cargo test --test pytest                    # Only the pytest cases
cargo test --test pytest -- test_keyboard   # Only the cases with this in their name
cargo test --test pytest --release          # The release build of the core
```

A case that's ignored has found a bug in the core that isn't fixed yet, or isn't for your system. The reason says which.
Once a bug is fixed, its case fails until you remove the `xfail` mark.

## Requirements

- [uv](https://docs.astral.sh/uv), which gets Python and the packages in [`uv.lock`](python/uv.lock).
- A Vulkan driver and an OpenGL 4.3 driver. Mesa's lavapipe and llvmpipe will do. Without them, the tests fail.
  On Linux, OpenGL also needs an X server, such as Xvfb.
- Khronos's validation layer, which comes with the [Vulkan SDK](https://vulkan.lunarg.com/sdk/home).
  Without it, `test_passes_validation` is ignored.

## Settings

These environment variables replace what the tests use:

| Variable                  | Default                                             |
|---------------------------|-----------------------------------------------------|
| `RUFFLE_LIBRETRO_PYTHON`  | The Python in `python/.venv`, which uv keeps synced |
| `RUFFLE_LIBRETRO_CORE`    | The core, built with the same profile and features  |
| `RUFFLE_LIBRETRO_SWFS`    | `tests/tests/swfs` in Cargo's checkout of Ruffle    |
| `RUST_LOG`                | What the core logs, except for setting up Vulkan    |

To set one for good, put it in `.cargo/local.toml`, which Git ignores.
For instance, this uses your own checkout of libretro.py:

```toml
[env]
RUFFLE_LIBRETRO_PYTHON = "C:/path/to/libretro.py/.venv/Scripts/python.exe"
```

The tests won't install anything into that Python.
It needs the packages in [`pyproject.toml`](python/pyproject.toml).

## Debugging

A failed case shows pytest's output and the core's log.
To use pytest's own options, such as `--pdb`,
set `RUFFLE_LIBRETRO_CORE` and `RUFFLE_LIBRETRO_SWFS`, then run a case from [`python`](python):

```sh
uv run pytest --pdb test_core.py::test_reset
```

Run one case at a time. The core only reads `RUST_LOG` once per process, so some cases need their own.
