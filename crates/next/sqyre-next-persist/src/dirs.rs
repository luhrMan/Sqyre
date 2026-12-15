//! Where Sqyre keeps its files: the user's [`Home`], the [`ConfigDir`] that
//! stays put, and the [`DataDir`] the user can move.

use crate::error::{at, PersistError, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// The data folder's name in the home folder.
pub const APP_DIR_NAME: &str = ".sqyre-next";
/// The config folder's name in the OS config folder.
pub const APP_ID: &str = "sqyre-next";
/// The library file in the data folder.
pub const DB_FILE: &str = "db.yaml";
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
        ConfigDir(self.config_base.join(APP_ID))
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

/// The per-user config folder (`~/.config/sqyre-next` on Linux): what must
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

/// The data folder (`~/.sqyre-next` unless moved): the library and the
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

    /// Make the folder if it is not there.
    pub fn create(&self) -> Result<()> {
        fs::create_dir_all(&self.0).map_err(at(&self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_data_folder_is_in_the_home_and_the_pointer_in_its_config() {
        let home = Home::at("/home/u");
        assert_eq!(
            home.default_data_dir().path(),
            Path::new("/home/u/.sqyre-next")
        );
        assert_eq!(
            home.config_dir().path(),
            Path::new("/home/u/.config/sqyre-next")
        );
        assert_eq!(
            home.default_data_dir().db_file(),
            Path::new("/home/u/.sqyre-next/db.yaml")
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
    fn create_makes_the_data_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::at(tmp.path().join("a/b"));
        data.create().unwrap();
        data.create().unwrap();
        assert!(data.path().is_dir());
    }
}
