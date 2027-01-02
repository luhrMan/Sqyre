//! Which control an edit came from. One pass over its path says, so no
//! control depends on which others are looked for first.

use sqyre_persist::{Replace, RestoreMode};
use sqyre_ui::{Path, Segment, ZoomPress};

use crate::backups::BackupPress;
use crate::macros::RowChange;
use crate::parts::PartPress;
use crate::unsaved::Answer;
use crate::updates::UpdatePress;
use crate::view::overlays::zoom_field;

/// What was edited. All but `OnPage` mean the same thing on every page that
/// has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    /// This button or field of Screen Cap or Match Check.
    Tool(&'static str),
    Palette,
    Chooser,
    Logs,
    Unsaved(Answer),
    /// Save the YAML over the macro that changed under it.
    OverwriteYaml,
    /// Drop the YAML for the macro that changed under it.
    ReloadYaml,
    Replace(Replace),
    FinishIntro,
    Update(UpdatePress),
    Part(PartPress),
    Zoom(ZoomPress),
    RightPanel,
    /// A change from a tree row's menu.
    Row(RowChange),
    /// Where the paste that was just asked for goes.
    PasteHere,
    SaveKeys,
    CancelKeys,
    /// A key field's Record button.
    RecordKeys,
    /// A place field's Pick on screen, or Pick cells.
    PickOnScreen,
    Backup(BackupPress),
    ReloadLibrary,
    Restore(RestoreMode),
    /// Enter in the field of a name.
    NameEntered,
    /// Rename of a tag, at its group's header.
    TagRename,
    /// A double click on a name of the title.
    TitleRename,
    /// Enter in the title's field.
    TitleEntered,
    /// An answer to a run's Prompt.
    PromptAnswer,
    /// The choice of an overlay button's macro.
    ButtonMacro,
    StartRecording,
    /// Record one mouse path for the form on show.
    RecordPath,
    StopRecording,
    ImportAi,
    HotkeyTags,
    /// Any other: a field, search or button that the page on show knows.
    OnPage,
}

impl Control {
    pub(crate) fn at(path: &Path) -> Self {
        if let [Segment::Named("screen-cap" | "match-check"), Segment::Field(field)] =
            path.segments()
        {
            return Self::Tool(field);
        }
        let mut segments = path.segments().iter();
        segments.find_map(Self::named_by).unwrap_or(Self::OnPage)
    }

    fn named_by(segment: &Segment) -> Option<Self> {
        match segment {
            Segment::Named(place) => Self::of_place(place),
            Segment::Field(field) => Self::of_field(field),
            Segment::Macro(_)
            | Segment::Action(_)
            | Segment::Else
            | Segment::Variable(_)
            | Segment::Program(_)
            | Segment::Item(_)
            | Segment::Point(_)
            | Segment::SearchArea(_)
            | Segment::MousePath(_)
            | Segment::Mask(_)
            | Segment::Atlas(_)
            | Segment::OverlayButton(_)
            | Segment::Variant(_)
            | Segment::Index(_) => None,
        }
    }

    fn of_place(place: &str) -> Option<Self> {
        Some(match place {
            "palette" => Self::Palette,
            "chooser" => Self::Chooser,
            "logs" => Self::Logs,
            _ => return None,
        })
    }

    fn of_field(field: &str) -> Option<Self> {
        Some(match field {
            "unsaved-save" => Self::Unsaved(Answer::Save),
            "unsaved-discard" => Self::Unsaved(Answer::Discard),
            "yaml-overwrite" => Self::OverwriteYaml,
            "yaml-reload" => Self::ReloadYaml,
            "replace-overwrite" => Self::Replace(Replace::Overwrite),
            "replace-clear" => Self::Replace(Replace::Clear),
            "intro-done" => Self::FinishIntro,
            "right-panel-toggle" => Self::RightPanel,
            "paste-here" => Self::PasteHere,
            "key-record-save" => Self::SaveKeys,
            "key-record-cancel" => Self::CancelKeys,
            "record" => Self::RecordKeys,
            "pick-screen" | "pick-cells" => Self::PickOnScreen,
            "settings-reload" => Self::ReloadLibrary,
            "restore-overwrite" => Self::Restore(RestoreMode::Overwrite),
            "restore-merge" => Self::Restore(RestoreMode::Merge),
            "name-enter" => Self::NameEntered,
            "tag-rename" => Self::TagRename,
            "title-rename" => Self::TitleRename,
            "title-enter" => Self::TitleEntered,
            "prompt-answer" => Self::PromptAnswer,
            "overlay-macro" => Self::ButtonMacro,
            "record-path" => Self::RecordPath,
            "record-start" => Self::StartRecording,
            "record-stop" => Self::StopRecording,
            "ai-import" => Self::ImportAi,
            "hotkey-tags" => Self::HotkeyTags,
            _ => return Self::of_area(field),
        })
    }

    /// The control of an area that names its own.
    fn of_area(field: &str) -> Option<Self> {
        let zooms = [ZoomPress::In, ZoomPress::Out, ZoomPress::Reset];
        let zoom = zooms.into_iter().find(|press| zoom_field(*press) == field);
        zoom.map(Self::Zoom)
            .or_else(|| UpdatePress::of(field).map(Self::Update))
            .or_else(|| PartPress::of(field).map(Self::Part))
            .or_else(|| BackupPress::of(field).map(Self::Backup))
            .or_else(|| RowChange::of(field).map(Self::Row))
    }
}
