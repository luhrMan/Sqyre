//! `make ocr-models`: the ocrs detection and recognition models, which the
//! OCR tests read with. They are not committed.

use std::path::Path;

use sqyre_update::parts::TEXT_MODELS;

use super::BuildError;

/// Downloads the models that are missing or out of date.
pub(crate) fn ensure(root: &Path) -> Result<(), BuildError> {
    for model in TEXT_MODELS {
        let dest = root.join("assets/ocr-models").join(model.name);
        model.pinned.ensure(&dest)?;
    }
    Ok(())
}
