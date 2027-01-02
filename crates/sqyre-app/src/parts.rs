//! The optional parts (`settings-preferences.md`, Optional downloads):
//! installing and removing them, and what needs one that is not there.

use std::path::{Path as FilePath, PathBuf};
use std::sync::Arc;

use sqyre_domain::{kind, Action, ActionKind, EntityId, LogType};
use sqyre_executor::{ActionError, RunError};
use sqyre_ports::{
    remove_if_there, BackendCause, FileFilter, FilePickError, FilePickRequest, Ocr, OcrError,
    OptionalPart, OptionalParts, PickOutcome,
};
use sqyre_ui::{EmojiFont, JobId, Path, Problem};
use sqyre_update::parts::{PartFile, EMOJI_FONT, TEXT_MODELS};
use sqyre_update::PinnedError;

use crate::backups::why;
use crate::core::Core;
use crate::gate::Gate;
use crate::view::settings::{PartRow, PartsView, SettingsSection};

/// A button of the Optional downloads section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartPress {
    Install(OptionalPart),
    Remove(OptionalPart),
    AddFile,
}

impl PartPress {
    const ALL: [Self; 5] = [
        Self::Install(OptionalPart::TextRecognition),
        Self::Install(OptionalPart::ColourEmojis),
        Self::Remove(OptionalPart::TextRecognition),
        Self::Remove(OptionalPart::ColourEmojis),
        Self::AddFile,
    ];

    /// The control that is this button.
    pub(crate) fn field(self) -> &'static str {
        match self {
            Self::Install(OptionalPart::TextRecognition) => "part-install-text",
            Self::Install(OptionalPart::ColourEmojis) => "part-install-emojis",
            Self::Remove(OptionalPart::TextRecognition) => "part-remove-text",
            Self::Remove(OptionalPart::ColourEmojis) => "part-remove-emojis",
            Self::AddFile => "part-add-file",
        }
    }

    /// The button that is the control `field`.
    pub(crate) fn of(field: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|press| press.field() == field)
    }
}

/// The everyday words the settings search finds a part by, its name first.
pub(crate) fn words(part: OptionalPart) -> &'static [&'static str] {
    match part {
        OptionalPart::TextRecognition => TEXT_RECOGNITION_WORDS,
        OptionalPart::ColourEmojis => COLOUR_EMOJIS_WORDS,
    }
}

pub(crate) const TEXT_RECOGNITION_WORDS: &[&str] = &["Text recognition", "ocr", "read text"];
pub(crate) const COLOUR_EMOJIS_WORDS: &[&str] = &["Colour emojis", "color", "font"];

/// What the user is told a part is.
pub(crate) fn label(part: OptionalPart) -> &'static str {
    words(part).first().copied().unwrap_or_default()
}

/// Why a part's file could not be added.
#[derive(Debug, thiserror::Error)]
enum AddError {
    #[error(transparent)]
    Pick(#[from] FilePickError),
    #[error(transparent)]
    Add(BackendCause),
}

#[derive(Default)]
pub(crate) struct PartsState {
    /// The button whose work is under way.
    job: Option<(PartPress, JobId)>,
    /// The emoji font being read.
    font: Option<JobId>,
    /// The parts that are there, as last looked.
    installed: Vec<OptionalPart>,
}

impl PartsState {
    /// See which parts are there, and have the emoji font read.
    pub(crate) fn look(&mut self, core: &Core) {
        let parts = &core.platform.adapters.parts;
        let all = OptionalPart::ALL.iter().copied();
        self.installed = all.filter(|part| parts.is_installed(*part)).collect();
        let parts = Arc::clone(parts);
        let read = move || parts.emoji_font().map(EmojiFont::new);
        self.font = Some(core.platform.jobs.spawn(read));
    }

    pub(crate) fn pressed(&mut self, core: &Core, gate: &Gate, press: PartPress) {
        if self.job.is_some() {
            return;
        }
        let parts = Arc::clone(&core.platform.adapters.parts);
        let jobs = &core.platform.jobs;
        let job = match press {
            PartPress::Install(part) => jobs.spawn(move || -> Result<(), AddError> {
                parts.install(part).map_err(AddError::Add)
            }),
            // A run may be reading with it.
            PartPress::Remove(_) if gate.running => return,
            PartPress::Remove(part) => jobs.spawn(move || -> Result<(), AddError> {
                parts.remove(part).map_err(AddError::Add)
            }),
            PartPress::AddFile => {
                let picker = Arc::clone(&core.platform.adapters.picker);
                let request = FilePickRequest {
                    title: "Add a downloaded file".to_string(),
                    start_dir: None,
                    filter: FileFilter::PartFiles,
                };
                jobs.spawn(move || -> Result<(), AddError> {
                    match picker.pick_file(&request)? {
                        PickOutcome::Cancelled => Ok(()),
                        PickOutcome::Picked(file) => parts.add_file(&file).map_err(AddError::Add),
                    }
                })
            }
        };
        self.job = Some((press, job));
    }

    /// Adopt what finished.
    pub(crate) fn poll(&mut self, core: &mut Core) {
        let jobs = core.platform.jobs.clone();
        if let Some(job) = self.font.filter(|job| jobs.is_done(*job)) {
            self.font = None;
            let font = jobs.drain::<Option<EmojiFont>>(job).flatten();
            core.cx.set_emoji_font(font);
        }
        let Some((press, job)) = self.job.filter(|(_, job)| jobs.is_done(*job)) else {
            return;
        };
        self.job = None;
        let section = SettingsSection::Downloads.path();
        core.report.forget(&section);
        let ended = jobs.drain::<Result<(), AddError>>(job);
        if !matches!(ended, Some(Ok(()))) {
            let what = match press {
                PartPress::Install(part) => format!("{} was not installed", label(part)),
                PartPress::Remove(part) => format!("{} was not removed", label(part)),
                PartPress::AddFile => "The file was not added".to_string(),
            };
            let problem = format!("{what}: {}", why(ended.and_then(Result::err)));
            core.report.failed(section.clone(), problem);
        }
        let before = std::mem::take(&mut self.installed);
        self.look(core);
        if self.installed != before {
            if self.has(OptionalPart::TextRecognition) {
                core.report.fixed_at(&section);
            }
            // The actions that need a part are marked with the library.
            core.library.generation += 1;
        }
    }

    /// Whether nothing is under way.
    #[cfg(test)]
    pub(crate) fn is_idle(&self) -> bool {
        self.job.is_none() && self.font.is_none()
    }

    fn has(&self, part: OptionalPart) -> bool {
        self.installed.contains(&part)
    }

    pub(crate) fn view(&self, gate: &Gate) -> PartsView {
        let busy = self.job.map(|(press, _)| press);
        let row = |part: OptionalPart| PartRow {
            part,
            installed: self.has(part),
            working: match busy {
                Some(PartPress::Install(of)) if of == part => Some("Installing…"),
                Some(PartPress::Remove(of)) if of == part => Some("Removing…"),
                _ => None,
            },
        };
        PartsView {
            rows: OptionalPart::ALL.iter().copied().map(row).collect(),
            adding: busy == Some(PartPress::AddFile),
            busy: busy.is_some(),
            running: gate.running,
        }
    }
}

/// `problem`, which installing text recognition fixes.
fn fixed_by_installing(problem: Problem) -> Problem {
    problem.fixed_at(SettingsSection::Downloads.path())
}

/// What is wrong with `action` when it reads text and nothing to read with
/// is installed.
pub(crate) fn cannot_read(ocr: &dyn Ocr, action: &Action) -> Option<Problem> {
    let reads = matches!(action.kind, ActionKind::Ocr(_));
    (reads && !ocr.installed()).then(|| {
        let id: EntityId<kind::Action> = action.id;
        let why = "Text recognition is not installed. Click to install it in Settings";
        fixed_by_installing(Problem::error(Path::action(id), why))
    })
}

/// `error`, which ended a run, as a problem at `at`.
pub(crate) fn run_problem(at: Path, error: &RunError) -> Problem {
    let problem = Problem::error(at, error.to_string());
    let cause = match error {
        RunError::Action { source, .. } => Some(&**source),
        _ => None,
    };
    if matches!(cause, Some(ActionError::Ocr(OcrError::NotInstalled))) {
        fixed_by_installing(problem)
    } else {
        problem
    }
}

/// The parts kept as files in `folder`.
pub(crate) struct PartsFolder {
    folder: PathBuf,
}

/// Why a file was not added.
#[derive(Debug, thiserror::Error)]
enum PartError {
    #[error(transparent)]
    Pinned(#[from] PinnedError),
    #[error("{0}")]
    File(#[from] std::io::Error),
    #[error("it is not a file of text recognition or of the colour emojis, or is another version")]
    Unknown,
}

/// More than any part's file.
const MAX_PART_BYTES: u64 = 64 * 1024 * 1024;

fn files(part: OptionalPart) -> &'static [PartFile] {
    match part {
        OptionalPart::TextRecognition => TEXT_MODELS,
        OptionalPart::ColourEmojis => EMOJI_FONT,
    }
}

impl PartsFolder {
    pub(crate) fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn path(&self, file: &PartFile) -> PathBuf {
        self.folder.join(file.name)
    }

    fn download(&self, part: OptionalPart) -> Result<(), PartError> {
        for file in files(part) {
            file.pinned.ensure(&self.path(file))?;
        }
        Ok(())
    }

    fn add(&self, file: &FilePath) -> Result<(), PartError> {
        if std::fs::metadata(file)?.len() > MAX_PART_BYTES {
            return Err(PartError::Unknown);
        }
        let bytes = std::fs::read(file)?;
        let mut all = OptionalPart::ALL.iter().flat_map(|part| files(*part));
        let known = all.find(|file| file.pinned.is(&bytes));
        let known = known.ok_or(PartError::Unknown)?;
        Ok(known.pinned.put(&bytes, &self.path(known))?)
    }

    fn delete(&self, part: OptionalPart) -> Result<(), PartError> {
        for file in files(part) {
            remove_if_there(&self.path(file))?;
        }
        Ok(())
    }
}

fn cause(error: PartError) -> BackendCause {
    Arc::new(error)
}

impl OptionalParts for PartsFolder {
    fn is_installed(&self, part: OptionalPart) -> bool {
        files(part).iter().all(|file| self.path(file).is_file())
    }

    fn install(&self, part: OptionalPart) -> Result<(), BackendCause> {
        self.download(part).map_err(cause)
    }

    fn add_file(&self, file: &FilePath) -> Result<(), BackendCause> {
        self.add(file).map_err(cause)
    }

    fn remove(&self, part: OptionalPart) -> Result<(), BackendCause> {
        self.delete(part).map_err(cause)
    }

    fn emoji_font(&self) -> Option<Vec<u8>> {
        let [font] = EMOJI_FONT else { return None };
        let bytes = std::fs::read(self.path(font)).ok()?;
        // A font that is damaged would end Sqyre at the first emoji drawn.
        let sound = font.pinned.is(&bytes);
        if !sound {
            let damaged = "the emoji font is damaged, so emojis have no colour";
            sqyre_ports::diag::note(LogType::Application.failed(), damaged);
        }
        sound.then_some(bytes)
    }
}

#[cfg(test)]
mod tests;
