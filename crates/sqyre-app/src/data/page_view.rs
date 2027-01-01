//! The Data Editor as it is drawn: its parts put into its three panels.

use sqyre_ui::{Command, Path, Segment};

use super::draft::DataDraft;
use super::entities::selection_name;
use super::DataPage;
use crate::catalog::EntityImages;
use crate::confirms::PendingDelete;
use crate::core::Core;
use crate::gate::Gate;
use crate::view::data::{
    broken_program_path, AtlasFormView, DataCenterView, DataFormBody, DataFormView, DataPageView,
    DataSelection, DataTab, ItemFormView, MaskFormView, MatchCheckToolView, MousePathFormView,
    NameRowView, OverlayButtonFormView, PlaceFormView, ProgramFormView, ScreenCapView,
    VARIANT_NAME,
};

fn is_variant(path: &Path) -> bool {
    matches!(path.segments().last(), Some(Segment::Variant(_)))
}

fn is_on_page(path: &Path) -> bool {
    *path == broken_program_path() || path.program_id().is_some()
}

impl DataPage {
    /// `icons` are the library's, apart from the rest of `core` as they
    /// last as long as the view. `asking` is the delete that waits for an
    /// answer.
    pub(crate) fn page_view<'a>(
        &'a mut self,
        core: &Core,
        icons: &'a EntityImages,
        gate: &Gate,
        asking: Option<&PendingDelete>,
    ) -> DataPageView<'a> {
        let library = core.library.handle.library();
        let scope = self.scope();
        let may = |path: &Path, command| self.may(path, command, library, gate);
        let rename_enabled = may(&scope, Command::Rename);
        let variant = self.variant().map(|variant| {
            let path = variant.path();
            let rename_enabled = may(&path, Command::Rename);
            (path, rename_enabled)
        });
        let broken_delete_enabled = may(&broken_program_path(), Command::Delete);
        let (monitor_size, recorded_scale) = self
            .recording(&core.library)
            .map_or(((1, 1), 1.0), |(at, recorded)| {
                ((at.width.get(), at.height.get()), recorded.scale)
            });
        let asked = |is_here: fn(&Path) -> bool| {
            let asking = asking.filter(|pending| is_here(&pending.path))?;
            Some(asking.question())
        };
        let shown = self.view(library);
        let image_actions_enabled = gate.may_change() && !shown.picking_image;
        let dirty = shown.form.dirty;
        let name = NameRowView {
            label: "Name",
            name: shown.form.name,
            path: scope.clone(),
            rename_enabled,
        };
        let (body, program_form) = match shown.form.draft {
            Some(DataDraft::Item(open)) => (
                DataFormBody::Item(Box::new(ItemFormView {
                    name,
                    draft: &mut open.draft,
                    dirty,
                    variants: shown.images.variants,
                    selected_variant: shown.selected_variant,
                    variant_name: variant.map(|(path, rename_enabled)| NameRowView {
                        label: VARIANT_NAME,
                        name: shown.form.variant_name,
                        path,
                        rename_enabled,
                    }),
                    pick_enabled: image_actions_enabled,
                    picking: shown.picking_image,
                    confirm_delete: asked(is_variant),
                })),
                None,
            ),
            Some(DataDraft::Point(open)) => (
                DataFormBody::Point(Box::new(PlaceFormView {
                    name,
                    editor: sqyre_ui::PointEditor {
                        point: &mut open.draft.value,
                        monitor_size,
                        scale: recorded_scale,
                    },
                    form: |editor| &*editor.point,
                    what: "point",
                    dirty,
                })),
                None,
            ),
            Some(DataDraft::SearchArea(open)) => (
                DataFormBody::SearchArea(Box::new(PlaceFormView {
                    name,
                    editor: sqyre_ui::SearchAreaEditor {
                        area: &mut open.draft.value,
                        monitor_size,
                        scale: recorded_scale,
                        image: shown.images.area,
                    },
                    form: |editor| &*editor.area,
                    what: "search area",
                    dirty,
                })),
                None,
            ),
            Some(DataDraft::MousePath(open)) => (
                DataFormBody::MousePath(MousePathFormView {
                    name,
                    track: &open.draft.value.track,
                }),
                None,
            ),
            Some(DataDraft::Mask(open)) => (
                DataFormBody::Mask(Box::new(MaskFormView {
                    name,
                    editor: sqyre_ui::MaskEditor {
                        mask: &mut open.draft.value,
                        preview_bytes: shown.images.mask_preview,
                        zoom: shown.images.mask_zoom,
                        scrim_state: shown.images.mask_scrim,
                    },
                    dirty,
                })),
                None,
            ),
            Some(DataDraft::Atlas(open)) => (
                DataFormBody::Atlas(Box::new(AtlasFormView {
                    name,
                    draft: &mut open.draft,
                    dirty,
                    members: shown.atlas.members,
                    candidates: shown.atlas.candidates,
                })),
                None,
            ),
            Some(DataDraft::OverlayButton(open)) => {
                let button = DataSelection::OverlayButton(open.id());
                let current_macro = selection_name(library, button).unwrap_or_default();
                (
                    DataFormBody::OverlayButton(Box::new(OverlayButtonFormView {
                        draft: &mut open.draft,
                        dirty,
                        path: scope,
                        current_macro,
                        macro_pick: shown.button_pick,
                    })),
                    None,
                )
            }
            Some(DataDraft::Program(open)) => (
                DataFormBody::None(""),
                Some(ProgramFormView {
                    name,
                    draft: Some(&mut open.draft),
                    dirty,
                    icon: shown.running.icon,
                    picker: shown.running.picker,
                }),
            ),
            None => {
                let body = match shown.tab {
                    DataTab::ScreenCap => DataFormBody::ScreenCap(ScreenCapView {
                        cap: shown.tools.cap,
                        area: shown.selected_path.is_some(),
                        may_change: image_actions_enabled,
                    }),
                    DataTab::MatchCheck => DataFormBody::MatchCheck(MatchCheckToolView {
                        check: shown.tools.check,
                        variants: shown.images.variants,
                        selected_variant: shown.selected_variant,
                    }),
                    DataTab::Programs => DataFormBody::None(""),
                    DataTab::Items => DataFormBody::None("Select an item"),
                    DataTab::Points => DataFormBody::None("Select a point"),
                    DataTab::SearchAreas => DataFormBody::None("Select a search area"),
                    DataTab::MousePaths => DataFormBody::None("Select a mouse path"),
                    DataTab::Masks => DataFormBody::None("Select a mask"),
                    DataTab::Atlases => DataFormBody::None("Select an atlas"),
                    DataTab::OverlayButtons => DataFormBody::None("Select an overlay button"),
                };
                (body, None)
            }
        };
        let tab_counts = shown.lists.programs.tab_counts;
        let mut rows = shown.lists.entities.iter();
        let selected = rows.find(|row| shown.selected_path.as_ref() == Some(&row.path));
        let picture = selected.and_then(|row| row.strip_picture(library, icons));
        DataPageView {
            list: shown.lists.programs,
            center: DataCenterView {
                tab: shown.tab,
                tab_counts,
                rows: shown.lists.entities,
                images: icons,
                selected_path: shown.selected_path,
                hovered: shown.lists.hovered,
                suggestions: shown.lists.suggestions,
                query: shown.lists.query,
                sort: shown.lists.sort,
                program_selected: shown.program_selected,
                program_form,
                broken: shown.broken,
                broken_delete_enabled,
                confirm_delete: asked(is_on_page),
            },
            form: DataFormView {
                tab: shown.tab,
                picture,
                body,
            },
        }
    }
}
