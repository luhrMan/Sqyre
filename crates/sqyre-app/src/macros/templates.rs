//! The templates: ready-made macros to start from, each showing a
//! different part of Sqyre.

#[cfg(test)]
mod tests;

use sqyre_domain::{EntityChange, EntityTarget};
use sqyre_persist::Op;
use sqyre_ui::{DescribedOption, Path};

use super::builders::read_document;
use super::MacroId;
use crate::core::Core;
use crate::view::macros::templates_path;

/// A macro to start from.
struct Template {
    section: &'static str,
    /// The name of the macro it makes.
    name: &'static str,
    description: &'static str,
    /// The macro, as a document.
    document: &'static str,
    /// The macros it runs, made along with it.
    runs: &'static [&'static str],
}

const BASICS: &str = "Basics";
const SCREEN: &str = "Look at the screen";
const REPEAT: &str = "Repeat over many things";
const DECIDE: &str = "Decide and combine";

/// Every template, by section, the easiest first.
const TEMPLATES: &[Template] = &[
    Template {
        section: BASICS,
        name: "Auto Clicker",
        description: "Clicks where you point, as often and as fast as you say.",
        document: include_str!("templates/auto_clicker.yaml"),
        runs: &[],
    },
    Template {
        section: BASICS,
        name: "Type a Saved Message",
        description: "Types a message you use often, with a name filled in.",
        document: include_str!("templates/saved_message.yaml"),
        runs: &[],
    },
    Template {
        section: SCREEN,
        name: "Click When a Color Appears",
        description: "Waits for a color, such as a button turning green, and clicks it.",
        document: include_str!("templates/click_color.yaml"),
        runs: &[],
    },
    Template {
        section: SCREEN,
        name: "Read Text to Clipboard",
        description: "Copies text you can see but not select, such as text in a picture.",
        document: include_str!("templates/read_text.yaml"),
        runs: &[],
    },
    Template {
        section: SCREEN,
        name: "Find an Item and Click It",
        description: "Finds a picture on the screen, such as loot in a bag, and clicks it. \
                      Make an item in the Data Editor first.",
        document: include_str!("templates/click_image.yaml"),
        runs: &[],
    },
    Template {
        section: REPEAT,
        name: "Fill In a List Row by Row",
        description: "Types a list into a spreadsheet or form, two columns to a row.",
        document: include_str!("templates/fill_list.yaml"),
        runs: &[],
    },
    Template {
        section: REPEAT,
        name: "Click Every Cell in a Grid",
        description: "Clicks the cells you pick one by one, such as inventory slots.",
        document: include_str!("templates/click_grid.yaml"),
        runs: &[],
    },
    Template {
        section: DECIDE,
        name: "Watch for Text, Then Act",
        description: "Waits for words to show up, then clicks them or saves what it read.",
        document: include_str!("templates/watch_text.yaml"),
        runs: &[],
    },
    Template {
        section: DECIDE,
        name: "Run Two Macros in a Row",
        description: "Saves a note, then pastes it: two small macros, and one that runs both.",
        document: include_str!("templates/chain.yaml"),
        runs: &[
            include_str!("templates/chain_note.yaml"),
            include_str!("templates/chain_paste.yaml"),
        ],
    },
];

/// The templates as their picker lists them.
pub(super) fn options() -> Vec<DescribedOption> {
    let options = TEMPLATES.iter().map(|template| DescribedOption {
        section: template.section,
        label: template.name,
        description: template.description,
    });
    options.collect()
}

/// Whether `path` is where a template is picked.
pub(crate) fn is_pick(path: &Path) -> bool {
    path.segments().starts_with(templates_path().segments())
}

/// Make the macros of the template picked at `path`, in one step, and find
/// the one it is named after. Each gets a free name, which the macro that
/// runs it follows.
pub(super) fn add(core: &mut Core, path: &Path) -> Option<MacroId> {
    let template = TEMPLATES.get(path.last_index()?)?;
    let what = format!("Template {}", template.name);
    let documents = std::iter::once(&template.document).chain(template.runs);
    let macros: Option<Vec<_>> = documents
        .map(|document| read_document(core, &Path::root(), &what, document))
        .collect();
    let mut macros = macros?;
    let library = core.library.handle.library();
    let mut renames = Vec::new();
    for (name, _) in &mut macros {
        let free = library.free_macro_name(name.as_str());
        let from = EntityTarget::Macro(std::mem::replace(name, free));
        renames.push(EntityChange::renamed(from, name.as_str()));
    }
    let main = macros.first()?.0.clone();
    let ops = macros.into_iter().map(|(name, mut macro_)| {
        for rename in &renames {
            macro_.follow_refs(rename);
        }
        Op::replace_macro_document(None, name, macro_)
    });
    let ops = ops.collect();
    if !core.commit(ops, &Path::root()) {
        return None;
    }
    core.library.handle.library().macros().id(main.key())
}
