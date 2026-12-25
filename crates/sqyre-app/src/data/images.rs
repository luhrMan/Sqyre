//! The Data Editor's images: what its canvases show.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use sqyre_domain::{kind, EntityId, EntityName, Program, SearchArea};
use sqyre_persist::Library;
use sqyre_ports::RunCatalog;
use sqyre_ui::{ImageViewState, MaskScrimState, Segment};

use super::draft::DataDraft;
use super::{ProgramId, Selection, VariantId};
use crate::catalog::LibraryCatalog;
use crate::core::LibraryData;
use crate::view::data::{DataSelection, VariantRow};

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
