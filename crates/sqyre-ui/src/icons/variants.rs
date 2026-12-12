//! Icon variant filesystem helpers.

use sqyre_domain::PROGRAM_DELIMITER;
use sqyre_persist::{confined_join, CatalogView};
use std::path::PathBuf;

pub(crate) use sqyre_domain::variant_name_from_path;

#[cfg(test)]
const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

/// `Err` when `item`/`variant` from `db.yaml` is not a safe path component —
/// imported names reach the filesystem here.
pub(crate) fn variant_path(
    catalog: CatalogView<'_>,
    program: &str,
    item: &str,
    variant: &str,
) -> Result<PathBuf, sqyre_persist::PersistError> {
    let dir = catalog.icons_dir(program);
    let name = if variant.is_empty() {
        format!("{item}.png")
    } else {
        format!("{item}{PROGRAM_DELIMITER}{variant}.png")
    };
    confined_join(&dir, &name)
        .map_err(|e| sqyre_persist::PersistError::UnsafePath(format!("unsafe icon path: {e}")))
}

pub(crate) fn variant_names(catalog: CatalogView<'_>, program: &str, item: &str) -> Vec<String> {
    let target = format!("{program}{PROGRAM_DELIMITER}{item}");
    let mut names: Vec<String> = catalog
        .variant_paths(&target)
        .into_iter()
        .map(|p| variant_name_from_path(&p, item))
        .collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
#[derive(Debug, thiserror::Error)]
pub(crate) enum PngFileError {
    #[error("file path cannot be empty")]
    EmptyPath,
    #[error("file does not exist")]
    NotFound,
    #[error("path is not a regular file")]
    NotFile,
    #[error("file too small to be a valid PNG")]
    TooSmall,
    #[error("file is not a valid PNG (invalid header signature)")]
    InvalidHeader,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
pub(crate) fn validate_png_file(path: &std::path::Path) -> Result<(), PngFileError> {
    if path.as_os_str().is_empty() {
        return Err(PngFileError::EmptyPath);
    }
    let meta = std::fs::metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            PngFileError::NotFound
        } else {
            PngFileError::Io(e)
        }
    })?;
    if !meta.is_file() {
        return Err(PngFileError::NotFile);
    }
    let mut file = std::fs::File::open(path)?;
    let mut header = [0u8; 8];
    use std::io::Read;
    let n = file.read(&mut header)?;
    if n < 8 {
        return Err(PngFileError::TooSmall);
    }
    if header != PNG_SIGNATURE {
        return Err(PngFileError::InvalidHeader);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_persist::{CatalogView, ProgramCatalog};
    use tempfile::tempdir;

    fn catalog_with_icons(root: &std::path::Path) -> ProgramCatalog {
        let mut c = ProgramCatalog::default();
        c.set_images_root(Some(root.to_path_buf()));
        c
    }

    #[test]
    fn a_jpeg_source_is_encoded_as_png() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src.jpg");
        crate::data_editor::helpers::write_image(
            &src,
            image::RgbImage::from_pixel(2, 2, image::Rgb([10, 20, 30])),
        );
        let png = crate::data_editor::helpers::image_file_as_png(&src).unwrap();
        let out = dir.path().join("out.png");
        sqyre_persist::test_support::write_file(&out, &png);
        assert!(validate_png_file(&out).is_ok());
    }

    #[test]
    fn variant_path_rejects_traversal_names() {
        let dir = tempdir().unwrap();
        let cat = catalog_with_icons(dir.path());
        assert!(variant_path(CatalogView::from(&cat), "Prog", "../../escape", "v").is_err());
        assert!(variant_path(CatalogView::from(&cat), "Prog", "a/b", "v").is_err());
        assert!(variant_path(CatalogView::from(&cat), "Prog", "Item", "../x").is_err());
        assert!(variant_path(CatalogView::from(&cat), "Prog", "Item", "/abs").is_err());
    }
}
