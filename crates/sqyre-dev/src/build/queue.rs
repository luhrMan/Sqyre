//! Runs one heavy command at a time over a checkout and all its worktrees.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::Path;
use std::process::Command;

use super::{host_path, tool, BuildError};
use crate::files::{read, FileContext};
use crate::git::Git;

/// Set for the queued command: one it runs in turn must not wait for it.
const QUEUED: &str = "SQYRE_QUEUED";

/// Runs `program` once no other checkout is running a queued command.
pub(crate) fn run(root: &Path, program: &str, args: &[&str]) -> Result<(), BuildError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(root)
        .env(QUEUED, "1")
        // `cargo run` sets it, and cargo-machete then misreads its arguments.
        .env_remove("CARGO_PKG_NAME");
    if crate::env::var_os(QUEUED).is_some() {
        return tool::run(&mut command);
    }
    // Both devcontainers mount this directory.
    let lock = Git::at(root).shared_dir()?.join("sqyre-queue.lock");
    // Held until the command ends. The system frees it if this process dies.
    let _turn = wait_for_turn(&lock, root)?;
    tool::run(&mut command)
}

fn wait_for_turn(path: &Path, root: &Path) -> Result<File, BuildError> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .during("open", path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            // Windows does not let a locked file be read.
            let holder = read(path).unwrap_or_default();
            println!("Waiting for the checks running in {holder} to end");
            file.lock().during("lock", path)?;
        }
        Err(TryLockError::Error(error)) => return Err(error).during("lock", path)?,
    }
    file.set_len(0).during("write", path)?;
    write!(file, "{}", host_path(root).display()).during("write", path)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_lasts_until_it_is_dropped() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("lock");
        let turn = wait_for_turn(&path, Path::new("/a/long/path")).expect("first turn");
        let other = File::open(&path).expect("lock file");
        assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
        drop(turn);
        let _turn = wait_for_turn(&path, Path::new("/b")).expect("second turn");
        drop(other);
        #[cfg(unix)]
        assert_eq!(read(&path).expect("lock file"), "/b");
    }
}
