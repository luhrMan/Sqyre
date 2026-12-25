//! The Data Editor's images: what its canvases show, and picking a new one.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::Arc;

use sqyre_domain::{kind, EntityId, EntityName, NameKey, Program, SearchArea};
use sqyre_persist::{InItem, Library, Op, PngImage};
use sqyre_ports::{FileFilter, FilePickError, FilePickRequest, PickOutcome, RunCatalog};
use sqyre_ui::{ImageViewState, JobId, MaskScrimState, Path, Segment};

use super::draft::DataDraft;
use super::entities::commit_new_variant;
use super::{ProgramId, Selection, VariantId};
use crate::catalog::LibraryCatalog;
use crate::core::LibraryData;
use crate::view::data::{DataSelection, DataTab, VariantRow};
use crate::view::PageKind;
use crate::SqyreApp;

/// An image pick running on a job for one Data Editor form: a new
/// icon variant's image in the item form, or a mask's image in the
/// mask form (`data-editor-forms.md`). The native dialog replaces
/// the window picker's list fetch; the answer lands the same way.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImagePickTarget {
    Variant {
        program: EntityId<kind::Program>,
        item: EntityId<kind::Item>,
    },
    Mask {
        program: EntityId<kind::Program>,
        mask: EntityId<kind::Mask>,
    },
}

impl ImagePickTarget {
    /// The asking form's path, where a failed pick is a problem.
    pub(crate) fn scope(self) -> Path {
        match self {
            ImagePickTarget::Variant { program, item } => DataSelection::Item(item).path(program),
            ImagePickTarget::Mask { program, mask } => DataSelection::Mask(mask).path(program),
        }
    }
}

/// A pick field while its job runs.
pub(crate) struct PendingImagePick {
    pub(crate) target: ImagePickTarget,
    pub(crate) job: JobId,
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

/// What the images were last read for.
#[derive(Clone, Copy, PartialEq)]
struct DerivedFor {
    program: Option<ProgramId>,
    entity: Option<DataSelection>,
    variant: Option<VariantId>,
}

/// The images of what is selected, and how the canvases show them. They
/// are read with a library change or another selection, never per frame.
#[derive(Default)]
pub(super) struct Images {
    open: Open,
    item_zoom: ImageViewState,
    mask_zoom: ImageViewState,
    mask_scrim: MaskScrimState,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    derived_for: Option<DerivedFor>,
    /// The selected item's icon variants.
    variants: Vec<VariantRow>,
    /// The selected variant's image.
    item: Option<Arc<[u8]>>,
    /// The selected search area's saved picture, under its canvas's grid
    /// (`data-editor-forms.md`).
    area: Option<Arc<Vec<u8>>>,
    mask: Option<Arc<[u8]>>,
    /// An item image the selected mask previews over.
    mask_preview: Option<Arc<[u8]>>,
    mask_has_image: bool,
}

/// The images as the page shows them.
pub(crate) struct Shown<'a> {
    pub(crate) variants: &'a [VariantRow],
    pub(crate) item: Option<Arc<[u8]>>,
    pub(crate) item_zoom: &'a mut ImageViewState,
    pub(crate) area: Option<Arc<Vec<u8>>>,
    pub(crate) mask: Option<&'a [u8]>,
    pub(crate) mask_preview: Option<&'a [u8]>,
    pub(crate) mask_has_image: bool,
    pub(crate) mask_zoom: &'a mut ImageViewState,
    pub(crate) mask_scrim: &'a mut MaskScrimState,
}

/// Whether two search areas have the same edges on the same monitor.
pub(crate) fn same_place(a: &SearchArea, b: &SearchArea) -> bool {
    a.monitor == b.monitor
        && a.left_x == b.left_x
        && a.top_y == b.top_y
        && a.right_x == b.right_x
        && a.bottom_y == b.bottom_y
}

impl Images {
    /// Start anew, for a freshly loaded library.
    pub(super) fn reload(&mut self) {
        self.open = Open::default();
    }

    /// Whether they are of something else than `selection`, or its form
    /// opened since.
    pub(super) fn are_stale(&self, selection: &Selection) -> bool {
        self.open.derived_for
            != Some(DerivedFor {
                program: selection.program,
                entity: selection.entity,
                variant: selection.variant,
            })
    }

    /// Have them read again on the next frame: another form opened, or its
    /// saved value moved.
    pub(super) fn invalidate(&mut self) {
        self.open.derived_for = None;
    }

    /// Read the images of `selection` from the library's files. The icon
    /// variant to select: an item's first, when it has not the one that is.
    pub(super) fn derive(
        &mut self,
        data: &LibraryData,
        selection: &Selection,
    ) -> Option<VariantId> {
        self.open = Open::default();
        let library = data.handle.library();
        let program = selection.program;
        let program = program.and_then(|id| Some((id, library.programs().by_id(id)?)));
        let mut variant = program.and(selection.variant);
        if let Some((program_id, (program_name, program))) = program {
            match selection.entity {
                Some(DataSelection::Item(item)) => {
                    variant = self.derive_item(data, program_id, item, variant);
                }
                Some(DataSelection::Mask(mask)) => {
                    self.derive_mask(&data.catalog, program_name, program, mask);
                }
                Some(DataSelection::SearchArea(area)) => {
                    let mut recordings = program.coordinates.values();
                    let area = recordings.find_map(|held| held.search_areas.by_id(area));
                    let path = area.and_then(|(name, _)| {
                        library.search_area_file(&data.data_dir, program_name.key(), name.key())
                    });
                    self.open.area = path.and_then(|path| std::fs::read(path).ok().map(Arc::from));
                }
                Some(DataSelection::Atlas(_)) => {}
                Some(DataSelection::Point(_) | DataSelection::OverlayButton(_)) | None => {
                    variant = None;
                }
            }
        }
        self.open.derived_for = Some(DerivedFor {
            program: program.map(|(id, _)| id),
            entity: selection.entity,
            variant,
        });
        variant
    }

    fn derive_item(
        &mut self,
        data: &LibraryData,
        program_id: ProgramId,
        item: EntityId<kind::Item>,
        selected: Option<VariantId>,
    ) -> Option<VariantId> {
        let library = data.handle.library();
        let path = DataSelection::Item(item).path(program_id);
        let variants = library.variants(item).into_iter();
        self.open.variants = variants
            .flat_map(|held| held.entries())
            .map(|(id, name, ())| VariantRow {
                id,
                name: name.as_str().to_string(),
                path: path.child(Segment::Variant(id)),
            })
            .collect();
        let rows = &self.open.variants;
        let at = rows.iter().position(|row| Some(row.id) == selected);
        let selected = rows.get(at.unwrap_or(0))?.id;
        if let Some((program_name, program)) = library.programs().by_id(program_id) {
            if let Some((item_name, _)) = program.items.by_id(item) {
                let files = data
                    .catalog
                    .variant_files(program_name.key(), item_name.key());
                let file = files.get(at.unwrap_or(0));
                self.open.item = file.and_then(|file| std::fs::read(file).ok().map(Arc::from));
            }
        }
        Some(selected)
    }

    fn derive_mask(
        &mut self,
        catalog: &LibraryCatalog,
        program_name: &EntityName<kind::Program>,
        program: &Program,
        mask: EntityId<kind::Mask>,
    ) {
        let Some((mask_name, _)) = program.masks.by_id(mask) else {
            return;
        };
        let file = catalog.mask_file(program_name.key(), mask_name.key());
        self.open.mask_has_image = file.is_some();
        self.open.mask = file.and_then(|file| std::fs::read(file).ok().map(Arc::from));
        // The preview paints over an item image that
        // uses this mask (the first, in name order).
        let mut items = program.items.entries();
        let masked = items.find(|(_, _, item)| item.mask.key() == mask_name.key());
        if let Some((_, item_name, _)) = masked {
            let files = catalog.variant_files(program_name.key(), item_name.key());
            let mut images = files.iter().filter_map(|file| std::fs::read(file).ok());
            self.open.mask_preview = images.next().map(Arc::from);
        }
    }

    /// The images beside `draft`. A search area's is of the saved place: a
    /// moved box shows the screen under it instead.
    pub(super) fn view(&mut self, library: &Library, draft: Option<&DataDraft>) -> Shown<'_> {
        let unmoved = if let Some(DataDraft::SearchArea(open)) = draft {
            let saved = library.draft::<SearchArea>(open.draft.target());
            saved.is_some_and(|saved| same_place(&saved.value, &open.draft.value))
        } else {
            false
        };
        Shown {
            variants: &self.open.variants,
            item: self.open.item.clone(),
            item_zoom: &mut self.item_zoom,
            area: self.open.area.clone().filter(|_| unmoved),
            mask: self.open.mask.as_deref(),
            mask_preview: self.open.mask_preview.as_deref(),
            mask_has_image: self.open.mask_has_image,
            mask_zoom: &mut self.mask_zoom,
            mask_scrim: &mut self.mask_scrim,
        }
    }
}

impl SqyreApp {
    /// The item form's pick: a new variant's image, picked off the
    /// UI thread (the `FilePicker` blocks, so it rides a Job like
    /// the window list, never a frame).
    pub(crate) fn start_variant_pick(&mut self) {
        let (Some(program), Some(DataSelection::Item(item))) =
            (self.data.selection.program, self.data.selection.entity)
        else {
            return;
        };
        if self.page != PageKind::Data || self.data.tab != DataTab::Items {
            return;
        }
        self.start_image_pick(
            ImagePickTarget::Variant { program, item },
            "Pick variant image",
        );
    }

    /// The mask form's pick: the mask's image, replacing the one it
    /// had. Same shape as the variant pick.
    pub(crate) fn start_mask_pick(&mut self) {
        let (Some(program), Some(DataSelection::Mask(mask))) =
            (self.data.selection.program, self.data.selection.entity)
        else {
            return;
        };
        if self.page != PageKind::Data || self.data.tab != DataTab::Masks {
            return;
        }
        self.start_image_pick(ImagePickTarget::Mask { program, mask }, "Pick mask image");
    }

    /// Run one image pick on a job: the dialog, then the picked
    /// file read and encoded as PNG off the UI thread. A second
    /// pick while one runs, or while a macro runs or the library
    /// is read-only, starts nothing (its button stands disabled).
    fn start_image_pick(&mut self, target: ImagePickTarget, title: &'static str) {
        if self.image_pick.is_some() || !self.gate().may_change() {
            return;
        }
        let picker = self.core.platform.adapters.picker.clone();
        let request = FilePickRequest {
            title: title.to_string(),
            start_dir: None,
            filter: FileFilter::Images,
        };
        let job = self.core.platform.jobs.spawn(
            move || -> Result<Option<PickedImage>, ImagePickError> {
                match picker.pick_file(&request)? {
                    PickOutcome::Cancelled => Ok(None),
                    PickOutcome::Picked(path) => Ok(Some(picked_image_as_png(&path)?)),
                }
            },
        );
        self.image_pick = Some(PendingImagePick { target, job });
    }

    /// Forget a pick whose asking form is no longer showing (another
    /// page, tab, program or entity): its answer, when it lands,
    /// goes nowhere, like a closed window picker's list.
    pub(crate) fn sync_image_pick(&mut self) {
        let valid = self.image_pick.as_ref().is_some_and(|pending| {
            self.page == PageKind::Data
                && match pending.target {
                    ImagePickTarget::Variant { program, item } => {
                        self.data.tab == DataTab::Items
                            && self.data.selection.program == Some(program)
                            && self.data.selection.entity == Some(DataSelection::Item(item))
                    }
                    ImagePickTarget::Mask { program, mask } => {
                        self.data.tab == DataTab::Masks
                            && self.data.selection.program == Some(program)
                            && self.data.selection.entity == Some(DataSelection::Mask(mask))
                    }
                }
        });
        if !valid {
            self.image_pick = None;
        }
    }

    /// Poll a finished pick job into its form: a cancel changes
    /// nothing and reports nothing; a failure or an unreadable or
    /// undecodable file is a problem at the form, with the draft
    /// and the library untouched; a picked image commits through
    /// the door as one undo step.
    pub(crate) fn poll_image_pick(&mut self) {
        let Some(pending) = self.image_pick.as_ref() else {
            return;
        };
        if !self.core.platform.jobs.is_done(pending.job) {
            return;
        }
        let pending = self.image_pick.take().expect("pick checked above");
        let scope = pending.target.scope();
        match self
            .core
            .platform
            .jobs
            .drain::<Result<Option<PickedImage>, ImagePickError>>(pending.job)
        {
            Some(Ok(Some(picked))) => match pending.target {
                ImagePickTarget::Variant { program, item } => {
                    self.apply_picked_variant(program, item, &picked, &scope)
                }
                ImagePickTarget::Mask { program, mask } => {
                    self.apply_picked_mask_image(program, mask, &picked, &scope)
                }
            },
            Some(Ok(None)) => {}
            Some(Err(error)) => {
                self.core
                    .report
                    .problems
                    .lock()
                    .error(scope, format!("Could not pick an image: {error}"));
            }
            None => {
                self.core
                    .report
                    .problems
                    .lock()
                    .error(scope, "Could not pick an image: the pick result was lost");
            }
        }
    }

    /// A picked image becomes a new variant of `item` through the
    /// door (its file written by persist in the same step), and is
    /// selected afterwards like the other variant commands.
    fn apply_picked_variant(
        &mut self,
        _program: EntityId<kind::Program>,
        item: EntityId<kind::Item>,
        picked: &PickedImage,
        scope: &Path,
    ) {
        let library = self.core.library.handle.library().clone();
        let Some(item_target) = library.target::<kind::Item>(item) else {
            return;
        };
        let name = picked_variant_name(&picked.stem, &library, item);
        let op = Op::create::<PngImage>(
            InItem {
                item: item_target,
                name,
                overwrite: false,
            },
            PngImage::png(picked.png.clone()),
        );
        if let Some(id) = commit_new_variant(&mut self.core, op, scope, item) {
            self.core.report.forget(scope);
            self.data.selection.variant = Some(id);
        }
    }

    /// A picked image becomes `mask`'s image through the door: the
    /// editor then previews over it with the geometry hidden,
    /// exactly as for an image already on disk, and the stored
    /// shape settings stay stored beneath it.
    fn apply_picked_mask_image(
        &mut self,
        _program: EntityId<kind::Program>,
        mask: EntityId<kind::Mask>,
        picked: &PickedImage,
        scope: &Path,
    ) {
        let library = self.core.library.handle.library().clone();
        let Some(mask_target) = library.target::<kind::Mask>(mask) else {
            return;
        };
        let op = Op::set_mask_image(mask_target, Some(PngImage::png(picked.png.clone())));
        if self.core.commit(vec![op], scope) {
            self.core.report.forget(scope);
        }
    }
}
