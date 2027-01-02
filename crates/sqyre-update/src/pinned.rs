//! Files from the network, pinned by hash: what they hold is known before
//! they are fetched, so where they come from need not be trusted.

use std::path::Path;

use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{sha256_hex, CONNECT_TIMEOUT, RESPONSE_TIMEOUT, USER_AGENT};

/// More than any file fetched here.
const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// A file at a fixed address, with fixed contents.
#[derive(Debug)]
pub struct Pinned {
    pub url: &'static str,
    pub sha256: &'static str,
}

/// Why a pinned file is not in its place.
#[derive(Debug, Error)]
pub enum PinnedError {
    #[error("could not download {url}: {source}")]
    Download {
        url: &'static str,
        #[source]
        source: Box<ureq::Error>,
    },
    #[error("{url} has SHA-256 {actual}, not the pinned {expected}")]
    Checksum {
        url: &'static str,
        expected: &'static str,
        actual: String,
    },
    #[error("could not write {path}: {source}")]
    Write {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

impl Pinned {
    /// Downloads the file to `dest`, unless it is there already.
    pub fn ensure(&self, dest: &Path) -> Result<(), PinnedError> {
        if std::fs::read(dest).is_ok_and(|bytes| self.is(&bytes)) {
            return Ok(());
        }
        let bytes = self.download().map_err(|source| PinnedError::Download {
            url: self.url,
            source: Box::new(source),
        })?;
        self.put(&bytes, dest)
    }

    /// Whether `bytes` are this file's.
    pub fn is(&self, bytes: &[u8]) -> bool {
        digest(bytes) == self.sha256
    }

    /// Writes `bytes` to `dest`, when they are this file's. Renamed into
    /// place, so nothing ever reads half a file.
    pub fn put(&self, bytes: &[u8], dest: &Path) -> Result<(), PinnedError> {
        let actual = digest(bytes);
        if actual != self.sha256 {
            return Err(PinnedError::Checksum {
                url: self.url,
                expected: self.sha256,
                actual,
            });
        }
        let write = || {
            let dir = dest.parent().unwrap_or(Path::new("."));
            std::fs::create_dir_all(dir)?;
            let partial = tempfile::NamedTempFile::new_in(dir)?;
            std::fs::write(partial.path(), bytes)?;
            partial.persist(dest).map_err(|error| error.error)?;
            Ok(())
        };
        write().map_err(|source| PinnedError::Write {
            path: dest.display().to_string(),
            source,
        })
    }

    fn download(&self) -> Result<Vec<u8>, ureq::Error> {
        let mut response = ureq::get(self.url)
            .config()
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(RESPONSE_TIMEOUT))
            .timeout_recv_body(Some(crate::BODY_TIMEOUT))
            .build()
            .header("User-Agent", USER_AGENT)
            .call()?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_vec()
    }
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    sha256_hex(Sha256::new_with_prefix(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: Pinned = Pinned {
        url: "http://invalid.invalid/",
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    #[test]
    fn a_file_with_the_pinned_hash_is_not_downloaded_again() {
        let dir = tempfile::tempdir().expect("temp dir");
        let dest = dir.path().join("abc");
        std::fs::write(&dest, "abc").expect("file");
        ABC.ensure(&dest).expect("already there");
        std::fs::write(&dest, "abd").expect("file");
        assert!(matches!(
            ABC.ensure(&dest),
            Err(PinnedError::Download { .. })
        ));
    }

    #[test]
    fn only_the_pinned_contents_are_put_in_place() {
        let dir = tempfile::tempdir().expect("temp dir");
        let dest = dir.path().join("new").join("abc");
        let refused = ABC.put(b"abd", &dest);
        assert!(matches!(refused, Err(PinnedError::Checksum { .. })));
        assert!(!dest.exists());
        ABC.put(b"abc", &dest).expect("the right contents");
        assert_eq!(std::fs::read(&dest).expect("written"), b"abc");
    }
}
