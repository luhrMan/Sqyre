//! The new tree's search and OCR ports, implemented on this crate.

mod ocr;
mod search;

pub use ocr::VisionOcr;
pub use search::VisionSearch;

pub(crate) fn cause(
    e: impl std::error::Error + Send + Sync + 'static,
) -> sqyre_next_ports::BackendCause {
    std::sync::Arc::new(e)
}

pub(crate) fn match_image(image: &sqyre_next_ports::ImageBuf) -> crate::ImageBuf {
    let size = |n: u32| usize::try_from(n).unwrap_or(0);
    crate::ImageBuf::from_raw(
        size(image.width()),
        size(image.height()),
        3,
        image.rgb().to_vec(),
    )
}
