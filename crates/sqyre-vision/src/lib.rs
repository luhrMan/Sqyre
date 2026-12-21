//! Image-search utilities: RGB load, PureCV matcher façade, find-pixel, OCR helpers.

mod error;
mod find_pixel;
mod image_limits;
mod image_util;
mod match_scale;
mod ocr_boxes;
mod ports;

mod ocr_engine;
mod ocr_preprocess;
mod search;
mod search_cache;
mod template_match;

pub use error::VisionError;
pub use find_pixel::{find_pixels, find_pixels_clustered};
pub use image_util::{
    flip_image_buf, flip_mask_u8, load_rgb_image, mask_as_u8, resize_mask, resize_nearest,
    rgb_to_grayscale, rgba_to_rgb_buf,
};
pub use match_scale::{remap_point_to_source, scale_for_match, ScaledMatchInputs};
pub use ocr_boxes::{
    find_target_occurrences, ocr_text_matches, text_from_ocr_boxes, OcrMatch, OcrMatchError,
    OcrRecognition, OcrWordBox, TargetOccurrence,
};
pub use ports::{VisionOcr, VisionSearch};
pub use template_match::{
    match_template_file, TemplateMatch, TemplateMatchError, TemplateMatchInput,
};

pub use ocr_engine::{shared_ocrs, OcrsEngine};
pub use ocr_preprocess::{
    preprocess_for_ocr, preprocess_for_ocr_with_steps, OcrPreprocessOptions, OcrPreprocessStage,
    OcrPreprocessStep,
};
pub use search::{search, SearchError, SearchInput, SearchOutput, SearchRegion};
pub use search_cache::{
    clear_search_cache, get_cached_blurred_template, get_cached_image_mask,
    get_cached_prepared_template, invalidate_search_masks_under, invalidate_search_templates_under,
    reset_search_cache_for_testing, search_cache_stats, with_search_cache_test_lock,
    SearchCacheStats,
};
/// The image type every function here reads, and the matcher's own
/// close-match distance, so a caller need not depend on `sqyre-match`
/// to build one or to fall back to its default.
pub use sqyre_match::{ImageBuf, DEFAULT_CLOSE_MATCHES_DISTANCE};
