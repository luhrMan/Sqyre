//! Icon variant filesystem helpers.

use crate::data_editor::helpers::copy_image_as_png;
use sqyre_domain::PROGRAM_DELIMITER;
use sqyre_persist::{confined_join, CatalogView};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub(crate) use sqyre_domain::variant_name_from_path;

const MAX_VARIANTS: usize = 100;
#[cfg(test)]
const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Debug, Clone, Error)]
#[error("variant '{variant_name}' already exists")]
pub(crate) struct VariantExistsError {
    pub(crate) variant_name: String,
}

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
#[derive(Debug, Error)]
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
pub(crate) fn validate_png_file(path: &Path) -> Result<(), PngFileError> {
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

fn sanitize_variant_name(name: &str) -> Result<String, sqyre_validate::ValidateError> {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim()
        .to_string();
    sqyre_validate::validate_name(sqyre_domain::EntityKind::Variant, &base)?;
    Ok(base)
}

#[derive(Debug, Error)]
pub(crate) enum AddVariantError {
    #[error(transparent)]
    Exists(VariantExistsError),
    #[error(transparent)]
    Copy(#[from] crate::data_editor::helpers::CopyImageError),
    #[error("{0}")]
    Message(String),
}

fn prepare_new_variant(
    catalog: CatalogView<'_>,
    program: &str,
    item: &str,
    variant_name: &str,
) -> Result<(String, PathBuf), AddVariantError> {
    if program.is_empty() || item.is_empty() {
        return Err(AddVariantError::Message(
            "program name and item name cannot be empty".into(),
        ));
    }
    let existing = variant_names(catalog, program, item);
    let name = if existing.is_empty() {
        sqyre_domain::ORIGINAL_VARIANT.to_string()
    } else {
        let n = sanitize_variant_name(variant_name)
            .map_err(|e| AddVariantError::Message(e.to_string()))?;
        if n.is_empty() {
            return Err(AddVariantError::Message(
                "variant name cannot be empty".into(),
            ));
        }
        n
    };
    if existing.contains(&name) {
        return Err(AddVariantError::Exists(VariantExistsError {
            variant_name: name,
        }));
    }
    if existing.len() >= MAX_VARIANTS {
        return Err(AddVariantError::Message(format!(
            "maximum variant limit ({MAX_VARIANTS}) reached for item '{item}'"
        )));
    }
    let dest_dir = catalog.icons_dir(program);
    std::fs::create_dir_all(&dest_dir)
        .map_err(|e| AddVariantError::Message(format!("create icons dir: {e}")))?;
    let dest = variant_path(catalog, program, item, &name)
        .map_err(|e| AddVariantError::Message(e.to_string()))?;
    Ok((name, dest))
}

pub(crate) fn add_variant(
    catalog: CatalogView<'_>,
    program: &str,
    item: &str,
    variant_name: &str,
    source: &Path,
) -> Result<String, AddVariantError> {
    let (name, dest) = prepare_new_variant(catalog, program, item, variant_name)?;
    copy_image_as_png(source, &dest).map_err(AddVariantError::Copy)?;
    invalidate_item_templates(catalog, program, item);
    Ok(name)
}

/// Write `img` as a new variant PNG. The first variant is always named `Original`.
pub(crate) fn add_variant_image(
    catalog: CatalogView<'_>,
    program: &str,
    item: &str,
    img: &image::RgbaImage,
) -> Result<String, AddVariantError> {
    let (name, dest) = prepare_new_variant(catalog, program, item, sqyre_domain::ORIGINAL_VARIANT)?;
    img.save(&dest)
        .map_err(|e| AddVariantError::Message(format!("save png: {e}")))?;
    invalidate_item_templates(catalog, program, item);
    Ok(name)
}

pub(crate) fn overwrite_variant(
    catalog: CatalogView<'_>,
    program: &str,
    item: &str,
    variant_name: &str,
    source: &Path,
) -> Result<(), AddVariantError> {
    if program.is_empty() || item.is_empty() || variant_name.is_empty() {
        return Err(AddVariantError::Message(
            "program name, item name, and variant name cannot be empty".into(),
        ));
    }
    let name =
        sanitize_variant_name(variant_name).map_err(|e| AddVariantError::Message(e.to_string()))?;
    let dest_dir = catalog.icons_dir(program);
    std::fs::create_dir_all(&dest_dir)
        .map_err(|e| AddVariantError::Message(format!("create icons dir: {e}")))?;
    let dest = variant_path(catalog, program, item, &name)
        .map_err(|e| AddVariantError::Message(e.to_string()))?;
    copy_image_as_png(source, &dest).map_err(AddVariantError::Copy)?;
    invalidate_item_templates(catalog, program, item);
    Ok(())
}

pub(crate) fn delete_variant(
    catalog: CatalogView<'_>,
    program: &str,
    item: &str,
    variant_name: &str,
) -> Result<(), AddVariantError> {
    if program.is_empty() || item.is_empty() {
        return Err(AddVariantError::Message(
            "program name and item name cannot be empty".into(),
        ));
    }
    if sqyre_domain::EntityKind::Variant
        .spec()
        .is_fixed(variant_name)
    {
        return Err(AddVariantError::Message(format!(
            "cannot delete the '{variant_name}' variant"
        )));
    }
    let path = variant_path(catalog, program, item, variant_name)
        .map_err(|e| AddVariantError::Message(e.to_string()))?;
    match std::fs::remove_file(&path) {
        Ok(()) => {
            invalidate_item_templates(catalog, program, item);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            invalidate_item_templates(catalog, program, item);
            Ok(())
        }
        Err(e) => Err(AddVariantError::Message(format!(
            "failed to delete variant file: {e}"
        ))),
    }
}

fn invalidate_item_templates(catalog: CatalogView<'_>, program: &str, item: &str) {
    let prefix = catalog.icons_dir(program).join(item);
    sqyre_persist::invalidate_icon_fs_cache_under(&prefix);
    crate::host::get().search_images_changed(&prefix);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_persist::{CatalogView, ProgramCatalog};
    use tempfile::tempdir;

    fn catalog_with_icons(root: &Path) -> ProgramCatalog {
        let mut c = ProgramCatalog::default();
        c.set_images_root(Some(root.to_path_buf()));
        c
    }

    #[test]
    fn add_first_variant_forced_original() {
        let dir = tempdir().unwrap();
        let cat = catalog_with_icons(dir.path());
        let icons = cat.icons_dir("Prog");
        std::fs::create_dir_all(&icons).unwrap();
        let src = dir.path().join("src.png");
        std::fs::write(&src, PNG_SIGNATURE).unwrap();
        // Need a valid enough PNG - signature alone may fail later loads, but validate only checks header
        let name = add_variant(CatalogView::from(&cat), "Prog", "Sword", "ignored", &src).unwrap();
        assert_eq!(name, "Original");
        assert!(
            variant_path(CatalogView::from(&cat), "Prog", "Sword", "Original")
                .unwrap()
                .is_file()
        );
    }

    #[test]
    fn add_variant_converts_jpeg_source_to_png() {
        let dir = tempdir().unwrap();
        let cat = catalog_with_icons(dir.path());
        let src = dir.path().join("src.jpg");
        image::RgbImage::from_pixel(2, 2, image::Rgb([10, 20, 30]))
            .save(&src)
            .unwrap();
        let name = add_variant(CatalogView::from(&cat), "Prog", "Sword", "ignored", &src).unwrap();
        assert_eq!(name, "Original");
        let path = variant_path(CatalogView::from(&cat), "Prog", "Sword", "Original").unwrap();
        assert!(validate_png_file(&path).is_ok());
    }

    #[test]
    fn overwrite_variant_converts_jpeg_source_to_png() {
        let dir = tempdir().unwrap();
        let cat = catalog_with_icons(dir.path());
        let icons = cat.icons_dir("Prog");
        std::fs::create_dir_all(&icons).unwrap();
        let src = dir.path().join("src.png");
        std::fs::write(&src, PNG_SIGNATURE).unwrap();
        add_variant(CatalogView::from(&cat), "Prog", "Sword", "ignored", &src).unwrap();
        let jpg = dir.path().join("new.jpg");
        image::RgbImage::from_pixel(2, 2, image::Rgb([40, 50, 60]))
            .save(&jpg)
            .unwrap();
        overwrite_variant(CatalogView::from(&cat), "Prog", "Sword", "Original", &jpg).unwrap();
        let path = variant_path(CatalogView::from(&cat), "Prog", "Sword", "Original").unwrap();
        assert!(validate_png_file(&path).is_ok());
    }

    #[test]
    fn add_variant_image_writes_original() {
        let dir = tempdir().unwrap();
        let cat = catalog_with_icons(dir.path());
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]));
        let name = add_variant_image(CatalogView::from(&cat), "Prog", "Potion", &img).unwrap();
        assert_eq!(name, "Original");
        let path = variant_path(CatalogView::from(&cat), "Prog", "Potion", "Original").unwrap();
        assert!(path.is_file());
        assert!(validate_png_file(&path).is_ok());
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

    #[test]
    fn delete_variant_cannot_remove_outside_icons_dir() {
        let dir = tempdir().unwrap();
        let cat = catalog_with_icons(dir.path());
        let outside = dir.path().join("victim.txt");
        std::fs::write(&outside, "keep me").unwrap();
        let err = delete_variant(
            CatalogView::from(&cat),
            "Prog",
            "victim",
            "../../victim.txt",
        )
        .unwrap_err();
        assert!(err.to_string().contains("unsafe icon path"), "{err}");
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep me");
    }
}
