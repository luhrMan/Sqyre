//! Picking an image file for an item or a mask of the Data Editor.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::Arc;

use sqyre_domain::{kind, EntityId, EntityName, NameKey};
use sqyre_persist::{InItem, Library, Op, PngImage};
use sqyre_ports::{FileFilter, FilePickError, FilePickRequest, PickOutcome};
use sqyre_ui::{JobId, Path};

use super::entities::commit_new_variant;
use super::{ProgramId, Selection, VariantId};
use crate::core::{Core, Platform};
use crate::gate::Gate;
use crate::view::data::{DataSelection, DataTab};

/// Whose image is picked: a new icon variant's in the item form, or a
/// mask's in the mask form (`data-editor-forms.md`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ImagePickTarget {
    Variant {
        program: ProgramId,
        item: EntityId<kind::Item>,
    },
    Mask {
        program: ProgramId,
        mask: EntityId<kind::Mask>,
    },
}

impl ImagePickTarget {
    /// What the form of `selection` on `tab` picks an image for.
    pub(super) fn on(tab: DataTab, selection: &Selection) -> Option<Self> {
        let program = selection.program?;
        match selection.entity? {
            DataSelection::Item(item) if tab == DataTab::Items => {
                Some(Self::Variant { program, item })
            }
            DataSelection::Mask(mask) if tab == DataTab::Masks => {
                Some(Self::Mask { program, mask })
            }
            DataSelection::Item(_)
            | DataSelection::Mask(_)
            | DataSelection::Point(_)
            | DataSelection::SearchArea(_)
            | DataSelection::Atlas(_)
            | DataSelection::OverlayButton(_) => None,
        }
    }

    /// The asking form's path, where a failed pick is a problem.
    fn scope(self) -> Path {
        match self {
            Self::Variant { program, item } => DataSelection::Item(item).path(program),
            Self::Mask { program, mask } => DataSelection::Mask(mask).path(program),
        }
    }

    /// The title of the file dialog.
    fn title(self) -> &'static str {
        match self {
            Self::Variant { .. } => "Pick variant image",
            Self::Mask { .. } => "Pick mask image",
        }
    }
}

/// The image picks: one at a time, on a job, as its dialog blocks. It
/// belongs to the loaded library.
#[derive(Default)]
pub(super) struct ImagePicker {
    pending: Option<(ImagePickTarget, JobId)>,
}

/// One picked image, read and encoded as PNG on its job: its file's
/// stem (a new variant's name starts from it) and its bytes.
struct PickedImage {
    stem: String,
    png: Arc<[u8]>,
}

/// Why a pick gave no image. A cancelled pick is none of these: it
/// changes nothing and reports nothing.
#[derive(Debug, thiserror::Error)]
enum ImagePickError {
    /// The platform picker failed or is absent here.
    #[error(transparent)]
    Picker(#[from] FilePickError),
    /// The picked file could not be read.
    #[error("could not read {}: {source}", path.display())]
    Read {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The picked file is over the size a pick may decode.
    #[error("the picked image {} is too large ({bytes} bytes)", path.display())]
    TooLarge {
        path: std::path::PathBuf,
        bytes: usize,
    },
    /// The picked file does not decode as an image.
    #[error("could not decode {} as an image: {source}", path.display())]
    Decode {
        path: std::path::PathBuf,
        #[source]
        source: image::ImageError,
    },
    /// The decoded image could not be encoded back as PNG.
    #[error("could not encode the picked image as PNG: {source}")]
    Encode {
        #[source]
        source: image::ImageError,
    },
}

/// The size a picked image may be before it is refused rather than
/// decoded: today's bounded-decode cap, in bytes.
const MAX_PICKED_IMAGE_BYTES: usize = 32 * 1024 * 1024;

const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

/// The image at `path` encoded as PNG: a PNG file's bytes as read,
/// any other decodable image re-encoded. Runs on the pick's job,
/// never in a frame.
fn picked_image_as_png(path: &std::path::Path) -> Result<PickedImage, ImagePickError> {
    let bytes = std::fs::read(path).map_err(|source| ImagePickError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    if bytes.len() > MAX_PICKED_IMAGE_BYTES {
        return Err(ImagePickError::TooLarge {
            path: path.to_path_buf(),
            bytes: bytes.len(),
        });
    }
    let png: Arc<[u8]> = if bytes.starts_with(&PNG_SIGNATURE) {
        Arc::from(bytes)
    } else {
        let decoded = image::load_from_memory(&bytes).map_err(|source| ImagePickError::Decode {
            path: path.to_path_buf(),
            source,
        })?;
        let mut out = Vec::new();
        {
            let encoder = image::codecs::png::PngEncoder::new(&mut out);
            use image::ImageEncoder as _;
            encoder
                .write_image(
                    &decoded.to_rgba8().into_raw(),
                    decoded.width(),
                    decoded.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(|source| ImagePickError::Encode { source })?;
        }
        Arc::from(out)
    };
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    Ok(PickedImage { stem, png })
}

/// A new variant's name from its picked file's stem, with a counter
/// while the item already holds that name. An item with no variants
/// names its first Original in persist whatever this says.
fn picked_variant_name(
    stem: &str,
    library: &Library,
    item: EntityId<kind::Item>,
) -> EntityName<kind::Variant> {
    let taken: HashSet<NameKey> = library
        .variants(item)
        .map(|variants| {
            variants
                .entries()
                .map(|(_, name, ())| name.key().clone())
                .collect()
        })
        .unwrap_or_default();
    let base = if stem.is_empty() {
        "New variant".to_string()
    } else {
        stem.to_string()
    };
    let mut candidate = base.clone();
    let mut counter = 2;
    while taken.contains(&NameKey::of(&candidate)) {
        candidate = format!("{base} {counter}");
        counter += 1;
    }
    EntityName::new(candidate)
}

impl ImagePicker {
    /// Pick an image for `target` on a job: the dialog, then the picked
    /// file read and encoded as PNG off the UI thread. A second
    /// pick while one runs, or while a macro runs or the library
    /// is read-only, starts nothing (its button stands disabled).
    pub(super) fn start(&mut self, platform: &Platform, target: ImagePickTarget, gate: &Gate) {
        if self.is_picking() || !gate.may_change() {
            return;
        }
        let picker = platform.adapters.picker.clone();
        let request = FilePickRequest {
            title: target.title().to_string(),
            start_dir: None,
            filter: FileFilter::Images,
        };
        let job = platform
            .jobs
            .spawn(move || -> Result<Option<PickedImage>, ImagePickError> {
                match picker.pick_file(&request)? {
                    PickOutcome::Cancelled => Ok(None),
                    PickOutcome::Picked(path) => Ok(Some(picked_image_as_png(&path)?)),
                }
            });
        self.pending = Some((target, job));
    }

    /// Whether a pick waits for its answer.
    pub(super) fn is_picking(&self) -> bool {
        self.pending.is_some()
    }

    /// Take a finished pick into its form, while that is what `showing`
    /// picks for; the answer of any other goes nowhere, like a closed
    /// window picker's list. A cancel changes nothing and reports
    /// nothing; a failure or an unreadable or undecodable file is a
    /// problem at the form, with the draft and the library untouched; a
    /// picked image commits through the door as one undo step. The icon
    /// variant that made.
    pub(super) fn poll(
        &mut self,
        core: &mut Core,
        showing: Option<ImagePickTarget>,
    ) -> Option<VariantId> {
        self.pending.take_if(|(target, _)| Some(*target) != showing);
        let jobs = &core.platform.jobs;
        let (target, job) = self.pending.take_if(|(_, job)| jobs.is_done(*job))?;
        let scope = target.scope();
        let why = match jobs.drain::<Result<Option<PickedImage>, ImagePickError>>(job) {
            Some(Ok(Some(picked))) => {
                return match target {
                    ImagePickTarget::Variant { item, .. } => {
                        add_variant(core, item, &picked, &scope)
                    }
                    ImagePickTarget::Mask { mask, .. } => {
                        set_mask_image(core, mask, picked, &scope);
                        None
                    }
                }
            }
            Some(Ok(None)) => return None,
            Some(Err(error)) => error.to_string(),
            None => "the pick result was lost".to_string(),
        };
        let problem = format!("Could not pick an image: {why}");
        core.report.error(scope, problem);
        None
    }
}

/// A picked image becomes a new variant of `item` through the
/// door (its file written by persist in the same step).
fn add_variant(
    core: &mut Core,
    item: EntityId<kind::Item>,
    picked: &PickedImage,
    scope: &Path,
) -> Option<VariantId> {
    let library = core.library.handle.library();
    let op = Op::create::<PngImage>(
        InItem {
            item: library.target::<kind::Item>(item)?,
            name: picked_variant_name(&picked.stem, library, item),
            overwrite: false,
        },
        PngImage::png(picked.png.clone()),
    );
    let made = commit_new_variant(core, op, scope, item)?;
    core.report.forget(scope);
    Some(made)
}

/// A picked image becomes `mask`'s image through the door: the
/// editor then previews over it with the geometry hidden,
/// exactly as for an image already on disk, and the stored
/// shape settings stay stored beneath it.
fn set_mask_image(core: &mut Core, mask: EntityId<kind::Mask>, picked: PickedImage, scope: &Path) {
    let library = core.library.handle.library();
    let Some(mask) = library.target::<kind::Mask>(mask) else {
        return;
    };
    let op = Op::set_mask_image(mask, Some(PngImage::png(picked.png)));
    if core.commit(vec![op], scope) {
        core.report.forget(scope);
    }
}
