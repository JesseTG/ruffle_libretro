//! Runs each pytest case in `tests/python` as a test of its own.
//!
//! `tests/README.md` lists the environment variables that change what it uses.

use std::env::{self, consts::DLL_EXTENSION};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::LazyLock;

use anyhow::{ensure, Context};
use libtest_mimic::{Arguments, Completion, Failed, Trial};
use serde_json::Value;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/python");

/// How `conftest.py` makes pytest exit if it skipped the case or expected it to fail.
const IGNORED: i32 = 77;

/// The variables that tell the tests where to find the core and Ruffle's own test movies.
const CORE: &str = "RUFFLE_LIBRETRO_CORE";
const SWFS: &str = "RUFFLE_LIBRETRO_SWFS";

/// Those variables, minus the ones that are already set. Only a test that runs needs them.
static PATHS: LazyLock<anyhow::Result<Vec<(&str, PathBuf)>>> = LazyLock::new(|| {
    let is_unset = |variable| env::var_os(variable).is_none();
    if !is_unset(CORE) && !is_unset(SWFS) {
        return Ok(vec![]);
    }

    let paths = build_core()?;
    Ok(paths.into_iter().filter(|(variable, _)| is_unset(variable)).collect())
});

fn main() -> anyhow::Result<ExitCode> {
    let args = Arguments::from_args();
    let python = find_python()?;
    let trials = collect_cases(&python)?
        .into_iter()
        .map(|case| {
            let python = python.clone();
            Trial::ignorable_test(case.clone(), move || run_case(&python, &case))
        })
        .collect();

    Ok(libtest_mimic::run(&args, trials).exit_code())
}

/// Finds a Python that has the packages in `tests/python/pyproject.toml`.
fn find_python() -> anyhow::Result<PathBuf> {
    if let Some(python) = env::var_os("RUFFLE_LIBRETRO_PYTHON") {
        return Ok(python.into());
    }

    let output = Command::new("uv")
        .args(["run", "--locked", "python", "-c", "import sys; print(sys.executable)"])
        .current_dir(PROJECT)
        .env("PYTHONUTF8", "1")
        .stderr(Stdio::inherit())
        .output()
        .context(
            "Couldn't run uv, which installs the tests' Python packages.\n\
             Get it from https://docs.astral.sh/uv, or set RUFFLE_LIBRETRO_PYTHON\n\
             to a Python that has the packages in tests/python/pyproject.toml.",
        )?;
    ensure!(output.status.success(), "uv couldn't set up tests/python");

    Ok(String::from_utf8(output.stdout)?.trim().into())
}

fn pytest(python: &Path) -> Command {
    let mut command = Command::new(python);
    command
        .args(["-m", "pytest", "-q", "-ra", "--no-header", "-p", "no:cacheprovider"])
        .current_dir(PROJECT)
        .env("PYTHONUTF8", "1");
    command
}

fn collect_cases(python: &Path) -> anyhow::Result<Vec<String>> {
    let output = pytest(python)
        .arg("--collect-only")
        .output()
        .with_context(|| format!("Couldn't run {}", python.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    ensure!(
        output.status.success(),
        "pytest couldn't collect the tests:\n{stdout}{stderr}"
    );

    // A blank line and a summary follow the cases.
    Ok(stdout
        .lines()
        .take_while(|line| !line.is_empty())
        .map(String::from)
        .collect())
}

/// Builds the core, because `cargo test` doesn't build a cdylib.
///
/// It would if the crate were an rlib too, but then Cargo would ignore `lto`.
fn build_core() -> anyhow::Result<[(&'static str, PathBuf); 2]> {
    let output = Command::new(env!("CARGO"))
        .args(["build", "--lib", "--message-format=json-render-diagnostics"])
        .args((!cfg!(debug_assertions)).then_some("--release"))
        .args(cfg!(feature = "profiler").then_some("--features=profiler"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stderr(Stdio::inherit())
        .output()?;
    ensure!(output.status.success(), "The core didn't build");

    let messages: Vec<Value> = output
        .stdout
        .lines()
        .map(|line| Ok(serde_json::from_str(&line?)?))
        .collect::<anyhow::Result<_>>()?;
    let artifact = |name| {
        messages
            .iter()
            .find(|message| message["reason"] == "compiler-artifact" && message["target"]["name"] == name)
            .with_context(|| format!("Cargo didn't mention {name}"))
    };

    let core = artifact(env!("CARGO_PKG_NAME"))?["filenames"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| file.as_str().map(PathBuf::from))
        .find(|file| file.extension().is_some_and(|extension| extension == DLL_EXTENSION))
        .context("Cargo didn't say where the core is")?;

    // Cargo checks out all of Ruffle's repository to get its crates.
    let swfs = artifact("ruffle_core")?["manifest_path"]
        .as_str()
        .and_then(|manifest| Path::new(manifest).ancestors().nth(2))
        .context("Cargo didn't say where Ruffle is")?
        .join("tests/tests/swfs");

    Ok([(CORE, core), (SWFS, swfs)])
}

fn run_case(python: &Path, case: &str) -> Result<Completion, Failed> {
    let paths = PATHS.as_ref().map_err(|error| format!("{error:#}"))?;
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(case.replace(|c: char| !c.is_alphanumeric(), "_"));
    let output = pytest(python)
        .arg(case)
        .arg("--basetemp")
        .arg(temp)
        .envs(paths.iter().map(|(variable, path)| (variable, path)))
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    match output.status.code() {
        Some(0) => Ok(Completion::Completed),
        Some(IGNORED) => Ok(Completion::ignored_with(find_reason(&stdout))),
        _ => Err(format!("pytest: {}\n{stdout}{stderr}", output.status).into()),
    }
}

/// Finds out why pytest skipped the case or expected it to fail, from the summary that `-ra` adds.
fn find_reason(stdout: &str) -> &str {
    stdout
        .lines()
        .find_map(|line| match line.split_once(' ')? {
            ("SKIPPED", rest) => rest.split_once(": "),
            ("XFAIL", rest) => rest.split_once(" - "),
            _ => None,
        })
        .map_or("for no given reason", |(_, reason)| reason)
}
