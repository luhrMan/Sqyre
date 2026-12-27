//! Files from the network, pinned by hash.

use std::path::Path;

use sha2::{Digest, Sha256};
use sqyre_update::sha256_hex;

use super::{create_dir, BuildError};
use crate::files::FileContext;

/// More than any file fetched here.
const MAX_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug)]
pub(super) struct Pinned {
    pub(super) url: &'static str,
    pub(super) sha256: &'static str,
}

impl Pinned {
    /// Downloads the file to `dest`, unless it is there already.
    pub(super) fn ensure(&self, dest: &Path) -> Result<(), BuildError> {
        if std::fs::read(dest).is_ok_and(|bytes| digest(&bytes) == self.sha256) {
            return Ok(());
        }
        eprintln!("Downloading {}", self.url);
        let bytes = self.download().map_err(|source| BuildError::Download {
            url: self.url,
            source: Box::new(source),
        })?;
        let actual = digest(&bytes);
        if actual != self.sha256 {
            return Err(BuildError::Checksum {
                url: self.url,
                expected: self.sha256,
                actual,
            });
        }
        // Renamed into place, so a build beside this one never reads half a file.
        let dir = dest.parent().unwrap_or(Path::new("."));
        create_dir(dir)?;
        let partial = tempfile::NamedTempFile::new_in(dir).during("create a file in", dir)?;
        std::fs::write(partial.path(), bytes).during("write", partial.path())?;
        partial
            .persist(dest)
            .map_err(|error| error.error)
            .during("write", dest)?;
        Ok(())
    }

    fn download(&self) -> Result<Vec<u8>, ureq::Error> {
        let mut response = ureq::get(self.url).call()?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_vec()
    }
}

fn digest(bytes: &[u8]) -> String {
    sha256_hex(Sha256::new_with_prefix(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_the_pinned_hash_is_not_downloaded_again() {
        let dir = tempfile::tempdir().expect("temp dir");
        let dest = dir.path().join("abc");
        std::fs::write(&dest, "abc").expect("file");
        let pinned = Pinned {
            url: "http://invalid.invalid/",
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        pinned.ensure(&dest).expect("already there");
        std::fs::write(&dest, "abd").expect("file");
        assert!(matches!(
            pinned.ensure(&dest),
            Err(BuildError::Download { .. })
        ));
    }
}
