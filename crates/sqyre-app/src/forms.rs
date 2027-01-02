//! The forms on show: each edits a draft only while it shows (`fields.md`).

#[cfg(test)]
mod tests;

use sqyre_domain::{Action, EntityKind};
use sqyre_ui::{Command, ItemVariants, Making, NewEntity, Path, Segment, TitlePart};

use crate::data::entities;
use crate::macros;
use crate::making::making;
use crate::title::{self, TitleOf};
use crate::view::macros::MacroCenterKind;
use crate::view::PageKind;
use crate::SqyreApp;

/// Where the right panel's action form is: the selected action's on the
/// Macros page, a type's default in Settings.
pub(crate) const ACTION_FORM: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];

/// How much of a page the window shows.
#[derive(Clone, Copy)]
pub(crate) struct Showing {
    /// It is the page on show.
    pub(crate) page: bool,
    /// The open submenu of the left bar lists the row that is a name field.
    pub(crate) name_row: bool,
    pub(crate) right_panel: bool,
    /// A question about unsaved edits covers the toolbar's popup.
    pub(crate) asking: bool,
}

impl SqyreApp {
    /// Open the draft of every form on show and drop those of the rest,
    /// once their unsaved edits were asked about. Runs after each intent
    /// and before each frame is built.
    pub(crate) fn sync_forms(&mut self) {
        // The popups go with the toolbar they hang from.
        if self.page != PageKind::Macros
            || !self.macros.shows(MacroCenterKind::Tree)
            || self.macros.selected().is_none()
            || self.core.platform.bridges.recording.status().is_some()
        {
            self.macros.close_popup();
        }
        self.hold_unsaved();
        self.macros
            .sync_forms(&self.core, self.showing(PageKind::Macros));
        let showing = self.showing(PageKind::Data);
        self.data.sync_form(&self.core, showing);
        self.sync_names();
        self.settings
            .sync_form(&self.core, self.page == PageKind::Settings);
        let form = Path::root().join(ACTION_FORM.iter().copied());
        let edited = self.macros.edited_action();
        let edited = edited.map(|action| Path::action(action.id));
        self.core
            .cx
            .set_form_scope(edited.map(|edited| (form, edited)));
        if self.leaving.is_none() {
            self.shown = Some(self.place());
        }
    }

    /// Give the open form's fields what they offer and show of the library.
    pub(crate) fn sync_fields(&mut self) {
        self.macros
            .sync_fields(&mut self.core, self.settings.open_default());
        if self.page == PageKind::Data {
            self.data.sync_fields(&mut self.core);
        }
    }

    /// Whether the YAML Builder is the middle view.
    pub(crate) fn yaml_shown(&self) -> bool {
        self.page == PageKind::Macros && self.macros.shows(MacroCenterKind::YamlBuilder)
    }

    pub(crate) fn showing(&self, page: PageKind) -> Showing {
        Showing {
            page: self.page == page,
            name_row: {
                let open = self.submenu.as_ref();
                open.is_some_and(|submenu| self.macros.lists_name(submenu))
            },
            right_panel: self.core.settings.value.ui.right_panel_open,
            asking: self.leaving.is_some(),
        }
    }

    /// What the pickers of the form on show may make.
    pub(crate) fn making(&self) -> Making {
        let library = self.core.library.handle.library();
        let (action, program) = match self.page {
            PageKind::Data => (None, self.data.program_name(library)),
            PageKind::Macros => (
                self.macros.edited_action(),
                self.macros.program_of_tags(library),
            ),
            PageKind::Settings => (self.settings.open_default(), None),
        };
        making(library, &self.gate(), action, program)
    }

    /// Make `new` and give it to its field. One that cannot be made is
    /// reported there.
    pub(crate) fn make(&mut self, new: NewEntity) {
        // A run can start while the picker is open.
        if !self.gate().may_change() {
            return;
        }
        let made = match new.kind {
            EntityKind::Macro => macros::make_for_field(&mut self.core, &new),
            EntityKind::Program | EntityKind::Of(_) => {
                entities::make_for_field(&mut self.core, &new)
            }
            // No picker offers these.
            EntityKind::Action | EntityKind::Variable | EntityKind::Variant => None,
        };
        let made = made.map(|wire| (new.field, wire));
        self.core.cx.set_made(made);
    }

    /// Edit the action whose form shows; `change` says whether it did.
    pub(crate) fn edit_form_action(&mut self, change: impl FnOnce(&mut Action) -> bool) {
        if self.settings.open_default().is_some() {
            self.settings.edit_default(&mut self.core, change);
        } else {
            self.macros.edit_action(change);
        }
    }

    /// What the page on show has selected, the outermost first.
    pub(crate) fn titled(&self) -> Vec<TitleOf> {
        match self.page {
            PageKind::Macros => {
                let selected = self.macros.selected().into_iter();
                selected.map(TitleOf::Macro).collect()
            }
            PageKind::Data => {
                let selected = self.data.selected_targets();
                selected.map(TitleOf::Data).collect()
            }
            PageKind::Settings => Vec::new(),
        }
    }

    /// The names of the title. One that does not load has nothing to rename.
    pub(crate) fn title_parts(&self) -> Vec<TitlePart<Option<TitleOf>>> {
        let library = self.core.library.handle.library();
        let broken = match self.page {
            PageKind::Macros => {
                let name = self.macros.selected_broken();
                name.map(|name| (EntityKind::Macro, name.as_str()))
            }
            PageKind::Data => {
                let name = self.data.selected_broken();
                name.map(|name| (EntityKind::Program, name.as_str()))
            }
            PageKind::Settings => None,
        };
        if let Some((kind, name)) = broken {
            let icon_only = kind.icon_only();
            return vec![TitlePart {
                id: None,
                label: title::label(kind, name),
                name: name.to_string(),
                editable: false,
                icon_only,
                images: ItemVariants::default(),
                program: kind == EntityKind::Program,
            }];
        }
        let titled = self.titled().into_iter();
        titled
            .filter_map(|of| {
                let name = of.name(library)?;
                let (icon_only, images) = self.title_icon(of);
                Some(TitlePart {
                    id: Some(of),
                    label: title::label(of.kind(), &name),
                    name,
                    editable: self.command_enabled(&of.path(), Command::Rename),
                    icon_only,
                    images,
                    program: of.kind() == EntityKind::Program,
                })
            })
            .collect()
    }

    /// Whether the title shows `of` as its icon, and those images.
    fn title_icon(&self, of: title::TitleOf) -> (bool, ItemVariants) {
        if !of.kind().icon_only() {
            return (false, ItemVariants::default());
        }
        let library = self.core.library.handle.library();
        let images = match of {
            title::TitleOf::Macro(_) => ItemVariants::default(),
            title::TitleOf::Data(crate::data::entities::DataTarget::Program(id)) => {
                let Some((name, _)) = library.programs().by_id(id) else {
                    return (true, ItemVariants::default());
                };
                crate::catalog::program_icon_option(name.as_str(), &self.core.library.program_icons)
                    .images
            }
            title::TitleOf::Data(crate::data::entities::DataTarget::Entity(program, entity)) => {
                let crate::view::data::DataSelection::Item(id) = entity else {
                    return (true, ItemVariants::default());
                };
                let Some((program_name, _)) = library.programs().by_id(program) else {
                    return (
                        true,
                        self.core
                            .library
                            .images
                            .get(&Segment::Item(id))
                            .cloned()
                            .unwrap_or_default(),
                    );
                };
                crate::catalog::item_shown(
                    library,
                    &self.core.library.images,
                    &self.core.library.program_icons,
                    program_name,
                    id,
                )
                .1
            }
            title::TitleOf::Data(crate::data::entities::DataTarget::Variant(_, _, variant)) => self
                .core
                .library
                .images
                .get(&Segment::Variant(variant))
                .cloned()
                .unwrap_or_default(),
        };
        (true, images)
    }
}
