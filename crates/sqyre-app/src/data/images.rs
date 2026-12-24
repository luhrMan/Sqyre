//! The Data Editor's images: what its canvases show, and picking a new one.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::Arc;

use sqyre_domain::{kind, EntityId, EntityName, NameKey};
use sqyre_persist::{InItem, Library, MaskImage, Op, VariantImage};
use sqyre_ports::{FileFilter, FilePickError, FilePickRequest, PickOutcome, RunCatalog};
use sqyre_ui::{JobId, Path, Segment};

use crate::data::draft::DataDraft;
use crate::view::data::{program_path, AtlasCandidateRow, DataSelection, DataTab, VariantRow};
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

/// What the image/atlas derivations were last made for: the
/// selected program, entity and variant.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct DataDerivationKey {
    pub(crate) program: Option<EntityId<kind::Program>>,
    pub(crate) selection: Option<DataSelection>,
    pub(crate) variant: Option<EntityId<kind::Variant>>,
}

impl SqyreApp {
    /// The item form's pick: a new variant's image, picked off the
    /// UI thread (the `FilePicker` blocks, so it rides a Job like
    /// the window list, never a frame).
    pub(crate) fn start_variant_pick(&mut self) {
        let (Some(program), Some(DataSelection::Item(item))) =
            (self.selected_program, self.selected_data)
        else {
            return;
        };
        if self.page != PageKind::Data || self.data_tab != DataTab::Items {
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
            (self.selected_program, self.selected_data)
        else {
            return;
        };
        if self.page != PageKind::Data || self.data_tab != DataTab::Masks {
            return;
        }
        self.start_image_pick(ImagePickTarget::Mask { program, mask }, "Pick mask image");
    }

    /// Run one image pick on a job: the dialog, then the picked
    /// file read and encoded as PNG off the UI thread. A second
    /// pick while one runs, or while a macro runs or the library
    /// is read-only, starts nothing (its button stands disabled).
    fn start_image_pick(&mut self, target: ImagePickTarget, title: &'static str) {
        if self.image_pick.is_some() || self.running.is_some() || !self.writable() {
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
                        self.data_tab == DataTab::Items
                            && self.selected_program == Some(program)
                            && self.selected_data == Some(DataSelection::Item(item))
                    }
                    ImagePickTarget::Mask { program, mask } => {
                        self.data_tab == DataTab::Masks
                            && self.selected_program == Some(program)
                            && self.selected_data == Some(DataSelection::Mask(mask))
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
        let before: HashSet<EntityId<kind::Variant>> = library
            .variants(item)
            .map(|variants| variants.entries().map(|(id, _, ())| id).collect())
            .unwrap_or_default();
        let name = picked_variant_name(&picked.stem, &library, item);
        let op = Op::create::<VariantImage>(
            InItem {
                item: item_target,
                name,
                overwrite: false,
            },
            VariantImage::png(picked.png.clone()),
        );
        if !self.commit_ops(vec![op], scope) {
            return;
        }
        self.core.report.problems.lock().retain_not_at(scope);
        self.refresh_derived();
        let library = self.core.library.handle.library().clone();
        if let Some(variants) = library.variants(item) {
            if let Some((id, _, ())) = variants.entries().find(|(id, _, ())| !before.contains(id)) {
                self.selected_variant = Some(id);
            }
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
        let op = Op::set_mask_image(mask_target, Some(MaskImage::png(picked.png.clone())));
        if self.commit_ops(vec![op], scope) {
            self.core.report.problems.lock().retain_not_at(scope);
            self.refresh_derived();
        }
    }

    /// Derive the Data Editor's image bytes and atlas lists from
    /// the snapshot and the files on disk. Called at refresh (after
    /// the catalog snapshot is replaced), never per frame.
    pub(crate) fn derive_data_images(&mut self) {
        self.variant_rows.clear();
        self.item_image_bytes = None;
        self.area_image_bytes = None;
        self.mask_image_bytes = None;
        self.mask_preview_bytes = None;
        self.mask_has_image = false;
        self.atlas_candidates.clear();
        self.atlas_member_paths.clear();
        let Some(program_id) = self.selected_program else {
            self.selected_variant = None;
            self.data_derived_for = Some(DataDerivationKey {
                program: None,
                selection: self.selected_data,
                variant: self.selected_variant,
            });
            self.sync_program_icon();
            return;
        };
        let library = self.core.library.handle.library().clone();
        let Some((program_name, program)) = library.programs().by_id(program_id) else {
            self.selected_variant = None;
            self.data_derived_for = Some(DataDerivationKey {
                program: None,
                selection: self.selected_data,
                variant: self.selected_variant,
            });
            self.sync_program_icon();
            return;
        };
        let program_name = program_name.clone();
        match self.selected_data {
            Some(DataSelection::Item(item_id)) => {
                let item_path = DataSelection::Item(item_id).path(program_id);
                let entries: Vec<(EntityId<kind::Variant>, String)> = library
                    .variants(item_id)
                    .map(|variants| {
                        variants
                            .entries()
                            .map(|(id, name, ())| (id, name.as_str().to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                self.variant_rows = entries
                    .iter()
                    .map(|(id, name)| VariantRow {
                        id: *id,
                        name: name.clone(),
                        path: item_path.child(Segment::Variant(*id)),
                    })
                    .collect();
                if !entries
                    .iter()
                    .any(|(id, _)| Some(*id) == self.selected_variant)
                {
                    self.selected_variant = entries.first().map(|(id, _)| *id);
                }
                if let (Some(selected), Some((item_name, _))) =
                    (self.selected_variant, program.items.by_id(item_id))
                {
                    let files = self.core.library.catalog.variant_files(
                        program_name.key(),
                        &sqyre_domain::NameKey::of(item_name.as_str()),
                    );
                    let path = entries
                        .iter()
                        .position(|(id, _)| *id == selected)
                        .and_then(|index| files.get(index).cloned());
                    if let Some(path) = path {
                        self.item_image_bytes = std::fs::read(path).ok().map(Arc::from);
                    }
                }
            }
            Some(DataSelection::Mask(mask_id)) => {
                if let Some((mask_name, _)) = program.masks.by_id(mask_id) {
                    let mask_key = mask_name.key().clone();
                    let path = self
                        .core
                        .library
                        .catalog
                        .mask_file(program_name.key(), &mask_key);
                    self.mask_has_image = path.is_some();
                    if let Some(path) = path {
                        self.mask_image_bytes = std::fs::read(path).ok().map(Arc::from);
                    }
                    // The preview paints over an item image that
                    // uses this mask (the first, in name order).
                    let preview_item = program
                        .items
                        .entries()
                        .find(|(_, _, item)| item.mask.key() == &mask_key)
                        .map(|(_, name, _)| name.key().clone());
                    if let Some(item_key) = preview_item {
                        let files = self
                            .core
                            .library
                            .catalog
                            .variant_files(program_name.key(), &item_key);
                        for file in files {
                            if let Ok(bytes) = std::fs::read(&file) {
                                self.mask_preview_bytes = Some(Arc::from(bytes));
                                break;
                            }
                        }
                    }
                }
            }
            Some(DataSelection::Atlas(atlas_id)) => {
                let members: Vec<sqyre_domain::AtlasMember> = match &self.data_draft {
                    Some(DataDraft::Atlas(draft)) => draft.value.members.clone(),
                    _ => program
                        .atlases
                        .by_id(atlas_id)
                        .map(|(_, atlas)| atlas.members.clone())
                        .unwrap_or_default(),
                };
                let bucket = self
                    .data_bucket
                    .and_then(|bucket| program.coordinates.get(&bucket));
                let resolve = |target: &sqyre_domain::AtlasTarget| -> Option<Path> {
                    let coordinates = bucket?;
                    match target {
                        sqyre_domain::AtlasTarget::Point(name) => coordinates
                            .points
                            .id(name.key())
                            .map(|id| program_path(program_id).child(Segment::Point(id))),
                        sqyre_domain::AtlasTarget::SearchArea(name) => coordinates
                            .search_areas
                            .id(name.key())
                            .map(|id| program_path(program_id).child(Segment::SearchArea(id))),
                    }
                };
                self.atlas_member_paths = members
                    .iter()
                    .map(|member| resolve(&member.target))
                    .collect();
                if let Some(coordinates) = bucket {
                    let is_member = |target: &sqyre_domain::AtlasTarget| {
                        members.iter().any(|m| &m.target == target)
                    };
                    for (id, name, _) in coordinates.search_areas.entries() {
                        let target = sqyre_domain::AtlasTarget::SearchArea(name.clone());
                        if !is_member(&target) {
                            self.atlas_candidates.push(AtlasCandidateRow {
                                label: target.to_string(),
                                target,
                                entity_path: program_path(program_id)
                                    .child(Segment::SearchArea(id)),
                            });
                        }
                    }
                    for (id, name, _) in coordinates.points.entries() {
                        let target = sqyre_domain::AtlasTarget::Point(name.clone());
                        if !is_member(&target) {
                            self.atlas_candidates.push(AtlasCandidateRow {
                                label: target.to_string(),
                                target,
                                entity_path: program_path(program_id).child(Segment::Point(id)),
                            });
                        }
                    }
                }
            }
            Some(DataSelection::SearchArea(area_id)) => {
                let area_key = program
                    .coordinates
                    .values()
                    .find_map(|coordinates| coordinates.search_areas.by_id(area_id))
                    .map(|(name, _)| name.key().clone());
                if let Some(key) = area_key {
                    if let Some(path) = library.search_area_file(
                        &self.core.library.data_dir,
                        program_name.key(),
                        &key,
                    ) {
                        self.area_image_bytes = std::fs::read(path).ok().map(std::sync::Arc::from);
                    }
                }
            }
            _ => {
                self.selected_variant = None;
                // No entity selected: the Programs tab's form.
                // Its saved process icon (when one is on disk)
                // leads the running-program row while the draft
                // path is the saved path (`sync_program_icon`);
                // freshen its entry in the icons map the walk
                // reads, as at refresh.
                if self.selected_data.is_none() {
                    if let Some(path) =
                        library.process_icon_file(&self.core.library.data_dir, program_name.key())
                    {
                        if let Ok(bytes) = std::fs::read(&path) {
                            let icon: Arc<[u8]> = Arc::from(bytes);
                            self.core
                                .library
                                .program_icons
                                .insert(program_name.key().clone(), icon.clone());
                            self.core.cx.set_program_icon(program_name.key(), icon);
                        }
                    }
                }
            }
        }
        self.data_derived_for = Some(DataDerivationKey {
            program: self.selected_program,
            selection: self.selected_data,
            variant: self.selected_variant,
        });
        self.sync_program_icon();
    }
}
