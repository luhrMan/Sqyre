//! The YAML and AI Macro Builders.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityId, EntityName, MacroMeta};
use sqyre_persist::Op;
use sqyre_ui::{Command, Intent, Path};

use crate::confirms::PendingRename;
use crate::macros::list::existing_macro_ids;
use crate::surfaces::Surface;
use crate::unsaved::Then;
use crate::view::macros::{broken_path, MacroCenterKind};
use crate::view::PageKind;
use crate::SqyreApp;

/// What the YAML Builder's text was loaded from.
#[derive(Clone, PartialEq)]
pub(crate) enum YamlSource {
    Loaded(EntityId<kind::Macro>),
    Broken(EntityName<kind::Macro>),
    /// No macro is selected: a blank one, to import.
    New,
}

/// Where the YAML Builder's Save is commanded and its problems show.
pub(crate) fn yaml_path(source: Option<&YamlSource>) -> Path {
    match source {
        Some(YamlSource::Loaded(id)) => Path::macro_(*id),
        Some(YamlSource::Broken(_)) => broken_path(),
        Some(YamlSource::New) | None => Path::root(),
    }
}

impl SqyreApp {
    /// Whether the YAML Builder is the middle view.
    pub(crate) fn yaml_shown(&self) -> bool {
        self.page == PageKind::Macros && self.macro_view == MacroCenterKind::YamlBuilder
    }

    /// What the YAML Builder should hold: the selected macro.
    pub(crate) fn yaml_wanted(&self) -> YamlSource {
        match (&self.selected_broken, self.selected_macro) {
            (Some(name), _) => YamlSource::Broken(name.clone()),
            (None, Some(id)) => YamlSource::Loaded(id),
            (None, None) => YamlSource::New,
        }
    }

    /// Whether the YAML Builder's text holds edits to save.
    pub(crate) fn yaml_dirty(&self) -> bool {
        self.yaml_source.is_some() && self.yaml_text != self.yaml_loaded_text
    }

    /// Keep the YAML Builder's text on the selected macro as it is saved,
    /// leaving edited text alone but for saying that the macro moved on.
    pub(crate) fn sync_yaml(&mut self) {
        if !self.yaml_shown() {
            self.close_yaml();
            return;
        }
        let wanted = self.yaml_wanted();
        let generation = self.core.library.generation;
        let same = self.yaml_source.as_ref() == Some(&wanted);
        if same && self.yaml_generation == generation {
            return;
        }
        self.yaml_generation = generation;
        let text = self.yaml_saved(&wanted);
        if same && self.yaml_dirty() {
            if text != self.yaml_loaded_text {
                self.core.report.problems.lock().warning(
                    yaml_path(Some(&wanted)),
                    "This macro changed after you began editing its YAML; Save asks which to keep",
                );
            }
            return;
        }
        self.yaml_loaded_text.clone_from(&text);
        self.yaml_text = text;
        self.yaml_source = Some(wanted);
    }

    /// Empty the YAML Builder, dropping its edits and their problems.
    pub(crate) fn close_yaml(&mut self) {
        if self.yaml_dirty() {
            self.forget_problems(&yaml_path(self.yaml_source.as_ref()));
        }
        self.yaml_source = None;
        self.yaml_text.clear();
        self.yaml_loaded_text.clear();
    }

    /// `source` as its macro is saved now.
    fn yaml_saved(&self, source: &YamlSource) -> String {
        let library = self.core.library.handle.library();
        match source {
            YamlSource::Loaded(id) => library
                .macros()
                .by_id(*id)
                .and_then(|(name, macro_)| {
                    sqyre_serialize::encode_macro_document(name, macro_).ok()
                })
                .unwrap_or_default(),
            YamlSource::Broken(name) => library
                .broken_macros()
                .iter()
                .find(|b| b.name() == name)
                .and_then(|entry| entry.yaml_text().ok())
                // The document as written: its name, then its value.
                .map(|value_text| format!("name: {}\n{value_text}", name.as_str()))
                .unwrap_or_default(),
            YamlSource::New => sqyre_serialize::encode_macro_document(
                &EntityName::<kind::Macro>::new("New Macro"),
                &sqyre_domain::Macro::with_meta(MacroMeta::default()),
            )
            .unwrap_or_default(),
        }
    }

    /// Save the YAML Builder's text: decode and check it, then commit
    /// the whole document as one step (replace, repair, or import).
    /// Unless `overwrite`, a macro that changed under the text asks first.
    pub(crate) fn save_yaml(&mut self, overwrite: bool) {
        let Some(source) = self.yaml_source.clone() else {
            return;
        };
        let scope = yaml_path(Some(&source));
        let (decoded_name, decoded) = match sqyre_serialize::decode_macro_document(&self.yaml_text)
        {
            Ok(decoded) => decoded,
            Err(error) => {
                self.core.report.error(scope, format!("YAML: {error}"));
                return;
            }
        };
        if let Err(error) = sqyre_validate::validate_macro(&decoded) {
            self.core.report.error(scope, format!("YAML: {error}"));
            return;
        }
        let again = Then::Do(Intent::Run(scope.clone(), Command::Save));
        if self.ask_before_yaml(again) {
            return;
        }
        if !overwrite && self.yaml_saved(&source) != self.yaml_loaded_text {
            self.opening(Surface::StaleYaml, None);
            self.stale_yaml = true;
            return;
        }
        let source_name: Option<EntityName<kind::Macro>> = match &source {
            YamlSource::Loaded(id) => self
                .core
                .library
                .handle
                .library()
                .macros()
                .by_id(*id)
                .map(|(name, _)| name.clone()),
            YamlSource::Broken(name) => Some(name.clone()),
            YamlSource::New => None,
        };
        // A loaded macro renamed by the document onto a taken
        // name asks first, like every rename (`entities.md`); a
        // broken source has no rename op to ask with and keeps
        // its refusal, and an import under a taken name is
        // uniquified free by persist.
        if let Some(src) = &source_name {
            if decoded_name.key() != src.key() {
                if let Some(holder) = self
                    .core
                    .library
                    .handle
                    .library()
                    .macro_holding(decoded_name.key())
                {
                    if matches!(source, YamlSource::Loaded(_)) {
                        let pending = PendingRename::Yaml {
                            source: source_name.clone(),
                            decoded_name: decoded_name.clone(),
                            decoded: Box::new(decoded),
                        };
                        self.request_replace(pending, scope);
                        return;
                    }
                    self.core.report.error(
                        scope,
                        format!("A macro named {} already exists", holder.as_str()),
                    );
                    return;
                }
            }
        }
        let pending = PendingRename::Yaml {
            source: source_name,
            decoded_name: decoded_name.clone(),
            decoded: Box::new(decoded),
        };
        self.commit_rename(&pending, &scope);
    }

    /// The AI Builder's prompt: the description, the action table,
    /// the catalog's entities, and the document shape to return.
    pub(crate) fn build_ai_prompt(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Write one Sqyre macro as a single YAML document. Reply with only the YAML, no markdown fences.\n"
        );
        let _ = writeln!(out, "Describe the macro:\n{}\n", self.ai_draft.trim());
        let _ = writeln!(out, "Available actions (type, what it does):");
        for meta in sqyre_domain::action_type_table() {
            let _ = writeln!(out, "- {}: {}", meta.label, meta.description);
        }
        let _ = writeln!(out, "\nPrograms and their entities (Program~Name):");
        let library = self.core.library.handle.library();
        for (program_name, program) in library.programs().iter() {
            let mut entities: Vec<String> = Vec::new();
            for (name, _) in program.items.iter() {
                entities.push(format!("{}~{}", program_name.as_str(), name.as_str()));
            }
            let mut points: Vec<String> = Vec::new();
            let mut areas: Vec<String> = Vec::new();
            for coordinates in program.coordinates.values() {
                for (name, _) in coordinates.points.iter() {
                    let entity = format!("{}~{}", program_name.as_str(), name.as_str());
                    if !points.contains(&entity) {
                        points.push(entity);
                    }
                }
                for (name, _) in coordinates.search_areas.iter() {
                    let entity = format!("{}~{}", program_name.as_str(), name.as_str());
                    if !areas.contains(&entity) {
                        areas.push(entity);
                    }
                }
            }
            entities.append(&mut points);
            entities.append(&mut areas);
            entities.sort();
            let _ = writeln!(out, "- {}: {}", program_name.as_str(), entities.join(", "));
        }
        let names: Vec<&str> = self
            .macro_names
            .iter()
            .map(|(_, name, _, _)| name.as_str())
            .collect();
        let _ = writeln!(
            out,
            "\nExisting macro names (choose a different name for the new macro): {}",
            names.join(", ")
        );
        out.push_str(
            "\nThe document is one macro: `name: <the macro's name>` first, then \
             `root:` a loop (`type: loop`, `subactions: [...]`), then optional \
             `globaldelay`, `keyboarddelay`, `mousedelay`, `hotkey`, `tags` and \
             `variables:`. Actions nest under `subactions:` (and `elseactions:` \
             where an Else branch is enabled).",
        );
        out
    }

    /// Import the AI reply: decode (a whole `db.yaml` is refused —
    /// a document decoder reads one macro document, no name at the
    /// top level of a database), validate, and commit it as a new
    /// macro under a free name, then select it in the tree view.
    pub(crate) fn import_ai(&mut self) {
        let (decoded_name, decoded) = match sqyre_serialize::decode_macro_document(&self.ai_import)
        {
            Ok(decoded) => decoded,
            Err(error) => {
                self.core
                    .report
                    .error(Path::root(), format!("AI import: {error}"));
                return;
            }
        };
        if let Err(error) = sqyre_validate::validate_macro(&decoded) {
            self.core
                .report
                .error(Path::root(), format!("AI import: {error}"));
            return;
        }
        let before = existing_macro_ids(self.core.library.handle.library());
        let op = Op::replace_macro_document(None, decoded_name, decoded);
        if self.core.commit(vec![op], &Path::root()) {
            self.ai_import.clear();
            self.select_new_macro(&before);
            self.macro_view = MacroCenterKind::Tree;
        }
    }
}
