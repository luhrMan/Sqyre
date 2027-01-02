//! The YAML and AI Macro Builders: the selected macro's YAML being edited,
//! and a prompt for an AI whose reply is imported as a new macro.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityKind, EntityName, Macro, MacroMeta};
use sqyre_persist::{Library, Op};
use sqyre_ui::{Path, Problem, Segment};

use super::list::commit_new_macro;
use super::{MacroId, Selection};
use crate::confirms::PendingRename;
use crate::core::{Core, Report};
use crate::gate::Gate;
use crate::view::macros::{broken_path, AiBuilderView, MacroCenterKind, YamlBuilderView};
use sqyre_domain::program_ref;

/// The YAML and AI Builders. Which macro is selected is told to them.
#[derive(Default)]
pub(super) struct Builders {
    yaml: Yaml,
    ai: Ai,
}

/// The YAML Builder's text. Its macro belongs to the loaded library; a
/// reload starts it anew.
#[derive(Default)]
struct Yaml {
    /// What the text was loaded from, while the builder shows.
    source: Option<YamlSource>,
    text: String,
    loaded_text: String,
    /// The library's generation the text was last compared with.
    generation: u64,
    /// Save asks which to keep: the text, or the macro as it changed under
    /// it.
    asks_which: bool,
}

/// The AI Builder's texts.
#[derive(Default)]
struct Ai {
    draft: String,
    prompt: String,
    import: String,
}

/// What the YAML Builder's text was loaded from.
#[derive(Clone)]
enum YamlSource {
    Loaded(MacroId),
    Broken(EntityName<kind::Macro>),
    /// No macro is selected: a blank one, to import.
    New,
}

/// Entries that do not load are told apart by their spelling: several may
/// have one name.
impl PartialEq for YamlSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Loaded(a), Self::Loaded(b)) => a == b,
            (Self::Broken(a), Self::Broken(b)) => a.as_str() == b.as_str(),
            (Self::New, Self::New) => true,
            (Self::Loaded(_) | Self::Broken(_) | Self::New, _) => false,
        }
    }
}

impl YamlSource {
    fn of(selection: &Selection) -> Self {
        match (&selection.broken, selection.loaded) {
            (Some(name), _) => YamlSource::Broken(name.clone()),
            (None, Some(id)) => YamlSource::Loaded(id),
            (None, None) => YamlSource::New,
        }
    }

    /// Its macro as it is saved now.
    fn saved(&self, library: &Library) -> String {
        match self {
            YamlSource::Loaded(id) => library
                .macros()
                .by_id(*id)
                .and_then(|(name, macro_)| {
                    sqyre_serialize::encode_macro_document(name, macro_).ok()
                })
                .unwrap_or_default(),
            YamlSource::Broken(name) => library
                .broken_macro(name)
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

    /// The name of its macro, when it has one.
    fn name(&self, library: &Library) -> Option<EntityName<kind::Macro>> {
        match self {
            YamlSource::Loaded(id) => {
                let (name, _) = library.macros().by_id(*id)?;
                Some(name.clone())
            }
            YamlSource::Broken(name) => Some(name.clone()),
            YamlSource::New => None,
        }
    }
}

impl Yaml {
    /// Where Save is commanded and what it did not save shows.
    fn path(&self) -> Path {
        match &self.source {
            Some(YamlSource::Loaded(id)) => Path::macro_(*id),
            Some(YamlSource::Broken(_)) => broken_path(),
            Some(YamlSource::New) | None => Path::root(),
        }
    }

    /// Where the problems of its text show: in the YAML Builder, of the macro
    /// it is of.
    fn problem_path(&self) -> Path {
        match &self.source {
            Some(YamlSource::Loaded(id)) => yaml_problems_of(*id),
            Some(YamlSource::Broken(_) | YamlSource::New) | None => {
                MacroCenterKind::YamlBuilder.path()
            }
        }
    }

    /// The macro its text holds, with its name, or why it is refused.
    fn read(&self) -> Result<(EntityName<kind::Macro>, Macro), Problem> {
        sqyre_serialize::read_macro_document(&self.text)
            .map_err(|refused| self.refusal(refused.line, format!("YAML: {refused}")))
    }

    /// What is wrong with the name its text holds, marked at its line.
    fn refused_name(&self, message: String) -> Problem {
        let line = sqyre_serialize::macro_name_line(&self.text);
        self.refusal(Some(line), message)
    }

    /// Why its macro does not load, if it does not. What its text does not
    /// show is about its name.
    fn load_problem(&self, library: &Library) -> Option<Problem> {
        let Some(YamlSource::Broken(name)) = &self.source else {
            return None;
        };
        let entry = library.broken_macro(name)?;
        let of_name = || self.refused_name(format!("YAML: {}", entry.error()));
        Some(self.read().err().unwrap_or_else(of_name))
    }

    /// Why its text is refused: marked at `line` of it when one line causes
    /// it, and there until the text is edited or saved.
    fn refusal(&self, line: Option<usize>, message: impl Into<String>) -> Problem {
        let at = self.problem_path();
        let scope = line.map_or_else(|| at.clone(), |line| at.child(Segment::Index(line)));
        Problem::error(scope, message).fixed_at(at)
    }

    fn is_dirty(&self) -> bool {
        self.source.is_some() && self.text != self.loaded_text
    }
}

/// Where the problems of the YAML of the loaded macro `id` show.
pub(crate) fn yaml_problems_of(id: MacroId) -> Path {
    let view = MacroCenterKind::YamlBuilder.path();
    Path::macro_(id).join(view.segments().iter().copied())
}

/// The YAML Builder's text, read and checked: a macro to save.
pub(crate) struct YamlSave {
    pub(crate) scope: Path,
    /// The macro changed after its text was loaded.
    pub(crate) stale: bool,
    pub(crate) name: YamlName,
    /// The save, as the rename it may be.
    pub(crate) rename: PendingRename,
}

/// Whether the name in the text can be given to its macro.
pub(crate) enum YamlName {
    Free,
    /// Another macro has it, so the user is asked, as before every rename
    /// (`entities.md`).
    Taken,
    /// Another macro has it, and one that does not load has no rename to
    /// ask with.
    Refused(Problem),
}

/// The macro that `document`, in a code block or not, holds, with its name.
/// One that is no good macro is reported at `scope` as `what`.
pub(super) fn read_document(
    core: &Core,
    scope: &Path,
    what: &str,
    document: &str,
) -> Option<(EntityName<kind::Macro>, Macro)> {
    let read = sqyre_serialize::prepare_macro_yaml(document);
    read.map_err(|error| core.report.error(scope.clone(), format!("{what}: {error}")))
        .ok()
}

impl Builders {
    /// Start anew, for a freshly loaded library. The AI Builder keeps its
    /// texts.
    pub(super) fn reload(&mut self, report: &Report) {
        self.close_yaml(report);
        self.yaml = Yaml::default();
    }

    /// Keep the YAML Builder's text on the selected macro as it is saved,
    /// leaving edited text alone but for saying that the macro moved on.
    /// One that does not load has its line marked from the start. Empty it while it is not `shown`.
    pub(super) fn sync_yaml(&mut self, core: &Core, selection: &Selection, shown: bool) {
        if !shown {
            self.close_yaml(&core.report);
            return;
        }
        let wanted = YamlSource::of(selection);
        let generation = core.library.generation;
        let yaml = &mut self.yaml;
        let same = yaml.source.as_ref() == Some(&wanted);
        if same && yaml.generation == generation {
            return;
        }
        yaml.generation = generation;
        let text = wanted.saved(core.library.handle.library());
        if same && yaml.is_dirty() {
            if text != yaml.loaded_text {
                core.report.problems.lock().warning(
                    yaml.problem_path(),
                    "This macro changed after you began editing its YAML; Save asks which to keep",
                );
            }
            return;
        }
        self.forget_yaml_problems(&core.report);
        let yaml = &mut self.yaml;
        yaml.loaded_text.clone_from(&text);
        yaml.text = text;
        yaml.source = Some(wanted);
        if let Some(problem) = yaml.load_problem(core.library.handle.library()) {
            core.report.report(problem);
        }
    }

    /// Empty the YAML Builder, dropping its edits and the problems of its
    /// text.
    pub(super) fn close_yaml(&mut self, report: &Report) {
        if self.yaml.is_dirty() {
            report.forget(&self.yaml.path());
        }
        if self.yaml.source.is_some() {
            self.forget_yaml_problems(report);
        }
        self.yaml.source = None;
        self.yaml.text.clear();
        self.yaml.loaded_text.clear();
    }

    /// The YAML Builder's text is not what was refused any more.
    pub(super) fn yaml_edited(&self, report: &Report) {
        report.fixed_at(&self.yaml.problem_path());
    }

    /// Drop all that was said of the YAML Builder's text.
    fn forget_yaml_problems(&self, report: &Report) {
        report.forget(&self.yaml.problem_path());
        self.yaml_edited(report);
    }

    /// Whether the YAML holds edits to save.
    pub(super) fn yaml_is_dirty(&self) -> bool {
        self.yaml.is_dirty()
    }

    /// Whether the YAML is still the selected macro's.
    pub(super) fn yaml_is_selected(&self, selection: &Selection) -> bool {
        self.yaml.source.as_ref() == Some(&YamlSource::of(selection))
    }

    /// Whether `library` no longer holds the macro whose YAML is edited.
    pub(super) fn yaml_gone_in(&self, library: &Library) -> bool {
        match &self.yaml.source {
            Some(YamlSource::Loaded(id)) => library.target::<kind::Macro>(*id).is_none(),
            Some(YamlSource::Broken(name)) => library.broken_macro(name).is_none(),
            Some(YamlSource::New) | None => false,
        }
    }

    /// The edited YAML in words, as a question names it.
    pub(super) fn describe_yaml(&self, library: &Library) -> String {
        match &self.yaml.source {
            Some(source @ (YamlSource::Loaded(_) | YamlSource::Broken(_))) => {
                let name = source.name(library);
                let name = name.as_ref().map_or("", EntityName::as_str);
                format!("the YAML of macro “{name}”")
            }
            Some(YamlSource::New) | None => "the YAML of a new macro".to_string(),
        }
    }

    /// Decode and check the YAML Builder's text, to save the whole document
    /// as one step (replace, repair, or import). Text that cannot be saved
    /// is reported.
    pub(super) fn read_yaml(&self, core: &Core) -> Option<YamlSave> {
        let source = self.yaml.source.as_ref()?;
        let scope = self.yaml.path();
        self.forget_yaml_problems(&core.report);
        let (decoded_name, decoded) = match self.yaml.read() {
            Ok(read) => read,
            Err(problem) => {
                core.report.report(problem);
                return None;
            }
        };
        // An import gets a name that may stand from persist.
        let imports = *source == YamlSource::New;
        let named = sqyre_validate::validate_named(EntityKind::Macro, decoded_name.as_str());
        if let (Err(error), false) = (named, imports) {
            let problem = self.yaml.refused_name(format!("YAML: {error}"));
            core.report.report(problem);
            return None;
        }
        let library = core.library.handle.library();
        let source_name = source.name(library);
        // An import under a taken name is uniquified free by persist.
        let holder = source_name.as_ref().and_then(|own| {
            let holder = library.macro_holding(decoded_name.key())?;
            let itself = match source {
                YamlSource::Loaded(_) => own.key() == decoded_name.key(),
                // Another entry may hold the name that keeps it from loading.
                YamlSource::Broken(_) | YamlSource::New => own.as_str() == holder.as_str(),
            };
            (!itself).then_some(holder)
        });
        let name = match (holder, source) {
            (None, _) => YamlName::Free,
            (Some(_), YamlSource::Loaded(_)) => YamlName::Taken,
            (Some(holder), YamlSource::Broken(_) | YamlSource::New) => {
                let message = format!("A macro named {} already exists", holder.as_str());
                YamlName::Refused(self.yaml.refused_name(message))
            }
        };
        Some(YamlSave {
            scope,
            stale: source.saved(library) != self.yaml.loaded_text,
            name,
            rename: PendingRename::Yaml {
                source: source_name,
                decoded_name,
                decoded: Box::new(decoded),
            },
        })
    }

    /// Ask whether to keep the YAML or the macro that changed under it.
    pub(super) fn ask_which_yaml(&mut self) {
        self.yaml.asks_which = true;
    }

    /// Close that question, unanswered or not.
    pub(super) fn close_which_yaml(&mut self) {
        self.yaml.asks_which = false;
    }

    /// Whether that question is open.
    pub(super) fn asks_which_yaml(&self) -> bool {
        self.yaml.asks_which
    }

    /// Write the AI Builder's prompt: the description, the action table,
    /// the catalog's entities, and the document shape to return.
    pub(super) fn write_ai_prompt(&mut self, library: &Library) {
        self.ai.prompt = self.ai_prompt(library);
    }

    fn ai_prompt(&self, library: &Library) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Write one Sqyre macro as a single YAML document. Reply with only the YAML, no markdown fences.\n"
        );
        let _ = writeln!(out, "Describe the macro:\n{}\n", self.ai.draft.trim());
        let _ = writeln!(out, "Available actions (type, what it does):");
        for meta in sqyre_domain::action_type_table() {
            let _ = writeln!(out, "- {}: {}", meta.label, meta.description);
        }
        let _ = writeln!(out, "\nPrograms and their entities (Program~Name):");
        for (program_name, program) in library.programs().iter() {
            let mut entities: Vec<String> = Vec::new();
            for (name, _) in program.items.iter() {
                entities.push(program_ref(program_name, name));
            }
            let mut points: Vec<String> = Vec::new();
            let mut areas: Vec<String> = Vec::new();
            for coordinates in program.coordinates.values() {
                for (name, _) in coordinates.points.iter() {
                    let entity = program_ref(program_name, name);
                    if !points.contains(&entity) {
                        points.push(entity);
                    }
                }
                for (name, _) in coordinates.search_areas.iter() {
                    let entity = program_ref(program_name, name);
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
        let macros = library.macros().iter();
        let names: Vec<&str> = macros.map(|(name, _)| name.as_str()).collect();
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

    /// Import the AI reply: read it, in a code block or not, and commit
    /// it as a new macro under a free name. A refused reply stays to be
    /// fixed.
    pub(super) fn import_ai(&mut self, core: &mut Core) -> Option<MacroId> {
        let scope = MacroCenterKind::AiBuilder.path();
        core.report.forget(&scope);
        let (name, macro_) = read_document(core, &scope, "AI import", &self.ai.import)?;
        let op = Op::replace_macro_document(None, name, macro_);
        let made = commit_new_macro(core, op, &scope)?;
        self.ai.import.clear();
        Some(made)
    }

    pub(super) fn view(&mut self, gate: &Gate) -> (YamlBuilderView<'_>, AiBuilderView<'_>) {
        let yaml = YamlBuilderView {
            path: self.yaml.path(),
            problems_at: self.yaml.problem_path(),
            imports: matches!(self.yaml.source, Some(YamlSource::New) | None),
            can_save: self.yaml.is_dirty() && gate.may_change(),
            text: &mut self.yaml.text,
        };
        let ai = AiBuilderView {
            draft: &mut self.ai.draft,
            prompt: &self.ai.prompt,
            import: &mut self.ai.import,
        };
        (yaml, ai)
    }
}
