//! The YAML and AI Macro Builders.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityId, EntityName, MacroMeta};
use sqyre_persist::Op;
use sqyre_ui::Path;

use crate::confirms::PendingRename;
use crate::macros::list::existing_macro_ids;
use crate::view::macros::{broken_path, MacroCenterKind};
use crate::SqyreApp;

/// What the YAML Builder's text was loaded from.
#[derive(Clone, PartialEq)]
pub(crate) enum YamlSource {
    Loaded(EntityId<kind::Macro>),
    Broken(EntityName<kind::Macro>),
}

impl SqyreApp {
    pub(crate) fn ensure_yaml_loaded(&mut self) {
        if self.macro_view != MacroCenterKind::YamlBuilder {
            return;
        }
        let source = match &self.selected_broken {
            Some(name) => Some(YamlSource::Broken(name.clone())),
            None => self.selected_macro.map(YamlSource::Loaded),
        };
        if source == self.yaml_source {
            return;
        }
        let text = match &source {
            Some(YamlSource::Loaded(id)) => self
                .core
                .library
                .handle
                .library()
                .macros()
                .by_id(*id)
                .map(|(name, macro_)| {
                    sqyre_serialize::encode_macro_document(name, macro_).unwrap_or_default()
                })
                .unwrap_or_default(),
            Some(YamlSource::Broken(name)) => self
                .core
                .library
                .handle
                .library()
                .broken_macros()
                .iter()
                .find(|b| b.name() == name)
                .and_then(|entry| entry.yaml_text().ok())
                .map(|value_text| {
                    // The document as written: its name, then its value.
                    format!("name: {}\n{value_text}", name.as_str())
                })
                .unwrap_or_default(),
            None => sqyre_serialize::encode_macro_document(
                &EntityName::<kind::Macro>::new("New Macro"),
                &sqyre_domain::Macro::with_meta(MacroMeta::default()),
            )
            .unwrap_or_default(),
        };
        self.yaml_text = text.clone();
        self.yaml_loaded_text = text;
        self.yaml_source = source;
    }

    /// Apply the YAML Builder's text: decode and check it, then commit
    /// the whole document as one step (replace, repair, or import).
    pub(crate) fn apply_yaml(&mut self) {
        let source = self.yaml_source.clone();
        let scope = match &source {
            Some(YamlSource::Loaded(id)) => Path::macro_(*id),
            Some(YamlSource::Broken(_)) => broken_path(),
            None => Path::root(),
        };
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
        let source_name: Option<EntityName<kind::Macro>> = match &source {
            Some(YamlSource::Loaded(id)) => self
                .core
                .library
                .handle
                .library()
                .macros()
                .by_id(*id)
                .map(|(name, _)| name.clone()),
            Some(YamlSource::Broken(name)) => Some(name.clone()),
            None => None,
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
                    if matches!(source, Some(YamlSource::Loaded(_))) {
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
        if self.commit_ops(vec![op], &Path::root()) {
            self.ai_import.clear();
            self.refresh_derived();
            self.select_new_macro(&before);
            self.macro_view = MacroCenterKind::Tree;
        }
    }
}
