//! Capture a search area and write the saved example PNG.

use sqyre_domain::{CoordinateRef, Macro, PROGRAM_DELIMITER};
use sqyre_persist::CatalogView;
use sqyre_ports::ScreenCapturer;
use std::path::{Path, PathBuf};

/// Why a collection capture + save failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CollectionCaptureError {
    /// `search area has no name`.
    #[error("search area has no name")]
    NoName,
    /// `search area capture`.
    #[error("search area capture: {0}")]
    Capture(String),
    /// `create search areas dir`.
    #[error("create search areas dir: {0}")]
    CreateDir(String),
    /// `save search area image`.
    #[error("save search area image {0}: {1}")]
    Save(String, String),
}

/// Resolve paths/coords on the UI thread; capture runs on a worker.
pub(crate) fn search_area_capture_job(
    catalog: CatalogView<'_>,
    program: &str,
    name: &str,
) -> Result<(PathBuf, i32, i32, i32, i32), CollectionCaptureError> {
    let (left, top, right, bottom) = resolve_search_area_capture_rect(catalog, program, name)?;
    let path = catalog.search_area_image_path(program, name);
    Ok((path, left, top, right, bottom))
}

/// Blocking capture+save used by worker threads with an injected capturer.
pub(crate) fn capture_search_area_to_png(
    capturer: &mut dyn ScreenCapturer,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    path: &Path,
) -> Result<(), CollectionCaptureError> {
    capture_rect_and_save_png_with(capturer, left, top, right, bottom, path)
}

/// Capture using an injected [`ScreenCapturer`] (tests use `SolidCapturer`).
#[cfg(test)]
pub(crate) fn capture_and_save_search_area_image_with(
    capturer: &mut dyn ScreenCapturer,
    catalog: CatalogView<'_>,
    program: &str,
    name: &str,
) -> Result<(), CollectionCaptureError> {
    let (path, left, top, right, bottom) = search_area_capture_job(catalog, program, name)?;
    capture_rect_and_save_png_with(capturer, left, top, right, bottom, &path)
}

/// Resolve a search area to screen coordinates.
pub(crate) fn resolve_search_area_capture_rect(
    catalog: CatalogView<'_>,
    program: &str,
    name: &str,
) -> Result<(i32, i32, i32, i32), CollectionCaptureError> {
    if name.is_empty() {
        return Err(CollectionCaptureError::NoName);
    }
    let sa_ref = CoordinateRef(format!("{program}{PROGRAM_DELIMITER}{name}"));
    // Data-editor capture uses literal coords only (no macro variable scope).
    let empty = Macro::new("", 0, vec![]);
    catalog
        .resolve_search_area(&sa_ref, &empty)
        .map_err(|e| CollectionCaptureError::Capture(e.to_string()))
}

/// Capture a search-area rectangle and write PNG to `path`.
pub(crate) fn capture_rect_and_save_png_with(
    capturer: &mut dyn ScreenCapturer,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    path: &Path,
) -> Result<(), CollectionCaptureError> {
    let (img, _) = capturer
        .capture_search_area(left, top, right, bottom)
        .map_err(|e| CollectionCaptureError::Capture(e.to_string()))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CollectionCaptureError::CreateDir(e.to_string()))?;
    }
    save_png(&img, path)
}

fn save_png(img: &image::RgbaImage, path: &Path) -> Result<(), CollectionCaptureError> {
    img.save(path)
        .map_err(|e| CollectionCaptureError::Save(path.display().to_string(), e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use sqyre_domain::ScalarValue;
    use sqyre_persist::{CatalogView, ProgramCatalog, ProgramSearchArea};
    use sqyre_ports::DesktopRect;
    use sqyre_ports::SolidCapturer;

    fn catalog_with_sa(root: PathBuf) -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(root));
        cat.create_program("Demo").unwrap();
        cat.upsert_search_area(
            "Demo",
            ProgramSearchArea {
                name: "Box".into(),
                monitor: 1,
                left_x: ScalarValue::Int(10),
                top_y: ScalarValue::Int(20),
                right_x: ScalarValue::Int(110),
                bottom_y: ScalarValue::Int(80),
                rows: 2,
                cols: 3,
            },
        )
        .unwrap();
        cat
    }

    #[test]
    fn capture_writes_png_sized_to_search_area() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = catalog_with_sa(tmp.path().to_path_buf());
        let mut capturer = SolidCapturer {
            color: Rgba([1, 2, 3, 255]),
            bounds: DesktopRect {
                x: 0,
                y: 0,
                w: 200,
                h: 200,
            },
        };
        capture_and_save_search_area_image_with(
            &mut capturer,
            CatalogView::from(&cat),
            "Demo",
            "Box",
        )
        .unwrap();
        let path = cat.search_area_image_path("Demo", "Box");
        assert!(path.is_file(), "expected {}", path.display());
        let img = image::open(&path).unwrap().into_rgba8();
        assert_eq!((img.width(), img.height()), (100, 60));
        assert_eq!(*img.get_pixel(0, 0), Rgba([1, 2, 3, 255]));
    }

    #[test]
    fn capture_requires_search_area() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = catalog_with_sa(tmp.path().to_path_buf());
        let mut capturer = SolidCapturer::default();
        let err = capture_and_save_search_area_image_with(
            &mut capturer,
            CatalogView::from(&cat),
            "Demo",
            "",
        )
        .unwrap_err();
        assert!(err.to_string().contains("no name"));
    }
}
