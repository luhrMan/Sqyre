//! `windows-smoke`: runs a built sqyre-probe.exe and sqyre.exe on a Windows desktop.
//!
//! It uses the real user profile, so it is for CI, virtual machines and Wine only.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::{create_dir, tool, write, BuildError};
use crate::files::{read, FileContext, FileError};

/// What the probe must find working. The app opens capture and input only when a
/// macro needs them, so its own log does not show them.
const REQUIRED: &str = "capture.open,capture.rect,input.open,hotkeys.start";
/// What the probe logs once they work.
const PROBED: [&str; 4] = [
    "SQYRE_SESSION type=windows",
    "SQYRE_CAP=ok backend=gdi",
    "SQYRE_INPUT=ok",
    "SQYRE_HOTKEY=ok backend=win32-llhook",
];
/// What the app logs once it listens for hotkeys.
const STARTED: [&str; 1] = ["hooks: global key watch started"];
const START_TIMEOUT: Duration = Duration::from_secs(90);
const EXIT_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the app must keep running once started.
const ALIVE: Duration = Duration::from_secs(15);

/// The first-start question holds the hotkeys back.
const SETTINGS: &str = "runtime:\n  permissions_intro_done: true\n";

fn failed<T>(why: String) -> Result<T, BuildError> {
    Err(BuildError::Unusable(why))
}

pub(crate) fn run(exe: &Path, probe: &Path) -> Result<(), BuildError> {
    let exe = std::path::absolute(exe).during("find", exe)?;
    let version = tool::text(Command::new(&exe).arg("--version"))?;
    if !version.starts_with(|first: char| first.is_ascii_digit()) {
        return failed(format!("--version printed {version:?}"));
    }
    println!("version: {version}");
    let help = tool::text(Command::new(&exe).arg("--help"))?;
    if !help.contains("Usage: sqyre") {
        return failed(format!("--help printed {help:?}"));
    }

    let data = std::env::home_dir()
        .ok_or(BuildError::NoVariable("USERPROFILE"))?
        .join(".sqyre");
    let settings = data.join("settings.yaml");
    if !settings.exists() {
        create_dir(&data)?;
        write(&settings, SETTINGS)?;
    }

    let logs = tempfile::tempdir().during("create a directory in", &std::env::temp_dir())?;
    // Before the app starts, as both watch the keyboard.
    let mut probe = App::start(
        Command::new(probe).args(["--human", "--require", REQUIRED]),
        logs.path().join("probe.log"),
    )?;
    let status = probe.wait_for_exit(EXIT_TIMEOUT)?;
    let log = probe.log()?;
    let missing = missing(&log, &PROBED);
    if !status.success() || !missing.is_empty() {
        return failed(format!(
            "the probe: {status}, not logged: {missing:?}\n{log}"
        ));
    }
    println!("{log}");

    let mut first = App::start(&mut Command::new(&exe), logs.path().join("first.log"))?;
    first.wait_for(&STARTED, START_TIMEOUT)?;
    first.stays_running(ALIVE)?;

    let mut second = App::start(&mut Command::new(&exe), logs.path().join("second.log"))?;
    let status = second.wait_for_exit(EXIT_TIMEOUT)?;
    if !status.success() || !second.log()?.contains("already running") {
        return failed(format!("a second start: {status}\n{}", second.log()?));
    }
    first.stays_running(Duration::ZERO)?;
    if !data.join("db.yaml").is_file() {
        return failed(format!("no db.yaml in {}", data.display()));
    }
    println!("{}\nsmoke: ok", first.log()?);
    Ok(())
}

/// Which of `lines` the log does not have.
fn missing<'a>(log: &str, lines: &[&'a str]) -> Vec<&'a str> {
    let absent = |line: &&str| !log.contains(line);
    lines.iter().copied().filter(absent).collect()
}

/// A running app and its log. Dropping it ends the app.
#[derive(Debug)]
struct App {
    process: Child,
    log: PathBuf,
}

impl App {
    fn start(command: &mut Command, log: PathBuf) -> Result<Self, BuildError> {
        let out = File::create(&log).during("create", &log)?;
        let err = out.try_clone().during("open", &log)?;
        let process =
            command
                .stdout(out)
                .stderr(err)
                .spawn()
                .map_err(|source| BuildError::Start {
                    program: command.get_program().to_string_lossy().into_owned(),
                    source,
                })?;
        Ok(Self { process, log })
    }

    fn log(&self) -> Result<String, FileError> {
        read(&self.log)
    }

    fn exited(&mut self) -> Result<Option<ExitStatus>, FileError> {
        self.process.try_wait().during("watch", &self.log)
    }

    /// Waits until the log has every one of `lines`.
    fn wait_for(&mut self, lines: &[&str], timeout: Duration) -> Result<(), BuildError> {
        let deadline = Instant::now() + timeout;
        loop {
            self.stays_running(Duration::from_millis(500))?;
            let log = self.log()?;
            let missing = missing(&log, lines);
            if missing.is_empty() {
                return Ok(());
            }
            if Instant::now() > deadline {
                return failed(format!("never logged {}\n{log}", missing.join(", ")));
            }
        }
    }

    fn stays_running(&mut self, time: Duration) -> Result<(), BuildError> {
        sleep(time);
        match self.exited()? {
            Some(status) => failed(format!("the app stopped ({status})\n{}", self.log()?)),
            None => Ok(()),
        }
    }

    fn wait_for_exit(&mut self, timeout: Duration) -> Result<ExitStatus, BuildError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.exited()? {
                return Ok(status);
            }
            if Instant::now() > deadline {
                return failed(format!("still running\n{}", self.log()?));
            }
            sleep(Duration::from_millis(200));
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // Fails only when the app has stopped already.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(800);

    /// A shell script standing in for the app, and the directory with its log.
    fn app(script: &str) -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut shell = Command::new("sh");
        let app = App::start(shell.args(["-c", script]), dir.path().join("log"));
        (dir, app.expect("start"))
    }

    #[test]
    fn a_started_app_logs_every_line() {
        let (_dir, mut app) = app("echo one; echo two >&2; exec sleep 60");
        app.wait_for(&["one", "two"], SHORT).expect("both lines");
        let error = app.wait_for(&["one", "three"], SHORT).expect_err("missing");
        assert!(error.to_string().starts_with("never logged three\n"));
    }

    #[test]
    fn an_app_that_stops_has_not_started() {
        let (_dir, mut app) = app("echo broken; exit 3");
        let error = app.wait_for(&["one"], SHORT).expect_err("stopped");
        assert!(error.to_string().contains("broken"));
        let status = app.wait_for_exit(SHORT).expect("exited");
        assert_eq!(status.code(), Some(3));
    }
}
