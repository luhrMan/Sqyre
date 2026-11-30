//! Capture a search area and write the saved example PNG.

use sqyre_domain::{CoordinateRef, Macro, PROGRAM_DELIMITER};
use sqyre_persist::CatalogView;
use sqyre_ports::ScreenCapturer;
use std::path::{Path, PathBuf};

/// Resolve paths/coords on the UI thread; capture runs on a worker.
pub fn search_area_capture_job(
    catalog: CatalogView<'_>,
    program: &str,
    name: &str,
) -> Result<(PathBuf, i32, i32, i32, i32), String> {
    let (left, top, right, bottom) = resolve_search_area_capture_rect(catalog, program, name)?;
    let path = catalog.search_area_image_path(program, name);
    Ok((path, left, top, right, bottom))
}

/// Blocking capture+save used by worker threads with an injected capturer.
pub fn capture_search_area_to_png(
    capturer: &mut dyn ScreenCapturer,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    path: &Path,
) -> Result<(), String> {
    capture_rect_and_save_png_with(capturer, left, top, right, bottom, path)
}

/// Capture using an injected [`ScreenCapturer`] (tests use `SolidCapturer`).
#[cfg(test)]
pub fn capture_and_save_search_area_image_with(
    capturer: &mut dyn ScreenCapturer,
    catalog: CatalogView<'_>,
    program: &str,
    name: &str,
) -> Result<(), String> {
    let (path, left, top, right, bottom) = search_area_capture_job(catalog, program, name)?;
    capture_rect_and_save_png_with(capturer, left, top, right, bottom, &path)
}

/// Resolve a search area to screen coordinates.
pub fn resolve_search_area_capture_rect(
    catalog: CatalogView<'_>,
    program: &str,
    name: &str,
) -> Result<(i32, i32, i32, i32), String> {
    if name.is_empty() {
        return Err("search area has no name".into());
    }
    let sa_ref = CoordinateRef(format!("{program}{PROGRAM_DELIMITER}{name}"));
    // Data-editor capture uses literal coords only (no macro variable scope).
    let empty = Macro::new("", 0, vec![]);
    catalog
        .resolve_search_area(&sa_ref, &empty)
        .map_err(|e| format!("search area capture: {e}"))
}

/// Capture a search-area rectangle and write PNG to `path`.
pub fn capture_rect_and_save_png_with(
    capturer: &mut dyn ScreenCapturer,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    path: &Path,
) -> Result<(), String> {
    let (img, _) = capturer
        .capture_search_area(left, top, right, bottom)
        .map_err(|e| format!("search area capture: {e}"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create search areas dir: {e}"))?;
    }
    save_png(&img, path)
}

fn save_png(img: &image::RgbaImage, path: &Path) -> Result<(), String> {
    img.save(path)
        .map_err(|e| format!("save search area image {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use sqyre_capture::SolidCapturer;
    use sqyre_domain::ScalarValue;
    use sqyre_persist::{CatalogView, ProgramCatalog, ProgramSearchArea};
    use sqyre_ports::DesktopRect;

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
        assert!(err.contains("no name"));
    }
}
