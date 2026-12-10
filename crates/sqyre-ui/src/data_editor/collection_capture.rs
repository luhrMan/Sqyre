//! Capture a search area as the PNG kept as its example image.

use sqyre_domain::{CoordinateRef, Macro, PROGRAM_DELIMITER};
use sqyre_persist::CatalogView;
use sqyre_ports::ScreenCapturer;

/// Why a collection capture + save failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CollectionCaptureError {
    /// `search area has no name`.
    #[error("search area has no name")]
    NoName,
    /// `search area capture`.
    #[error("search area capture: {0}")]
    Capture(String),
    /// The capture could not be encoded as PNG.
    #[error("encode search area image: {0}")]
    Encode(String),
}

/// Capture `program`'s search area `name` with `capturer` (tests use
/// `SolidCapturer`).
#[cfg(test)]
pub(crate) fn capture_search_area_image_with(
    capturer: &mut dyn ScreenCapturer,
    catalog: CatalogView<'_>,
    program: &str,
    name: &str,
) -> Result<Vec<u8>, CollectionCaptureError> {
    let (left, top, right, bottom) = resolve_search_area_capture_rect(catalog, program, name)?;
    capture_rect_as_png(capturer, left, top, right, bottom)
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

/// Capture a screen rectangle, encoded as PNG.
pub(crate) fn capture_rect_as_png(
    capturer: &mut dyn ScreenCapturer,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) -> Result<Vec<u8>, CollectionCaptureError> {
    let (img, _) = capturer
        .capture_search_area(left, top, right, bottom)
        .map_err(|e| CollectionCaptureError::Capture(e.to_string()))?;
    crate::data_editor::helpers::rgba_as_png(&img)
        .map_err(|e| CollectionCaptureError::Encode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use sqyre_domain::ScalarValue;
    use sqyre_persist::{CatalogView, ProgramCatalog, ProgramSearchArea};
    use sqyre_ports::DesktopRect;
    use sqyre_ports::SolidCapturer;

    fn catalog_with_sa(root: std::path::PathBuf) -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(root));
        cat.apply(&[sqyre_persist::EntityOp::create_program("Demo")])
            .unwrap();
        cat.apply(&[sqyre_persist::EntityOp::create_in(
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
        )])
        .unwrap();
        cat
    }

    #[test]
    fn capture_is_a_png_sized_to_search_area() {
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
        let png =
            capture_search_area_image_with(&mut capturer, CatalogView::from(&cat), "Demo", "Box")
                .unwrap();
        let img = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!((img.width(), img.height()), (100, 60));
        assert_eq!(*img.get_pixel(0, 0), Rgba([1, 2, 3, 255]));
    }

    #[test]
    fn capture_requires_search_area() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = catalog_with_sa(tmp.path().to_path_buf());
        let mut capturer = SolidCapturer::default();
        let err =
            capture_search_area_image_with(&mut capturer, CatalogView::from(&cat), "Demo", "")
                .unwrap_err();
        assert!(err.to_string().contains("no name"));
    }
}
