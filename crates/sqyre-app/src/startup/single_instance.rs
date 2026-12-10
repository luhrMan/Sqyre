//! Exclusive process lock so only one native Sqyre can run per user.
//!
//! Lock path is fixed under the XDG config dir (not the relocatable data dir),
//! so a second launch cannot slip through after `sqyre_dir` moves.
//! WASM has no process lock.

mod native {
    use std::fs::{self, File, TryLockError};
    use std::io;

    /// Holds the open lock file for the process lifetime.
    pub struct InstanceLock {
        _file: File,
    }

    fn lock_path() -> std::path::PathBuf {
        sqyre_persist::sqyre_config_dir().join("sqyre.lock")
    }

    pub fn try_acquire() -> io::Result<Option<InstanceLock>> {
        let path = lock_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = File::create(&path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(InstanceLock { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }
}

pub use native::{try_acquire, InstanceLock};
