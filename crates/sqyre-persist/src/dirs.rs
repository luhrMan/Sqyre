//! Where Sqyre keeps its files: the user's [`Home`], the [`ConfigDir`] that
//! stays put, and the [`DataDir`] the user can move.

use crate::error::{at, PersistError, Result};
use sqyre_domain::BINARY_NAME;
use std::fs;
use std::path::{Path, PathBuf};

/// The data folder's name in the home folder.
pub const APP_DIR_NAME: &str = ".sqyre";
/// The library file in the data folder.
pub const DB_FILE: &str = "db.yaml";
/// The logs' folder in the data folder.
pub const LOGS_FOLDER: &str = "logs";
/// The optional parts' folder in the data folder.
pub const PARTS_FOLDER: &str = "parts";
/// The file in the config folder a running Sqyre holds locked. Not in the
/// data folder: that can move while Sqyre runs.
const LOCK_FILE: &str = "sqyre.lock";
/// The pointer file in the config folder: the data folder's path, when the
/// user moved it out of the home folder.
pub const POINTER_FILE: &str = "data_dir";

/// The user's home folder, and the OS config folder beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    home: PathBuf,
    config_base: PathBuf,
}

impl Home {
    /// The home the OS reports, with its config folder: `$XDG_CONFIG_HOME`
    /// (`%APPDATA%` on Windows) when set to an absolute path, else
    /// `~/.config`.
    pub fn from_env() -> Result<Self> {
        let home = crate::env::home().ok_or(PersistError::NoHome)?;
        let config_base = crate::env::config_base().unwrap_or_else(|| home.join(".config"));
        Ok(Self { home, config_base })
    }

    /// A home at `path`, its config folder `path/.config`: an app-private
    /// folder with no OS home (Android), or a test's.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        let home = path.into();
        let config_base = home.join(".config");
        Self { home, config_base }
    }

    /// The folder that holds the data-folder pointer. It never moves.
    pub fn config_dir(&self) -> ConfigDir {
        ConfigDir(self.config_base.join(BINARY_NAME))
    }

    /// The data folder when the user has not moved it.
    pub fn default_data_dir(&self) -> DataDir {
        DataDir(self.home.join(APP_DIR_NAME))
    }

    /// The data folder: the one the pointer names, else the default.
    pub fn data_dir(&self) -> Result<DataDir> {
        Ok(self
            .config_dir()
            .pointer()?
            .unwrap_or_else(|| self.default_data_dir()))
    }
}

/// The per-user config folder (`~/.config/sqyre` on Linux): what must
/// not move when the data folder does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDir(PathBuf);

impl ConfigDir {
    pub fn path(&self) -> &Path {
        &self.0
    }

    fn pointer_file(&self) -> PathBuf {
        self.0.join(POINTER_FILE)
    }

    /// The data folder the pointer names; `None` with no pointer, or one
    /// that names nothing. A pointer naming a relative path is an error:
    /// what it is relative to is not known.
    pub fn pointer(&self) -> Result<Option<DataDir>> {
        let file = self.pointer_file();
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(at(file)(e)),
        };
        let named = text.lines().next().unwrap_or("").trim();
        if named.is_empty() {
            return Ok(None);
        }
        let named = PathBuf::from(named);
        if !named.is_absolute() {
            return Err(PersistError::RelativePointer {
                pointer: file,
                named,
            });
        }
        Ok(Some(DataDir(named)))
    }

    /// Point at `data`, or remove the pointer with `None` so the default
    /// data folder is used.
    pub fn set_pointer(&self, data: Option<&DataDir>) -> Result<()> {
        let file = self.pointer_file();
        match data {
            None => match fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(at(file)(e)),
                Ok(()) | Err(_) => Ok(()),
            },
            Some(data) => {
                fs::create_dir_all(&self.0).map_err(at(&self.0))?;
                let line = format!("{}\n", data.path().display());
                crate::fs::atomic_write(&file, line.as_bytes())
            }
        }
    }
}

/// Held while Sqyre runs: only one may, since two would both answer every
/// hotkey and save over each other. The system lets go of it when the
/// process ends, however it ends.
#[derive(Debug)]
pub struct InstanceLock {
    _file: fs::File,
}

impl ConfigDir {
    /// Claim to be the running Sqyre; `None` when another one is.
    pub fn lock_instance(&self) -> Result<Option<InstanceLock>> {
        fs::create_dir_all(&self.0).map_err(at(&self.0))?;
        let path = self.0.join(LOCK_FILE);
        let file = fs::File::create(&path).map_err(at(&path))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(InstanceLock { _file: file })),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(at(path)(e)),
        }
    }
}

/// The data folder (`~/.sqyre` unless moved): the library and the
/// images that go with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir(PathBuf);

impl DataDir {
    /// The data folder at `path`.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// `db.yaml`: the macros and programs.
    pub fn db_file(&self) -> PathBuf {
        self.0.join(DB_FILE)
    }

    /// `settings.yaml`: the user's preferences.
    pub fn settings_file(&self) -> PathBuf {
        self.0.join(crate::settings::SETTINGS_FILE)
    }

    /// Where the diagnostic and crash logs go.
    pub fn logs(&self) -> PathBuf {
        self.0.join(LOGS_FOLDER)
    }

    /// Where the files of the optional parts go.
    pub fn parts(&self) -> PathBuf {
        self.0.join(PARTS_FOLDER)
    }

    /// The Wayland portal's restore token: what the user agreed to share.
    pub fn portal_token_file(&self) -> PathBuf {
        self.0.join("wayland-remote.token")
    }

    /// Where Screen Cap's pictures go.
    pub fn screen_caps(&self) -> PathBuf {
        self.0.join("images").join("ScreenCap")
    }

    /// Save a picture named `name`, taken at `now`; its file comes back.
    /// A character no file name takes becomes `_`.
    pub fn save_screen_cap(
        &self,
        name: &str,
        png: &[u8],
        now: std::time::SystemTime,
    ) -> Result<PathBuf> {
        let folder = self.screen_caps();
        fs::create_dir_all(&folder).map_err(at(&folder))?;
        let safe = |c: char| !c.is_control() && !r#"<>:"/\|?*"#.contains(c);
        let name: String = name
            .chars()
            .map(|c| if safe(c) { c } else { '_' })
            .take(100)
            .collect();
        let stem = format!("{}_{name}", crate::backup::timestamp(now));
        let file = (1..)
            .map(|nth| match nth {
                1 => folder.join(format!("{stem}.png")),
                _ => folder.join(format!("{stem} {nth}.png")),
            })
            .find(|file| !file.exists())
            .expect("some number is free");
        crate::fs::atomic_write(&file, png)?;
        Ok(file)
    }

    /// Make the folder if it is not there.
    pub fn create(&self) -> Result<()> {
        fs::create_dir_all(&self.0).map_err(at(&self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_cap_keeps_every_picture_under_a_name_a_file_can_have() {
        let dir = tempfile::tempdir().unwrap();
        let data = DataDir::at(dir.path());
        let now = std::time::UNIX_EPOCH;
        let first = data.save_screen_cap("a/b: c", b"one", now).unwrap();
        let second = data.save_screen_cap("a/b: c", b"two", now).unwrap();
        assert_eq!(first, data.screen_caps().join("19700101-000000_a_b_ c.png"));
        assert_ne!(first, second);
        assert_eq!(fs::read(first).unwrap(), b"one");
        assert_eq!(fs::read(second).unwrap(), b"two");
    }

    #[test]
    fn the_default_data_folder_is_in_the_home_and_the_pointer_in_its_config() {
        let home = Home::at("/home/u");
        assert_eq!(home.default_data_dir().path(), Path::new("/home/u/.sqyre"));
        assert_eq!(home.config_dir().path(), Path::new("/home/u/.config/sqyre"));
        assert_eq!(
            home.default_data_dir().db_file(),
            Path::new("/home/u/.sqyre/db.yaml")
        );
    }

    #[test]
    fn the_pointer_names_the_data_folder_until_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path());
        assert_eq!(home.data_dir().unwrap(), home.default_data_dir());

        let moved = DataDir::at(tmp.path().join("elsewhere"));
        home.config_dir().set_pointer(Some(&moved)).unwrap();
        assert_eq!(home.data_dir().unwrap(), moved);
        assert_eq!(
            home.data_dir().unwrap().portal_token_file(),
            tmp.path().join("elsewhere").join("wayland-remote.token")
        );

        home.config_dir().set_pointer(None).unwrap();
        assert_eq!(home.data_dir().unwrap(), home.default_data_dir());
        home.config_dir().set_pointer(None).unwrap();
    }

    #[test]
    fn a_pointer_naming_nothing_is_no_pointer_and_a_relative_one_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path());
        let config = home.config_dir();
        fs::create_dir_all(config.path()).unwrap();

        fs::write(config.pointer_file(), "  \n").unwrap();
        assert_eq!(home.data_dir().unwrap(), home.default_data_dir());

        fs::write(config.pointer_file(), "data\n").unwrap();
        assert!(matches!(
            home.data_dir(),
            Err(PersistError::RelativePointer { named, .. }) if named == Path::new("data")
        ));
    }

    #[test]
    fn only_one_sqyre_runs_at_a_time() {
        let tmp = tempfile::tempdir().unwrap();
        let config = Home::at(tmp.path()).config_dir();
        let first = config.lock_instance().unwrap();
        assert!(first.is_some());
        assert!(config.lock_instance().unwrap().is_none());
        drop(first);
        assert!(config.lock_instance().unwrap().is_some());
    }

    #[test]
    fn create_makes_the_data_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::at(tmp.path().join("a/b"));
        data.create().unwrap();
        data.create().unwrap();
        assert!(data.path().is_dir());
    }
}
