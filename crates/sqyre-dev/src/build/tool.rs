//! Runs the programs a build needs.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

use super::BuildError;

fn program(command: &Command) -> String {
    command.get_program().to_string_lossy().into_owned()
}

fn start_error(command: &Command) -> impl Fn(std::io::Error) -> BuildError {
    let program = program(command);
    move |source| BuildError::Start {
        program: program.clone(),
        source,
    }
}

fn failure(command: &Command, status: std::process::ExitStatus) -> BuildError {
    let mut words = vec![program(command)];
    words.extend(
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned()),
    );
    BuildError::Failed {
        command: words.join(" "),
        status,
    }
}

/// Runs the command to its end, its output shown.
pub(super) fn run(command: &mut Command) -> Result<(), BuildError> {
    let status = command.status().map_err(start_error(command))?;
    if status.success() {
        Ok(())
    } else {
        Err(failure(command, status))
    }
}

/// What the command prints, without the whitespace around it.
pub(super) fn text(command: &mut Command) -> Result<String, BuildError> {
    let output = command
        .stderr(Stdio::inherit())
        .output()
        .map_err(start_error(command))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(failure(command, output.status))
    }
}

/// What the command prints, or `None` when it fails or is not installed.
pub(super) fn answer(command: &mut Command) -> Option<String> {
    let output = command.output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Whether `name` is a program on `PATH`.
pub(super) fn installed(name: &str) -> bool {
    crate::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}

/// The Cargo running this command, with the extra arguments from `CARGO_FLAGS`
/// left to the caller: they go after the subcommand.
pub(crate) fn cargo(root: &Path) -> Command {
    let mut cargo = Command::new(crate::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo.current_dir(root);
    if sandbox_target_dir() {
        cargo.env_remove("CARGO_TARGET_DIR");
    }
    cargo
}

/// The editor sandbox points `CARGO_TARGET_DIR` at a throwaway tree; Cargo should
/// use this checkout's `target/` instead.
pub(crate) fn sandbox_target_dir() -> bool {
    crate::env::var_os("CARGO_TARGET_DIR").is_some_and(|dir| {
        dir.to_str()
            .is_some_and(|dir| dir.contains("cursor-sandbox-cache"))
    })
}

/// `CARGO_FLAGS`, split at spaces.
pub(super) fn cargo_flags() -> Vec<String> {
    let flags = crate::env::var("CARGO_FLAGS").unwrap_or_default();
    flags.split_whitespace().map(str::to_owned).collect()
}

/// Lets anyone run the file, and its owner change it.
pub(super) fn make_executable(path: &Path) -> Result<(), BuildError> {
    run(Command::new("chmod").arg("755").arg(path))
}

/// Drops the symbols from a shipped copy; the one Cargo built keeps them.
pub(super) fn strip(path: impl AsRef<OsStr>) -> Result<(), BuildError> {
    run(Command::new("strip").arg("--strip-unneeded").arg(path))
}
