//! Image-search utilities: RGB load, PureCV matcher façade, find-pixel, OCR helpers.

mod env;
mod error;
mod find_pixel;
mod image_util;
mod match_scale;
mod ocr_boxes;
mod ports;

mod ocr_engine;
mod ocr_preprocess;
mod search;
mod search_cache;

pub use error::VisionError;
pub use find_pixel::find_pixels_clustered;
pub use image_util::rgba_to_rgb_buf;
pub use ocr_boxes::{OcrRecognition, OcrWordBox};
pub use ocr_engine::{OcrsEngine, MODEL_FILES};
pub use ocr_preprocess::{
    preprocess_for_ocr, OcrPreprocessOptions, OcrPreprocessStage, OcrPreprocessStep,
};
pub use ports::{VisionOcr, VisionSearch};
pub use search::{search, SearchError, SearchInput, SearchOutput, SearchRegion};
