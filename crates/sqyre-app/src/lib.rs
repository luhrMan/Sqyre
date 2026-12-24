// `deny`, not `forbid`: `android_main` (cfg android) is the FFI
// entry `NativeActivity` calls by name, and `forbid` cannot be
// scoped. The one `#[expect(unsafe_code)]` on it carries the
// reason; everything else here stays unsafe-free.
#![deny(unsafe_code)]

//! The next app (slice): root value, view state, intent dispatcher
//! and service wiring. It names no egui type; the renderer in
//! `sqyre-ui` draws and the shell drives frames.

mod android;
mod catalog;
mod env;
mod files;
mod overlay;
mod recorder;
mod seed;
mod services;
mod tray;
mod view;

pub use android::{ActiveRun, AndroidKit, ShellEvents};

use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;
use sqyre_bridges::{partition_pending, Bridges, Chord, ChordBinding};
use sqyre_domain::{
    kind, Action, ActionKind, Atlas, CellSelection, EntityId, EntityKind, EntityName, FieldMut,
    FieldRef, Item, ItemRef, Macro, MacroMeta, Mask, NameKey, OverlayButton, Point,
    ProgramEntityKind, ProgramMeta, PromptQuestionKind, Resolution, SearchArea, TagName,
};
use sqyre_executor::{Launch, RunError, RunKit};
use sqyre_persist::{
    DataDir, Draft, InItem, InProgram, Library, LibraryHandle, ListSort, LiveHolders, MaskImage,
    Op, PersistError, ProgramIconImage, Replace, Retained, Settings, VariantImage,
};
use sqyre_ports::{
    FileFilter, FilePickError, FilePickRequest, FocusError, InputError, PickOutcome, ProcessIcon,
    RunCatalog, Tray, TrayCommand, WindowInfo,
};
use sqyre_theme::{Palette, Theme};
use sqyre_ui::{
    glyph, name_matches, ActionIconSpec, App, ButtonIcon, Command, Frame, FrameCx, ImageViewState,
    Intent, JobId, Jobs, MaskScrimState, PaletteRowView, Path, Problems, ProcessIconView, Segment,
    Severity, SortDir, TargetCell, TargetGroup, TargetLook, TargetTint, TreeNode, WindowPickerRow,
    WindowPickerView,
};
use sqyre_validate::{ValidateError, WarningSeg};

use catalog::{
    build_ref_options, collect_live_filters, item_icon, load_item_icons, load_program_icons,
    variant_icon, ItemIcons, LibraryCatalog, LibraryLookup,
};
use services::{build_run_services, build_ui_services, AdapterSet, PromptService, SharedSinks};
use view::{
    broken_path, broken_program_path, build_log_rows, chooser_path, macro_settings_path,
    palette_path, program_path, replace_path, run_prompt_path, running_program_path, variable_path,
    window_picker_path, ActionFormView, AiBuilderView, AtlasCandidateRow, AtlasFormView,
    ChooserRow, DataCenterView, DataEntityRow, DataFormBody, DataFormView, DataPageView,
    DataSelection, DataTab, ItemFormView, LogDisplayRow, LogsWindowView, MacroCenterKind,
    MacroCenterView, MacroListRow, MacroListView, MacroPageView, MaskFormView, NameRowView,
    OverlayButtonFormView, PageKind, PageView, PermissionRowView, PermissionsView, PointFormView,
    ProgramFormView, ProgramListRow, ProgramListView, PromptDisplayQuestion, PromptOptionRow,
    ReplacePromptView, RightFormView, RunPromptView, SearchAreaFormView, SettingsPageView,
    SettingsSection, ShellOverlaysView, ShellRootView, SqyreRoot, StatusView, ToolbarView,
    TreePopup, VariableFormView, VariableRow, VariablesCenterView, VariantRow, YamlBuilderView,
};

/// The walk segments of a macro setting's field below its section,
/// when `segments` is one's path.
fn macro_setting_segments(segments: &[Segment]) -> Option<&[Segment]> {
    let (_section, field) = segments
        .strip_prefix(macro_settings_path().segments())?
        .split_first()?;
    Some(field)
}

/// What the YAML Builder's text was loaded from.
#[derive(Clone, PartialEq)]
enum YamlSource {
    Loaded(EntityId<kind::Macro>),
    Broken(EntityName<kind::Macro>),
}

/// What a command-palette entry does when picked (shell.md:
/// the shell's commands, and with a query also jumps to macros
/// and program entities; listed A–Z, ranking nothing).
#[derive(Clone)]
enum PaletteAction {
    Page(PageKind),
    DataTab(DataTab),
    MacroView(MacroCenterKind),
    NewMacro,
    NewProgram,
    NewEntity(DataTab),
    OpenAddAction,
    AddAction(sqyre_domain::ActionType),
    Macro(EntityId<kind::Macro>),
    Program(EntityId<kind::Program>),
    DataEntity(Path),
}

/// One palette entry before filtering: commands (always offered,
/// the mutating ones omitted while a macro runs) and, with a
/// query, jumps.
struct PaletteEntry {
    label: String,
    hint: String,
    icon: ButtonIcon,
    /// The saved icon of the item this entry names, or else of the
    /// program it names or reaches into.
    saved_icon: Option<Arc<[u8]>>,
    action: PaletteAction,
    jump: bool,
}

/// Whether hiding the window for an armed capture is possible
/// here: never on Android, whose one window is the pick's
/// surface (`recording-input.md`).
#[cfg(target_os = "android")]
const HIDE_FOR_RECORDING_SUPPORTED: bool = false;
#[cfg(not(target_os = "android"))]
const HIDE_FOR_RECORDING_SUPPORTED: bool = true;

/// A delete the user asked for, waiting on its confirm prompt. The ops
/// are rebuilt from the path on confirm and previewed again there.
struct PendingDelete {
    path: Path,
    message: String,
}

/// A rename onto a name its kind already uses, waiting for its
/// Overwrite/Clear answer (`entities.md`): enough to rebuild its
/// ops under either choice. `Entity` targets re-read the name-row
/// text on confirm (the prompt is modal, so it cannot change).
#[derive(Clone)]
enum PendingRename {
    Macro {
        id: EntityId<kind::Macro>,
        to: EntityName<kind::Macro>,
    },
    Program {
        id: EntityId<kind::Program>,
        to: EntityName<kind::Program>,
    },
    Variant {
        id: EntityId<kind::Variant>,
        to: EntityName<kind::Variant>,
    },
    Entity(DataTarget),
    OverlayButton {
        program: EntityId<kind::Program>,
        button: EntityId<kind::OverlayButton>,
        picked: String,
    },
    Yaml {
        source: Option<EntityName<kind::Macro>>,
        decoded_name: EntityName<kind::Macro>,
        decoded: Box<Macro>,
    },
}

/// The rename-onto prompt showing (its question and reference
/// lines, built from both answers' previews at request time).
struct PendingReplace {
    path: Path,
    message: String,
    lines: Vec<String>,
    rename: PendingRename,
}

/// Where a key recording goes when saved (`recording-input.md`):
/// back to the form field that started it (its walk segments
/// below that form), in the selected action's draft or the
/// macro meta draft.
#[derive(Clone)]
enum KeyRecordOrigin {
    Action(Vec<Segment>),
    Meta(Vec<Segment>),
}

/// An open key/hotkey record (`recording-input.md`): one prompt;
/// `chord` is the last pressed set (for single-key record, the
/// newest key only), kept while keys are released.
struct KeyRecord {
    origin: KeyRecordOrigin,
    single: bool,
    chord: Vec<sqyre_domain::Key>,
    prev_pressed: Vec<sqyre_domain::Key>,
}

/// A screen pick armed from a form field (`recording-input.md`):
/// the field's walk segments below the action form and its full
/// walk path (for error reports on the asking form).
struct ScreenPick {
    segments: Vec<Segment>,
    path: Path,
}

/// The reference field whose picker is open in the right panel
/// (`shell.md`): the action it belongs to, its field segments
/// below that action's form (`Field`/`Index` walk segments), and
/// its full walk path (the intents a pick or close arrives on).
#[derive(Clone)]
struct RefPicker {
    action: EntityId<kind::Action>,
    segments: Vec<Segment>,
    path: Path,
}

/// The window picker open over one program's running-program row
/// (`data-editor-forms.md`): the focuser's own-order window list,
/// fetched on a job when it opened, its filter query, and the
/// already-filtered display rows. A pick writes the window's
/// binding into the program draft (the existing draft path, no
/// new commit door) and closes it.
struct WindowPicker {
    program: EntityId<kind::Program>,
    query: String,
    windows: Vec<WindowInfo>,
    rows: Vec<WindowPickerRow>,
    job: Option<JobId>,
    loading: bool,
    error: Option<String>,
}

/// An image pick running on a job for one Data Editor form: a new
/// icon variant's image in the item form, or a mask's image in the
/// mask form (`data-editor-forms.md`). The native dialog replaces
/// the window picker's list fetch; the answer lands the same way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ImagePickTarget {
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
    fn scope(self) -> Path {
        match self {
            ImagePickTarget::Variant { program, item } => DataSelection::Item(item).path(program),
            ImagePickTarget::Mask { program, mask } => DataSelection::Mask(mask).path(program),
        }
    }
}

/// A pick field while its job runs.
struct PendingImagePick {
    target: ImagePickTarget,
    job: JobId,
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

/// Show a global hook failure with its cause, and log it.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn report_hooks_error(problems: &Mutex<Problems>, error: &sqyre_hotkeys::HooksError) {
    let mut message = format!("Hotkeys and key recording are off: {error}");
    let mut cause = std::error::Error::source(error);
    while let Some(source) = cause {
        message.push_str(&format!(": {source}"));
        cause = source.source();
    }
    sqyre_ports::diag::note(&format!("hooks: {message}"));
    problems.lock().error(Path::root(), message);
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

/// A process icon's RGBA encoded as PNG, the bytes a program
/// save carries into its icon file; `None` when the pixels do
/// not fit the size or will not encode.
fn process_icon_png(icon: &ProcessIcon) -> Option<Arc<[u8]>> {
    let img = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba.clone())?;
    let mut out = Vec::new();
    {
        let encoder = image::codecs::png::PngEncoder::new(&mut out);
        use image::ImageEncoder as _;
        encoder
            .write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )
            .ok()?;
    }
    Some(Arc::from(out))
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

/// The running-program row's loaded icon for the draft binding:
/// the OS icon a listed or picked window carried, or the saved
/// process icon's bytes. Resolved by `sync_program_icon` whenever
/// the binding, the window list or the saved icon moves, so the
/// walk only reads it.
enum ProgramIcon {
    Window(ProcessIcon),
    Saved(Arc<[u8]>),
}

/// One action's wire bytes, for the draft-dirty measure.
fn wire_bytes(action: &Action) -> Vec<u8> {
    serde_yaml::to_string(action)
        .map(String::into_bytes)
        .unwrap_or_default()
}

/// One Data Editor entity's wire bytes, for its draft-dirty measure
/// (a case-only rename counts, as everywhere).
fn value_wire_bytes<T: serde::Serialize>(value: &T) -> Vec<u8> {
    serde_yaml::to_string(value)
        .map(String::into_bytes)
        .unwrap_or_default()
}

/// The Data Editor's one open draft: a program's meta or one program
/// entity, edited on the right (or, for a program, the centre).
enum DataDraft {
    Program(Draft<ProgramMeta>),
    Item(Draft<Item>),
    Point(Draft<Point>),
    SearchArea(Draft<SearchArea>),
    Mask(Draft<Mask>),
    Atlas(Draft<Atlas>),
    OverlayButton(Box<Draft<OverlayButton>>),
}

/// What the image/atlas derivations were last made for: the
/// selected program, entity and variant.
#[derive(Clone, Copy, PartialEq)]
struct DataDerivationKey {
    program: Option<EntityId<kind::Program>>,
    selection: Option<DataSelection>,
    variant: Option<EntityId<kind::Variant>>,
}

/// What the Data Editor draft should hold right now.
#[derive(Clone, Copy)]
enum DataDesired {
    Program(EntityId<kind::Program>),
    Entity(DataSelection),
}

/// Whether `draft` already edits what `desired` names.
fn draft_matches(draft: &DataDraft, desired: &DataDesired) -> bool {
    match (draft, desired) {
        (DataDraft::Program(d), DataDesired::Program(id)) => d.target().id() == *id,
        (DataDraft::Item(d), DataDesired::Entity(DataSelection::Item(id))) => {
            d.target().id() == *id
        }
        (DataDraft::Point(d), DataDesired::Entity(DataSelection::Point(id))) => {
            d.target().id() == *id
        }
        (DataDraft::SearchArea(d), DataDesired::Entity(DataSelection::SearchArea(id))) => {
            d.target().id() == *id
        }
        (DataDraft::Mask(d), DataDesired::Entity(DataSelection::Mask(id))) => {
            d.target().id() == *id
        }
        (DataDraft::Atlas(d), DataDesired::Entity(DataSelection::Atlas(id))) => {
            d.target().id() == *id
        }
        (DataDraft::OverlayButton(d), DataDesired::Entity(DataSelection::OverlayButton(id))) => {
            d.target().id() == *id
        }
        _ => false,
    }
}

/// Build the draft `desired` needs from `library`, with its base
/// value and the entity's name as spelled.
fn build_data_draft(
    library: &sqyre_persist::Library,
    desired: &DataDesired,
) -> Option<(DataDraft, DataBase, String)> {
    match *desired {
        DataDesired::Program(id) => {
            let (name, _) = library.programs().by_id(id)?;
            let draft = library.draft::<ProgramMeta>(library.target::<kind::Program>(id)?)?;
            let base = DataBase::Program(draft.value.clone());
            Some((DataDraft::Program(draft), base, name.as_str().to_string()))
        }
        DataDesired::Entity(selection) => {
            let name = selection_name(library, selection)?;
            match selection {
                DataSelection::Item(id) => {
                    let draft = library.draft::<Item>(library.target::<kind::Item>(id)?)?;
                    let base = DataBase::Item(draft.value.clone());
                    Some((DataDraft::Item(draft), base, name))
                }
                DataSelection::Point(id) => {
                    let draft = library.draft::<Point>(library.target::<kind::Point>(id)?)?;
                    let base = DataBase::Point(draft.value.clone());
                    Some((DataDraft::Point(draft), base, name))
                }
                DataSelection::SearchArea(id) => {
                    let draft =
                        library.draft::<SearchArea>(library.target::<kind::SearchArea>(id)?)?;
                    let base = DataBase::SearchArea(draft.value.clone());
                    Some((DataDraft::SearchArea(draft), base, name))
                }
                DataSelection::Mask(id) => {
                    let draft = library.draft::<Mask>(library.target::<kind::Mask>(id)?)?;
                    let base = DataBase::Mask(draft.value.clone());
                    Some((DataDraft::Mask(draft), base, name))
                }
                DataSelection::Atlas(id) => {
                    let draft = library.draft::<Atlas>(library.target::<kind::Atlas>(id)?)?;
                    let base = DataBase::Atlas(draft.value.clone());
                    Some((DataDraft::Atlas(draft), base, name))
                }
                DataSelection::OverlayButton(id) => {
                    let draft = library
                        .draft::<OverlayButton>(library.target::<kind::OverlayButton>(id)?)?;
                    let base = DataBase::OverlayButton(Box::new(draft.value.clone()));
                    Some((DataDraft::OverlayButton(Box::new(draft)), base, name))
                }
            }
        }
    }
}

/// The name as spelled of the selected entity, wherever its
/// program holds it (a point/search area in any bucket).
fn selection_name(library: &sqyre_persist::Library, selection: DataSelection) -> Option<String> {
    let programs: Vec<&sqyre_domain::Program> = library.programs().iter().map(|(_, p)| p).collect();
    let found = match selection {
        DataSelection::Item(id) => programs
            .iter()
            .find_map(|p| p.items.by_id(id).map(|(n, _)| n.as_str().to_string())),
        DataSelection::Point(id) => programs.iter().find_map(|p| {
            p.coordinates
                .values()
                .find_map(|c| c.points.by_id(id).map(|(n, _)| n.as_str().to_string()))
        }),
        DataSelection::SearchArea(id) => programs.iter().find_map(|p| {
            p.coordinates.values().find_map(|c| {
                c.search_areas
                    .by_id(id)
                    .map(|(n, _)| n.as_str().to_string())
            })
        }),
        DataSelection::Mask(id) => programs
            .iter()
            .find_map(|p| p.masks.by_id(id).map(|(n, _)| n.as_str().to_string())),
        DataSelection::Atlas(id) => programs
            .iter()
            .find_map(|p| p.atlases.by_id(id).map(|(n, _)| n.as_str().to_string())),
        DataSelection::OverlayButton(id) => programs.iter().find_map(|p| {
            p.overlay_buttons
                .by_id(id)
                .map(|(n, _)| n.as_str().to_string())
        }),
    };
    found
}

/// A Data Editor target parsed from a command's path: a program,
/// one of its entities, or an item's icon variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DataTarget {
    Program(EntityId<kind::Program>),
    Item(EntityId<kind::Program>, EntityId<kind::Item>),
    Point(EntityId<kind::Program>, EntityId<kind::Point>),
    SearchArea(EntityId<kind::Program>, EntityId<kind::SearchArea>),
    Mask(EntityId<kind::Program>, EntityId<kind::Mask>),
    Atlas(EntityId<kind::Program>, EntityId<kind::Atlas>),
    OverlayButton(EntityId<kind::Program>, EntityId<kind::OverlayButton>),
    Variant(
        EntityId<kind::Program>,
        EntityId<kind::Item>,
        EntityId<kind::Variant>,
    ),
}

impl DataTarget {
    /// The program the target belongs to (itself, for a program).
    fn program(self) -> EntityId<kind::Program> {
        match self {
            DataTarget::Program(id)
            | DataTarget::Item(id, _)
            | DataTarget::Point(id, _)
            | DataTarget::SearchArea(id, _)
            | DataTarget::Mask(id, _)
            | DataTarget::Atlas(id, _)
            | DataTarget::OverlayButton(id, _)
            | DataTarget::Variant(id, _, _) => id,
        }
    }

    /// The target as a selection, when it is a program entity.
    fn selection(self) -> Option<DataSelection> {
        match self {
            DataTarget::Item(_, id) => Some(DataSelection::Item(id)),
            DataTarget::Point(_, id) => Some(DataSelection::Point(id)),
            DataTarget::SearchArea(_, id) => Some(DataSelection::SearchArea(id)),
            DataTarget::Mask(_, id) => Some(DataSelection::Mask(id)),
            DataTarget::Atlas(_, id) => Some(DataSelection::Atlas(id)),
            DataTarget::OverlayButton(_, id) => Some(DataSelection::OverlayButton(id)),
            DataTarget::Program(_) | DataTarget::Variant(_, _, _) => None,
        }
    }

    /// The target's kind.
    fn kind(self) -> EntityKind {
        match self {
            DataTarget::Program(_) => EntityKind::Program,
            DataTarget::Item(_, _) => EntityKind::Of(ProgramEntityKind::Item),
            DataTarget::Point(_, _) => EntityKind::Of(ProgramEntityKind::Point),
            DataTarget::SearchArea(_, _) => EntityKind::Of(ProgramEntityKind::SearchArea),
            DataTarget::Mask(_, _) => EntityKind::Of(ProgramEntityKind::Mask),
            DataTarget::Atlas(_, _) => EntityKind::Of(ProgramEntityKind::Atlas),
            DataTarget::OverlayButton(_, _) => EntityKind::Of(ProgramEntityKind::OverlayButton),
            DataTarget::Variant(_, _, _) => EntityKind::Variant,
        }
    }

    /// The identity path the target is commanded at.
    fn path(self) -> Path {
        match self {
            DataTarget::Program(id) => program_path(id),
            DataTarget::Variant(program, item, variant) => program_path(program)
                .child(Segment::Item(item))
                .child(Segment::Variant(variant)),
            DataTarget::Item(program, id) => DataSelection::Item(id).path(program),
            DataTarget::Point(program, id) => DataSelection::Point(id).path(program),
            DataTarget::SearchArea(program, id) => DataSelection::SearchArea(id).path(program),
            DataTarget::Mask(program, id) => DataSelection::Mask(id).path(program),
            DataTarget::Atlas(program, id) => DataSelection::Atlas(id).path(program),
            DataTarget::OverlayButton(program, id) => {
                DataSelection::OverlayButton(id).path(program)
            }
        }
    }
}

/// Entity identities of one kind in one program, captured before a
/// create/duplicate so the new one can be selected after it.
enum DataIdSet {
    Program(HashSet<EntityId<kind::Program>>),
    Item(HashSet<EntityId<kind::Item>>),
    Point(HashSet<EntityId<kind::Point>>),
    SearchArea(HashSet<EntityId<kind::SearchArea>>),
    Mask(HashSet<EntityId<kind::Mask>>),
    Atlas(HashSet<EntityId<kind::Atlas>>),
    OverlayButton(HashSet<EntityId<kind::OverlayButton>>),
    Variant(HashSet<EntityId<kind::Variant>>),
}

/// The identities `kind` holds in `program` (in `bucket`, for the
/// per-resolution kinds).
fn capture_data_ids(
    program: &sqyre_domain::Program,
    bucket: Option<Resolution>,
    kind: ProgramEntityKind,
) -> DataIdSet {
    match kind {
        ProgramEntityKind::Item => {
            DataIdSet::Item(program.items.entries().map(|(id, _, _)| id).collect())
        }
        ProgramEntityKind::Point => DataIdSet::Point(
            bucket
                .and_then(|bucket| program.coordinates.get(&bucket))
                .map(|coordinates| coordinates.points.entries().map(|(id, _, _)| id).collect())
                .unwrap_or_default(),
        ),
        ProgramEntityKind::SearchArea => DataIdSet::SearchArea(
            bucket
                .and_then(|bucket| program.coordinates.get(&bucket))
                .map(|coordinates| {
                    coordinates
                        .search_areas
                        .entries()
                        .map(|(id, _, _)| id)
                        .collect()
                })
                .unwrap_or_default(),
        ),
        ProgramEntityKind::Mask => {
            DataIdSet::Mask(program.masks.entries().map(|(id, _, _)| id).collect())
        }
        ProgramEntityKind::Atlas => {
            DataIdSet::Atlas(program.atlases.entries().map(|(id, _, _)| id).collect())
        }
        ProgramEntityKind::OverlayButton => DataIdSet::OverlayButton(
            program
                .overlay_buttons
                .entries()
                .map(|(id, _, _)| id)
                .collect(),
        ),
    }
}

/// Parse a command path's Data Editor target, if it names one.
fn data_target_at(path: &Path) -> Option<DataTarget> {
    let mut program: Option<EntityId<kind::Program>> = None;
    let mut item: Option<EntityId<kind::Item>> = None;
    let mut target = None;
    for segment in path.segments() {
        match *segment {
            Segment::Program(id) => {
                program = Some(id);
                target = Some(DataTarget::Program(id));
            }
            Segment::Item(id) => {
                item = Some(id);
                target = program.map(|p| DataTarget::Item(p, id));
            }
            Segment::Point(id) => {
                target = program.map(|p| DataTarget::Point(p, id));
            }
            Segment::SearchArea(id) => {
                target = program.map(|p| DataTarget::SearchArea(p, id));
            }
            Segment::Mask(id) => {
                target = program.map(|p| DataTarget::Mask(p, id));
            }
            Segment::Atlas(id) => {
                target = program.map(|p| DataTarget::Atlas(p, id));
            }
            Segment::OverlayButton(id) => {
                target = program.map(|p| DataTarget::OverlayButton(p, id));
            }
            Segment::Variant(id) => {
                target = match (program, item) {
                    (Some(p), Some(i)) => Some(DataTarget::Variant(p, i, id)),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    target
}

/// What a `DataDraft` edits, as the library last held it.
#[derive(Clone, PartialEq)]
enum DataBase {
    Program(ProgramMeta),
    Item(Item),
    Point(Point),
    SearchArea(SearchArea),
    Mask(Mask),
    Atlas(Atlas),
    OverlayButton(Box<OverlayButton>),
}

/// Why the app could not start.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error(transparent)]
    Persist(#[from] PersistError),
    #[error(transparent)]
    Input(#[from] InputError),
    #[error(transparent)]
    Seed(Box<seed::SeedError>),
}

impl From<seed::SeedError> for StartupError {
    fn from(error: seed::SeedError) -> Self {
        Self::Seed(Box::new(error))
    }
}

/// The slice app: the library door, the run wiring, and the Macros
/// page's view state (selection, one action draft, derived caches).
pub struct SqyreApp {
    handle: LibraryHandle,
    data_dir: DataDir,
    live_filters: Vec<TagName>,
    bridges: Bridges,
    jobs: Jobs,
    /// The Android shell's slots (stop, continue, overlay runs,
    /// picks): a value on every platform, installed into the
    /// bridge only on Android, its kit refreshed on commits and
    /// settings changes.
    shell_events: android::ShellEvents,
    /// The overlay façade, built once at startup; its one detection
    /// counter serves both service builders.
    overlay: sqyre_overlay::MacroOverlay,
    /// The run-session mark slot the façade reads; written beside
    /// `running_macro` at every launch/finish (never from selection).
    overlay_running: Arc<Mutex<Option<EntityName<kind::Macro>>>>,
    /// The snapshot last synced to the façade (rebuilt on commit only).
    overlay_snapshot: Option<sqyre_overlay::OverlaySnapshot>,
    /// Snapshot generations built, for the rebuild-on-commit test.
    overlay_gen: u64,
    overlay_dirty: bool,
    /// (relocate active, selected overlay button) last synced.
    overlay_relocate_key: (bool, Option<sqyre_domain::EntityId<kind::OverlayButton>>),
    /// Last `buttons_in_detection` pushed onto the detection counter.
    detection_pushed: Option<bool>,
    hub_fan_expanded: bool,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    recording_overlay: sqyre_overlay::recording::RecordingOverlay,
    adapters: AdapterSet,
    shared: SharedSinks,
    services: Arc<sqyre_ui::Services>,
    problems: Arc<Mutex<Problems>>,
    cx: FrameCx,
    lookup: Arc<LibraryLookup>,
    catalog: Arc<LibraryCatalog>,
    selected_macro: Option<EntityId<kind::Macro>>,
    selected_action: Option<EntityId<kind::Action>>,
    draft: Option<Draft<Action>>,
    draft_base: Option<Action>,
    /// Cached dirty measure over wire bytes (see `recompute_draft_dirty`).
    draft_dirty: bool,
    /// A delete awaiting its confirm prompt, with the message it shows.
    pending_delete: Option<PendingDelete>,
    /// A rename onto a taken name awaiting its answer.
    pending_replace: Option<PendingReplace>,
    rename_text: String,
    running: Option<JobId>,
    running_macro: Option<EntityName<kind::Macro>>,
    running_macro_id: Option<EntityId<kind::Macro>>,
    /// Every loaded macro: id, name as spelled, runnable, and its tags
    /// (the list's groups are derived from the tags at refresh).
    macro_names: Vec<(EntityId<kind::Macro>, String, bool, Vec<TagName>)>,
    /// The macro list's filter query; its sort choice is persisted in
    /// `settings.ui.macro_sort` and mirrored here for the frame.
    macro_query: String,
    macro_sort: SortDir,
    /// Derived display rows: `macro_names` filtered, grouped by tag
    /// path and ordered by the sort, rebuilt on query/sort/commit/
    /// group toggle. A macro row's problem flag is its mark (I17),
    /// refreshed per problems generation.
    macro_rows: Vec<MacroListRow>,
    /// The selected macro's meta draft and the base it edits.
    meta_draft: Option<Draft<MacroMeta>>,
    meta_base: Option<MacroMeta>,
    meta_dirty: bool,
    /// A selected macro that does not load, by its typed name.
    selected_broken: Option<EntityName<kind::Macro>>,
    /// List groups collapsed for this session, by joined segment keys.
    collapsed_groups: HashSet<String>,
    /// The open popup of the action tree's toolbar, if any.
    tree_popup: Option<TreePopup>,
    /// Which centre view shows now.
    macro_view: MacroCenterKind,
    /// The declared variable selected in the Variables view.
    selected_variable: Option<EntityId<kind::Variable>>,
    var_draft: Option<Draft<sqyre_domain::VariableDecl>>,
    var_base: Option<sqyre_domain::VariableDecl>,
    var_dirty: bool,
    /// Declared-variable rows for the selected macro (derived at refresh).
    variable_rows: Vec<VariableRow>,
    /// Built-in catalog rows (`name — description`), monitor-count sized.
    builtin_rows: Vec<(String, &'static str)>,
    /// Live monitor count at load, for the built-ins catalog.
    monitor_count: usize,
    /// The runtime variables as last snapshotted for the Variables
    /// view (read live there; untouched in other views).
    runtime_snapshot: Vec<(String, String)>,
    /// The YAML Builder's text, and the text it was loaded with.
    yaml_text: String,
    yaml_loaded_text: String,
    yaml_source: Option<YamlSource>,
    /// The AI Builder's description, generated prompt and pasted reply.
    ai_draft: String,
    ai_prompt: String,
    ai_import: String,
    /// The OS hooks feeding the bridges, started with the app
    /// (`global-keys.md`; dropping stops them). `None` when they did
    /// not start, and in tests. Platforms without global hooks
    /// (Android) have no hooks to hold.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    hooks: Option<sqyre_hotkeys::OsHooks>,
    /// The system tray icon, when the platform installed one; its
    /// picks are drained in `frame` (`poll_tray`).
    tray: Option<std::rc::Rc<dyn Tray>>,
    /// Whether the main window hides in the tray. The one copy: the
    /// tray's check mark mirrors it through `set_hidden`, and every
    /// hide/show (tray picks today) writes it.
    tray_hidden: bool,
    /// The Settings section showing now, and the search over them.
    selected_section: SettingsSection,
    settings_query: String,
    settings_sections: Vec<SettingsSection>,
    /// Panic-key capture state (General section).
    panic_capturing: bool,
    panic_captured: Option<String>,
    /// Settings problems currently reported, by their walk path.
    reported_settings: Vec<(Path, String)>,
    /// Unknown-variable warnings currently reported, by walk path.
    reported_var_warnings: Vec<(Path, String)>,
    /// Problems generation the row flags were last computed for.
    problem_gen: u64,
    /// Pop-once watermark for the status line (I17).
    status_seen: u64,
    /// The live primary monitor's resolution at load: geometry
    /// buckets recorded there win (the executor's placement rule).
    primary_resolution: Option<Resolution>,
    tree_rows: Vec<sqyre_ui::TreeRow>,
    recomputes: u64,
    /// The user's preferences, loaded at startup and saved when they
    /// settle (after each intent batch, when changed).
    settings: Settings,
    /// The settings as last saved to disk; a save happens only when
    /// `settings` differs from this.
    settings_saved: Settings,
    /// The settings as last attempted to save; a failed save is not
    /// retried until the settings change again.
    settings_attempted: Settings,
    /// Whether settings saving is blocked (the file did not load).
    settings_blocked: bool,
    /// The panic key last pushed to the bridges.
    pushed_panic: Option<Option<sqyre_domain::Key>>,
    /// The page showing now; the only "is it showing" state (no back stack).
    page: PageKind,
    /// The Data Editor tab showing now.
    data_tab: DataTab,
    /// The selected program (loaded), by identity.
    selected_program: Option<EntityId<kind::Program>>,
    /// A selected program that does not load, by its typed name.
    selected_broken_program: Option<EntityName<kind::Program>>,
    /// Every loaded program: id and name as spelled (the list's rows
    /// derive from it at refresh).
    program_names: Vec<(EntityId<kind::Program>, String)>,
    /// The program list's filter query and sort choice (session).
    program_query: String,
    program_sort: SortDir,
    /// Derived program display rows (filtered, ordered, broken last).
    program_rows: Vec<ProgramListRow>,
    /// Per-entity-tab filter queries and sort choices (session),
    /// indexed by `DataTab::entity_index`.
    entity_queries: [String; 6],
    entity_sorts: [SortDir; 6],
    /// The items list's sort mirror: the search row toggles between
    /// the name orders, folded back into the persisted
    /// `data_editor_items_sort` when it is a name order.
    items_sort: SortDir,
    /// Derived entity rows for the active tab.
    data_rows: Vec<DataEntityRow>,
    /// The selected program entity, by kind and identity.
    selected_data: Option<DataSelection>,
    /// The Data Editor draft (program meta or the selected entity).
    data_draft: Option<DataDraft>,
    data_base: Option<DataBase>,
    data_dirty: bool,
    /// The name-row text for the selected program or entity.
    data_rename_text: String,
    /// The active resolution bucket of the selected program: the
    /// bucket recorded at the primary resolution when it holds one,
    /// else the first (map order). Points and search areas list and
    /// edit in this bucket; New adds at it.
    data_bucket: Option<Resolution>,
    /// The selected item's icon variants (derived rows).
    variant_rows: Vec<VariantRow>,
    /// The item's variant selected for its image, and the variant
    /// being renamed inline with its name text.
    selected_variant: Option<EntityId<kind::Variant>>,
    renaming_variant: Option<EntityId<kind::Variant>>,
    variant_rename_text: String,
    /// Derived image bytes (read at refresh, never per frame): the
    /// selected variant's, the selected mask's own image, and an
    /// item image the selected mask previews over.
    item_image_bytes: Option<Arc<[u8]>>,
    /// The selected search area's saved example image bytes,
    /// under its editor canvas's grid (`data-editor-forms.md`).
    area_image_bytes: Option<Arc<Vec<u8>>>,
    mask_image_bytes: Option<Arc<[u8]>>,
    mask_preview_bytes: Option<Arc<[u8]>>,
    mask_has_image: bool,
    /// The (program, selection, variant) the image/atlas derivations
    /// were last made for; `frame` re-derives when it moves.
    data_derived_for: Option<DataDerivationKey>,
    /// Atlas add-list candidates and member edit paths (derived).
    atlas_candidates: Vec<AtlasCandidateRow>,
    atlas_member_paths: Vec<Option<Path>>,
    /// The macro picked in an overlay button's form, to rename to.
    overlay_macro_pick: Option<String>,
    /// The selected button's macro, as spelled (its picker current).
    overlay_current_macro: String,
    /// Image/mask view state (zoom, scrim), keyed by the walk path
    /// in egui memory for the canvases; the plain zoom states live
    /// here like other view state.
    item_zoom: ImageViewState,
    mask_zoom: ImageViewState,
    mask_scrim: MaskScrimState,
    /// The run Prompt's service: a waiting run blocks on it, the
    /// frame paints it from `prompt_pending`'s snapshot edits.
    prompt_service: PromptService,
    /// The pending prompt the answer/cell drafts were made for.
    prompt_seen_id: Option<u64>,
    /// A new prompt replaced the drafts this frame: its first
    /// answer field takes the focus (surfaces.md).
    prompt_focus_pending: bool,
    prompt_questions: Vec<PromptDisplayQuestion>,
    prompt_answers: Vec<String>,
    prompt_cells: Vec<CellSelection>,
    /// Macro chords the hooks fired, queued by the hook thread
    /// and drained into `chooser_queue` each frame.
    fired_queue: Arc<Mutex<Vec<EntityName<kind::Macro>>>>,
    /// Fired macros not yet launched: singles launch at once,
    /// a chord's several wait in the chooser.
    chooser_queue: Vec<EntityName<kind::Macro>>,
    /// The chooser's display rows, derived with the queue.
    chooser_rows: Vec<ChooserRow>,
    /// The command palette: open state, its query and keyboard
    /// selection, and its derived entries/rows.
    palette_open: bool,
    /// The reference field whose picker shows in the right panel
    /// (`shell.md`); `None` shows the form.
    ref_picker: Option<RefPicker>,
    /// An open key/hotkey record (`recording-input.md`); while
    /// open (and until a saved chord is released) macro hotkeys
    /// stay suspended.
    key_record: Option<KeyRecord>,
    /// A saved record's chord still held down, keeping hotkeys
    /// suspended until it is released.
    record_release: Option<Vec<sqyre_domain::Key>>,
    /// A screen pick armed from a form field, until it finishes.
    screen_pick: Option<ScreenPick>,
    palette_seen_open: bool,
    palette_query: String,
    palette_selected: usize,
    palette_entries: Vec<PaletteEntry>,
    palette_filtered: Vec<usize>,
    palette_row_views: Vec<PaletteRowView>,
    /// The Logs window: the action whose log it follows, its
    /// derived rows and per-image zoom states.
    logs_action: Option<EntityId<kind::Action>>,
    logs_open: bool,
    logs_title: String,
    logs_for: Option<EntityId<kind::Action>>,
    logs_seen_len: usize,
    logs_query: String,
    logs_rows: Vec<LogDisplayRow>,
    logs_collapsed: HashSet<usize>,
    logs_zoom_states: Vec<ImageViewState>,
    logs_expanded: Option<usize>,
    logs_pinned: Option<(usize, usize)>,
    /// The find row under the pointer in the Logs window, for
    /// its desktop outline (`action-logs.md`).
    logs_hovered: Option<(usize, usize)>,
    /// The Permissions probe's rows and refresh job.
    permission_rows: Vec<sqyre_probe::PermissionRow>,
    permissions_probing: bool,
    permissions_job: Option<JobId>,
    permissions_error: Option<String>,
    permissions_only_needed: bool,
    permissions_tried: bool,
    /// The window picker over the selected program's
    /// running-program row, while it stands open.
    window_picker: Option<WindowPicker>,
    /// An image pick running on a job for the item or mask form,
    /// while its dialog is unanswered.
    image_pick: Option<PendingImagePick>,
    /// Whether the picker already showed a frame (its search
    /// takes focus when it appears, `surfaces.md`).
    window_picker_seen_open: bool,
    /// The OS icon of the last listed or picked window for a
    /// binding, keyed by that binding's (path, title).
    program_window_icon: Option<(String, String, Option<ProcessIcon>)>,
    /// Every bound program's saved process icon bytes, by name
    /// key (derived at refresh; the selected program's entry may
    /// freshen when its file derivation runs).
    program_icons: std::collections::HashMap<NameKey, Arc<[u8]>>,
    /// Every item's icon variants, for the icon grids (rebuilt at
    /// commit).
    item_icons: ItemIcons,
    /// The row's effective leading icon for the draft binding.
    program_icon: Option<ProgramIcon>,
}

impl SqyreApp {
    /// Load the library at `data_dir`, seed General, and build the
    /// services. A library that did not load still opens (read-only,
    /// its error as a problem); only platform/input failure refuses.
    pub fn load(data_dir: &DataDir) -> Result<Self, StartupError> {
        // The tray's wake closure is the jobs' wake: a menu pick on
        // the backend's thread repaints the frame that polls it.
        let jobs = Jobs::new();
        let wake_jobs = jobs.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || wake_jobs.wake());
        let app = Self::build(data_dir, jobs, AdapterSet::new(wake)?)?;
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let app = app.with_hooks();
        Ok(app)
    }

    /// The app this crate's tests run: the same build over the fake
    /// adapter set, so no test opens a window, reads a window list,
    /// or sends a keystroke to the developer's desktop.
    #[cfg(test)]
    fn load_headless(data_dir: &DataDir) -> Result<Self, StartupError> {
        Self::build(data_dir, Jobs::new(), AdapterSet::fake())
    }

    fn build(data_dir: &DataDir, jobs: Jobs, adapters: AdapterSet) -> Result<Self, StartupError> {
        // Startup housekeeping (page-shell): prune the trash
        // older than the keep window. A failure is a problem and
        // a log line, never a refused start.
        let prune_error = sqyre_persist::prune_trash(data_dir, std::time::SystemTime::now()).err();
        let mut handle = LibraryHandle::load(data_dir);
        let primary_resolution = adapters.monitors.primary_resolution();
        let bridges = Bridges::new(android::continue_source());
        let shared = SharedSinks::default();
        let mut live_filters = collect_live_filters(handle.library());
        let mut seed_error =
            seed::seed_general(&mut handle, &*adapters.monitors, &mut live_filters)
                .err()
                .map(|error| error.to_string());
        if seed_error.is_none() {
            seed_error = seed::ensure_temporary_program(&mut handle, &mut live_filters)
                .err()
                .map(|error| error.to_string());
        }
        let prompt_service = PromptService::new();
        let problems = Arc::new(Mutex::new(Problems::new()));
        let shell_events = android::ShellEvents::new(&bridges, jobs.clone(), Arc::clone(&problems));
        let snapshot = handle.library().clone();
        let catalog = Arc::new(LibraryCatalog::new(snapshot.clone(), data_dir.clone()));
        let lookup = Arc::new(LibraryLookup::new(snapshot));
        // The overlay, built once from the same values the services
        // are built from. Its one SpanCounter serves both builders.
        let overlay_running: Arc<Mutex<Option<EntityName<kind::Macro>>>> =
            Arc::new(Mutex::new(None));
        let overlay_wake = {
            let jobs = jobs.clone();
            move || jobs.wake()
        };
        #[cfg(target_os = "android")]
        let android_services = {
            let run_events = shell_events.clone();
            let move_events = shell_events.clone();
            let context_events = shell_events.clone();
            Some(sqyre_overlay::AndroidServices {
                windows: Arc::new(sqyre_overlay::overlay_windows::OverlayWindows::new()),
                on_tap_run: Arc::new(move |name: &str| run_events.request_overlay_run(name)),
                on_move: Arc::new(move |id: &str, x: i32, y: i32| {
                    move_events.request_overlay_move(id, x, y)
                }),
                on_context: Arc::new(move |id: &str, action: &str| {
                    context_events.request_overlay_context(id, action)
                }),
            })
        };
        let gate_catalog: Arc<dyn sqyre_ports::RunCatalog> = catalog.clone();
        let overlay = sqyre_overlay::MacroOverlay::new(sqyre_overlay::OverlayServices {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            host: adapters.host.clone(),
            focuser: adapters.windows.clone(),
            running: Arc::clone(&overlay_running),
            stop_raiser: {
                let stop = bridges.stop.clone();
                Arc::new(move || stop.raise())
            },
            wake: Arc::new(overlay_wake),
            #[cfg(target_os = "android")]
            android: android_services,
            gate: Some(sqyre_overlay::GateServices {
                capturer: adapters.capturer.clone(),
                search: adapters.templates.clone(),
                catalog: gate_catalog,
            }),
        });
        let detection = overlay.detection();
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let recording_overlay = {
            let wake = Arc::new({
                let jobs = jobs.clone();
                move || jobs.wake()
            });
            // No host values, no native surfaces (the fake set tests run on).
            if adapters.host.is_some() {
                sqyre_overlay::recording::RecordingOverlay::new(
                    adapters.session.clone(),
                    adapters.monitors.clone(),
                    wake,
                )
            } else {
                sqyre_overlay::recording::RecordingOverlay::unhosted(
                    adapters.session.clone(),
                    adapters.monitors.clone(),
                    wake,
                )
            }
        };
        let services = Arc::new(build_ui_services(
            &adapters,
            &bridges,
            &shared,
            &prompt_service,
            detection,
        ));
        let (settings, settings_error) = match Settings::load(data_dir) {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error)),
        };
        let settings_blocked = settings_error.is_some();
        let items_sort = match settings.ui.data_editor_items_sort.effective() {
            sqyre_domain::CatalogItemSort::NameDesc => SortDir::Descending,
            _ => SortDir::Ascending,
        };
        let macro_sort = match settings.ui.macro_sort.effective() {
            ListSort::Ascending => SortDir::Ascending,
            ListSort::Descending => SortDir::Descending,
        };
        let saved_icons = load_program_icons(handle.library(), data_dir);
        let options = Arc::new(build_ref_options(
            handle.library(),
            &saved_icons,
            &load_item_icons(handle.library(), data_dir),
        ));
        let cx = FrameCx::new(services.clone(), problems.clone(), options.clone());
        cx.set_panels(settings.ui.left_panel_open, settings.ui.right_panel_open);
        let monitor_count = adapters.monitors.monitors().len();
        let mut app = Self {
            handle,
            data_dir: data_dir.clone(),
            live_filters,
            bridges,
            jobs,
            shell_events,
            tray: adapters.tray.clone(),
            tray_hidden: false,
            adapters,
            shared,
            services,
            problems,
            cx,
            lookup,
            catalog,
            overlay,
            overlay_running,
            overlay_snapshot: None,
            overlay_gen: 0,
            overlay_dirty: true,
            overlay_relocate_key: (false, None),
            detection_pushed: None,
            hub_fan_expanded: false,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            recording_overlay,
            selected_macro: None,
            selected_action: None,
            draft: None,
            draft_base: None,
            draft_dirty: false,
            pending_delete: None,
            pending_replace: None,
            rename_text: String::new(),
            running: None,
            running_macro: None,
            running_macro_id: None,
            macro_names: Vec::new(),
            macro_query: String::new(),
            macro_sort,
            macro_rows: Vec::new(),
            problem_gen: u64::MAX,
            status_seen: 0,
            primary_resolution,
            tree_rows: Vec::new(),
            recomputes: 0,
            settings_saved: settings.clone(),
            settings_attempted: settings.clone(),
            settings,
            settings_blocked,
            pushed_panic: None,
            page: PageKind::Macros,
            data_tab: DataTab::Programs,
            selected_program: None,
            selected_broken_program: None,
            program_names: Vec::new(),
            program_query: String::new(),
            program_sort: SortDir::Ascending,
            program_rows: Vec::new(),
            entity_queries: Default::default(),
            entity_sorts: [SortDir::Ascending; 6],
            items_sort,
            data_rows: Vec::new(),
            selected_data: None,
            data_draft: None,
            data_base: None,
            data_dirty: false,
            data_rename_text: String::new(),
            data_bucket: None,
            variant_rows: Vec::new(),
            selected_variant: None,
            renaming_variant: None,
            variant_rename_text: String::new(),
            item_image_bytes: None,
            area_image_bytes: None,
            mask_image_bytes: None,
            mask_preview_bytes: None,
            mask_has_image: false,
            data_derived_for: None,
            atlas_candidates: Vec::new(),
            atlas_member_paths: Vec::new(),
            overlay_macro_pick: None,
            overlay_current_macro: String::new(),
            item_zoom: ImageViewState::default(),
            mask_zoom: ImageViewState::default(),
            mask_scrim: MaskScrimState::default(),
            meta_draft: None,
            meta_base: None,
            meta_dirty: false,
            selected_broken: None,
            collapsed_groups: HashSet::new(),
            tree_popup: None,
            macro_view: MacroCenterKind::Tree,
            selected_variable: None,
            var_draft: None,
            var_base: None,
            var_dirty: false,
            variable_rows: Vec::new(),
            builtin_rows: Vec::new(),
            monitor_count,
            runtime_snapshot: Vec::new(),
            yaml_text: String::new(),
            yaml_loaded_text: String::new(),
            yaml_source: None,
            ai_draft: String::new(),
            ai_prompt: String::new(),
            ai_import: String::new(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            hooks: None,
            selected_section: SettingsSection::General,
            settings_query: String::new(),
            settings_sections: SettingsSection::ALL.to_vec(),
            panic_capturing: false,
            panic_captured: None,
            reported_settings: Vec::new(),
            reported_var_warnings: Vec::new(),
            prompt_service,
            prompt_seen_id: None,
            prompt_focus_pending: false,
            prompt_questions: Vec::new(),
            prompt_answers: Vec::new(),
            prompt_cells: Vec::new(),
            fired_queue: Arc::new(Mutex::new(Vec::new())),
            chooser_queue: Vec::new(),
            chooser_rows: Vec::new(),
            palette_open: false,
            ref_picker: None,
            key_record: None,
            record_release: None,
            screen_pick: None,
            palette_seen_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            palette_entries: Vec::new(),
            palette_filtered: Vec::new(),
            palette_row_views: Vec::new(),
            logs_action: None,
            logs_open: false,
            logs_title: String::new(),
            logs_for: None,
            logs_seen_len: 0,
            logs_query: String::new(),
            logs_rows: Vec::new(),
            logs_collapsed: HashSet::new(),
            logs_zoom_states: Vec::new(),
            logs_expanded: None,
            logs_pinned: None,
            logs_hovered: None,
            permission_rows: Vec::new(),
            permissions_probing: false,
            permissions_job: None,
            permissions_error: None,
            permissions_only_needed: false,
            permissions_tried: false,
            window_picker: None,
            image_pick: None,
            window_picker_seen_open: false,
            program_window_icon: None,
            program_icons: std::collections::HashMap::new(),
            item_icons: ItemIcons::new(),
            program_icon: None,
        };
        if let Some(error) = app.handle.load_error() {
            let message = error.to_string();
            app.problems.lock().error(Path::root(), message);
        }
        if let Some(message) = seed_error {
            app.problems
                .lock()
                .error(Path::root(), format!("Could not seed General: {message}"));
        }
        if let Some(error) = settings_error {
            app.problems
                .lock()
                .error(Path::root(), format!("Settings did not load: {error}"));
        }
        if let Some(error) = prune_error {
            sqyre_ports::diag::note(&format!("could not prune old trash: {error}"));
            app.problems
                .lock()
                .error(Path::root(), format!("Could not prune old trash: {error}"));
        }
        #[cfg(target_os = "android")]
        app.shell_events.install();
        app.sync_panic_key();
        app.push_detection_setting();
        app.sync_settings_problems();
        app.refresh_derived();
        Ok(app)
    }

    fn report(&self, scope: Path, message: impl Into<String>) {
        self.problems.lock().error(scope, message);
    }

    /// Push the settings' panic key to the bridges, but only when it
    /// changed: settings reach runtime objects on change, never per frame.
    fn sync_panic_key(&mut self) {
        let effective = self.settings.runtime.panic_key_effective();
        if self.pushed_panic != Some(effective) {
            self.bridges.panic_key.set(effective);
            self.pushed_panic = Some(effective);
        }
    }

    /// The app's look, built from the persisted appearance preferences:
    /// font sizes clamped at this point of use, the accent colour when
    /// it parses, else the brand palette.
    fn current_theme(&self) -> Theme {
        use sqyre_persist::settings::bounds;
        let ui = &self.settings.ui;
        let palette = match sqyre_domain::parse_hex_color(ui.accent_color.trim()) {
            Some([r, g, b, _]) => Palette::new(sqyre_theme::Color::rgb(r, g, b)),
            None => Palette::brand(),
        };
        let base = bounds::UI_FONT_SIZE.clamp(ui.ui_font_size) as f32;
        let mono = bounds::MONO_FONT_SIZE.clamp(ui.mono_font_size) as f32;
        let density = match ui.density.effective() {
            sqyre_persist::UiDensity::Compact => sqyre_theme::Density::Compact,
            sqyre_persist::UiDensity::Normal => sqyre_theme::Density::Normal,
            sqyre_persist::UiDensity::Spacious => sqyre_theme::Density::Spacious,
        };
        Theme::new(palette, base, mono, density)
    }

    /// Recompute the visible settings sections from the search query
    /// (section label/keywords, or any field's label/help in it).
    fn recompute_settings_sections(&mut self) {
        fn specs(section: SettingsSection) -> &'static [sqyre_domain::FieldSpec] {
            match section {
                SettingsSection::General => {
                    <sqyre_persist::RuntimeSettings as sqyre_domain::Fields>::FIELDS
                }
                SettingsSection::Appearance => {
                    <sqyre_persist::UiSettings as sqyre_domain::Fields>::FIELDS
                }
                SettingsSection::Overlay => {
                    <sqyre_persist::OverlaySettings as sqyre_domain::Fields>::FIELDS
                }
                SettingsSection::Sound => {
                    <sqyre_persist::SoundSettings as sqyre_domain::Fields>::FIELDS
                }
                SettingsSection::Permissions => &[],
                SettingsSection::Data => {
                    <sqyre_persist::DataSettings as sqyre_domain::Fields>::FIELDS
                }
            }
        }
        let query = self.settings_query.clone();
        self.settings_sections = SettingsSection::ALL
            .iter()
            .copied()
            .filter(|section| {
                query.trim().is_empty()
                    || name_matches(&query, section.label())
                    || section.keywords().iter().any(|k| name_matches(&query, k))
                    || specs(*section).iter().any(|spec| {
                        name_matches(&query, spec.label) || name_matches(&query, spec.help)
                    })
                    // "advanced" names every Advanced knob
                    // (lists.md): a section holding one stays,
                    // its advanced panel showing them unwrapped.
                    || (name_matches(&query, "advanced")
                        && specs(*section).iter().any(|spec| spec.advanced))
            })
            .collect();
        if !self.settings_sections.contains(&self.selected_section) {
            if let Some(first) = self.settings_sections.first() {
                self.selected_section = *first;
            }
        }
    }

    /// Keep the settings problems in sync with the stored values:
    /// one problem per unusable row, at its field's walk path,
    /// removed when the value is fixed.
    fn sync_settings_problems(&mut self) {
        fn spec_for(
            section: SettingsSection,
            key: &str,
        ) -> Option<&'static sqyre_domain::FieldSpec> {
            let specs: &'static [sqyre_domain::FieldSpec] = match section {
                SettingsSection::General => {
                    <sqyre_persist::RuntimeSettings as sqyre_domain::Fields>::FIELDS
                }
                SettingsSection::Appearance => {
                    <sqyre_persist::UiSettings as sqyre_domain::Fields>::FIELDS
                }
                SettingsSection::Overlay => {
                    <sqyre_persist::OverlaySettings as sqyre_domain::Fields>::FIELDS
                }
                SettingsSection::Sound => {
                    <sqyre_persist::SoundSettings as sqyre_domain::Fields>::FIELDS
                }
                SettingsSection::Permissions => &[],
                SettingsSection::Data => {
                    <sqyre_persist::DataSettings as sqyre_domain::Fields>::FIELDS
                }
            };
            let _ = key;
            specs.iter().find(|spec| spec.key == key)
        }
        let desired: Vec<(Path, String)> = self
            .settings
            .unusable_rows()
            .iter()
            .filter_map(|row| {
                let (group, key) = row.field.split_once('.')?;
                let section = match group {
                    "runtime" => SettingsSection::General,
                    "ui" => SettingsSection::Appearance,
                    "overlay" => SettingsSection::Overlay,
                    "sound" => SettingsSection::Sound,
                    "data" => SettingsSection::Data,
                    _ => return None,
                };
                let advanced = spec_for(section, key).is_some_and(|spec| spec.advanced);
                let panel = if advanced { "advanced" } else { "basic" };
                // The walk path's field segment is the spec key; for
                // skipped fields (the panic key) it is the field name.
                let field_key: &'static str = spec_for(section, key)
                    .map(|spec| spec.key)
                    .unwrap_or_else(|| match key {
                        "panic_key" => "panic_key",
                        _ => "",
                    });
                if field_key.is_empty() {
                    return None;
                }
                Some((
                    Path::named("page")
                        .child(Segment::Named(panel))
                        .child(Segment::Field(field_key)),
                    row.message.clone(),
                ))
            })
            .collect();
        let mut problems = self.problems.lock();
        for (path, message) in &self.reported_settings {
            if !desired.contains(&(path.clone(), message.clone())) {
                problems.retain_not_at(path);
            }
        }
        for (path, message) in &desired {
            if !self
                .reported_settings
                .iter()
                .any(|(p, m)| p == path && m == message)
            {
                problems.retain_not_at(path);
                problems.error(path.clone(), message.clone());
            }
        }
        self.reported_settings = desired;
    }

    /// The reference field at `segments` (the walk path below its
    /// action: field keys and row indexes) in `fields`: its kind,
    /// its form label and its current wire text, for the picker.
    fn ref_field_at(
        fields: &dyn sqyre_domain::Visit,
        segments: &[Segment],
    ) -> Option<(EntityKind, &'static str, String)> {
        let (first, rest) = segments.split_first()?;
        let Segment::Field(key) = first else {
            return None;
        };
        let mut found: Option<(EntityKind, &'static str, String)> = None;
        fields.visit(&mut |spec, value| {
            if found.is_some() || spec.key != *key {
                return;
            }
            if rest.is_empty() {
                if let FieldRef::Ref(name, kind) = value {
                    found = Some((kind, spec.label, name.to_string()));
                }
                return;
            }
            match value {
                FieldRef::Rows(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        if *i < rows.len() {
                            found = Self::ref_field_at(rows.row(*i), &rest[1..]);
                        }
                    }
                }
                FieldRef::Keyed(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        if *i < rows.len() {
                            found = Self::ref_field_at(rows.row(*i), &rest[1..]);
                        }
                    }
                }
                FieldRef::Nested(inner) => {
                    found = Self::ref_field_at(inner, rest);
                }
                FieldRef::Toggle(Some(inner)) => {
                    found = Self::ref_field_at(inner, rest);
                }
                _ => {}
            }
        });
        found
    }

    /// Write `wire` into the reference field at `segments` in
    /// `fields`. Returns whether the field was found.
    fn set_ref_field(
        fields: &mut dyn sqyre_domain::Visit,
        segments: &[Segment],
        wire: &str,
    ) -> bool {
        let Some((first, rest)) = segments.split_first() else {
            return false;
        };
        let Segment::Field(key) = first else {
            return false;
        };
        let mut done = false;
        fields.visit_mut(&mut |spec, value| {
            if done || spec.key != *key {
                return;
            }
            if rest.is_empty() {
                if let FieldMut::Ref(mut name, _) = value {
                    name.set(wire.to_string());
                    done = true;
                }
                return;
            }
            match value {
                FieldMut::Rows(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        let i = *i;
                        if i < rows.len() {
                            done = Self::set_ref_field(rows.row_mut(i), &rest[1..], wire);
                        }
                    }
                }
                FieldMut::Keyed(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        let i = *i;
                        if i < rows.len() {
                            done = Self::set_ref_field(rows.row_mut(i), &rest[1..], wire);
                        }
                    }
                }
                FieldMut::Nested(inner) => {
                    done = Self::set_ref_field(inner, rest, wire);
                }
                FieldMut::Toggle(toggled) => {
                    if let Some(inner) = toggled.on_mut() {
                        done = Self::set_ref_field(inner, rest, wire);
                    }
                }
                _ => {}
            }
        });
        done
    }

    /// The picker view for the open reference field, when it
    /// still resolves in the selected action's draft (`shell.md`).
    fn ref_picker_view(&mut self) -> Option<view::RefPickerView> {
        use sqyre_ui::ViewCx as _;
        let picker = self.ref_picker.clone()?;
        if Some(picker.action) != self.selected_action {
            self.ref_picker = None;
            return None;
        }
        let resolved = {
            let draft = self.draft.as_ref()?;
            Self::ref_field_at(&draft.value.kind, &picker.segments)
        };
        let (kind, label, current) = resolved?;
        let options = self.cx.ref_options(kind);
        Some(view::RefPickerView {
            label,
            current,
            options,
            path: picker.path,
        })
    }

    /// Show or hide one action's Else branch (`action-tree.md`):
    /// on its draft when it has unsaved edits (they save together),
    /// else as one commit.
    fn set_else_visible(&mut self, id: EntityId<kind::Action>, visible: bool) {
        if self.selected_action == Some(id) {
            if let Some(draft) = self.draft.as_mut() {
                let _changed = if visible {
                    draft.value.enable_else_folder()
                } else {
                    draft.value.disable_else_folder()
                };
                self.recompute_draft_dirty();
                return;
            }
        }
        let library = self.handle.library();
        let Some(target) = library.target::<kind::Action>(id) else {
            return;
        };
        let Some(mut draft) = library.draft::<Action>(target) else {
            return;
        };
        if visible {
            draft.value.enable_else_folder();
        } else {
            draft.value.disable_else_folder();
        }
        if self.commit_ops(vec![Op::update(draft)], &Path::action(id)) {
            self.refresh_derived();
        }
    }

    /// Flip one action's Disabled flag (`action-tree.md`), on its
    /// draft when it has one, else as one commit.
    fn toggle_action_disabled(&mut self, id: EntityId<kind::Action>) {
        if self.selected_action == Some(id) {
            if let Some(draft) = self.draft.as_mut() {
                draft.value.flags.disabled = !draft.value.flags.disabled;
                self.recompute_draft_dirty();
                return;
            }
        }
        let library = self.handle.library();
        let Some(target) = library.target::<kind::Action>(id) else {
            return;
        };
        let Some(mut draft) = library.draft::<Action>(target) else {
            return;
        };
        draft.value.flags.disabled = !draft.value.flags.disabled;
        if self.commit_ops(vec![Op::update(draft)], &Path::action(id)) {
            self.refresh_derived();
        }
    }

    /// Open the key recorder for the field at `path` (its last
    /// segment is the Record button's `record`): the action
    /// form's fields resolve in the action draft, the macro
    /// settings' in the meta draft (`recording-input.md`).
    /// Macro hotkeys suspend while it is open.
    fn open_key_record(&mut self, path: &Path) {
        let segments = path.segments();
        let Some((_, field_path)) = segments.split_last() else {
            return;
        };
        let form_prefix: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];
        let resolved = if let Some(rest) = macro_setting_segments(field_path) {
            self.meta_draft
                .as_ref()
                .and_then(|draft| Self::key_field_at(&draft.value, rest))
                .map(|single| (KeyRecordOrigin::Meta(rest.to_vec()), single))
        } else if let Some(rest) = field_path.strip_prefix(form_prefix) {
            self.draft
                .as_ref()
                .and_then(|draft| Self::key_field_at(&draft.value.kind, rest))
                .map(|single| (KeyRecordOrigin::Action(rest.to_vec()), single))
        } else {
            None
        };
        let Some((origin, single)) = resolved else {
            return;
        };
        self.begin_key_record(origin, single);
    }

    /// Begin waiting on a chord for `origin` (see
    /// `open_key_record`): hotkeys suspend until it settles.
    fn begin_key_record(&mut self, origin: KeyRecordOrigin, single: bool) {
        self.bridges.chords.suspend();
        self.key_record = Some(KeyRecord {
            origin,
            single,
            chord: Vec::new(),
            prev_pressed: self.bridges.chords.pressed_keys(),
        });
    }

    /// Save the open key record into its origin field
    /// (`recording-input.md`): hotkeys stay suspended until the
    /// saved chord is released (`poll_key_record`).
    fn save_key_record(&mut self) {
        let Some(record) = self.key_record.take() else {
            return;
        };
        if record.chord.is_empty() {
            self.bridges.chords.resume();
            return;
        }
        match &record.origin {
            KeyRecordOrigin::Action(segments) => {
                if let Some(draft) = self.draft.as_mut() {
                    if Self::set_key_field(&mut draft.value.kind, segments, &record.chord) {
                        self.recompute_draft_dirty();
                    }
                }
            }
            KeyRecordOrigin::Meta(segments) => {
                if let Some(draft) = self.meta_draft.as_mut() {
                    if Self::set_key_field(&mut draft.value, segments, &record.chord) {
                        self.recompute_meta_dirty();
                    }
                }
            }
        }
        self.record_release = Some(record.chord);
    }

    /// Track the open record's chord from the hook's pressed set
    /// and lift a saved record's suspend once its chord is
    /// released (`recording-input.md`). Runs every frame.
    fn poll_key_record(&mut self) {
        if let Some(record) = &mut self.key_record {
            let pressed = self.bridges.chords.pressed_keys();
            if pressed != record.prev_pressed {
                if !pressed.is_empty() {
                    if record.single {
                        if let Some(newest) = pressed
                            .iter()
                            .find(|key| !record.prev_pressed.contains(key))
                        {
                            record.chord = vec![*newest];
                        }
                    } else {
                        record.chord = pressed.clone();
                    }
                }
                record.prev_pressed = pressed;
            }
        }
        if let Some(saved) = self.record_release.clone() {
            if self.bridges.chords.released(&Chord::new(&saved)) {
                self.record_release = None;
                self.bridges.chords.resume();
            }
        }
    }

    /// Whether the field at `segments` in `fields` is a key field
    /// (`Some(true)` single key, `Some(false)` chord list), for
    /// the recorder's capture mode.
    fn key_field_at(fields: &dyn sqyre_domain::Visit, segments: &[Segment]) -> Option<bool> {
        let (first, rest) = segments.split_first()?;
        let Segment::Field(key) = first else {
            return None;
        };
        let mut found: Option<bool> = None;
        fields.visit(&mut |spec, value| {
            if found.is_some() || spec.key != *key {
                return;
            }
            if rest.is_empty() {
                found = match value {
                    FieldRef::Key(_) | FieldRef::OptionalKey(_) => Some(true),
                    FieldRef::Keys(_) => Some(false),
                    FieldRef::OneOf(chosen) => match chosen.chosen().1 {
                        FieldRef::Key(_) | FieldRef::OptionalKey(_) => Some(true),
                        FieldRef::Keys(_) => Some(false),
                        _ => None,
                    },
                    _ => None,
                };
                return;
            }
            match value {
                FieldRef::Rows(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        if *i < rows.len() {
                            found = Self::key_field_at(rows.row(*i), &rest[1..]);
                        }
                    }
                }
                FieldRef::Keyed(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        if *i < rows.len() {
                            found = Self::key_field_at(rows.row(*i), &rest[1..]);
                        }
                    }
                }
                FieldRef::Nested(inner) => {
                    found = Self::key_field_at(inner, rest);
                }
                FieldRef::Toggle(Some(inner)) => {
                    found = Self::key_field_at(inner, rest);
                }
                FieldRef::OneOf(chosen) => {
                    let _ = chosen;
                }
                _ => {}
            }
        });
        found
    }

    /// Write `chord` into the key field at `segments` in
    /// `fields` (a single-key field takes its first key).
    fn set_key_field(
        fields: &mut dyn sqyre_domain::Visit,
        segments: &[Segment],
        chord: &[sqyre_domain::Key],
    ) -> bool {
        let Some((first, rest)) = segments.split_first() else {
            return false;
        };
        let Segment::Field(key) = first else {
            return false;
        };
        let mut done = false;
        fields.visit_mut(&mut |spec, value| {
            if done || spec.key != *key {
                return;
            }
            if rest.is_empty() {
                match value {
                    FieldMut::Key(slot) => {
                        if let Some(key) = chord.first() {
                            *slot = *key;
                            done = true;
                        }
                    }
                    FieldMut::OptionalKey(slot) => {
                        *slot = chord.first().copied();
                        done = true;
                    }
                    FieldMut::Keys(slots) => {
                        slots.clear();
                        slots.extend_from_slice(chord);
                        done = true;
                    }
                    FieldMut::OneOf(chosen) => {
                        let (_alt_spec, alt) = chosen.chosen_mut();
                        match alt {
                            FieldMut::Key(slot) => {
                                if let Some(key) = chord.first() {
                                    *slot = *key;
                                    done = true;
                                }
                            }
                            FieldMut::OptionalKey(slot) => {
                                *slot = chord.first().copied();
                                done = true;
                            }
                            FieldMut::Keys(slots) => {
                                slots.clear();
                                slots.extend_from_slice(chord);
                                done = true;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
                return;
            }
            match value {
                FieldMut::Rows(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        let i = *i;
                        if i < rows.len() {
                            done = Self::set_key_field(rows.row_mut(i), &rest[1..], chord);
                        }
                    }
                }
                FieldMut::Keyed(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        let i = *i;
                        if i < rows.len() {
                            done = Self::set_key_field(rows.row_mut(i), &rest[1..], chord);
                        }
                    }
                }
                FieldMut::Nested(inner) => {
                    done = Self::set_key_field(inner, rest, chord);
                }
                FieldMut::Toggle(toggled) => {
                    if let Some(inner) = toggled.on_mut() {
                        done = Self::set_key_field(inner, rest, chord);
                    }
                }
                _ => {}
            }
        });
        done
    }

    /// Arm a screen pick for the coord/color field at `path`
    /// (its last segment is the pick button's `pick-screen`),
    /// in the selected action's form (`recording-input.md`):
    /// the grab takes the desktop until the pick finishes.
    /// Macro hotkeys suspend while it is armed.
    fn open_screen_pick(&mut self, path: &Path) {
        let segments = path.segments();
        let Some((_, field_path)) = segments.split_last() else {
            return;
        };
        let form_prefix: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];
        if !field_path.starts_with(form_prefix) {
            return;
        }
        let rest = field_path[form_prefix.len()..].to_vec();
        let target = self
            .draft
            .as_ref()
            .and_then(|draft| Self::coord_target_at(&draft.value.kind, &rest));
        let Some(target) = target else {
            return;
        };
        self.bridges.chords.suspend();
        self.bridges.screen_click.arm(target);
        self.screen_pick = Some(ScreenPick {
            segments: rest,
            path: path.clone(),
        });
    }

    /// A finished screen pick (`recording-input.md`): a point or
    /// area becomes a Temporary-program entity and goes into its
    /// field; a color sample is read at the picked spot, its
    /// failure reported on the asking form. Hotkeys resume.
    fn poll_screen_pick(&mut self) {
        if self.screen_pick.is_none() {
            return;
        }
        let Some(picked) = self.bridges.screen_click.take() else {
            return;
        };
        let Some(pick) = self.screen_pick.take() else {
            return;
        };
        self.bridges.chords.resume();
        use sqyre_bridges::Picked;
        match picked {
            Picked::Cancelled => {}
            Picked::Point { x, y } => {
                if let Some(wire) = self.create_temp_point(x, y) {
                    self.set_picked_coord(&pick, &wire);
                }
            }
            Picked::Area { rect, .. } => {
                if let Some(wire) = self.create_temp_area(rect) {
                    self.set_picked_coord(&pick, &wire);
                }
            }
            Picked::Color { x, y } => match self.sample_color(x, y) {
                Ok(rgb) => self.set_picked_coord(&pick, &rgb.to_string()),
                Err(error) => {
                    self.report(
                        pick.path.clone(),
                        format!("Could not sample the color: {error}"),
                    );
                }
            },
        }
    }

    fn set_picked_coord(&mut self, pick: &ScreenPick, wire: &str) {
        if let Some(draft) = self.draft.as_mut() {
            if Self::set_coord_field(&mut draft.value.kind, &pick.segments, wire) {
                self.recompute_draft_dirty();
            }
        }
    }

    /// The pixel at a picked spot, for a color sample.
    fn sample_color(&self, x: i32, y: i32) -> Result<sqyre_domain::Rgb, String> {
        let rect = sqyre_ports::DesktopRect::new(x, y, 1, 1);
        let capture = self
            .adapters
            .capturer
            .capture(rect, sqyre_ports::Freshness::Fresh)
            .map_err(|error| error.to_string())?;
        capture
            .image
            .pixel(0, 0)
            .map(|[r, g, b]| sqyre_domain::Rgb::new(r, g, b))
            .ok_or_else(|| "the capture came back empty".to_string())
    }

    /// Create the Temporary program's next `RecNNN` point at a
    /// picked spot (monitor-relative, as the recorder's points
    /// are), returning its wire reference.
    fn create_temp_point(&mut self, x: i32, y: i32) -> Option<String> {
        use sqyre_domain::{MonitorSlot, NameKey, ScalarValue};
        let library = self.handle.library().clone();
        let temp_id = library
            .programs()
            .id(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))?;
        let temp_target = library.target::<kind::Program>(temp_id)?;
        let taken: std::collections::HashSet<String> = library
            .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
            .map(|program| {
                program
                    .coordinates
                    .values()
                    .flat_map(|bucket| {
                        bucket
                            .points
                            .entries()
                            .map(|(_, name, _)| name.as_str().to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let name = recorder::next_name(&taken);
        let monitors = self.adapters.monitors.monitors();
        let (index, rel_x, rel_y) = Self::monitor_relative(&monitors, x, y);
        let resolution = self
            .primary_resolution
            .or_else(|| monitors.first().and_then(|m| m.resolution()))
            .unwrap_or(sqyre_domain::Resolution::new(
                std::num::NonZeroU32::new(1920).expect("1920 nonzero"),
                std::num::NonZeroU32::new(1080).expect("1080 nonzero"),
            ));
        let op = Op::create::<sqyre_domain::Point>(
            InProgram {
                program: temp_target,
                at: resolution,
                name: EntityName::<kind::Point>::new(name.clone()),
            },
            sqyre_domain::Point {
                monitor: MonitorSlot::new(
                    std::num::NonZeroU32::new(u32::try_from(index + 1).unwrap_or(1))
                        .expect("monitor index is positive"),
                ),
                x: ScalarValue::Int(i64::from(rel_x)),
                y: ScalarValue::Int(i64::from(rel_y)),
            },
        );
        if self.commit_ops(vec![op], &Path::root()) {
            self.refresh_derived();
            Some(format!("{}~{name}", sqyre_domain::TEMPORARY_PROGRAM))
        } else {
            None
        }
    }

    /// Create the Temporary program's next `RecNNN` search area
    /// over a picked rectangle, returning its wire reference.
    fn create_temp_area(&mut self, rect: sqyre_ports::DesktopRect) -> Option<String> {
        use sqyre_domain::{MonitorSlot, NameKey, ScalarValue};
        let library = self.handle.library().clone();
        let temp_id = library
            .programs()
            .id(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))?;
        let temp_target = library.target::<kind::Program>(temp_id)?;
        let taken: std::collections::HashSet<String> = library
            .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
            .map(|program| {
                program
                    .coordinates
                    .values()
                    .flat_map(|bucket| {
                        bucket
                            .search_areas
                            .entries()
                            .map(|(_, name, _)| name.as_str().to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let name = recorder::next_name(&taken);
        let monitors = self.adapters.monitors.monitors();
        let (index, rel_x, rel_y) = Self::monitor_relative(&monitors, rect.x, rect.y);
        let resolution = self
            .primary_resolution
            .or_else(|| monitors.first().and_then(|m| m.resolution()))
            .unwrap_or(sqyre_domain::Resolution::new(
                std::num::NonZeroU32::new(1920).expect("1920 nonzero"),
                std::num::NonZeroU32::new(1080).expect("1080 nonzero"),
            ));
        let area = sqyre_domain::SearchArea {
            monitor: MonitorSlot::new(
                std::num::NonZeroU32::new(u32::try_from(index + 1).unwrap_or(1))
                    .expect("monitor index is positive"),
            ),
            left_x: ScalarValue::Int(i64::from(rel_x)),
            top_y: ScalarValue::Int(i64::from(rel_y)),
            right_x: ScalarValue::Int(i64::from(rel_x + rect.w)),
            bottom_y: ScalarValue::Int(i64::from(rel_y + rect.h)),
            ..sqyre_domain::SearchArea::default()
        };
        let op = Op::create::<sqyre_domain::SearchArea>(
            InProgram {
                program: temp_target,
                at: resolution,
                name: EntityName::<kind::SearchArea>::new(name.clone()),
            },
            area,
        );
        if self.commit_ops(vec![op], &Path::root()) {
            self.refresh_derived();
            Some(format!("{}~{name}", sqyre_domain::TEMPORARY_PROGRAM))
        } else {
            None
        }
    }

    /// What a pick at `segments` in `fields` would take: a point,
    /// an area or a color, by its field kind.
    fn coord_target_at(
        fields: &dyn sqyre_domain::Visit,
        segments: &[Segment],
    ) -> Option<sqyre_bridges::ClickTarget> {
        use sqyre_bridges::ClickTarget;
        let (first, rest) = segments.split_first()?;
        let Segment::Field(key) = first else {
            return None;
        };
        let mut found: Option<ClickTarget> = None;
        fields.visit(&mut |spec, value| {
            if found.is_some() || spec.key != *key {
                return;
            }
            if rest.is_empty() {
                found = match value {
                    FieldRef::Point(_) => Some(ClickTarget::Point),
                    FieldRef::Area(_) => Some(ClickTarget::Area),
                    FieldRef::Color(_) => Some(ClickTarget::Color),
                    FieldRef::OneOf(chosen) => match chosen.chosen().1 {
                        FieldRef::Point(_) => Some(ClickTarget::Point),
                        FieldRef::Area(_) => Some(ClickTarget::Area),
                        FieldRef::Color(_) => Some(ClickTarget::Color),
                        _ => None,
                    },
                    _ => None,
                };
                return;
            }
            match value {
                FieldRef::Rows(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        if *i < rows.len() {
                            found = Self::coord_target_at(rows.row(*i), &rest[1..]);
                        }
                    }
                }
                FieldRef::Keyed(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        if *i < rows.len() {
                            found = Self::coord_target_at(rows.row(*i), &rest[1..]);
                        }
                    }
                }
                FieldRef::Nested(inner) => {
                    found = Self::coord_target_at(inner, rest);
                }
                FieldRef::Toggle(Some(inner)) => {
                    found = Self::coord_target_at(inner, rest);
                }
                _ => {}
            }
        });
        found
    }

    /// Write `wire` into the coord/color field at `segments`.
    fn set_coord_field(
        fields: &mut dyn sqyre_domain::Visit,
        segments: &[Segment],
        wire: &str,
    ) -> bool {
        let Some((first, rest)) = segments.split_first() else {
            return false;
        };
        let Segment::Field(key) = first else {
            return false;
        };
        let mut done = false;
        fields.visit_mut(&mut |spec, value| {
            if done || spec.key != *key {
                return;
            }
            if rest.is_empty() {
                match value {
                    FieldMut::Point(slot) => {
                        *slot = sqyre_domain::CoordRef::parse(wire);
                        done = true;
                    }
                    FieldMut::Area(slot) => {
                        *slot = sqyre_domain::CoordRef::parse(wire);
                        done = true;
                    }
                    FieldMut::Color(slot) => {
                        *slot = sqyre_domain::ColorSource::parse(wire);
                        done = true;
                    }
                    FieldMut::OneOf(chosen) => {
                        let (_alt_spec, alt) = chosen.chosen_mut();
                        match alt {
                            FieldMut::Point(slot) => {
                                *slot = sqyre_domain::CoordRef::parse(wire);
                                done = true;
                            }
                            FieldMut::Area(slot) => {
                                *slot = sqyre_domain::CoordRef::parse(wire);
                                done = true;
                            }
                            FieldMut::Color(slot) => {
                                *slot = sqyre_domain::ColorSource::parse(wire);
                                done = true;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
                return;
            }
            match value {
                FieldMut::Rows(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        let i = *i;
                        if i < rows.len() {
                            done = Self::set_coord_field(rows.row_mut(i), &rest[1..], wire);
                        }
                    }
                }
                FieldMut::Keyed(rows) => {
                    if let Some(Segment::Index(i)) = rest.first() {
                        let i = *i;
                        if i < rows.len() {
                            done = Self::set_coord_field(rows.row_mut(i), &rest[1..], wire);
                        }
                    }
                }
                FieldMut::Nested(inner) => {
                    done = Self::set_coord_field(inner, rest, wire);
                }
                FieldMut::Toggle(toggled) => {
                    if let Some(inner) = toggled.on_mut() {
                        done = Self::set_coord_field(inner, rest, wire);
                    }
                }
                _ => {}
            }
        });
        done
    }

    /// Tint one item by a filter list (`action-tree.md`): an
    /// exclude it carries wins over an include it carries;
    /// neither is untinted.
    fn tint_for_tags(
        tags: &[sqyre_domain::TagName],
        filters: &[sqyre_domain::TagFilter],
    ) -> TargetTint {
        let has = |filter: &sqyre_domain::TagFilter| {
            !filter.is_blank() && tags.iter().any(|tag| tag == filter.tag())
        };
        if filters.iter().filter(|f| !f.is_include()).any(&has) {
            TargetTint::Exclude
        } else if filters.iter().filter(|f| f.is_include()).any(has) {
            TargetTint::Include
        } else {
            TargetTint::None
        }
    }

    /// Every program item in `library` as a catalog ref with its
    /// tags, for resolving Image Search target sets.
    fn catalog_item_refs(library: &sqyre_persist::Library) -> Vec<sqyre_domain::CatalogItemRef> {
        library
            .programs()
            .entries()
            .flat_map(|(_, program_name, program)| {
                program.items.entries().map(move |(_, item_name, item)| {
                    sqyre_domain::CatalogItemRef {
                        target: sqyre_domain::ItemTarget {
                            item: sqyre_domain::EntityRef {
                                program: program_name.clone(),
                                name: item_name.clone(),
                            },
                            variant: None,
                        },
                        tags: item.tags.clone(),
                    }
                })
            })
            .collect()
    }

    /// One Image Search's tooltip grids (`action-tree.md`): each
    /// tag filter's items, then the set it will search, all in
    /// search order.
    fn image_search_targets(
        search: &sqyre_domain::ImageSearch,
        library: &sqyre_persist::Library,
        icons: &ItemIcons,
    ) -> Arc<[TargetGroup]> {
        let catalog = Self::catalog_item_refs(library);
        let item_of = |target: &sqyre_domain::ItemTarget| {
            let items = &library.program(target.item.program.key())?.items;
            let id = items.id(target.item.name.key())?;
            items.by_id(id).map(|(_, item)| (id, item))
        };
        let cell = |target: ItemRef| {
            let ItemRef::Item(target) = target else {
                return None;
            };
            let found = item_of(&target);
            let variants = found.and_then(|(id, _)| match &target.variant {
                // A target naming one variant searches only that one.
                Some(only) => Some(Arc::from([variant_icon(library, icons, id, only)?])),
                None => icons.get(&id).cloned(),
            });
            Some(TargetCell {
                name: target.item.name.as_str().to_string(),
                tint: Self::tint_for_tags(
                    found.map_or(&[], |(_, item)| item.tags.as_slice()),
                    &search.target_tags,
                ),
                variants: variants.unwrap_or_default(),
            })
        };
        let cells = |targets: Vec<ItemRef>| -> Vec<TargetCell> {
            let infos: Vec<sqyre_domain::ItemSortInfo> = targets
                .into_iter()
                .map(|target| {
                    let item = match &target {
                        ItemRef::Item(found) => item_of(found).map(|(_, item)| item),
                        _ => None,
                    };
                    sqyre_domain::ItemSortInfo::new(target, item)
                })
                .collect();
            sqyre_domain::ordered_item_targets(
                &infos,
                search.sort_by,
                search.sort_then,
                &search.tag_priority,
            )
            .into_iter()
            .filter_map(cell)
            .collect()
        };
        let filters = search.target_tags.iter().filter(|f| !f.is_blank());
        let mut groups: Vec<TargetGroup> = filters
            .map(|filter| {
                let members = catalog.iter().filter(|item| {
                    item.tags.contains(filter.tag())
                        && (!filter.is_include()
                            || sqyre_domain::item_matches_tag_filters(
                                &item.tags,
                                &search.target_tags,
                            ))
                });
                TargetGroup {
                    title: filter.tag().as_str().to_string(),
                    tint: if filter.is_include() {
                        TargetTint::Include
                    } else {
                        TargetTint::Exclude
                    },
                    cells: cells(
                        members
                            .map(|item| ItemRef::Item(item.target.clone()))
                            .collect(),
                    ),
                }
            })
            .collect();
        let searched = cells(sqyre_domain::expand_image_search_targets(
            &search.targets,
            &search.target_tags,
            &catalog,
        ));
        if !searched.is_empty() {
            groups.push(TargetGroup {
                title: "Items".to_string(),
                tint: TargetTint::None,
                cells: searched,
            });
        }
        groups.into()
    }

    /// The selected Image Search action's picked targets'
    /// looks, aligned by index for the form's rows
    /// (`action-tree.md`): from its draft where it has one, else
    /// the saved action. Runs at commits and intent batches.
    fn sync_target_looks(&mut self) {
        let picked: Option<(Vec<sqyre_domain::ItemRef>, Vec<sqyre_domain::TagFilter>)> = {
            let from_action = |action: &Action| match &action.kind {
                ActionKind::ImageSearch(search) => {
                    Some((search.targets.clone(), search.target_tags.clone()))
                }
                _ => None,
            };
            match self
                .draft
                .as_ref()
                .and_then(|draft| from_action(&draft.value))
            {
                Some(found) => Some(found),
                None => {
                    let library = self.handle.library();
                    self.selected_action.and_then(|id| {
                        library
                            .macros()
                            .by_id(self.selected_macro?)
                            .and_then(|(_, macro_)| macro_.root.find_by_id(id))
                            .and_then(from_action)
                    })
                }
            }
        };
        let looks = match picked {
            Some((targets, filters)) => {
                let library = self.handle.library();
                targets
                    .iter()
                    .map(|target| match target {
                        ItemRef::Item(found) => {
                            let program = found.item.program.key();
                            let items = library.program(program).map(|program| &program.items);
                            let id = items.and_then(|items| items.id(found.item.name.key()));
                            let item = id.and_then(|id| items?.by_id(id));
                            let icon = id.and_then(|id| match &found.variant {
                                Some(only) => variant_icon(library, &self.item_icons, id, only),
                                None => item_icon(library, &self.item_icons, id),
                            });
                            TargetLook {
                                tint: Self::tint_for_tags(
                                    item.map_or(&[], |(_, item)| item.tags.as_slice()),
                                    &filters,
                                ),
                                saved_icon: icon
                                    .or_else(|| self.program_icons.get(program).cloned()),
                            }
                        }
                        _ => TargetLook::default(),
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        self.cx.set_target_looks(looks);
    }

    /// Fill every Image Search tree row's tinted target lines
    /// from the saved macro (`action-tree.md`); called wherever
    /// the tree rows are rebuilt.
    fn fill_target_tips(&mut self) {
        let library = self.handle.library().clone();
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        let Some((_, macro_)) = library.macros().by_id(macro_id) else {
            return;
        };
        for row in &mut self.tree_rows {
            if let TreeNode::Action(id) = row.node {
                if let Some(ActionKind::ImageSearch(search)) =
                    macro_.root.find_by_id(id).map(|action| &action.kind)
                {
                    row.targets_tip =
                        Self::image_search_targets(search, &library, &self.item_icons);
                }
            }
        }
    }

    /// Fill every tree row's program icon from the saved macro
    /// (`action-tree.md`): the first program the action
    /// references, or the program a Focus Window's binding
    /// names; called wherever the tree rows are rebuilt, like
    /// [`Self::fill_target_tips`].
    fn fill_program_icons(&mut self) {
        let library = self.handle.library().clone();
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        let Some((_, macro_)) = library.macros().by_id(macro_id) else {
            return;
        };
        for row in &mut self.tree_rows {
            if let TreeNode::Action(id) = row.node {
                if let Some(action) = macro_.root.find_by_id(id) {
                    row.program_icon =
                        Self::action_program_icon(action, &library, &self.program_icons);
                }
            }
        }
    }

    /// The saved icon of the program `action` leads its row with:
    /// its first referenced program's, or — for a Focus Window
    /// not focusing the previous window — the bound program its
    /// process path (and title, when set) names.
    fn action_program_icon(
        action: &Action,
        library: &Library,
        icons: &std::collections::HashMap<NameKey, Arc<[u8]>>,
    ) -> Option<Arc<[u8]>> {
        let key = match &action.kind {
            ActionKind::FocusWindow(focus) if !focus.previous => library
                .programs()
                .entries()
                .find(|(_, _, program)| {
                    let path = program.meta.process_path.trim();
                    !path.is_empty()
                        && path == focus.process_path.trim()
                        && (focus.window_title.trim().is_empty()
                            || program.meta.window_title.trim() == focus.window_title.trim())
                })
                .map(|(_, name, _)| name.key().clone()),
            _ => view::first_referenced_program(action),
        }?;
        icons.get(&key).cloned()
    }

    /// The selected macro's known variable spellings, for
    /// `{variable}`/`@` completion (`fields.md`): declared and
    /// bound names in name order, from the one collection in
    /// domain. Runs at commits and intent batches, never per
    /// frame.
    fn sync_variable_names(&mut self) {
        let names = match self
            .selected_macro
            .and_then(|id| self.handle.library().macros().by_id(id))
        {
            Some((_, macro_)) => {
                let known = sqyre_domain::collect_known_variable_names(macro_);
                let mut names: Vec<String> =
                    known.iter().map(|name| name.as_str().to_string()).collect();
                names.sort_by(|a, b| {
                    sqyre_domain::NameKey::of(a).cmp(&sqyre_domain::NameKey::of(b))
                });
                names
            }
            None => Vec::new(),
        };
        self.cx.set_variable_names(names);
    }

    /// Unknown-variable warnings on the selected macro's action
    /// fields (fields.md: shown on the field, never blocking a
    /// save), synced like the settings problems: the desired set
    /// comes from the selected action's draft where there is one
    /// and from the saved tree elsewhere, diffed against what was
    /// reported. Runs on commits and intent batches, never per
    /// frame.
    fn sync_unknown_variable_warnings(&mut self) {
        let desired: Vec<(Path, String)> = match self.selected_macro {
            None => Vec::new(),
            Some(macro_id) => {
                let library = self.handle.library();
                match library.macros().by_id(macro_id) {
                    None => Vec::new(),
                    Some((_, macro_)) => {
                        let selected_action = self.selected_action;
                        let draft_value = self.draft.as_ref().map(|draft| &draft.value);
                        let mut desired = Vec::new();
                        macro_.root.walk(&mut |action| {
                            let value = if Some(action.id) == selected_action {
                                draft_value.unwrap_or(action)
                            } else {
                                action
                            };
                            let warnings =
                                sqyre_validate::action_unknown_variable_warnings(value, macro_);
                            for warning in warnings {
                                let mut path = Path::action(action.id);
                                for seg in warning.path {
                                    path = path.child(match seg {
                                        WarningSeg::Field(key) => Segment::Field(key),
                                        WarningSeg::Row(index) => Segment::Index(index),
                                    });
                                }
                                desired.push((path, warning.unknown.to_string()));
                            }
                        });
                        desired
                    }
                }
            }
        };
        let mut problems = self.problems.lock();
        for (path, message) in &self.reported_var_warnings {
            if !desired.contains(&(path.clone(), message.clone())) {
                problems.retain_not_at(path);
            }
        }
        for (path, message) in &desired {
            if !self
                .reported_var_warnings
                .iter()
                .any(|(p, m)| p == path && m == message)
            {
                problems.retain_not_at(path);
                problems.warning(path.clone(), message.clone());
            }
        }
        self.reported_var_warnings = desired;
    }

    /// Reload the library from disk (Settings → Data): a fresh handle,
    /// re-seeded, with selection, drafts and caches reset against it.
    /// A file that still does not load keeps the current library.
    fn reload_library(&mut self) {
        let mut handle = LibraryHandle::load(&self.data_dir);
        if let Some(error) = handle.load_error() {
            let message = error.to_string();
            self.report(
                Path::named("page")
                    .child(Segment::Named("basic"))
                    .child(Segment::Field("reload")),
                format!("Library did not load: {message}"),
            );
            return;
        }
        let mut seed_error = seed::seed_general(
            &mut handle,
            &*self.adapters.monitors,
            &mut self.live_filters,
        )
        .err()
        .map(|error| error.to_string());
        if seed_error.is_none() {
            seed_error = seed::ensure_temporary_program(&mut handle, &mut self.live_filters)
                .err()
                .map(|error| error.to_string());
        }
        self.handle = handle;
        self.selected_macro = None;
        self.selected_action = None;
        self.selected_broken = None;
        self.selected_variable = None;
        self.draft = None;
        self.draft_base = None;
        self.draft_dirty = false;
        self.meta_draft = None;
        self.meta_base = None;
        self.meta_dirty = false;
        self.var_draft = None;
        self.var_base = None;
        self.var_dirty = false;
        self.selected_program = None;
        self.selected_broken_program = None;
        self.selected_data = None;
        self.data_draft = None;
        self.data_base = None;
        self.data_dirty = false;
        self.selected_variant = None;
        self.renaming_variant = None;
        self.pending_delete = None;
        self.logs_action = None;
        self.logs_open = false;
        self.logs_for = None;
        self.chooser_queue.clear();
        self.chooser_rows.clear();
        self.palette_open = false;
        self.window_picker = None;
        self.window_picker_seen_open = false;
        self.program_window_icon = None;
        self.program_icon = None;
        self.yaml_source = None;
        if let Some(message) = seed_error {
            self.problems
                .lock()
                .error(Path::root(), format!("Could not seed General: {message}"));
        }
        self.refresh_derived();
    }

    /// Save the settings when they settled: after an applied intent
    /// batch, only when they differ from the last save — and once per
    /// distinct value, so a failing save is reported once, not per frame.
    fn save_settings_if_changed(&mut self) {
        if self.settings_blocked
            || self.settings == self.settings_saved
            || self.settings == self.settings_attempted
        {
            return;
        }
        self.settings_attempted = self.settings.clone();
        match self.settings.save(&self.data_dir) {
            Ok(()) => {
                self.settings_saved = self.settings.clone();
                self.push_detection_setting();
                self.overlay_dirty = true;
            }
            Err(error) => self.report(Path::root(), format!("Failed to save settings: {error}")),
        }
    }

    /// Adopt an overlay button's run (launched from the kit
    /// snapshot on a background thread) as the app's running run:
    /// the mark, the palette's mutating-command gate and the
    /// result drain then treat it like any foreground launch.
    fn adopt_overlay_run(&mut self) {
        if self.running.is_some() {
            return;
        }
        let Some(active) = self.shell_events.active() else {
            return;
        };
        if !active.overlay {
            return;
        }
        self.running = Some(active.job);
        self.running_macro_id = self.handle.library().macros().id(active.name.key());
        self.running_macro = Some(active.name);
        self.sync_overlay_running_mark();
        self.rebuild_palette();
    }

    /// Apply the tray menu's picks queued since the last frame
    /// (runs while the window is hidden in the tray, so Focus and
    /// Quit land there too): Focus shows and focuses, the Hide
    /// toggle flips, Quit asks the shell to close — never by
    /// showing the window first.
    fn poll_tray(&mut self) {
        let Some(tray) = self.tray.clone() else {
            return;
        };
        for command in tray.poll() {
            match command {
                TrayCommand::Focus => self.set_tray_visible(true),
                TrayCommand::ToggleHidden => self.set_tray_visible(self.tray_hidden),
                TrayCommand::Quit => {
                    sqyre_ports::diag::set_process_exiting();
                    sqyre_ports::diag::event_log("SQYRE_TRAY", &[("quit", "yes")]);
                    self.cx.request_quit();
                }
            }
        }
    }

    /// Show or hide the main window in the tray and record it, so
    /// the tray's check mark agrees however the window was hidden.
    /// Showing asks the shell to focus the window it remaps.
    fn set_tray_visible(&mut self, visible: bool) {
        self.tray_hidden = !visible;
        self.cx.set_tray_hidden(self.tray_hidden);
        if let Some(tray) = &self.tray {
            tray.set_hidden(self.tray_hidden);
        }
        if visible {
            self.cx.request_focus();
        }
        sqyre_ports::diag::event_log(
            "SQYRE_TRAY",
            &[("visible", if visible { "yes" } else { "no" })],
        );
    }

    fn poll_jobs(&mut self) {
        let Some(id) = self.running else {
            return;
        };
        if !self.jobs.is_done(id) {
            return;
        }
        let result = self.jobs.drain::<Result<(), RunError>>(id);
        self.shell_events.clear_active(id);
        self.running = None;
        self.running_macro = None;
        self.sync_overlay_running_mark();
        let scope = self
            .running_macro_id
            .map(Path::macro_)
            .unwrap_or_else(Path::root);
        self.running_macro_id = None;
        // The palette's mutating commands return when the run ends.
        self.rebuild_palette();
        match result {
            Some(Ok(())) => {}
            Some(Err(error)) => self.report(scope, error.to_string()),
            None => self.report(scope, "the run result was lost"),
        }
    }

    fn ensure_draft(&mut self) {
        let Some(action_id) = self.selected_action else {
            self.draft = None;
            self.draft_base = None;
            self.draft_dirty = false;
            return;
        };
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == action_id)
        {
            return;
        }
        let library = self.handle.library();
        let Some(target) = library.target::<kind::Action>(action_id) else {
            self.draft = None;
            self.draft_base = None;
            self.draft_dirty = false;
            self.selected_action = None;
            return;
        };
        match library.draft::<Action>(target) {
            Some(draft) => {
                self.draft_base = Some(draft.value.clone());
                self.draft = Some(draft);
                self.recompute_draft_dirty();
            }
            None => {
                self.draft = None;
                self.draft_base = None;
                self.draft_dirty = false;
                self.selected_action = None;
            }
        }
    }

    /// Whether the draft's wire bytes differ from its base's, so a
    /// case-only rename counts as a change. Cached and recomputed when
    /// the draft changes (`Edited`), never encoded per frame.
    fn recompute_draft_dirty(&mut self) {
        self.draft_dirty = match (&self.draft, &self.draft_base) {
            (Some(draft), Some(base)) => wire_bytes(&draft.value) != wire_bytes(base),
            _ => false,
        };
    }

    fn ensure_meta_draft(&mut self) {
        let Some(macro_id) = self.selected_macro else {
            self.meta_draft = None;
            self.meta_base = None;
            self.meta_dirty = false;
            return;
        };
        if self
            .meta_draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == macro_id)
        {
            return;
        }
        let library = self.handle.library();
        let Some(target) = library.target::<kind::Macro>(macro_id) else {
            self.meta_draft = None;
            self.meta_base = None;
            self.meta_dirty = false;
            return;
        };
        match library.draft::<MacroMeta>(target) {
            Some(draft) => {
                self.meta_base = Some(draft.value.clone());
                self.meta_draft = Some(draft);
                self.recompute_meta_dirty();
            }
            None => {
                self.meta_draft = None;
                self.meta_base = None;
                self.meta_dirty = false;
            }
        }
    }

    /// The meta draft's dirty measure, over wire bytes like the action's.
    fn recompute_meta_dirty(&mut self) {
        self.meta_dirty = match (&self.meta_draft, &self.meta_base) {
            (Some(draft), Some(base)) => {
                serde_yaml::to_string(&draft.value).unwrap_or_default()
                    != serde_yaml::to_string(base).unwrap_or_default()
            }
            _ => false,
        };
    }

    fn ensure_var_draft(&mut self) {
        let Some(variable_id) = self.selected_variable else {
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
            return;
        };
        if self
            .var_draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == variable_id)
        {
            return;
        }
        let library = self.handle.library();
        let Some(target) = library.target::<kind::Variable>(variable_id) else {
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
            return;
        };
        match library.draft::<sqyre_domain::VariableDecl>(target) {
            Some(draft) => {
                self.var_base = Some(draft.value.clone());
                self.var_draft = Some(draft);
                self.recompute_var_dirty();
            }
            None => {
                self.var_draft = None;
                self.var_base = None;
                self.var_dirty = false;
            }
        }
    }

    fn recompute_var_dirty(&mut self) {
        self.var_dirty = match (&self.var_draft, &self.var_base) {
            (Some(draft), Some(base)) => {
                serde_yaml::to_string(&draft.value).unwrap_or_default()
                    != serde_yaml::to_string(base).unwrap_or_default()
            }
            _ => false,
        };
    }

    fn save_var(&mut self) {
        let Some(variable_id) = self.selected_variable else {
            return;
        };
        if !self.var_dirty {
            return;
        }
        // The Number-start check is this draft's own gate: an unusable
        // start keeps the draft for fixing (the walk shows the row's
        // problem; saving elsewhere would not rewrite it either way).
        if let Some(draft) = &self.var_draft {
            if !sqyre_validate::number_variable_start_ok(&draft.value) {
                let name = self
                    .variable_rows
                    .iter()
                    .find(|row| row.id == variable_id)
                    .map(|row| EntityName::<kind::Variable>::new(row.name.clone()))
                    .unwrap_or_else(|| EntityName::new(""));
                self.report(
                    variable_path(variable_id),
                    sqyre_validate::ValidateError::NumberVariableStart { name }.to_string(),
                );
                return;
            }
        }
        let Some(draft) = self.var_draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = variable_path(variable_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.problems.lock().retain_not_at(&scope);
                self.var_base = None;
                self.refresh_derived();
                self.ensure_var_draft();
            }
            false => {
                let library = self.handle.library();
                if let Some(target) = library.target::<kind::Variable>(variable_id) {
                    if let Some(mut fresh) = library.draft::<sqyre_domain::VariableDecl>(target) {
                        self.var_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.var_draft = Some(fresh);
                        self.recompute_var_dirty();
                    }
                }
            }
        }
    }

    /// Load the YAML Builder's text for the current selection when it
    /// changed (a loaded macro's document, a broken macro as written,
    /// or a blank document to import).
    /// What the Data Editor draft should hold: the selected
    /// program's meta on the Programs tab, else the selected entity.
    fn desired_data(&self) -> Option<DataDesired> {
        match self.data_tab {
            DataTab::Programs => self.selected_program.map(DataDesired::Program),
            _ => self
                .selected_data
                .filter(|sel| sel.tab() == self.data_tab)
                .map(DataDesired::Entity),
        }
    }

    /// Open the draft the selection needs, rebuilding it when the
    /// selection (or tab) moved to another entity. The rename text
    /// syncs to the entity's name on every rebuild.
    fn ensure_data_draft(&mut self) {
        let Some(desired) = self.desired_data() else {
            self.data_draft = None;
            self.data_base = None;
            self.data_dirty = false;
            return;
        };
        if self
            .data_draft
            .as_ref()
            .is_some_and(|draft| draft_matches(draft, &desired))
        {
            return;
        }
        let library = self.handle.library().clone();
        let built = build_data_draft(&library, &desired);
        match built {
            Some((draft, base, name)) => {
                self.data_draft = Some(draft);
                self.data_base = Some(base);
                self.data_rename_text = name;
                self.recompute_data_dirty();
            }
            None => {
                self.data_draft = None;
                self.data_base = None;
                self.data_dirty = false;
                if matches!(desired, DataDesired::Entity(_)) {
                    self.selected_data = None;
                }
            }
        }
    }

    /// Whether the data draft's wire bytes differ from its base's.
    fn recompute_data_dirty(&mut self) {
        self.data_dirty = match (&self.data_draft, &self.data_base) {
            (Some(DataDraft::Program(d)), Some(DataBase::Program(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::Item(d)), Some(DataBase::Item(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::Point(d)), Some(DataBase::Point(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::SearchArea(d)), Some(DataBase::SearchArea(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::Mask(d)), Some(DataBase::Mask(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::Atlas(d)), Some(DataBase::Atlas(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::OverlayButton(d)), Some(DataBase::OverlayButton(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b.as_ref())
            }
            _ => false,
        };
    }

    /// Save the data draft as one `Update` commit (I1), restoring the
    /// edits onto a fresh draft when the commit is refused.
    fn save_data(&mut self) {
        if !self.data_dirty {
            return;
        }
        let Some(draft) = self.data_draft.take() else {
            return;
        };
        let (ops, scope, edited) = match draft {
            DataDraft::Program(d) => {
                let id = d.target().id();
                let edited = DataBase::Program(d.value.clone());
                let prev_path = match &self.data_base {
                    Some(DataBase::Program(base)) => base.process_path.clone(),
                    _ => String::new(),
                };
                // The icon the picked window handed over rides
                // the binding's save in the same commit; a new
                // binding with no icon drops the stale one.
                let icon_op = self.program_icon_op(d.target(), &d.value, &prev_path);
                let mut ops = vec![Op::update(d)];
                if let Some(icon_op) = icon_op {
                    ops.push(icon_op);
                }
                (ops, program_path(id), edited)
            }
            DataDraft::Item(d) => {
                let scope = self.data_scope();
                let edited = DataBase::Item(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::Point(d) => {
                let scope = self.data_scope();
                let edited = DataBase::Point(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::SearchArea(d) => {
                let scope = self.data_scope();
                let edited = DataBase::SearchArea(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::Mask(d) => {
                let scope = self.data_scope();
                let edited = DataBase::Mask(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::Atlas(d) => {
                let scope = self.data_scope();
                let edited = DataBase::Atlas(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::OverlayButton(d) => {
                let scope = self.data_scope();
                let edited = DataBase::OverlayButton(Box::new(d.value.clone()));
                (vec![Op::update(*d)], scope, edited)
            }
        };
        match self.commit_ops(ops, &scope) {
            true => {
                self.problems.lock().retain_not_at(&scope);
                self.data_base = None;
                // The saved value moved: file-derived state (the
                // saved process icon's gate included) re-derives
                // on the next frame.
                self.data_derived_for = None;
                self.refresh_derived();
                self.ensure_data_draft();
            }
            false => self.restore_data_draft(edited),
        }
    }

    /// The path the data draft is commanded and reported at.
    fn data_scope(&self) -> Path {
        match (self.selected_program, self.selected_data) {
            (Some(program), Some(selection)) => selection.path(program),
            (Some(program), None) => program_path(program),
            _ => Path::root(),
        }
    }

    /// The process-icon change a program save carries beside its
    /// binding (`data-editor-forms.md`): the icon a listed or
    /// picked window handed over for exactly this binding, encoded
    /// as the program's icon file; a binding changed to a path with
    /// no icon drops the stale file; an unchanged binding, or a
    /// cleared one, leaves the file alone. An icon that will not
    /// encode is noted and skipped — the binding still saves.
    fn program_icon_op(
        &self,
        target: sqyre_persist::Target<kind::Program>,
        meta: &ProgramMeta,
        prev_path: &str,
    ) -> Option<Op> {
        let path = meta.process_path.trim();
        if path.is_empty() {
            return None;
        }
        if let Some((window_path, window_title, Some(icon))) = &self.program_window_icon {
            if window_path == &meta.process_path && window_title == &meta.window_title {
                return match process_icon_png(icon) {
                    Some(png) => Some(Op::set_program_icon(
                        target,
                        Some(ProgramIconImage::png(png)),
                    )),
                    None => {
                        sqyre_ports::diag::note(
                            "could not encode a program's process icon; its binding saved without one",
                        );
                        None
                    }
                };
            }
        }
        (prev_path.trim() != path).then(|| Op::set_program_icon(target, None))
    }

    /// Put refused edits back onto a fresh draft over the unchanged
    /// library value (the action/meta drafts' pattern).
    fn restore_data_draft(&mut self, edited: DataBase) {
        let library = self.handle.library().clone();
        let restored = match edited {
            DataBase::Program(value) => self
                .selected_program
                .and_then(|id| library.target::<kind::Program>(id))
                .and_then(|target| library.draft::<ProgramMeta>(target))
                .map(|mut fresh| {
                    let base = DataBase::Program(fresh.value.clone());
                    fresh.value = value;
                    (DataDraft::Program(fresh), base)
                }),
            DataBase::Item(value) => match self.selected_data {
                Some(DataSelection::Item(id)) => library
                    .target::<kind::Item>(id)
                    .and_then(|target| library.draft::<Item>(target))
                    .map(|mut fresh| {
                        let base = DataBase::Item(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::Item(fresh), base)
                    }),
                _ => None,
            },
            DataBase::Point(value) => match self.selected_data {
                Some(DataSelection::Point(id)) => library
                    .target::<kind::Point>(id)
                    .and_then(|target| library.draft::<Point>(target))
                    .map(|mut fresh| {
                        let base = DataBase::Point(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::Point(fresh), base)
                    }),
                _ => None,
            },
            DataBase::SearchArea(value) => match self.selected_data {
                Some(DataSelection::SearchArea(id)) => library
                    .target::<kind::SearchArea>(id)
                    .and_then(|target| library.draft::<SearchArea>(target))
                    .map(|mut fresh| {
                        let base = DataBase::SearchArea(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::SearchArea(fresh), base)
                    }),
                _ => None,
            },
            DataBase::Mask(value) => match self.selected_data {
                Some(DataSelection::Mask(id)) => library
                    .target::<kind::Mask>(id)
                    .and_then(|target| library.draft::<Mask>(target))
                    .map(|mut fresh| {
                        let base = DataBase::Mask(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::Mask(fresh), base)
                    }),
                _ => None,
            },
            DataBase::Atlas(value) => match self.selected_data {
                Some(DataSelection::Atlas(id)) => library
                    .target::<kind::Atlas>(id)
                    .and_then(|target| library.draft::<Atlas>(target))
                    .map(|mut fresh| {
                        let base = DataBase::Atlas(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::Atlas(fresh), base)
                    }),
                _ => None,
            },
            DataBase::OverlayButton(value) => match self.selected_data {
                Some(DataSelection::OverlayButton(id)) => library
                    .target::<kind::OverlayButton>(id)
                    .and_then(|target| library.draft::<OverlayButton>(target))
                    .map(|mut fresh| {
                        let base = DataBase::OverlayButton(Box::new(fresh.value.clone()));
                        fresh.value = *value;
                        (DataDraft::OverlayButton(Box::new(fresh)), base)
                    }),
                _ => None,
            },
        };
        if let Some((draft, base)) = restored {
            self.data_draft = Some(draft);
            self.data_base = Some(base);
            self.recompute_data_dirty();
        }
    }

    fn ensure_yaml_loaded(&mut self) {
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
                .handle
                .library()
                .macros()
                .by_id(*id)
                .map(|(name, macro_)| {
                    sqyre_serialize::encode_macro_document(name, macro_).unwrap_or_default()
                })
                .unwrap_or_default(),
            Some(YamlSource::Broken(name)) => self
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
    fn apply_yaml(&mut self) {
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
                self.report(scope, format!("YAML: {error}"));
                return;
            }
        };
        if let Err(error) = sqyre_validate::validate_macro(&decoded) {
            self.report(scope, format!("YAML: {error}"));
            return;
        }
        let source_name: Option<EntityName<kind::Macro>> = match &source {
            Some(YamlSource::Loaded(id)) => self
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
                if let Some(holder) = self.handle.library().macro_holding(decoded_name.key()) {
                    if matches!(source, Some(YamlSource::Loaded(_))) {
                        let pending = PendingRename::Yaml {
                            source: source_name.clone(),
                            decoded_name: decoded_name.clone(),
                            decoded: Box::new(decoded),
                        };
                        self.request_replace(pending, scope);
                        return;
                    }
                    self.report(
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

    /// Whether global hooks can feed a recording.
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    fn has_hooks(&self) -> bool {
        false
    }

    /// Whether global hooks can feed a recording.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn has_hooks(&self) -> bool {
        self.hooks.is_some()
    }

    /// Start the OS hooks over the bridges: macro hotkeys, the panic
    /// key and every recorder read keys from them. A hook that does
    /// not start, or ends early, is a problem on the status bar.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn with_hooks(mut self) -> Self {
        // Fired macro chords queue here for the frame to drain
        // (direct fires launch, shared chords open the chooser).
        let fired_queue = self.fired_queue.clone();
        let chords = self.bridges.chords.clone();
        let key_jobs = self.jobs.clone();
        let end_jobs = self.jobs.clone();
        let problems = Arc::clone(&self.problems);
        let started = sqyre_hotkeys::OsHooks::start(
            self.bridges.clone(),
            Arc::new(move |fired| {
                // Other keys leave the UI asleep: most are typed
                // into some other window.
                let wakes = !fired.macros.is_empty() || chords.is_suspended();
                fired_queue.lock().extend(fired.macros);
                if wakes {
                    key_jobs.wake();
                }
            }),
            Arc::new(move |error| {
                report_hooks_error(&problems, &error);
                end_jobs.wake();
            }),
        );
        match started {
            Ok(hooks) => {
                sqyre_ports::diag::note("hooks: global key watch started");
                self.hooks = Some(hooks);
            }
            Err(error) => report_hooks_error(&self.problems, &error),
        }
        self
    }

    /// Absolute desktop pixels to the monitor-relative point the
    /// catalog stores, on the monitor holding it (else the nearest,
    /// clamped inside): the one conversion recorder points and
    /// screen picks share.
    fn monitor_relative(monitors: &[sqyre_ports::Monitor], x: i32, y: i32) -> (usize, i32, i32) {
        let (index, rect) = monitors
            .iter()
            .enumerate()
            .map(|(i, m)| (i, m.rect))
            .find(|(_, r)| x >= r.x && x < r.x + r.w.max(1) && y >= r.y && y < r.y + r.h.max(1))
            .unwrap_or_else(|| {
                monitors
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (i, m.rect))
                    .min_by_key(|(_, r)| {
                        let dx = (x - r.x).max(r.x + r.w - x).max(0);
                        let dy = (y - r.y).max(r.y + r.h - y).max(0);
                        dx.abs() + dy.abs()
                    })
                    .unwrap_or((0, sqyre_ports::DesktopRect::new(0, 0, 1920, 1080)))
            });
        let rel_x = (x - rect.x).clamp(0, rect.w.max(1) - 1);
        let rel_y = (y - rect.y).clamp(0, rect.h.max(1) - 1);
        (index, rel_x, rel_y)
    }

    /// A finished recording becomes actions (and their Temporary
    /// points) inserted at the selected place, as one commit.
    fn insert_recorded(
        &mut self,
        started: std::time::Instant,
        events: &[sqyre_bridges::RecordEvent],
    ) {
        use sqyre_domain::{MonitorSlot, NameKey, ScalarValue};
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        let thresholds = recorder::Thresholds {
            wait_ms: i64::from(self.settings.runtime.record_wait_threshold_ms),
            move_min_px: self.settings.runtime.record_move_min_distance,
            tap_max_ms: i64::from(self.settings.runtime.record_tap_max_ms),
        };
        let library = self.handle.library().clone();
        let used_names: HashSet<String> = library
            .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
            .map(|program| {
                program
                    .coordinates
                    .values()
                    .flat_map(|bucket| {
                        bucket
                            .points
                            .entries()
                            .map(|(_, name, _)| name.as_str().to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (actions, points) =
            recorder::events_to_actions(events, started, &thresholds, &used_names);
        if actions.is_empty() {
            return;
        }
        let root = library
            .macros()
            .by_id(macro_id)
            .map(|(_, macro_)| macro_.root.clone())
            .expect("selected macro");
        let (list, base_slot) = self.insert_place(&root);
        // Created actions get fresh identities when the commit applies
        // them, so later inserts cannot slot After an earlier insert;
        // they slot Before the sibling that already followed the place.
        let rest_slot = match base_slot {
            sqyre_domain::InsertSlot::After(sibling) => sqyre_domain::InsertSlot::Before(sibling),
            other => other,
        };
        let mut slot = base_slot;
        let mut ops: Vec<Op> = Vec::new();
        if !points.is_empty() {
            let Some(temp_target) = library
                .programs()
                .id(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
                .and_then(|id| library.target::<kind::Program>(id))
            else {
                self.report(
                    Path::macro_(macro_id),
                    "The Temporary program is missing, so the recording was not inserted",
                );
                return;
            };
            let monitors = self.adapters.monitors.monitors();
            let resolution = self
                .primary_resolution
                .or_else(|| monitors.first().and_then(|m| m.resolution()))
                .unwrap_or(sqyre_domain::Resolution::new(
                    std::num::NonZeroU32::new(1920).expect("1920 nonzero"),
                    std::num::NonZeroU32::new(1080).expect("1080 nonzero"),
                ));
            for point in &points {
                let (index, rel_x, rel_y) = Self::monitor_relative(&monitors, point.x, point.y);
                ops.push(Op::create::<sqyre_domain::Point>(
                    sqyre_persist::InProgram {
                        program: temp_target,
                        at: resolution,
                        name: EntityName::<kind::Point>::new(point.name.clone()),
                    },
                    sqyre_domain::Point {
                        monitor: MonitorSlot::new(
                            std::num::NonZeroU32::new(u32::try_from(index + 1).unwrap_or(1))
                                .expect("monitor index is positive"),
                        ),
                        x: ScalarValue::Int(i64::from(rel_x)),
                        y: ScalarValue::Int(i64::from(rel_y)),
                    },
                ));
            }
        }
        for action in &actions {
            ops.push(Op::create::<Action>(
                sqyre_persist::InTree { parent: list, slot },
                action.clone(),
            ));
            slot = rest_slot;
        }
        let scope = Path::macro_(macro_id);
        if self.commit_ops(ops, &scope) {
            self.refresh_derived();
            self.selected_action = Some(actions[0].id);
        }
    }

    /// The AI Builder's prompt: the description, the action table,
    /// the catalog's entities, and the document shape to return.
    fn build_ai_prompt(&self) -> String {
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
        let library = self.handle.library();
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
    fn import_ai(&mut self) {
        let (decoded_name, decoded) = match sqyre_serialize::decode_macro_document(&self.ai_import)
        {
            Ok(decoded) => decoded,
            Err(error) => {
                self.report(Path::root(), format!("AI import: {error}"));
                return;
            }
        };
        if let Err(error) = sqyre_validate::validate_macro(&decoded) {
            self.report(Path::root(), format!("AI import: {error}"));
            return;
        }
        let before: HashSet<EntityId<kind::Macro>> =
            self.macro_names.iter().map(|(id, _, _, _)| *id).collect();
        let op = Op::replace_macro_document(None, decoded_name, decoded);
        if self.commit_ops(vec![op], &Path::root()) {
            self.ai_import.clear();
            self.refresh_derived();
            if let Some((id, _, _, _)) = self
                .macro_names
                .iter()
                .find(|(id, _, _, _)| !before.contains(id))
            {
                self.selected_macro = Some(*id);
                self.selected_broken = None;
                self.selected_action = None;
                self.macro_view = MacroCenterKind::Tree;
            }
        }
    }

    fn save_meta(&mut self) {
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        if !self.meta_dirty {
            return;
        }
        // No whole-macro validation gate here: a macro may be unrunnable
        // for reasons outside its meta (its actions), and persist keeps
        // that as its check, not a refused commit. The meta fields are
        // bounded widgets; preview refuses what is truly refused.
        let Some(draft) = self.meta_draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = Path::macro_(macro_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.problems.lock().retain_not_at(&scope);
                self.meta_base = None;
                self.refresh_derived();
                self.ensure_meta_draft();
            }
            false => {
                let library = self.handle.library();
                if let Some(target) = library.target::<kind::Macro>(macro_id) {
                    if let Some(mut fresh) = library.draft::<MacroMeta>(target) {
                        self.meta_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.meta_draft = Some(fresh);
                        self.recompute_meta_dirty();
                    }
                }
            }
        }
    }

    /// Rebuild every derived cache from the library. Called on a
    /// commit (and once at load), never per frame.
    fn refresh_derived(&mut self) {
        self.overlay_dirty = true;
        self.recomputes += 1;
        let library = self.handle.library().clone();
        self.macro_names = library
            .macros()
            .entries()
            .map(|(id, name, macro_)| {
                (
                    id,
                    name.as_str().to_string(),
                    matches!(library.runnable(id), Some(Ok(_))),
                    macro_.meta.tags.clone(),
                )
            })
            .collect();
        if self
            .selected_broken
            .as_ref()
            .is_some_and(|name| !library.broken_macros().iter().any(|b| b.name() == name))
        {
            self.selected_broken = None;
        }
        if self.selected_broken.is_none()
            && !self
                .macro_names
                .iter()
                .any(|(id, _, _, _)| Some(*id) == self.selected_macro)
        {
            self.selected_macro = self.macro_names.first().map(|(id, _, _, _)| *id);
            self.selected_action = None;
            self.draft = None;
            self.draft_base = None;
            self.draft_dirty = false;
        }
        if let Some(id) = self.selected_macro {
            if let Some((name, _)) = library.macros().by_id(id) {
                self.rename_text = name.as_str().to_string();
            }
        }
        // The saved program icons freshen first: the macro rows'
        // group icons and the tree rows' program icons below read
        // this refresh's map, not the last one's.
        self.program_icons = load_program_icons(&library, &self.data_dir);
        self.item_icons = load_item_icons(&library, &self.data_dir);
        self.recompute_macro_rows();
        self.tree_rows = self
            .selected_macro
            .and_then(|id| library.macros().by_id(id))
            .map(|(_, macro_)| view::build_tree_rows(&macro_.root))
            .unwrap_or_default();
        self.fill_target_tips();
        self.fill_program_icons();
        if let Some(action_id) = self.selected_action {
            let current = self
                .selected_macro
                .and_then(|id| library.macros().by_id(id))
                .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned());
            match current {
                None => {
                    self.selected_action = None;
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
                }
                Some(current) => {
                    // The action changed under an open draft (another
                    // commit, undo, a reload): rebase the draft onto the
                    // new base, keeping the user's edits, and say so once.
                    if self.draft.is_some()
                        && self
                            .draft_base
                            .as_ref()
                            .is_some_and(|base| base != &current)
                    {
                        self.draft_base = Some(current);
                        self.recompute_draft_dirty();
                        self.problems.lock().warning(
                            Path::action(action_id),
                            "This action changed elsewhere; your edits still apply on top of the new version",
                        );
                    }
                }
            }
        }
        // The meta draft rebases like the action draft when its base moved.
        if self.meta_draft.is_some() {
            if let Some(current) = self
                .selected_macro
                .and_then(|id| library.macros().by_id(id))
                .map(|(_, macro_)| macro_.meta.clone())
            {
                if self.meta_base.as_ref().is_some_and(|base| base != &current) {
                    let macro_path = Path::macro_(
                        self.meta_draft
                            .as_ref()
                            .expect("draft checked above")
                            .target()
                            .id(),
                    );
                    self.meta_base = Some(current);
                    self.recompute_meta_dirty();
                    self.problems.lock().warning(
                        macro_path,
                        "This macro's settings changed elsewhere; your edits still apply on top of the new version",
                    );
                }
            } else {
                self.meta_draft = None;
                self.meta_base = None;
                self.meta_dirty = false;
            }
        }
        // Declared-variable rows for the selected macro, with the
        // Number-start problem marked per row.
        self.variable_rows = self
            .selected_macro
            .and_then(|id| library.macros().by_id(id))
            .map(|(_, macro_)| {
                macro_
                    .variable_decls
                    .entries()
                    .map(|(id, name, decl)| VariableRow {
                        id,
                        name: name.as_str().to_string(),
                        kind_label: decl.type_.label().to_string(),
                        problem: !sqyre_validate::number_variable_start_ok(decl),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if self
            .selected_variable
            .is_some_and(|id| !self.variable_rows.iter().any(|row| row.id == id))
        {
            self.selected_variable = None;
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
        }
        self.builtin_rows = sqyre_domain::builtin_variable_catalog(self.monitor_count)
            .into_iter()
            .map(|info| (info.name.as_str().to_string(), info.description))
            .collect();
        // The variable draft rebases like the others when its base moved.
        if self.var_draft.is_some() {
            let current = self.selected_variable.and_then(|id| {
                self.selected_macro
                    .and_then(|mid| library.macros().by_id(mid))
                    .and_then(|(_, macro_)| macro_.variable_decls.by_id(id))
                    .map(|(_, decl)| decl.clone())
            });
            match current {
                Some(current) if self.var_base.as_ref().is_some_and(|base| base != &current) => {
                    let scope = variable_path(self.selected_variable.expect("draft checked above"));
                    self.var_base = Some(current);
                    self.recompute_var_dirty();
                    self.problems.lock().warning(
                        scope,
                        "This variable changed elsewhere; your edits still apply on top of the new version",
                    );
                }
                None => {
                    self.var_draft = None;
                    self.var_base = None;
                    self.var_dirty = false;
                }
                _ => {}
            }
        }
        // The Data Editor's caches: program names, the selected
        // program and entity, the active bucket, and the rows. The
        // data draft rebases like the others when its base moved.
        self.program_names = library
            .programs()
            .entries()
            .map(|(id, name, _)| (id, name.as_str().to_string()))
            .collect();
        if self
            .selected_broken_program
            .as_ref()
            .is_some_and(|name| !library.broken_programs().iter().any(|b| b.name() == name))
        {
            self.selected_broken_program = None;
        }
        if self.selected_broken_program.is_none()
            && !self
                .program_names
                .iter()
                .any(|(id, _)| Some(*id) == self.selected_program)
        {
            self.selected_program = self.program_names.first().map(|(id, _)| *id);
            self.selected_data = None;
            self.data_draft = None;
            self.data_base = None;
            self.data_dirty = false;
        }
        self.data_bucket = self
            .selected_program
            .and_then(|id| library.programs().by_id(id))
            .map(|(_, program)| program)
            .and_then(|program| active_bucket(program, self.primary_resolution));
        if let (Some(program_id), Some(selection)) = (self.selected_program, self.selected_data) {
            let (_, program) = library
                .programs()
                .by_id(program_id)
                .expect("selected program held above");
            if !selection_exists(program, selection) {
                self.selected_data = None;
                self.data_draft = None;
                self.data_base = None;
                self.data_dirty = false;
            }
        }
        if self.data_draft.is_some() {
            let current = self
                .desired_data()
                .and_then(|desired| build_data_draft(&library, &desired))
                .map(|(_, base, _)| base);
            match current {
                Some(current) if self.data_base.as_ref().is_some_and(|base| base != &current) => {
                    let scope = self.data_scope();
                    let noun = match &current {
                        DataBase::Program(_) => "program",
                        DataBase::Item(_) => "item",
                        DataBase::Point(_) => "point",
                        DataBase::SearchArea(_) => "search area",
                        DataBase::Mask(_) => "mask",
                        DataBase::Atlas(_) => "atlas",
                        DataBase::OverlayButton(_) => "overlay button",
                    };
                    self.data_base = Some(current);
                    self.recompute_data_dirty();
                    self.problems.lock().warning(
                        scope,
                        format!(
                            "This {noun} changed elsewhere; your edits still apply on top of the new version"
                        ),
                    );
                }
                None => {
                    self.data_draft = None;
                    self.data_base = None;
                    self.data_dirty = false;
                }
                _ => {}
            }
        }
        // The rename text follows the selected program/entity's
        // name (synced here so a rename commit lands it spelled as
        // saved; typing alone never refreshes).
        if let Some(desired) = self.desired_data() {
            if let Some((_, _, name)) = build_data_draft(&library, &desired) {
                self.data_rename_text = name.clone();
                if matches!(
                    desired,
                    DataDesired::Entity(DataSelection::OverlayButton(_))
                ) {
                    self.overlay_current_macro = name;
                }
            }
        }
        self.recompute_program_rows();
        self.recompute_data_rows();

        self.live_filters = collect_live_filters(&library);
        self.lookup = Arc::new(LibraryLookup::new(library.clone()));
        self.catalog = Arc::new(LibraryCatalog::new(library.clone(), self.data_dir.clone()));
        let program_icons = self.program_icons.clone();
        let options = Arc::new(build_ref_options(
            &library,
            &program_icons,
            &self.item_icons,
        ));
        let geometries = Arc::new(build_coord_geometries(
            &library,
            &self.data_dir,
            self.primary_resolution,
        ));
        self.cx = FrameCx::with_geometries_and_program_icons(
            self.services.clone(),
            self.problems.clone(),
            options,
            geometries,
            program_icons,
        );
        self.cx.set_panels(
            self.settings.ui.left_panel_open,
            self.settings.ui.right_panel_open,
        );
        self.sync_variable_names();
        self.sync_target_looks();
        // The hotkey chords follow the macros' hotkeys (the
        // chooser's groups are formed from them), and the palette
        // rebuilds from the committed library.
        let bindings: Vec<ChordBinding> = library
            .macros()
            .entries()
            .filter_map(|(_, name, macro_)| {
                let chord = Chord::new(&macro_.meta.hotkey);
                (!chord.is_empty()).then(|| ChordBinding {
                    macro_: name.clone(),
                    chord,
                    trigger: macro_.meta.hotkey_trigger,
                })
            })
            .collect();
        self.bridges.chords.set_bindings(bindings);
        self.rebuild_palette();
        if self.logs_action.is_some_and(|action_id| {
            !library
                .macros()
                .iter()
                .any(|(_, macro_)| macro_.root.find_by_id(action_id).is_some())
        }) {
            self.logs_action = None;
            self.logs_open = false;
            self.logs_for = None;
        }
        self.sync_unknown_variable_warnings();
        self.refresh_problem_flags();
        self.derive_data_images();
        // The Android kit snapshot follows the same rebuild: a
        // commit (or reload) replaces it wholesale, a frame never
        // touches it.
        let kit = self.build_kit();
        let lookup = Arc::clone(&self.lookup);
        let settings = self.settings.clone();
        self.shell_events.refresh(kit, lookup, settings);
    }

    /// Recompute the tree and list problem flags when the problems
    /// generation moved (I17: a problem marks its path, every tree
    /// ancestor and its entity's list row). Gated on the generation,
    /// so a frame without a problems change computes nothing.
    fn refresh_problem_flags(&mut self) {
        let (gen, scopes) = {
            let problems = self.problems.lock();
            (
                problems.generation(),
                problems
                    .iter()
                    .map(|p| p.scope.clone())
                    .collect::<HashSet<Path>>(),
            )
        };
        if gen == self.problem_gen {
            return;
        }
        self.problem_gen = gen;
        for row in &mut self.macro_rows {
            if let MacroListRow::Macro { id, problem, .. } = row {
                *problem = scopes.contains(&Path::macro_(*id));
            }
        }
        for row in &mut self.program_rows {
            if let ProgramListRow::Loaded { id, problem, .. } = row {
                // At the program or below it (its running-program
                // row included): the list row carries the mark (I17).
                let base = program_path(*id);
                *problem = scopes
                    .iter()
                    .any(|scope| scope.segments().starts_with(base.segments()));
            }
        }
        for row in &mut self.data_rows {
            row.problem = scopes.contains(&row.path);
        }
        fn rollup(
            rows: &mut [sqyre_ui::TreeRow],
            scopes: &HashSet<Path>,
            pos: &mut usize,
            depth: usize,
        ) -> bool {
            let mut any = false;
            while *pos < rows.len() && rows[*pos].depth == depth {
                let index = *pos;
                *pos += 1;
                let own = scopes.contains(&Path::action(rows[index].node.owner()));
                let below = if *pos < rows.len() && rows[*pos].depth > depth {
                    rollup(rows, scopes, pos, rows[*pos].depth)
                } else {
                    false
                };
                rows[index].problem = own || below;
                any |= own || below;
            }
            any
        }
        if !self.tree_rows.is_empty() {
            let mut pos = 0;
            let depth = self.tree_rows[0].depth;
            rollup(&mut self.tree_rows, &scopes, &mut pos, depth);
        }
    }

    /// Preview and commit `ops` as one step, reporting any refusal or
    /// save failure as a problem at `scope`. Returns whether the
    /// commit landed; callers refresh their derived caches on `true`.
    fn commit_ops(&mut self, ops: Vec<Op>, scope: &Path) -> bool {
        let Some(writer) = self.handle.writer() else {
            self.problems.lock().error(
                scope.clone(),
                "the library did not load, so nothing was saved",
            );
            return false;
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.live_filters,
        };
        let checked = match writer.preview(ops, &live) {
            Ok(checked) => checked,
            Err(error) => {
                self.problems.lock().error(scope.clone(), error.to_string());
                return false;
            }
        };
        match checked.commit(live) {
            Ok(_) => true,
            Err(error) => {
                self.problems.lock().error(scope.clone(), error.to_string());
                false
            }
        }
    }

    fn validate_draft_value(&self, value: &Action) -> Result<(), ValidateError> {
        let macro_ = self
            .selected_macro
            .and_then(|id| self.handle.library().macros().by_id(id))
            .map(|(_, macro_)| macro_);
        sqyre_validate::validate_action_tree_persist(value, macro_)
    }

    fn save_draft(&mut self) {
        let Some(action_id) = self.selected_action else {
            return;
        };
        if !self.draft_dirty {
            return;
        }
        // Ordinary validation failures keep the draft for fixing.
        if let Some(draft) = &self.draft {
            if let Err(error) = self.validate_draft_value(&draft.value) {
                self.report(Path::action(action_id), error.to_string());
                return;
            }
        }
        let Some(draft) = self.draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = Path::action(action_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.problems.lock().retain_not_at(&scope);
                self.draft_base = None;
                self.refresh_derived();
                self.ensure_draft();
            }
            false => {
                // Restore the edits onto a fresh draft over the
                // unchanged library value.
                let library = self.handle.library();
                if let Some(target) = library.target::<kind::Action>(action_id) {
                    if let Some(mut fresh) = library.draft::<Action>(target) {
                        self.draft_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.draft = Some(fresh);
                        self.recompute_draft_dirty();
                    }
                }
            }
        }
    }

    fn launch_selected(&mut self) {
        let Some(id) = self.selected_macro else {
            return;
        };
        let Some(name) = self
            .handle
            .library()
            .macros()
            .by_id(id)
            .map(|(name, _)| name.clone())
        else {
            return;
        };
        self.launch_named(&name, Launch::Toolbar);
    }

    /// A run kit over the current library snapshot and settings:
    /// every foreground launch and every Android kit snapshot
    /// builds one the same way.
    fn build_kit(&self) -> RunKit {
        RunKit::new(
            self.settings.runtime.run_options(),
            build_run_services(
                &self.adapters,
                &self.bridges,
                &self.shared,
                &self.prompt_service,
                &self.data_dir,
                self.overlay.detection(),
            ),
            self.lookup.clone(),
            self.catalog.clone(),
        )
    }

    /// The one way a run starts, from every origin (toolbar,
    /// hotkey, chooser pick): one `RunKit`, one error for a macro
    /// that cannot run. The running mark follows the run, never
    /// the list selection (S8). An overlay button launches through
    /// the kit snapshot instead (a background thread cannot hold
    /// `&mut self`), then the next frame adopts its job as the
    /// running run.
    fn launch_named(&mut self, name: &EntityName<kind::Macro>, origin: Launch) {
        let id = self.handle.library().macros().id(name.key());
        let scope = id.map(Path::macro_).unwrap_or_else(Path::root);
        if self.running.is_some() || self.shell_events.is_running() {
            self.report(scope, format!("{} is already running", name.as_str()));
            return;
        }
        let Some(id) = id else {
            self.report(scope, format!("{} is not in the library", name.as_str()));
            return;
        };
        self.bridges.stop.lower();
        let kit = self.build_kit();
        let job_name = name.clone();
        let job = self.jobs.spawn(move || kit.launch(origin, &job_name));
        self.shell_events.note_active(name.clone(), job);
        self.running = Some(job);
        self.running_macro = Some(name.clone());
        self.running_macro_id = Some(id);
        self.sync_overlay_running_mark();
        // The palette leaves out every mutating command while a
        // macro runs (shell.md), so its entries rebuild here.
        self.rebuild_palette();
    }

    /// Rebuild the palette's entries from the library and the
    /// run state (page-shell): on a commit, at launch and when a
    /// run ends — never per frame.
    fn rebuild_palette(&mut self) {
        let library = self.handle.library().clone();
        let running = self.running.is_some();
        let mut entries: Vec<PaletteEntry> = Vec::new();
        let mut push = |label: String, hint: &str, icon: ButtonIcon, action: PaletteAction| {
            entries.push(PaletteEntry {
                label,
                hint: hint.to_string(),
                icon,
                saved_icon: None,
                action,
                jump: false,
            });
        };
        for page in PageKind::LANDED {
            push(
                format!("Open {}", page.label()),
                "Go to",
                page.icon(),
                PaletteAction::Page(*page),
            );
        }
        for tab in DataTab::ALL {
            push(
                format!("Open {}", tab.label()),
                "Go to",
                tab.icon(),
                PaletteAction::DataTab(*tab),
            );
        }
        for view in [
            MacroCenterKind::Variables,
            MacroCenterKind::AiBuilder,
            MacroCenterKind::YamlBuilder,
        ] {
            push(
                format!("Open {}", view.label()),
                "Go to",
                view.icon(),
                PaletteAction::MacroView(view),
            );
        }
        if !running {
            push(
                "New Macro".into(),
                "New",
                ButtonIcon::Glyph(glyph::PLUS),
                PaletteAction::NewMacro,
            );
            push(
                "New Program".into(),
                "New",
                ButtonIcon::Glyph(glyph::PLUS),
                PaletteAction::NewProgram,
            );
            for tab in DataTab::ALL {
                if let Some(kind) = tab.entity_kind() {
                    push(
                        format!("New {}", kind.spec().title),
                        "New",
                        ButtonIcon::Glyph(glyph::PLUS),
                        PaletteAction::NewEntity(*tab),
                    );
                }
            }
            if self.selected_macro.is_some() {
                push(
                    "Add Action".into(),
                    "Action",
                    ButtonIcon::Glyph(glyph::PLUS),
                    PaletteAction::OpenAddAction,
                );
                for meta in sqyre_domain::action_type_table() {
                    push(
                        format!("Add {}", meta.label),
                        "Action",
                        ButtonIcon::Painted(ActionIconSpec::for_type(meta.action_type)),
                        PaletteAction::AddAction(meta.action_type),
                    );
                }
            }
        }
        let temporary = sqyre_domain::NameKey::of(sqyre_domain::TEMPORARY_PROGRAM);
        for (id, name, _) in library.macros().entries() {
            entries.push(PaletteEntry {
                label: name.as_str().to_string(),
                hint: "Macro".into(),
                icon: ButtonIcon::Glyph(glyph::PLAY),
                saved_icon: None,
                action: PaletteAction::Macro(id),
                jump: true,
            });
        }
        for (program_id, program_name, program) in library.programs().entries() {
            if *program_name.key() == temporary {
                continue;
            }
            let program_icon = self.program_icons.get(program_name.key()).cloned();
            entries.push(PaletteEntry {
                label: program_name.as_str().to_string(),
                hint: "Program".into(),
                icon: DataTab::Programs.icon(),
                saved_icon: program_icon.clone(),
                action: PaletteAction::Program(program_id),
                jump: true,
            });
            let mut entity = |tab: DataTab, selection: DataSelection| {
                let icon = match selection {
                    DataSelection::Item(id) => item_icon(&library, &self.item_icons, id),
                    _ => None,
                };
                entries.push(PaletteEntry {
                    label: selection_name(&library, selection).unwrap_or_default(),
                    hint: format!(
                        "{} · {}",
                        tab.entity_kind()
                            .map(|kind| kind.spec().title)
                            .unwrap_or_default(),
                        program_name.as_str()
                    ),
                    icon: tab.icon(),
                    saved_icon: icon.or_else(|| program_icon.clone()),
                    action: PaletteAction::DataEntity(selection.path(program_id)),
                    jump: true,
                });
            };
            for (id, _, _) in program.items.entries() {
                entity(DataTab::Items, DataSelection::Item(id));
            }
            if let Some(bucket) = active_bucket(program, self.primary_resolution)
                .and_then(|resolution| program.coordinates.get(&resolution))
            {
                for (id, _, _) in bucket.points.entries() {
                    entity(DataTab::Points, DataSelection::Point(id));
                }
                for (id, _, _) in bucket.search_areas.entries() {
                    entity(DataTab::SearchAreas, DataSelection::SearchArea(id));
                }
            }
            for (id, _, _) in program.masks.entries() {
                entity(DataTab::Masks, DataSelection::Mask(id));
            }
            for (id, _, _) in program.atlases.entries() {
                entity(DataTab::Atlases, DataSelection::Atlas(id));
            }
            for (id, _, _) in program.overlay_buttons.entries() {
                entity(DataTab::OverlayButtons, DataSelection::OverlayButton(id));
            }
        }
        self.palette_entries = entries;
        self.recompute_palette_rows();
    }

    /// Filter the palette's entries by its query (every list's
    /// filter) and list them A–Z by label, ranking nothing; with
    /// no query, commands only (shell.md, lists.md).
    fn recompute_palette_rows(&mut self) {
        let query = self.palette_query.clone();
        let mut filtered: Vec<usize> = self
            .palette_entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                if query.trim().is_empty() {
                    // No query: commands only (shell.md).
                    !entry.jump
                } else {
                    name_matches(&query, &entry.label) || name_matches(&query, &entry.hint)
                }
            })
            .map(|(index, _)| index)
            .collect();
        filtered.sort_by(|&a, &b| {
            self.palette_entries[a]
                .label
                .to_lowercase()
                .cmp(&self.palette_entries[b].label.to_lowercase())
                .then_with(|| {
                    self.palette_entries[a]
                        .label
                        .cmp(&self.palette_entries[b].label)
                })
        });
        self.palette_row_views = filtered
            .iter()
            .map(|&index| {
                let entry = &self.palette_entries[index];
                PaletteRowView {
                    label: entry.label.clone(),
                    hint: entry.hint.clone(),
                    icon: entry.icon.clone(),
                    saved_icon: entry.saved_icon.clone(),
                }
            })
            .collect();
        self.palette_filtered = filtered;
        if self.palette_selected >= self.palette_row_views.len() {
            self.palette_selected = self.palette_row_views.len().saturating_sub(1);
        }
    }

    /// Pick the palette row at display `index`: close the palette
    /// and run its action through the same paths as the toolbar
    /// tab, search-row New and the tree's Add Action button.
    fn apply_palette_pick(&mut self, index: usize) {
        let Some(&entry_index) = self.palette_filtered.get(index) else {
            return;
        };
        let Some(entry) = self.palette_entries.get(entry_index) else {
            return;
        };
        let action = entry.action.clone();
        self.palette_open = false;
        self.palette_query.clear();
        self.palette_selected = 0;
        self.recompute_palette_rows();
        match action {
            PaletteAction::Page(page) => self.select(&page.path()),
            PaletteAction::DataTab(tab) => {
                self.show_page(PageKind::Data);
                self.select(&tab.path());
            }
            PaletteAction::MacroView(view) => {
                self.show_page(PageKind::Macros);
                self.select(&view.path());
            }
            PaletteAction::NewMacro => {
                self.show_page(PageKind::Macros);
                self.run_command(&Path::root(), Command::New);
            }
            PaletteAction::NewProgram => {
                self.show_page(PageKind::Data);
                self.run_command(&Path::root(), Command::New);
            }
            PaletteAction::NewEntity(tab) => {
                self.show_page(PageKind::Data);
                self.data_tab = tab;
                self.run_command(&Path::root().child(Segment::Named("center")), Command::New);
            }
            PaletteAction::OpenAddAction => {
                self.show_page(PageKind::Macros);
                self.macro_view = MacroCenterKind::Tree;
                if self.selected_macro.is_some() && self.running.is_none() {
                    self.tree_popup = Some(TreePopup::AddAction);
                }
            }
            PaletteAction::AddAction(action_type) => {
                self.show_page(PageKind::Macros);
                if self.running.is_none() {
                    self.insert_action(action_type);
                }
            }
            PaletteAction::Macro(id) => {
                self.show_page(PageKind::Macros);
                self.select(&Path::macro_(id));
            }
            PaletteAction::Program(id) => {
                self.show_page(PageKind::Data);
                self.select(&program_path(id));
            }
            PaletteAction::DataEntity(path) => {
                self.show_page(PageKind::Data);
                self.select(&path);
            }
        }
    }

    /// Drain the hook thread's fired macros into the chooser
    /// queue and settle what can launch now (page-shell): a
    /// direct fire and a chord firing one macro launch at once;
    /// a chord's several wait for the chooser. While a macro
    /// runs the queue waits (`poll_jobs` settles it after).
    fn drain_fired(&mut self) {
        let fired = std::mem::take(&mut *self.fired_queue.lock());
        for name in fired {
            if !self.chooser_queue.contains(&name) {
                self.chooser_queue.push(name);
            }
        }
        if self.running.is_none() && !self.chooser_queue.is_empty() {
            let pending = partition_pending(&self.chooser_queue, self.handle.library().macros());
            let mut launch: Vec<EntityName<kind::Macro>> = pending.direct;
            for group in &pending.groups {
                if group.macros.len() == 1 {
                    launch.push(group.macros[0].clone());
                }
            }
            for name in launch {
                self.chooser_queue.retain(|queued| queued != &name);
                self.launch_named(&name, Launch::Hotkey);
                if self.running.is_some() {
                    break;
                }
            }
        }
        self.sync_chooser_rows();
    }

    /// The chooser's display rows from the queue: one group per
    /// chord and trigger, direct fires under no header.
    fn sync_chooser_rows(&mut self) {
        if self.chooser_queue.is_empty() {
            self.chooser_rows.clear();
            return;
        }
        let pending = partition_pending(&self.chooser_queue, self.handle.library().macros());
        let mut rows = Vec::new();
        for group in &pending.groups {
            let trigger = match group.trigger {
                sqyre_domain::HotkeyTrigger::Press => "on press",
                sqyre_domain::HotkeyTrigger::Release => "on release",
            };
            rows.push(ChooserRow::Header(format!("{} ({trigger})", group.chord)));
            for name in &group.macros {
                rows.push(ChooserRow::Macro(name.as_str().to_string()));
            }
        }
        for name in &pending.direct {
            rows.push(ChooserRow::Macro(name.as_str().to_string()));
        }
        self.chooser_rows = rows;
    }

    /// Keep the answer drafts matched to the prompt a run is
    /// blocked on: a new prompt (its id moves) resets them and
    /// derives its picker options from the library snapshot.
    fn sync_prompt(&mut self) {
        match self.prompt_service.pending() {
            Some(pending) if self.prompt_seen_id != Some(pending.id) => {
                self.prompt_questions =
                    build_prompt_questions(&pending.questions, self.handle.library());
                let count = pending.questions.len();
                self.prompt_answers = vec![String::new(); count];
                self.prompt_cells = vec![CellSelection::default(); count];
                self.prompt_seen_id = Some(pending.id);
                self.prompt_focus_pending = true;
            }
            Some(_) => {}
            None => {
                self.prompt_seen_id = None;
                self.prompt_questions.clear();
                self.prompt_answers.clear();
                self.prompt_cells.clear();
            }
        }
    }

    /// Answer the pending prompt with the surface's drafts
    /// (its Confirm): the waiting run writes each answer.
    fn confirm_prompt(&mut self) {
        if let Some(pending) = self.prompt_service.pending() {
            self.prompt_service
                .answer(pending.id, self.prompt_answers.clone());
        }
    }

    /// Keep the Logs window following its action's entries:
    /// closed when its window closed or its action went away;
    /// its section defaults reset when the action changes or
    /// the log shrinks (only Start and the latest attempt open).
    fn sync_logs(&mut self) {
        let Some(action_id) = self.logs_action else {
            return;
        };
        if !self.logs_open {
            self.logs_action = None;
            self.logs_for = None;
            self.logs_rows.clear();
            return;
        }
        let entries = self.shared.log.entries_for(action_id);
        if self.logs_for != Some(action_id) || entries.len() < self.logs_seen_len {
            let sections = log_section_count(&entries);
            self.logs_collapsed = (0..sections)
                .filter(|index| *index != 0 && *index + 1 != sections)
                .collect();
            self.logs_for = Some(action_id);
            self.logs_expanded = None;
            self.logs_pinned = None;
            self.logs_hovered = None;
            self.logs_title = self
                .handle
                .library()
                .macros()
                .iter()
                .find_map(|(_, macro_)| {
                    macro_
                        .root
                        .find_by_id(action_id)
                        .map(|action| action.display_name())
                })
                .unwrap_or_else(|| "Action log".to_string());
        }
        self.logs_seen_len = entries.len();
        self.logs_rows = build_log_rows(
            &entries,
            &self.logs_query,
            &self.logs_collapsed,
            self.logs_pinned,
            self.logs_hovered.or(self.logs_pinned),
        );
        let images = self
            .logs_rows
            .iter()
            .filter(|row| {
                matches!(
                    row,
                    LogDisplayRow::Image { .. } | LogDisplayRow::Item { .. }
                )
            })
            .count();
        self.logs_zoom_states
            .resize_with(images, ImageViewState::default);
    }

    /// Poll a finished permissions probe job into its rows.
    fn poll_permissions(&mut self) {
        let Some(id) = self.permissions_job else {
            return;
        };
        if !self.jobs.is_done(id) {
            return;
        }
        self.permissions_job = None;
        self.permissions_probing = false;
        match self
            .jobs
            .drain::<Result<Vec<sqyre_probe::PermissionRow>, sqyre_probe::ProbeError>>(id)
        {
            Some(Ok(rows)) => {
                self.permission_rows = rows;
                self.permissions_error = None;
            }
            Some(Err(error)) => {
                self.permissions_error = Some(error.to_string());
            }
            None => {
                self.permissions_error = Some("the permissions probe result was lost".into());
            }
        }
    }

    /// Start a probe off the UI thread (Jobs is the only way the
    /// UI starts background work), unless one is already running.
    /// The first visit probes on its own; Refresh re-probes.
    fn maybe_start_permissions_probe(&mut self) {
        if self.permissions_probing {
            return;
        }
        self.permissions_tried = true;
        self.permissions_probing = true;
        self.permissions_error = None;
        let job = self.jobs.spawn(sqyre_probe::probe_permissions);
        self.permissions_job = Some(job);
    }

    /// Drop the window picker when the form it opened from is no
    /// longer showing (another page, tab or program): leaving
    /// closes its surfaces (`surfaces.md`).
    fn sync_window_picker(&mut self) {
        let valid = self.page == PageKind::Data
            && self.data_tab == DataTab::Programs
            && self
                .window_picker
                .as_ref()
                .is_some_and(|picker| Some(picker.program) == self.selected_program)
            && matches!(&self.data_draft, Some(DataDraft::Program(draft)) if Some(draft.target().id()) == self.selected_program);
        if !valid {
            self.window_picker = None;
            self.window_picker_seen_open = false;
        }
    }

    /// Open the window picker for `program`'s row: list windows
    /// off the UI thread through Jobs, like the permissions
    /// probe. Reopening the open picker keeps its list and query.
    fn open_window_picker(&mut self, program: EntityId<kind::Program>) {
        if self.page != PageKind::Data
            || self.data_tab != DataTab::Programs
            || self.selected_program != Some(program)
        {
            return;
        }
        if self
            .window_picker
            .as_ref()
            .is_some_and(|picker| picker.program == program)
        {
            return;
        }
        let focuser = self.adapters.windows.clone();
        let job = self.jobs.spawn(move || focuser.list());
        self.window_picker = Some(WindowPicker {
            program,
            query: String::new(),
            windows: Vec::new(),
            rows: Vec::new(),
            job: Some(job),
            loading: true,
            error: None,
        });
        self.window_picker_seen_open = false;
    }

    /// Poll a finished window-list job into the picker, and from
    /// a window matching the draft binding, its OS icon.
    fn poll_window_picker(&mut self) {
        let (program, result) = {
            let Some(picker) = self.window_picker.as_mut() else {
                return;
            };
            let Some(job) = picker.job else {
                return;
            };
            if !self.jobs.is_done(job) {
                return;
            }
            picker.job = None;
            picker.loading = false;
            let result = self.jobs.drain::<Result<Vec<WindowInfo>, FocusError>>(job);
            let program = picker.program;
            match &result {
                Some(Ok(windows)) => {
                    picker.windows = windows.clone();
                    picker.error = None;
                }
                Some(Err(error)) => {
                    picker.error = Some(error.to_string());
                }
                None => {
                    picker.error = Some("the window list result was lost".into());
                }
            }
            (program, result)
        };
        match result {
            Some(Ok(windows)) => {
                self.recompute_window_rows();
                if let Some(DataDraft::Program(draft)) = &self.data_draft {
                    if draft.target().id() == program && !draft.value.process_path.trim().is_empty()
                    {
                        let binding = sqyre_ports::WindowBinding {
                            process_path: draft.value.process_path.clone(),
                            window_title: draft.value.window_title.clone(),
                        };
                        if let Some(window) = binding.pick(&windows) {
                            self.program_window_icon = Some((
                                draft.value.process_path.clone(),
                                draft.value.window_title.clone(),
                                window.icon.clone(),
                            ));
                        }
                    }
                }
                self.sync_program_icon();
            }
            Some(Err(error)) => {
                self.problems.lock().error(
                    running_program_path(program),
                    format!("Could not list windows: {error}"),
                );
            }
            None => {
                self.problems.lock().error(
                    running_program_path(program),
                    "Could not list windows: the window list result was lost",
                );
            }
        }
    }

    /// Rebuild the picker's display rows: the focuser's windows
    /// in their own order (`lists.md`), filtered by the query as
    /// every list filter matches (case-folding subsequence of
    /// title, process name or path), the bound window current.
    fn recompute_window_rows(&mut self) {
        let Some(picker) = self.window_picker.as_mut() else {
            return;
        };
        let binding = match &self.data_draft {
            Some(DataDraft::Program(draft)) => Some(sqyre_ports::WindowBinding {
                process_path: draft.value.process_path.clone(),
                window_title: draft.value.window_title.clone(),
            }),
            _ => None,
        };
        let bound = binding.as_ref().is_some_and(|binding| {
            !binding.process_path.trim().is_empty() || !binding.window_title.trim().is_empty()
        });
        let query = picker.query.clone();
        picker.rows = picker
            .windows
            .iter()
            .enumerate()
            .filter(|(_, window)| {
                query.trim().is_empty()
                    || name_matches(&query, &window.title)
                    || name_matches(&query, &window.process_name)
                    || name_matches(&query, &window.process_path)
            })
            .map(|(index, window)| WindowPickerRow {
                label: window.label(),
                window: index,
                icon: window.icon.clone(),
                current: bound
                    && binding
                        .as_ref()
                        .is_some_and(|binding| binding.matches(window)),
            })
            .collect();
    }

    /// Pick window `index`: write its binding into the program
    /// draft (the existing `ProgramMeta` draft path — Save still
    /// commits it as one `Update`), remember its icon, and close
    /// the picker. On Android the window's path is its package.
    fn apply_window_pick(&mut self, index: usize) {
        let Some(window) = self
            .window_picker
            .as_ref()
            .and_then(|picker| picker.windows.get(index).cloned())
        else {
            return;
        };
        let Some(picker) = self.window_picker.take() else {
            return;
        };
        self.window_picker_seen_open = false;
        let program = picker.program;
        if self.selected_program != Some(program) {
            return;
        }
        if let Some(DataDraft::Program(draft)) = &mut self.data_draft {
            if draft.target().id() != program {
                return;
            }
            draft.value.process_path = window.process_key().to_string();
            draft.value.window_title = window.title.clone();
            self.program_window_icon = Some((
                draft.value.process_path.clone(),
                draft.value.window_title.clone(),
                window.icon.clone(),
            ));
        }
        self.recompute_data_dirty();
        self.sync_program_icon();
        self.problems
            .lock()
            .retain_not_at(&running_program_path(program));
    }

    /// The row's eraser: empty the draft binding (unsaved until
    /// Save, like every draft edit), and drop its icon.
    fn clear_running_program(&mut self) {
        if let Some(DataDraft::Program(draft)) = &mut self.data_draft {
            draft.value.process_path.clear();
            draft.value.window_title.clear();
        }
        self.program_window_icon = None;
        self.recompute_data_dirty();
        self.sync_program_icon();
        if let Some(program) = self.selected_program {
            self.problems
                .lock()
                .retain_not_at(&running_program_path(program));
        }
    }

    /// The row's folder: open the draft's process path (on
    /// Android, the package's App info screen) through the
    /// revealer service. Success clears any earlier failure at
    /// the row; failure is a problem there, never silence.
    fn reveal_program_folder(&mut self) {
        let Some(program) = self.selected_program else {
            return;
        };
        let path = match &self.data_draft {
            Some(DataDraft::Program(draft)) if draft.target().id() == program => {
                draft.value.process_path.trim().to_string()
            }
            _ => return,
        };
        if path.is_empty() {
            return;
        }
        let row_path = running_program_path(program);
        match self.adapters.revealer.reveal(std::path::Path::new(&path)) {
            Ok(()) => {
                self.problems.lock().retain_not_at(&row_path);
            }
            Err(error) => {
                self.problems
                    .lock()
                    .error(row_path, format!("Could not open folder: {error}"));
            }
        }
    }

    /// The item form's pick: a new variant's image, picked off the
    /// UI thread (the `FilePicker` blocks, so it rides a Job like
    /// the window list, never a frame).
    fn start_variant_pick(&mut self) {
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
    fn start_mask_pick(&mut self) {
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
        let picker = self.adapters.picker.clone();
        let request = FilePickRequest {
            title: title.to_string(),
            start_dir: None,
            filter: FileFilter::Images,
        };
        let job = self
            .jobs
            .spawn(move || -> Result<Option<PickedImage>, ImagePickError> {
                match picker.pick_file(&request)? {
                    PickOutcome::Cancelled => Ok(None),
                    PickOutcome::Picked(path) => Ok(Some(picked_image_as_png(&path)?)),
                }
            });
        self.image_pick = Some(PendingImagePick { target, job });
    }

    /// Forget a pick whose asking form is no longer showing (another
    /// page, tab, program or entity): its answer, when it lands,
    /// goes nowhere, like a closed window picker's list.
    fn sync_image_pick(&mut self) {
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
    fn poll_image_pick(&mut self) {
        let Some(pending) = self.image_pick.as_ref() else {
            return;
        };
        if !self.jobs.is_done(pending.job) {
            return;
        }
        let pending = self.image_pick.take().expect("pick checked above");
        let scope = pending.target.scope();
        match self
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
                self.problems
                    .lock()
                    .error(scope, format!("Could not pick an image: {error}"));
            }
            None => {
                self.problems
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
        let library = self.handle.library().clone();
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
        self.problems.lock().retain_not_at(scope);
        self.refresh_derived();
        let library = self.handle.library().clone();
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
        let library = self.handle.library().clone();
        let Some(mask_target) = library.target::<kind::Mask>(mask) else {
            return;
        };
        let op = Op::set_mask_image(mask_target, Some(MaskImage::png(picked.png.clone())));
        if self.commit_ops(vec![op], scope) {
            self.problems.lock().retain_not_at(scope);
            self.refresh_derived();
        }
    }

    /// Resolve the row's effective leading icon from the draft
    /// binding: a listed or picked window's icon for exactly
    /// that binding, else the saved process icon while the draft
    /// path is the saved path, else the window glyph (`None`).
    fn sync_program_icon(&mut self) {
        let binding = match &self.data_draft {
            Some(DataDraft::Program(draft))
                if Some(draft.target().id()) == self.selected_program =>
            {
                (
                    draft.value.process_path.clone(),
                    draft.value.window_title.clone(),
                )
            }
            _ => {
                self.program_icon = None;
                return;
            }
        };
        if binding.0.trim().is_empty() {
            self.program_icon = None;
            return;
        }
        if let Some((path, title, icon)) = &self.program_window_icon {
            if *path == binding.0 && *title == binding.1 {
                self.program_icon = icon.clone().map(ProgramIcon::Window);
                return;
            }
        }
        // The saved icon while the draft path is the saved path
        // (the library's meta, read here once per sync).
        let saved = self.selected_program.and_then(|program_id| {
            let saved_path = self
                .handle
                .library()
                .programs()
                .by_id(program_id)
                .map(|(_, program)| program.meta.process_path.clone());
            let key = self
                .program_names
                .iter()
                .find(|(id, _)| *id == program_id)
                .map(|(_, name)| NameKey::of(name));
            match (key, saved_path) {
                (Some(key), Some(saved_path)) if saved_path == binding.0 => {
                    self.program_icons.get(&key).cloned()
                }
                _ => None,
            }
        });
        self.program_icon = saved.map(ProgramIcon::Saved);
    }

    /// Open a shell surface by its path (the palette, the Add
    /// Action picker, an action's Logs window).
    fn open_path(&mut self, path: &Path) {
        if *path == palette_path() {
            self.palette_open = true;
            self.palette_query.clear();
            self.palette_selected = 0;
            self.recompute_palette_rows();
            return;
        }
        if *path == Path::named("add-action") {
            if self.page == PageKind::Macros
                && self.macro_view == MacroCenterKind::Tree
                && self.selected_macro.is_some()
                && self.running.is_none()
            {
                self.tree_popup = Some(TreePopup::AddAction);
            }
            return;
        }
        // The running program row's window picker: a Popup over
        // the program form (`data-editor-forms.md`).
        if path.segments().last() == Some(&Segment::Field("window-picker")) {
            if let Some(program) = path.segments().iter().find_map(|segment| match segment {
                Segment::Program(id) => Some(*id),
                _ => None,
            }) {
                self.open_window_picker(program);
            }
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Named("logs")))
        {
            if let Some(action_id) = path.segments().iter().find_map(|segment| match segment {
                Segment::Action(id) => Some(*id),
                _ => None,
            }) {
                self.logs_action = Some(action_id);
                self.logs_open = true;
                self.logs_for = None;
                self.logs_query.clear();
                self.logs_expanded = None;
                self.logs_pinned = None;
                self.logs_hovered = None;
            }
            return;
        }
        // A reference field's picker button (`shell.md`): its
        // walk path sits under the action form (`page/form/…`);
        // the picker shows in the right panel while `ref_picker`
        // names its field, resolved against the selected draft.
        let form_prefix: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];
        if path.segments().starts_with(form_prefix) {
            if let Some(action) = self.selected_action {
                self.ref_picker = Some(RefPicker {
                    action,
                    segments: path.segments()[form_prefix.len()..].to_vec(),
                    path: path.clone(),
                });
            }
        }
    }

    fn undo_redo(&mut self, undo: bool) {
        let Some(writer) = self.handle.writer() else {
            self.report(
                Path::root(),
                "the library did not load, so nothing can be undone",
            );
            return;
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.live_filters,
        };
        let result = if undo {
            writer.undo(live)
        } else {
            writer.redo(live)
        };
        match result {
            Ok(()) => {
                // An open draft rebases onto the undone/redone value in
                // refresh_derived (or is dropped there if its action is gone).
                self.refresh_derived();
            }
            Err(error) => self.report(Path::root(), error.to_string()),
        }
    }

    /// Select a Data Editor program, entity or variant by its
    /// identity path. Returns whether `path` was one.
    fn select_data_path(&mut self, path: &Path) -> bool {
        let program_id = path.segments().iter().find_map(|segment| match segment {
            Segment::Program(id) => Some(*id),
            _ => None,
        });
        let entity = match path.segments().last() {
            Some(Segment::Item(id)) => Some(DataSelection::Item(*id)),
            Some(Segment::Point(id)) => Some(DataSelection::Point(*id)),
            Some(Segment::SearchArea(id)) => Some(DataSelection::SearchArea(*id)),
            Some(Segment::Mask(id)) => Some(DataSelection::Mask(*id)),
            Some(Segment::Atlas(id)) => Some(DataSelection::Atlas(*id)),
            Some(Segment::OverlayButton(id)) => Some(DataSelection::OverlayButton(*id)),
            _ => None,
        };
        if let Some(selection) = entity {
            let Some(program_id) = program_id.or(self.selected_program) else {
                return true;
            };
            let changed =
                self.selected_data != Some(selection) || self.selected_program != Some(program_id);
            self.selected_program = Some(program_id);
            self.selected_broken_program = None;
            self.selected_data = Some(selection);
            self.data_tab = selection.tab();
            if changed {
                self.data_draft = None;
                self.data_base = None;
                self.data_dirty = false;
                self.selected_variant = None;
                self.renaming_variant = None;
                if let Some(name) = selection_name(self.handle.library(), selection) {
                    self.data_rename_text = name;
                }
                self.data_bucket = {
                    let library = self.handle.library();
                    library
                        .programs()
                        .by_id(program_id)
                        .and_then(|(_, program)| active_bucket(program, self.primary_resolution))
                };
                self.recompute_data_rows();
            }
            return true;
        }
        match path.segments().last() {
            Some(Segment::Variant(id)) => {
                let variant_id = *id;
                let item_id = path.segments().iter().find_map(|segment| match segment {
                    Segment::Item(id) => Some(*id),
                    _ => None,
                });
                if let (Some(program_id), Some(item_id)) = (program_id, item_id) {
                    self.selected_program = Some(program_id);
                    self.selected_broken_program = None;
                    self.selected_data = Some(DataSelection::Item(item_id));
                    self.data_tab = DataTab::Items;
                    self.selected_variant = Some(variant_id);
                }
                true
            }
            Some(Segment::Program(id)) => {
                let id = *id;
                if self.selected_program != Some(id) || self.selected_broken_program.is_some() {
                    let (name, bucket) = {
                        let library = self.handle.library();
                        match library.programs().by_id(id) {
                            Some((name, program)) => (
                                Some(name.as_str().to_string()),
                                active_bucket(program, self.primary_resolution),
                            ),
                            None => (None, None),
                        }
                    };
                    self.selected_program = Some(id);
                    self.selected_broken_program = None;
                    self.selected_data = None;
                    self.data_draft = None;
                    self.data_base = None;
                    self.data_dirty = false;
                    self.selected_variant = None;
                    self.renaming_variant = None;
                    if let Some(name) = name {
                        self.data_rename_text = name;
                    }
                    self.data_bucket = bucket;
                    self.recompute_data_rows();
                }
                true
            }
            _ => false,
        }
    }

    /// Leaving a page closes every surface of the page it leaves
    /// first, and coming back does not reopen them (`surfaces.md`):
    /// the Logs window, the palette, the hotkey chooser, the Add
    /// Action picker and a waiting delete confirm (closing it is
    /// its Cancel — nothing was committed). A run's own Prompt is
    /// not a page surface: it belongs to the run, and the page
    /// cannot change under its modal.
    fn close_page_surfaces(&mut self) {
        self.tree_popup = None;
        self.logs_action = None;
        self.logs_open = false;
        self.logs_for = None;
        self.palette_open = false;
        self.palette_query.clear();
        self.palette_selected = 0;
        self.recompute_palette_rows();
        self.chooser_queue.clear();
        self.chooser_rows.clear();
        self.pending_delete = None;
        self.pending_replace = None;
        self.ref_picker = None;
        self.window_picker = None;
        self.window_picker_seen_open = false;
    }

    /// Show `page`, closing the surfaces of the page it leaves
    /// first when the page actually changes.
    fn show_page(&mut self, page: PageKind) {
        if page != self.page {
            self.close_page_surfaces();
            self.page = page;
        }
    }

    fn select(&mut self, path: &Path) {
        if self.page == PageKind::Data && self.select_data_path(path) {
            return;
        }
        match path.segments().last() {
            Some(Segment::Macro(id)) => {
                let id = *id;
                if self.selected_macro != Some(id) || self.selected_broken.is_some() {
                    self.tree_popup = None;
                    self.selected_macro = Some(id);
                    self.selected_broken = None;
                    self.selected_action = None;
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
                    if let Some((name, macro_)) = self.handle.library().macros().by_id(id) {
                        self.rename_text = name.as_str().to_string();
                        self.tree_rows = view::build_tree_rows(&macro_.root);
                    }
                    self.fill_target_tips();
                    self.fill_program_icons();
                }
            }
            Some(Segment::Action(id)) => {
                if self.selected_action != Some(*id) {
                    self.selected_action = Some(*id);
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
                }
            }
            Some(Segment::Index(index)) => {
                // A broken program's list row (Data page), likewise
                // by display-row index: it has no identity, only its
                // name; selecting it shows its Programs-tab centre.
                if self.page == PageKind::Data {
                    if let Some(ProgramListRow::Broken { name }) = self.program_rows.get(*index) {
                        self.selected_broken_program =
                            Some(EntityName::<kind::Program>::new(name.clone()));
                        self.selected_program = None;
                        self.selected_data = None;
                        self.data_draft = None;
                        self.data_base = None;
                        self.data_dirty = false;
                        self.selected_variant = None;
                        self.renaming_variant = None;
                        self.data_tab = DataTab::Programs;
                        self.data_rows.clear();
                    }
                    return;
                }
                // A broken macro's list row, by its display-row index:
                // it has no identity to target, only its name.
                if let Some(MacroListRow::Broken { name, .. }) = self.macro_rows.get(*index) {
                    let name = EntityName::<kind::Macro>::new(name.clone());
                    self.selected_broken = Some(name);
                    // Selecting it opens its YAML in the YAML Builder.
                    self.macro_view = MacroCenterKind::YamlBuilder;
                    self.selected_macro = None;
                    self.selected_action = None;
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
                    self.tree_rows.clear();
                    self.rename_text.clear();
                }
            }
            Some(Segment::Variable(id)) => {
                self.selected_variable = Some(*id);
                self.var_draft = None;
                self.var_base = None;
                self.var_dirty = false;
            }
            Some(Segment::Named(name)) => {
                // A page tab: only landed pages can be selected (the tabs
                // offered are exactly those). Leaving a page closes its
                // surfaces first (shell.md, surfaces.md).
                if let Some(page) = PageKind::from_path_name(name) {
                    if PageKind::LANDED.contains(&page) {
                        self.show_page(page);
                    }
                }
                // A centre-view tab, likewise only for landed views.
                if let Some(kind) = MacroCenterKind::from_path_name(name) {
                    if MacroCenterKind::LANDED.contains(&kind) {
                        self.macro_view = kind;
                    }
                }
                // A settings section row.
                if let Some(section) = SettingsSection::from_path_name(name) {
                    self.selected_section = section;
                    if section == SettingsSection::Permissions {
                        // The first visit probes on its own, as
                        // the old panel did on paint.
                        self.maybe_start_permissions_probe();
                    }
                }
                // A Data Editor tab.
                if let Some(tab) = DataTab::from_path_name(name) {
                    self.data_tab = tab;
                    if self
                        .selected_data
                        .is_some_and(|selection| selection.tab() != tab)
                    {
                        self.selected_data = None;
                        self.data_draft = None;
                        self.data_base = None;
                        self.data_dirty = false;
                        self.selected_variant = None;
                        self.renaming_variant = None;
                    }
                    self.recompute_data_rows();
                }
            }
            _ => {}
        }
    }

    /// Rebuild the macro list's display rows: grouped by tag path
    /// (one row per tag — tags are keywords), nested as the path
    /// nests, filtered by name, tag or group title, ordered by the
    /// sort (reversing reverses groups too), with untagged and
    /// broken macros in the trailing Untagged group. Called on a
    /// commit, a search-row edit and a group toggle, never per frame.
    fn recompute_macro_rows(&mut self) {
        use sqyre_domain::NameKey;
        use std::collections::BTreeMap;
        struct Node {
            label: String,
            here: Vec<usize>,
            children: BTreeMap<NameKey, Node>,
        }
        impl Node {
            fn new(label: String) -> Self {
                Self {
                    label,
                    here: Vec::new(),
                    children: BTreeMap::new(),
                }
            }
            fn insert(&mut self, keys: &[NameKey], spellings: &[&str], at: usize) {
                if keys.is_empty() {
                    self.here.push(at);
                    return;
                }
                let child = self
                    .children
                    .entry(keys[0].clone())
                    .or_insert_with(|| Node::new(spellings[0].to_string()));
                if spellings[0] < child.label.as_str() {
                    child.label = spellings[0].to_string();
                }
                child.insert(&keys[1..], &spellings[1..], at);
            }
            fn count(&self) -> usize {
                // Distinct macros in this subtree: a macro tagged at
                // several levels counts once per header.
                let mut ids = std::collections::HashSet::new();
                let mut stack = vec![self];
                while let Some(node) = stack.pop() {
                    ids.extend(node.here.iter().copied());
                    stack.extend(node.children.values());
                }
                ids.len()
            }
        }
        let visible = |index: usize, app: &SqyreApp| -> bool {
            let (_, name, _, tags) = &app.macro_names[index];
            let query = &app.macro_query;
            if query.trim().is_empty() || name_matches(query, name) {
                return true;
            }
            tags.iter().any(|tag| {
                name_matches(query, tag.as_str())
                    || tag
                        .segments()
                        .scan(String::new(), |prefix, segment| {
                            if !prefix.is_empty() {
                                prefix.push('/');
                            }
                            prefix.push_str(segment);
                            Some(name_matches(query, prefix.as_str()))
                        })
                        .any(|hit| hit)
            })
        };
        let mut root = Node::new(String::new());
        let mut untagged: Vec<usize> = Vec::new();
        for index in 0..self.macro_names.len() {
            if !visible(index, self) {
                continue;
            }
            let tags: Vec<TagName> = self.macro_names[index].3.clone();
            let mut placed = false;
            let mut seen: Vec<sqyre_domain::TagKey> = Vec::new();
            for tag in &tags {
                if tag.key().is_empty() || seen.contains(tag.key()) {
                    continue;
                }
                seen.push(tag.key().clone());
                placed = true;
                let keys: Vec<NameKey> = tag.key().segments().to_vec();
                let spellings: Vec<&str> = tag.segments().collect();
                if keys.len() == spellings.len() {
                    root.insert(&keys, &spellings, index);
                }
            }
            if !placed {
                untagged.push(index);
            }
        }
        let descending = self.macro_sort == SortDir::Descending;
        // Each bound program's name-or-tag paths with its saved
        // icon: a group header at one of those paths leads with
        // the icon (`lists.md`). Built owned so the rows borrow
        // nothing from the library.
        let program_tag_icons: Vec<(Vec<NameKey>, Arc<[u8]>)> = {
            let mut out: Vec<(Vec<NameKey>, Arc<[u8]>)> = Vec::new();
            for (name, program) in self.handle.library().programs().iter() {
                let Some(icon) = self.program_icons.get(name.key()) else {
                    continue;
                };
                let mut paths: Vec<Vec<NameKey>> = vec![vec![name.key().clone()]];
                for tag in &program.meta.tags {
                    let path = tag.key().segments().to_vec();
                    if !path.is_empty() && !paths.contains(&path) {
                        paths.push(path);
                    }
                }
                for path in paths {
                    out.push((path, icon.clone()));
                }
            }
            out
        };
        fn flatten(
            node: &Node,
            prefix: &mut Vec<NameKey>,
            depth: usize,
            app: &SqyreApp,
            descending: bool,
            program_tag_icons: &[(Vec<NameKey>, Arc<[u8]>)],
            out: &mut Vec<MacroListRow>,
        ) {
            let macro_row = |index: usize, out: &mut Vec<MacroListRow>| {
                let (id, name, runnable, _) = &app.macro_names[index];
                out.push(MacroListRow::Macro {
                    id: *id,
                    name: name.clone(),
                    runnable: *runnable,
                    problem: false,
                    // `depth` is this node's children's level (the
                    // root's direct macros sit at the top level).
                    depth,
                });
            };
            let mut here = node.here.clone();
            if descending {
                here.reverse();
            }
            for index in here {
                macro_row(index, out);
            }
            let children: Vec<(&NameKey, &Node)> = if descending {
                node.children.iter().rev().collect()
            } else {
                node.children.iter().collect()
            };
            for (key, child) in children {
                prefix.push(key.clone());
                let group_key = prefix
                    .iter()
                    .map(|k| format!("{k:?}"))
                    .collect::<Vec<_>>()
                    .join("/");
                // A filter opens the groups that hold a match
                // (lists.md); the collapse itself is kept and returns
                // when the query clears.
                let collapsed =
                    app.macro_query.trim().is_empty() && app.collapsed_groups.contains(&group_key);
                let icons = program_tag_icons
                    .iter()
                    .filter(|(path, _)| path == prefix)
                    .map(|(_, icon)| icon.clone())
                    .collect();
                out.push(MacroListRow::Group {
                    key: group_key,
                    label: child.label.clone(),
                    depth,
                    count: child.count(),
                    collapsed,
                    icons,
                });
                // Every row is listed, collapsed or not: the tree
                // view hides a closed group's subtree, and a filter
                // reopens it by deriving `collapsed: false` above.
                flatten(
                    child,
                    prefix,
                    depth + 1,
                    app,
                    descending,
                    program_tag_icons,
                    out,
                );
                prefix.pop();
            }
        }
        let mut rows: Vec<MacroListRow> = Vec::new();
        flatten(
            &root,
            &mut Vec::new(),
            0,
            self,
            descending,
            &program_tag_icons,
            &mut rows,
        );
        // The trailing Untagged group, always last: untagged macros in
        // sort order, then the macros that do not load in name order.
        let mut broken: Vec<String> = self
            .handle
            .library()
            .broken_macros()
            .iter()
            .map(|b| b.name().as_str().to_string())
            .filter(|name| {
                self.macro_query.trim().is_empty() || name_matches(&self.macro_query, name)
            })
            .collect();
        broken.sort();
        if !untagged.is_empty() || !broken.is_empty() {
            if descending {
                untagged.reverse();
            }
            let filtering = !self.macro_query.trim().is_empty();
            let untagged_collapsed = !filtering && self.collapsed_groups.contains("");
            rows.push(MacroListRow::Group {
                key: String::new(),
                label: "Untagged".to_string(),
                depth: 0,
                count: untagged.len() + broken.len(),
                collapsed: untagged_collapsed,
                icons: Vec::new(),
            });
            for index in untagged {
                let (id, name, runnable, _) = &self.macro_names[index];
                rows.push(MacroListRow::Macro {
                    id: *id,
                    name: name.clone(),
                    runnable: *runnable,
                    problem: false,
                    depth: 1,
                });
            }
            for name in broken {
                rows.push(MacroListRow::Broken { name, depth: 1 });
            }
        }
        self.macro_rows = rows;
    }

    /// Rebuild the program list's display rows: loaded programs in
    /// name order (reversed when Z–A), filtered by the query, then
    /// the programs that do not load in name order.
    fn recompute_program_rows(&mut self) {
        let descending = self.program_sort == SortDir::Descending;
        let mut loaded: Vec<ProgramListRow> = self
            .program_names
            .iter()
            .filter(|(_, name)| {
                self.program_query.trim().is_empty() || name_matches(&self.program_query, name)
            })
            .map(|(id, name)| ProgramListRow::Loaded {
                id: *id,
                name: name.clone(),
                problem: false,
            })
            .collect();
        if descending {
            loaded.reverse();
        }
        let mut broken: Vec<String> = self
            .handle
            .library()
            .broken_programs()
            .iter()
            .map(|b| b.name().as_str().to_string())
            .filter(|name| {
                self.program_query.trim().is_empty() || name_matches(&self.program_query, name)
            })
            .collect();
        broken.sort();
        loaded.extend(
            broken
                .into_iter()
                .map(|name| ProgramListRow::Broken { name }),
        );
        self.program_rows = loaded;
    }

    /// Rebuild the active tab's entity rows from the selected
    /// program: filtered by the tab's query, ordered by its sort
    /// (items by the persisted catalog order). Points and search
    /// areas list in the active bucket only.
    fn recompute_data_rows(&mut self) {
        self.data_rows = Vec::new();
        let Some(kind) = self.data_tab.entity_kind() else {
            return;
        };
        let Some(program_id) = self.selected_program else {
            return;
        };
        let index = self.data_tab.entity_index().expect("entity tab");
        let query = self.entity_queries[index].clone();
        let library = self.handle.library().clone();
        let Some((_, program)) = library.programs().by_id(program_id) else {
            return;
        };
        let matches = |name: &str| query.trim().is_empty() || name_matches(&query, name);
        let mut rows: Vec<DataEntityRow> = Vec::new();
        let path_of = |segment: Segment| program_path(program_id).child(segment);
        match kind {
            ProgramEntityKind::Item => {
                struct Row {
                    id: EntityId<kind::Item>,
                    name: String,
                    footprint: u64,
                    tags: Vec<sqyre_domain::TagName>,
                }
                let mut items: Vec<Row> = program
                    .items
                    .entries()
                    .filter(|(_, name, _)| matches(name.as_str()))
                    .map(|(id, name, item)| Row {
                        id,
                        name: name.as_str().to_string(),
                        footprint: u64::from(item.rows.get()) * u64::from(item.cols.get()),
                        tags: item.tags.clone(),
                    })
                    .collect();
                let effective = self.settings.ui.data_editor_items_sort.effective();
                let priority: Vec<sqyre_domain::TagKey> = self
                    .settings
                    .ui
                    .data_editor_items_tag_priority
                    .iter()
                    .map(|word| sqyre_domain::TagName::new(word).key().clone())
                    .collect();
                match effective {
                    sqyre_domain::CatalogItemSort::NameAsc => {}
                    sqyre_domain::CatalogItemSort::NameDesc => items.reverse(),
                    sqyre_domain::CatalogItemSort::FootprintLarge => {
                        items.sort_by(|a, b| {
                            b.footprint
                                .cmp(&a.footprint)
                                .then_with(|| a.name.cmp(&b.name))
                        });
                    }
                    sqyre_domain::CatalogItemSort::FootprintSmall => {
                        items.sort_by(|a, b| {
                            a.footprint
                                .cmp(&b.footprint)
                                .then_with(|| a.name.cmp(&b.name))
                        });
                    }
                    sqyre_domain::CatalogItemSort::Tags => {
                        let rank = |row: &Row| {
                            row.tags
                                .iter()
                                .filter_map(|tag| priority.iter().position(|key| key == tag.key()))
                                .min()
                                .unwrap_or(usize::MAX)
                        };
                        items.sort_by(|a, b| {
                            rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
                        });
                    }
                }
                rows.extend(items.into_iter().map(|row| DataEntityRow {
                    path: path_of(Segment::Item(row.id)),
                    label: row.name,
                    problem: false,
                }));
            }
            ProgramEntityKind::Point | ProgramEntityKind::SearchArea => {
                let coordinates = self
                    .data_bucket
                    .and_then(|bucket| program.coordinates.get(&bucket));
                if let Some(coordinates) = coordinates {
                    match kind {
                        ProgramEntityKind::Point => {
                            for (id, name, _) in coordinates.points.entries() {
                                if matches(name.as_str()) {
                                    rows.push(DataEntityRow {
                                        path: path_of(Segment::Point(id)),
                                        label: name.as_str().to_string(),
                                        problem: false,
                                    });
                                }
                            }
                        }
                        _ => {
                            for (id, name, _) in coordinates.search_areas.entries() {
                                if matches(name.as_str()) {
                                    rows.push(DataEntityRow {
                                        path: path_of(Segment::SearchArea(id)),
                                        label: name.as_str().to_string(),
                                        problem: false,
                                    });
                                }
                            }
                        }
                    }
                }
                if self.entity_sorts[index] == SortDir::Descending {
                    rows.reverse();
                }
            }
            ProgramEntityKind::Mask => {
                for (id, name, _) in program.masks.entries() {
                    if matches(name.as_str()) {
                        rows.push(DataEntityRow {
                            path: path_of(Segment::Mask(id)),
                            label: name.as_str().to_string(),
                            problem: false,
                        });
                    }
                }
                if self.entity_sorts[index] == SortDir::Descending {
                    rows.reverse();
                }
            }
            ProgramEntityKind::Atlas => {
                for (id, name, _) in program.atlases.entries() {
                    if matches(name.as_str()) {
                        rows.push(DataEntityRow {
                            path: path_of(Segment::Atlas(id)),
                            label: name.as_str().to_string(),
                            problem: false,
                        });
                    }
                }
                if self.entity_sorts[index] == SortDir::Descending {
                    rows.reverse();
                }
            }
            ProgramEntityKind::OverlayButton => {
                for (id, name, _) in program.overlay_buttons.entries() {
                    if matches(name.as_str()) {
                        rows.push(DataEntityRow {
                            path: path_of(Segment::OverlayButton(id)),
                            label: name.as_str().to_string(),
                            problem: false,
                        });
                    }
                }
                if self.entity_sorts[index] == SortDir::Descending {
                    rows.reverse();
                }
            }
        }
        self.data_rows = rows;
    }

    /// Derive the Data Editor's image bytes and atlas lists from
    /// the snapshot and the files on disk. Called at refresh (after
    /// the catalog snapshot is replaced), never per frame.
    fn derive_data_images(&mut self) {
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
        let library = self.handle.library().clone();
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
                    let files = self.catalog.variant_files(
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
                    let path = self.catalog.mask_file(program_name.key(), &mask_key);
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
                        let files = self.catalog.variant_files(program_name.key(), &item_key);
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
                    if let Some(path) =
                        library.search_area_file(&self.data_dir, program_name.key(), &key)
                    {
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
                        library.process_icon_file(&self.data_dir, program_name.key())
                    {
                        if let Ok(bytes) = std::fs::read(&path) {
                            let icon: Arc<[u8]> = Arc::from(bytes);
                            self.program_icons
                                .insert(program_name.key().clone(), icon.clone());
                            self.cx.set_program_icon(program_name.key(), icon);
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

    fn edited(&mut self, path: &Path) {
        // The shell overlays (page-shell) own their Edited paths
        // on every page: the palette's search and picks, the
        // chooser's picks, the Logs window's controls.
        let named = |name: &'static str| {
            path.segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Named(n) if *n == name))
        };
        let field = |name: &'static str| {
            path.segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Field(f) if *f == name))
        };
        let last_index = path
            .segments()
            .iter()
            .rev()
            .find_map(|segment| match segment {
                Segment::Index(index) => Some(*index),
                _ => None,
            });
        if macro_setting_segments(path.segments()).is_some() {
            if field("record") {
                self.open_key_record(path);
            } else {
                self.recompute_meta_dirty();
            }
            return;
        }
        if named("palette") {
            if field("search") {
                self.palette_selected = 0;
                self.recompute_palette_rows();
            } else if let Some(index) = last_index {
                self.apply_palette_pick(index);
            }
            return;
        }
        if named("chooser") {
            if let Some(index) = last_index {
                if let Some(ChooserRow::Macro(name)) = self.chooser_rows.get(index).cloned() {
                    let name = EntityName::<kind::Macro>::new(name);
                    self.chooser_queue.retain(|queued| queued != &name);
                    self.launch_named(&name, Launch::Hotkey);
                    self.sync_chooser_rows();
                }
            }
            return;
        }
        if named("logs") {
            if field("log-clear") {
                if let Some(action_id) = self.logs_action {
                    self.shared.log.clear_for(action_id);
                    self.logs_seen_len = 0;
                }
            } else if field("log-section") {
                if let Some(index) = last_index {
                    if !self.logs_collapsed.remove(&index) {
                        self.logs_collapsed.insert(index);
                    }
                }
            } else if field("log-image") {
                if let Some(index) = last_index {
                    self.logs_expanded = if self.logs_expanded == Some(index) {
                        None
                    } else {
                        Some(index)
                    };
                }
            } else if field("log-find") {
                let indices: Vec<usize> = path
                    .segments()
                    .iter()
                    .filter_map(|segment| match segment {
                        Segment::Index(index) => Some(*index),
                        _ => None,
                    })
                    .collect();
                if let [entry, find] = indices.as_slice() {
                    let pin = (*entry, *find);
                    self.logs_pinned = if self.logs_pinned == Some(pin) {
                        None
                    } else {
                        Some(pin)
                    };
                }
            }
            return;
        }
        if named("replace") {
            if field("replace-overwrite") {
                self.confirm_replace(Replace::Overwrite);
            } else if field("replace-clear") {
                self.confirm_replace(Replace::Clear);
            }
            return;
        }
        // The Data Editor's image picks (`data-editor-forms.md`):
        // the item and mask forms' Pick buttons start a pick on a
        // job; removing a mask's image asks first, like every
        // delete of saved data (`surfaces.md`).
        if field("variant-pick") {
            self.start_variant_pick();
            return;
        }
        if field("mask-pick") {
            self.start_mask_pick();
            return;
        }
        if field("mask-image-remove") {
            self.request_delete(path);
            return;
        }
        // The running program row and its window picker
        // (`data-editor-forms.md`): the filter refilters the
        // picker's rows, a pick writes the draft binding, Clear
        // empties it, and the folder reveals the draft path.
        if field("window-search") {
            self.recompute_window_rows();
            return;
        }
        if field("window-pick") {
            if let Some(index) = last_index {
                self.apply_window_pick(index);
            }
            return;
        }
        if field("running-clear") {
            self.clear_running_program();
            return;
        }
        if field("running-reveal") {
            self.reveal_program_folder();
            return;
        }
        // The toolbar's panel toggles (`shell.md`): flip the saved
        // open state and tell the walk; the settled save at the end
        // of apply() persists it.
        if field("left-panel-toggle") {
            self.settings.ui.left_panel_open = !self.settings.ui.left_panel_open;
            self.cx.set_panels(
                self.settings.ui.left_panel_open,
                self.settings.ui.right_panel_open,
            );
            return;
        }
        if field("right-panel-toggle") {
            self.settings.ui.right_panel_open = !self.settings.ui.right_panel_open;
            self.cx.set_panels(
                self.settings.ui.left_panel_open,
                self.settings.ui.right_panel_open,
            );
            return;
        }
        // The tree row menu's mutations (`action-tree.md`): Add
        // else, Hide else and Disable/Enable act on the named
        // action — its draft when it has one, else one commit.
        if field("add-else") || field("hide-else") || field("toggle-disabled") {
            if let Some(id) = path.segments().iter().find_map(|segment| match segment {
                Segment::Action(id) => Some(*id),
                _ => None,
            }) {
                if field("add-else") {
                    self.set_else_visible(id, true);
                } else if field("hide-else") {
                    self.set_else_visible(id, false);
                } else {
                    self.toggle_action_disabled(id);
                }
            }
            return;
        }
        // The key recorder (`recording-input.md`): a field's
        // Record button opens it; its prompt's Save/Cancel act on
        // the recording it opened.
        if field("key-record-save") {
            self.save_key_record();
            return;
        }
        if field("key-record-cancel") {
            self.key_record = None;
            self.bridges.chords.resume();
            return;
        }
        if field("record") {
            self.open_key_record(path);
            return;
        }
        if field("pick-screen") {
            self.open_screen_pick(path);
            return;
        }
        // A picker pick (`shell.md`): the index under the open
        // field's path names the option; write its wire text into
        // the draft field it resolved in.
        if let Some(open) = self.ref_picker.clone() {
            if path.segments().starts_with(open.path.segments()) {
                if let Some(Segment::Index(index)) = path.segments().last() {
                    let index = *index;
                    let segments = open.segments.clone();
                    let wire = {
                        use sqyre_ui::ViewCx as _;
                        let draft = self.draft.as_ref();
                        draft
                            .and_then(|draft| Self::ref_field_at(&draft.value.kind, &segments))
                            .and_then(|(kind, _, _)| {
                                self.cx
                                    .ref_options(kind)
                                    .into_iter()
                                    .nth(index)
                                    .map(|option| option.wire)
                            })
                    };
                    if let (Some(wire), Some(draft)) = (wire, self.draft.as_mut()) {
                        if Self::set_ref_field(&mut draft.value.kind, &segments, &wire) {
                            self.recompute_draft_dirty();
                        }
                    }
                }
                return;
            }
        }
        // The Settings page: its search, panic-key row and reload are
        // its own; live field edits need nothing here (the settled
        // save and problem sync run at the end of apply()).
        if self.page == PageKind::Settings {
            let has = |name: &'static str| {
                path.segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field(f) if *f == name))
            };
            if has("search") {
                self.recompute_settings_sections();
            } else if has("perm-refresh") {
                self.maybe_start_permissions_probe();
            } else if has("perm-share") || has("perm-revoke") || has("perm-shortcuts") {
                if has("perm-share") {
                    sqyre_probe::request_share_screen();
                } else if has("perm-revoke") {
                    if sqyre_probe::revoke_portal_grants() {
                        mark_portal_revoked(&mut self.permission_rows);
                        self.maybe_start_permissions_probe();
                    }
                } else {
                    sqyre_probe::open_system_shortcuts();
                }
            } else if has("panic-save") {
                if let Some(wire) = self.panic_captured.take() {
                    if let Some(key) = sqyre_domain::Key::try_parse(&wire) {
                        self.settings.runtime.panic_key = Some(sqyre_persist::PanicKey::Key(key));
                    }
                }
                self.panic_capturing = false;
            } else if has("panic-off") {
                self.settings.runtime.panic_key = None;
            } else if has("settings-reload") {
                self.reload_library();
            }
            return;
        }
        // The Data Editor: its search rows recompute their lists
        // (the items sort folds back into its persisted choice);
        // the name rows' text is bound in the view state; the macro
        // picker renames the button; every other edit (form fields,
        // canvases, atlas member edits) re-measures the data draft.
        if self.page == PageKind::Data {
            let has = |name: &'static str| {
                path.segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field(f) if *f == name))
            };
            if has("search") {
                if path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Named("list")))
                {
                    self.recompute_program_rows();
                } else {
                    if self.data_tab == DataTab::Items {
                        match self.settings.ui.data_editor_items_sort.effective() {
                            sqyre_domain::CatalogItemSort::NameAsc
                            | sqyre_domain::CatalogItemSort::NameDesc => {
                                self.settings.ui.data_editor_items_sort =
                                    Retained::Known(match self.items_sort {
                                        SortDir::Ascending => {
                                            sqyre_domain::CatalogItemSort::NameAsc
                                        }
                                        SortDir::Descending => {
                                            sqyre_domain::CatalogItemSort::NameDesc
                                        }
                                    });
                            }
                            _ => {}
                        }
                    }
                    self.recompute_data_rows();
                }
                return;
            }
            if has("entity-name") || has("variant-name") {
                return;
            }
            if has("overlay-macro") {
                if let Some(pick) = self.overlay_macro_pick.take() {
                    self.rename_overlay_button(&pick);
                }
                return;
            }
            self.recompute_data_dirty();
            if matches!(self.data_draft, Some(DataDraft::Atlas(_))) {
                self.derive_data_images();
            }
            return;
        }
        // The macro list's search row: query or sort changed.
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("search")))
        {
            self.recompute_macro_rows();
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("record-start")))
        {
            if self.running.is_some() {
                let scope = self
                    .selected_macro
                    .map(Path::macro_)
                    .unwrap_or_else(Path::root);
                self.report(scope, "Stop the run to record");
            } else if seed::ensure_temporary_program(&mut self.handle, &mut self.live_filters)
                .is_ok()
                && self.has_hooks()
            {
                self.bridges.recording.arm();
            }
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("record-stop")))
        {
            self.bridges.recording.on_escape();
            return;
        }
        // AI Builder buttons arrive as Edited at their fields.
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("ai-generate")))
        {
            self.ai_prompt = self.build_ai_prompt();
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("ai-import")))
        {
            self.import_ai();
            return;
        }
        // A list group header toggled, or expand/collapse-all
        // flipped every group (the view already flipped the
        // collapsed set; the rows rebuild here).
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("group" | "groups")))
        {
            self.recompute_macro_rows();
            return;
        }
        // The variable form's fields (Variables view, no action
        // segment): dirty measure and the Number-start gate.
        if self.macro_view == MacroCenterKind::Variables
            && !path
                .segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Action(_)))
            && self.var_draft.is_some()
        {
            self.recompute_var_dirty();
            if let (Some(variable_id), Some(draft)) = (self.selected_variable, &self.var_draft) {
                let scope = variable_path(variable_id);
                self.problems.lock().retain_not_at(&scope);
                if !sqyre_validate::number_variable_start_ok(&draft.value) {
                    let name = self
                        .variable_rows
                        .iter()
                        .find(|row| row.id == variable_id)
                        .map(|row| EntityName::<kind::Variable>::new(row.name.clone()))
                        .unwrap_or_else(|| EntityName::new(""));
                    self.problems.lock().error(
                        scope,
                        sqyre_validate::ValidateError::NumberVariableStart { name }.to_string(),
                    );
                }
            }
            return;
        }
        // The right panel's form fields: the selected action's.
        let form_prefix: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];
        if !path.segments().starts_with(form_prefix) {
            return;
        }
        let Some(draft) = &self.draft else {
            return;
        };
        let scope = Path::action(draft.target().id());
        self.problems.lock().retain_not_at(&scope);
        if let Err(error) = self.validate_draft_value(&draft.value) {
            self.problems.lock().error(scope, error.to_string());
        }
        self.recompute_draft_dirty();
    }

    fn rename_selected(&mut self, path: &Path) {
        let Some(id) = path
            .segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
        else {
            return;
        };
        let new_name = EntityName::<kind::Macro>::new(self.rename_text.trim().to_string());
        let library = self.handle.library();
        let Some((current, _)) = library.macros().by_id(id) else {
            return;
        };
        if current.as_str() == new_name.as_str() {
            return;
        }
        let pending = PendingRename::Macro { id, to: new_name };
        let scope = Path::macro_(id);
        self.commit_rename(&pending, &scope);
    }

    /// The delete `path` asks for, with its prompt's first line:
    /// a loaded or broken macro or program, a program entity, or an
    /// icon variant. `None` when the path names none of them.
    fn delete_op_for(&self, path: &Path) -> Option<(Op, String)> {
        let has_field = |name: &'static str| {
            path.segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Field(f) if *f == name))
        };
        let library = self.handle.library();
        if has_field("broken-program") {
            let name = self.selected_broken_program.clone()?;
            return Some((
                Op::delete_broken_program(name.clone()),
                format!("Delete program {}?", name.as_str()),
            ));
        }
        if has_field("broken") {
            let name = self.selected_broken.clone()?;
            return Some((
                Op::delete_broken_macro(name.clone()),
                format!("Delete macro {}?", name.as_str()),
            ));
        }
        if has_field("mask-image-remove") {
            let (Some(_program), Some(DataSelection::Mask(id))) =
                (self.selected_program, self.selected_data)
            else {
                return None;
            };
            let name = selection_name(library, DataSelection::Mask(id))?;
            let target = library.target::<kind::Mask>(id)?;
            return Some((
                Op::set_mask_image(target, None),
                format!(
                    "Remove the mask image for “{name}”? Searches fall back to the shape settings."
                ),
            ));
        }
        if let Some(target) = data_target_at(path) {
            return match target {
                DataTarget::Program(id) => {
                    let (name, _) = library.programs().by_id(id)?;
                    let target = library.target::<kind::Program>(id)?;
                    Some((
                        Op::delete(target),
                        format!("Delete program {}?", name.as_str()),
                    ))
                }
                DataTarget::Item(program, id) => {
                    let name = selection_name(library, DataSelection::Item(id))?;
                    let target = library.target::<kind::Item>(id)?;
                    let _ = program;
                    Some((Op::delete(target), format!("Delete item {name}?")))
                }
                DataTarget::Point(program, id) => {
                    let name = selection_name(library, DataSelection::Point(id))?;
                    let target = library.target::<kind::Point>(id)?;
                    let _ = program;
                    Some((Op::delete(target), format!("Delete point {name}?")))
                }
                DataTarget::SearchArea(program, id) => {
                    let name = selection_name(library, DataSelection::SearchArea(id))?;
                    let target = library.target::<kind::SearchArea>(id)?;
                    let _ = program;
                    Some((Op::delete(target), format!("Delete search area {name}?")))
                }
                DataTarget::Mask(program, id) => {
                    let name = selection_name(library, DataSelection::Mask(id))?;
                    let target = library.target::<kind::Mask>(id)?;
                    let _ = program;
                    Some((Op::delete(target), format!("Delete mask {name}?")))
                }
                DataTarget::Atlas(program, id) => {
                    let name = selection_name(library, DataSelection::Atlas(id))?;
                    let target = library.target::<kind::Atlas>(id)?;
                    let _ = program;
                    Some((Op::delete(target), format!("Delete atlas {name}?")))
                }
                DataTarget::OverlayButton(program, id) => {
                    let name = selection_name(library, DataSelection::OverlayButton(id))?;
                    let target = library.target::<kind::OverlayButton>(id)?;
                    let _ = program;
                    Some((Op::delete(target), format!("Delete overlay button {name}?")))
                }
                DataTarget::Variant(_, item, id) => {
                    let (name, ()) = library.variants(item)?.by_id(id)?;
                    let target = library.target::<kind::Variant>(id)?;
                    Some((
                        Op::delete(target),
                        format!("Delete icon variant {}?", name.as_str()),
                    ))
                }
            };
        }
        if let Some(action_id) = path.segments().iter().find_map(|segment| match segment {
            Segment::Action(id) => Some(*id),
            _ => None,
        }) {
            let target = library.target::<kind::Action>(action_id)?;
            let name = library
                .macros()
                .iter()
                .find_map(|(_, macro_)| macro_.root.find_by_id(action_id))
                .map(|action| action.display_name())
                .unwrap_or_else(|| "action".to_string());
            return Some((Op::delete(target), format!("Delete action {name}?")));
        }
        if let Some(variable_id) = path.segments().iter().find_map(|segment| match segment {
            Segment::Variable(id) => Some(*id),
            _ => None,
        }) {
            let target = library.target::<kind::Variable>(variable_id)?;
            let name = self
                .selected_macro
                .and_then(|id| library.macros().by_id(id))
                .and_then(|(_, macro_)| macro_.variable_decls.by_id(variable_id))
                .map(|(name, _)| name.as_str().to_string())
                .unwrap_or_else(|| "variable".to_string());
            return Some((Op::delete(target), format!("Delete variable {name}?")));
        }
        let macro_id = path.segments().iter().find_map(|segment| match segment {
            Segment::Macro(id) => Some(*id),
            _ => None,
        })?;
        let (name, _) = library.macros().by_id(macro_id)?;
        let target = library.target::<kind::Macro>(macro_id)?;
        Some((
            Op::delete(target),
            format!("Delete macro {}?", name.as_str()),
        ))
    }

    /// Ask first (a destructive command): preview the delete, remember
    /// it, and let the confirm prompt show its message. Nothing commits
    /// here.
    fn request_delete(&mut self, path: &Path) {
        let Some((op, first_line)) = self.delete_op_for(path) else {
            return;
        };
        let Some(writer) = self.handle.writer() else {
            self.report(
                Path::root(),
                "the library did not load, so nothing was saved".to_string(),
            );
            return;
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.live_filters,
        };
        match writer.preview(vec![op], &live) {
            Ok(checked) => {
                let report = checked.report().clone();
                let mut lines: Vec<String> =
                    report.edits().iter().map(|edit| edit.to_string()).collect();
                // A macro's overlay buttons go with it and are
                // listed too (`entities.md`).
                for change in report.changes() {
                    if let sqyre_domain::EntityChange::Deleted(
                        sqyre_domain::EntityTarget::OverlayButton(target),
                    ) = change
                    {
                        lines.push(format!(
                            "program “{}” — overlay button “{}”",
                            target.program.as_str(),
                            target.name.as_str()
                        ));
                    }
                }
                let mut text = first_line;
                for line in lines.iter().take(12) {
                    text.push_str(&format!("\n{line}"));
                }
                if lines.len() > 12 {
                    text.push_str(&format!("\n…and {} more", lines.len() - 12));
                }
                self.pending_delete = Some(PendingDelete {
                    path: path.clone(),
                    message: text,
                });
            }
            Err(error) => self.report(path.clone(), error.to_string()),
        }
    }

    /// The prompt's confirm: rebuild the delete's op from the pending
    /// path and commit it as one step (re-previewed inside the commit).
    fn confirm_delete(&mut self, path: &Path) {
        let Some(pending) = self.pending_delete.take() else {
            return;
        };
        if pending.path != *path {
            self.pending_delete = Some(pending);
            return;
        }
        let Some((op, _)) = self.delete_op_for(path) else {
            return;
        };
        if self.commit_ops(vec![op], path) {
            self.refresh_derived();
        }
    }

    /// The ops a pending rename commits under `replace` (`None`
    /// asks persist and is refused on a taken name): a plain
    /// rename for most; an overlay button's pick is delete +
    /// create (its kind has no rename op), deleting the picked
    /// macro's existing button under either answer; a YAML
    /// apply onto a taken name renames first, then replaces the
    /// document under the new name.
    fn pending_rename_ops(
        &self,
        pending: &PendingRename,
        replace: Option<Replace>,
    ) -> Option<Vec<Op>> {
        let library = self.handle.library();
        match pending {
            PendingRename::Macro { id, to } => Some(vec![Op::rename(
                library.target::<kind::Macro>(*id)?,
                to.clone(),
                replace,
            )]),
            PendingRename::Program { id, to } => Some(vec![Op::rename(
                library.target::<kind::Program>(*id)?,
                to.clone(),
                replace,
            )]),
            PendingRename::Variant { id, to } => Some(vec![Op::rename(
                library.target::<kind::Variant>(*id)?,
                to.clone(),
                replace,
            )]),
            PendingRename::Entity(target) => {
                let selection = target.selection()?;
                let to_text = self.data_rename_text.trim().to_string();
                if selection_name(library, selection).as_deref() == Some(to_text.as_str()) {
                    return None;
                }
                let op = match target {
                    DataTarget::Item(_, id) => Op::rename(
                        library.target::<kind::Item>(*id)?,
                        EntityName::new(to_text),
                        replace,
                    ),
                    DataTarget::Point(_, id) => Op::rename(
                        library.target::<kind::Point>(*id)?,
                        EntityName::new(to_text),
                        replace,
                    ),
                    DataTarget::SearchArea(_, id) => Op::rename(
                        library.target::<kind::SearchArea>(*id)?,
                        EntityName::new(to_text),
                        replace,
                    ),
                    DataTarget::Mask(_, id) => Op::rename(
                        library.target::<kind::Mask>(*id)?,
                        EntityName::new(to_text),
                        replace,
                    ),
                    DataTarget::Atlas(_, id) => Op::rename(
                        library.target::<kind::Atlas>(*id)?,
                        EntityName::new(to_text),
                        replace,
                    ),
                    _ => return None,
                };
                Some(vec![op])
            }
            PendingRename::OverlayButton {
                program,
                button,
                picked,
            } => {
                let (_, program_value) = library.programs().by_id(*program)?;
                let (_, value) = program_value.overlay_buttons.by_id(*button)?;
                let value = value.clone();
                let current = program_value.overlay_buttons.by_id(*button)?.0.clone();
                if current.key() == &sqyre_domain::NameKey::of(picked) {
                    return None;
                }
                let program_target = library.target::<kind::Program>(*program)?;
                let old_target = library.target::<kind::OverlayButton>(*button)?;
                let mut ops = vec![Op::delete(old_target)];
                if replace.is_some() {
                    if let Some(existing) = program_value
                        .overlay_buttons
                        .id(&sqyre_domain::NameKey::of(picked))
                    {
                        if existing != *button {
                            ops.push(Op::delete(library.target::<kind::OverlayButton>(existing)?));
                        }
                    }
                }
                ops.push(Op::create::<OverlayButton>(
                    InProgram {
                        program: program_target,
                        at: (),
                        name: EntityName::new(picked.clone()),
                    },
                    value,
                ));
                Some(ops)
            }
            PendingRename::Yaml {
                source,
                decoded_name,
                decoded,
            } => match replace {
                None => Some(vec![Op::replace_macro_document(
                    source.clone(),
                    decoded_name.clone(),
                    (**decoded).clone(),
                )]),
                Some(choice) => {
                    let src_id = library.macros().id(source.as_ref()?.key())?;
                    let src_target = library.target::<kind::Macro>(src_id)?;
                    Some(vec![
                        Op::rename(src_target, decoded_name.clone(), Some(choice)),
                        Op::replace_macro_document(
                            Some(decoded_name.clone()),
                            decoded_name.clone(),
                            (**decoded).clone(),
                        ),
                    ])
                }
            },
        }
    }

    /// Commit a rename, asking first when its name is taken
    /// (`entities.md`): preview catches the refusal and the
    /// Overwrite/Clear prompt opens instead of an error report.
    fn commit_rename(&mut self, pending: &PendingRename, scope: &Path) -> bool {
        let Some(ops) = self.pending_rename_ops(pending, None) else {
            return false;
        };
        let taken = {
            let Some(writer) = self.handle.writer() else {
                self.report(
                    Path::root(),
                    "the library did not load, so nothing was saved".to_string(),
                );
                return false;
            };
            let live = LiveHolders {
                hotkey_tag_filters: &mut self.live_filters,
            };
            matches!(
                writer.preview(ops.clone(), &live),
                Err(sqyre_persist::CommitError::Taken(_))
            )
        };
        if taken {
            self.request_replace(pending.clone(), scope.clone());
            return false;
        }
        if self.commit_ops(ops, scope) {
            self.refresh_derived();
            self.after_rename(pending);
            true
        } else {
            false
        }
    }

    /// Open the rename-onto prompt: its question and the
    /// references Clear clears, marked where Overwrite clears
    /// them too, from both answers' previews (`entities.md`).
    fn request_replace(&mut self, pending: PendingRename, scope: Path) {
        let Some((message, lines)) = self.replace_prompt_text(&pending) else {
            return;
        };
        self.pending_replace = Some(PendingReplace {
            path: scope,
            message,
            lines,
            rename: pending,
        });
    }

    /// The references `ops` would clear, one line each
    /// (`entities.md` prompt lines).
    fn cleared_lines(&mut self, ops: Vec<Op>) -> Option<Vec<String>> {
        let writer = self.handle.writer()?;
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.live_filters,
        };
        let checked = writer.preview(ops, &live).ok()?;
        Some(
            checked
                .report()
                .edits()
                .iter()
                .filter(|edit| edit.cleared)
                .map(|edit| edit.to_string())
                .collect(),
        )
    }

    fn replace_prompt_text(&mut self, pending: &PendingRename) -> Option<(String, Vec<String>)> {
        use sqyre_domain::EntityKind;
        let kind = match pending {
            PendingRename::Macro { .. } | PendingRename::Yaml { .. } => EntityKind::Macro,
            PendingRename::Program { .. } => EntityKind::Program,
            PendingRename::Variant { .. } => EntityKind::Variant,
            PendingRename::Entity(target) => target.kind(),
            PendingRename::OverlayButton { .. } => EntityKind::Of(ProgramEntityKind::OverlayButton),
        };
        let new_name = match pending {
            PendingRename::Macro { to, .. } => to.as_str().to_string(),
            PendingRename::Program { to, .. } => to.as_str().to_string(),
            PendingRename::Variant { to, .. } => to.as_str().to_string(),
            PendingRename::Entity(_) => self.data_rename_text.trim().to_string(),
            PendingRename::OverlayButton { picked, .. } => picked.clone(),
            PendingRename::Yaml { decoded_name, .. } => decoded_name.as_str().to_string(),
        };
        let ow_ops = self.pending_rename_ops(pending, Some(Replace::Overwrite))?;
        let overwrite_cleared: HashSet<String> = self.cleared_lines(ow_ops)?.into_iter().collect();
        let cl_ops = self.pending_rename_ops(pending, Some(Replace::Clear))?;
        let lines: Vec<String> = self
            .cleared_lines(cl_ops)?
            .into_iter()
            .map(|line| {
                if overwrite_cleared.contains(&line) {
                    format!("{line} (Overwrite clears it too)")
                } else {
                    line
                }
            })
            .collect();
        Some((
            format!(
                "{} “{}” already exists. Overwrite replaces it and keeps the references \
                 that still fit; Clear replaces it and clears every reference to it.",
                kind.spec().title,
                new_name
            ),
            lines,
        ))
    }

    /// The replace prompt's answer: rebuild the rename under
    /// the choice and commit it as one step.
    fn confirm_replace(&mut self, choice: Replace) {
        let Some(pending) = self.pending_replace.take() else {
            return;
        };
        let scope = pending.path.clone();
        if let Some(ops) = self.pending_rename_ops(&pending.rename, Some(choice)) {
            if self.commit_ops(ops, &scope) {
                self.refresh_derived();
                self.after_rename(&pending.rename);
            }
        }
    }

    /// What a landed rename leaves behind it: a variant's inline
    /// editor closes, an overlay button's pick selects the new
    /// button, a YAML apply selects the decoded macro.
    fn after_rename(&mut self, pending: &PendingRename) {
        match pending {
            PendingRename::Variant { .. } => {
                self.renaming_variant = None;
            }
            PendingRename::OverlayButton {
                program, picked, ..
            } => {
                let key = sqyre_domain::NameKey::of(picked);
                let library = self.handle.library().clone();
                if let Some((_, program_value)) = library.programs().by_id(*program) {
                    if let Some(new_id) = program_value.overlay_buttons.id(&key) {
                        self.selected_data = Some(DataSelection::OverlayButton(new_id));
                        self.data_draft = None;
                        self.data_base = None;
                        self.data_dirty = false;
                    }
                }
            }
            PendingRename::Yaml { decoded_name, .. } => {
                self.selected_broken = None;
                if let Some(id) = self.handle.library().macros().id(decoded_name.key()) {
                    self.selected_macro = Some(id);
                }
                self.yaml_source = None;
            }
            _ => {}
        }
    }

    /// New program from the program list's search row: one commit,
    /// selected.
    fn new_program(&mut self) {
        let before: HashSet<EntityId<kind::Program>> =
            self.program_names.iter().map(|(id, _)| *id).collect();
        let scope = Path::root();
        let created = Op::create::<ProgramMeta>(
            EntityName::<kind::Program>::new("New Program"),
            ProgramMeta::default(),
        );
        if self.commit_ops(vec![created], &scope) {
            self.refresh_derived();
            self.select_new_program(&before);
        }
    }

    /// Select the program a commit just made (not in `before`).
    fn select_new_program(&mut self, before: &HashSet<EntityId<kind::Program>>) {
        let found = self
            .program_names
            .iter()
            .find(|(id, _)| !before.contains(id))
            .cloned();
        if let Some((id, name)) = found {
            self.selected_program = Some(id);
            self.selected_broken_program = None;
            self.selected_data = None;
            self.data_draft = None;
            self.data_base = None;
            self.data_dirty = false;
            self.selected_variant = None;
            self.renaming_variant = None;
            self.data_rename_text = name;
            self.data_bucket = {
                let library = self.handle.library();
                library
                    .programs()
                    .by_id(id)
                    .and_then(|(_, program)| active_bucket(program, self.primary_resolution))
            };
            self.recompute_data_rows();
        }
    }

    /// New entity of the active tab in the selected program, from
    /// the centre list's search row: blank of its kind, one commit,
    /// selected. A point or search area joins at the active bucket;
    /// an overlay button is named after the first macro without one
    /// in the program, and when every macro has one nothing is
    /// created and the status line says so.
    fn new_data_entity(&mut self, path: &Path) {
        let Some(program_id) = self.selected_program else {
            self.report(path.clone(), "Select a program first");
            return;
        };
        let Some(kind) = self.data_tab.entity_kind() else {
            return;
        };
        let (target, before, first_free_macro, program_name) = {
            let library = self.handle.library();
            let Some((program_name, program)) = library.programs().by_id(program_id) else {
                return;
            };
            let bucket = active_bucket(program, self.primary_resolution);
            let first_free_macro: Option<String> = library
                .macros()
                .entries()
                .find(|(_, name, _)| !program.overlay_buttons.contains(name.key()))
                .map(|(_, name, _)| name.as_str().to_string());
            (
                library
                    .target::<kind::Program>(program_id)
                    .expect("selected program held"),
                capture_data_ids(program, bucket, kind),
                first_free_macro,
                program_name.as_str().to_string(),
            )
        };
        let resolution = match kind {
            ProgramEntityKind::Point | ProgramEntityKind::SearchArea => {
                self.data_bucket.or(self.primary_resolution)
            }
            _ => None,
        };
        let op = match kind {
            ProgramEntityKind::Item => Op::create::<Item>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::new("New Item"),
                },
                Item::default(),
            ),
            ProgramEntityKind::Point => {
                let Some(at) = resolution else {
                    self.report(
                        path.clone(),
                        "No screen resolution is recorded for this program, and no primary monitor is available",
                    );
                    return;
                };
                Op::create::<Point>(
                    InProgram {
                        program: target,
                        at,
                        name: EntityName::new("New Point"),
                    },
                    Point::default(),
                )
            }
            ProgramEntityKind::SearchArea => {
                let Some(at) = resolution else {
                    self.report(
                        path.clone(),
                        "No screen resolution is recorded for this program, and no primary monitor is available",
                    );
                    return;
                };
                Op::create::<SearchArea>(
                    InProgram {
                        program: target,
                        at,
                        name: EntityName::new("New Search Area"),
                    },
                    SearchArea::default(),
                )
            }
            ProgramEntityKind::Mask => Op::create::<Mask>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::new("New Mask"),
                },
                Mask::default(),
            ),
            ProgramEntityKind::Atlas => Op::create::<Atlas>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::new("New Atlas"),
                },
                Atlas::default(),
            ),
            ProgramEntityKind::OverlayButton => {
                let Some(macro_name) = first_free_macro else {
                    self.report(
                        path.clone(),
                        format!("Every macro already has an overlay button in {program_name}"),
                    );
                    return;
                };
                Op::create::<OverlayButton>(
                    InProgram {
                        program: target,
                        at: (),
                        name: EntityName::new(macro_name),
                    },
                    OverlayButton::default(),
                )
            }
        };
        if self.commit_ops(vec![op], path) {
            self.refresh_derived();
            self.select_new_data_entity(program_id, &before);
        }
    }

    /// Select the entity a commit just made (its id not in `before`).
    fn select_new_data_entity(&mut self, program_id: EntityId<kind::Program>, before: &DataIdSet) {
        let library = self.handle.library().clone();
        let Some((_, program)) = library.programs().by_id(program_id) else {
            return;
        };
        let bucket = self.data_bucket;
        let found: Option<DataSelection> = match before {
            DataIdSet::Program(_) | DataIdSet::Variant(_) => None,
            DataIdSet::Item(ids) => program
                .items
                .entries()
                .find(|(id, _, _)| !ids.contains(id))
                .map(|(id, _, _)| DataSelection::Item(id)),
            DataIdSet::Point(ids) => bucket
                .and_then(|bucket| program.coordinates.get(&bucket))
                .and_then(|coordinates| {
                    coordinates
                        .points
                        .entries()
                        .find(|(id, _, _)| !ids.contains(id))
                        .map(|(id, _, _)| DataSelection::Point(id))
                }),
            DataIdSet::SearchArea(ids) => bucket
                .and_then(|bucket| program.coordinates.get(&bucket))
                .and_then(|coordinates| {
                    coordinates
                        .search_areas
                        .entries()
                        .find(|(id, _, _)| !ids.contains(id))
                        .map(|(id, _, _)| DataSelection::SearchArea(id))
                }),
            DataIdSet::Mask(ids) => program
                .masks
                .entries()
                .find(|(id, _, _)| !ids.contains(id))
                .map(|(id, _, _)| DataSelection::Mask(id)),
            DataIdSet::Atlas(ids) => program
                .atlases
                .entries()
                .find(|(id, _, _)| !ids.contains(id))
                .map(|(id, _, _)| DataSelection::Atlas(id)),
            DataIdSet::OverlayButton(ids) => program
                .overlay_buttons
                .entries()
                .find(|(id, _, _)| !ids.contains(id))
                .map(|(id, _, _)| DataSelection::OverlayButton(id)),
        };
        if let Some(selection) = found {
            self.selected_data = Some(selection);
            self.data_tab = selection.tab();
            self.data_draft = None;
            self.data_base = None;
            self.data_dirty = false;
            self.selected_variant = None;
            self.renaming_variant = None;
        }
    }

    /// Duplicate the entity `path` names, beside it, one commit,
    /// selected. An icon variant duplicates its file the same way.
    fn duplicate_data(&mut self, target: DataTarget) {
        if matches!(target, DataTarget::OverlayButton(_, _)) {
            return;
        }
        let scope = target.path();
        let program_id = target.program();
        let before = match target {
            DataTarget::Variant(_, item, _) => {
                let ids: HashSet<EntityId<kind::Variant>> = self
                    .handle
                    .library()
                    .variants(item)
                    .map(|variants| variants.entries().map(|(id, _, ())| id).collect())
                    .unwrap_or_default();
                DataIdSet::Variant(ids)
            }
            DataTarget::Program(_) => {
                DataIdSet::Program(self.program_names.iter().map(|(id, _)| *id).collect())
            }
            DataTarget::Item(_, _)
            | DataTarget::Point(_, _)
            | DataTarget::SearchArea(_, _)
            | DataTarget::Mask(_, _)
            | DataTarget::Atlas(_, _)
            | DataTarget::OverlayButton(_, _) => {
                let library = self.handle.library().clone();
                let bucket = self.data_bucket;
                let (_, program) = library
                    .programs()
                    .by_id(program_id)
                    .expect("duplicate target's program");
                let kind = target.kind();
                let kind = match kind {
                    EntityKind::Of(kind) => kind,
                    _ => unreachable!("entity target"),
                };
                capture_data_ids(program, bucket, kind)
            }
        };
        let op = {
            let library = self.handle.library().clone();
            match target {
                DataTarget::Program(id) => {
                    Op::duplicate(library.target::<kind::Program>(id).expect("program held"))
                }
                DataTarget::Item(_, id) => {
                    Op::duplicate(library.target::<kind::Item>(id).expect("item held"))
                }
                DataTarget::Point(_, id) => {
                    Op::duplicate(library.target::<kind::Point>(id).expect("point held"))
                }
                DataTarget::SearchArea(_, id) => Op::duplicate(
                    library
                        .target::<kind::SearchArea>(id)
                        .expect("search area held"),
                ),
                DataTarget::Mask(_, id) => {
                    Op::duplicate(library.target::<kind::Mask>(id).expect("mask held"))
                }
                DataTarget::Atlas(_, id) => {
                    Op::duplicate(library.target::<kind::Atlas>(id).expect("atlas held"))
                }
                DataTarget::OverlayButton(_, _) => {
                    unreachable!("overlay buttons are not duplicable (guarded above)")
                }
                DataTarget::Variant(_, _, id) => {
                    Op::duplicate(library.target::<kind::Variant>(id).expect("variant held"))
                }
            }
        };
        if !self.commit_ops(vec![op], &scope) {
            return;
        }
        self.refresh_derived();
        match before {
            DataIdSet::Program(ids) => self.select_new_program(&ids),
            DataIdSet::Variant(ids) => {
                if let DataTarget::Variant(_, item, _) = target {
                    let library = self.handle.library().clone();
                    if let Some(variants) = library.variants(item) {
                        if let Some((id, _, ())) =
                            variants.entries().find(|(id, _, ())| !ids.contains(id))
                        {
                            self.selected_variant = Some(id);
                        }
                    }
                }
            }
            other => self.select_new_data_entity(program_id, &other),
        }
    }

    /// Rename the entity `path` names to the name-row text, one
    /// commit (every reference and file follows in persist). A
    /// variant's rename is two-phase: the row menu's Rename only
    /// opens its inline editor; the editor's Rename commits.
    fn rename_data(&mut self, target: DataTarget) {
        match target {
            DataTarget::Variant(program, item, id) => {
                if self.renaming_variant != Some(id) {
                    self.renaming_variant = Some(id);
                    self.variant_rename_text = self
                        .handle
                        .library()
                        .variants(item)
                        .and_then(|variants| variants.by_id(id))
                        .map(|(name, ())| name.as_str().to_string())
                        .unwrap_or_default();
                    self.selected_variant = Some(id);
                    let _ = program;
                    return;
                }
                let to =
                    EntityName::<kind::Variant>::new(self.variant_rename_text.trim().to_string());
                let current = self
                    .handle
                    .library()
                    .variants(item)
                    .and_then(|variants| variants.by_id(id))
                    .map(|(name, ())| name.clone());
                if current.as_ref() == Some(&to) {
                    self.renaming_variant = None;
                    return;
                }
                let pending = PendingRename::Variant { id, to };
                let scope = DataTarget::Variant(program, item, id).path();
                self.commit_rename(&pending, &scope);
            }
            DataTarget::Program(id) => {
                let to = EntityName::<kind::Program>::new(self.data_rename_text.trim().to_string());
                let current = self
                    .handle
                    .library()
                    .programs()
                    .by_id(id)
                    .map(|(name, _)| name.clone());
                if current.as_ref() == Some(&to) {
                    return;
                }
                let pending = PendingRename::Program { id, to };
                self.commit_rename(&pending, &program_path(id));
            }
            DataTarget::OverlayButton(_, _) => {
                // Not a Rename-command kind: its macro picker
                // renames it (see `rename_overlay_button`).
            }
            DataTarget::Item(_, _)
            | DataTarget::Point(_, _)
            | DataTarget::SearchArea(_, _)
            | DataTarget::Mask(_, _)
            | DataTarget::Atlas(_, _) => {
                self.rename_data_entity(target);
            }
        }
    }

    /// Rename a non-variant program entity to the name-row text
    /// (through the rename door, `commit_rename`).
    fn rename_data_entity(&mut self, target: DataTarget) {
        let scope = target.path();
        let pending = PendingRename::Entity(target);
        self.commit_rename(&pending, &scope);
    }

    /// Point the selected overlay button at the macro `picked`:
    /// choosing another macro in its form renames the button (its
    /// name is its macro's), through the rename door — there is
    /// no rename op for a button, so it lands as delete + create
    /// under the new macro's name in one commit, asking first
    /// when that macro already has a button (`entities.md`).
    fn rename_overlay_button(&mut self, picked: &str) {
        let (Some(program_id), Some(DataSelection::OverlayButton(id))) =
            (self.selected_program, self.selected_data)
        else {
            return;
        };
        if selection_name(self.handle.library(), DataSelection::OverlayButton(id)).as_deref()
            == Some(picked)
        {
            return;
        }
        let pending = PendingRename::OverlayButton {
            program: program_id,
            button: id,
            picked: picked.to_string(),
        };
        let scope = DataSelection::OverlayButton(id).path(program_id);
        self.commit_rename(&pending, &scope);
    }

    fn macro_at(&self, path: &Path) -> Option<EntityId<kind::Macro>> {
        path.segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
    }

    fn writable(&mut self) -> bool {
        self.handle.writer().is_some()
    }

    fn undo_state(&mut self) -> sqyre_persist::UndoState {
        self.handle
            .writer()
            .map(|writer| writer.undo_state())
            .unwrap_or_default()
    }

    /// Whether `command` at `path` may run right now — the one table
    /// every offer of a command (button, menu, shortcut, palette)
    /// reads, and dispatch re-checks (`shell.md` Commands). While a
    /// macro runs, every command that changes it is unavailable.
    /// Whether `command` may act on a Data Editor target: the
    /// entity exists, its kind allows the change, a fixed entity
    /// (General, Original, the hub button) is neither renamed nor
    /// deleted, and an item keeps its last variant.
    fn data_command_may(&self, target: DataTarget, command: Command) -> bool {
        let library = self.handle.library();
        let name: Option<String> = match target {
            DataTarget::Program(id) => library
                .programs()
                .by_id(id)
                .map(|(name, _)| name.as_str().to_string()),
            DataTarget::Variant(_, item, id) => library
                .variants(item)
                .and_then(|variants| variants.by_id(id))
                .map(|(name, ())| name.as_str().to_string()),
            DataTarget::Item(_, id) => selection_name(library, DataSelection::Item(id)),
            DataTarget::Point(_, id) => selection_name(library, DataSelection::Point(id)),
            DataTarget::SearchArea(_, id) => selection_name(library, DataSelection::SearchArea(id)),
            DataTarget::Mask(_, id) => selection_name(library, DataSelection::Mask(id)),
            DataTarget::Atlas(_, id) => selection_name(library, DataSelection::Atlas(id)),
            DataTarget::OverlayButton(_, id) => {
                selection_name(library, DataSelection::OverlayButton(id))
            }
        };
        let Some(name) = name else {
            return false;
        };
        let kind = target.kind();
        let fixed = kind.spec().is_fixed(&sqyre_domain::NameKey::of(&name));
        let allowed = |op: sqyre_domain::OpKind| kind.ops().contains(&op);
        match command {
            Command::Duplicate => allowed(sqyre_domain::OpKind::Duplicate),
            Command::Rename => !fixed && allowed(sqyre_domain::OpKind::Rename),
            Command::Delete => {
                if fixed || !allowed(sqyre_domain::OpKind::Delete) {
                    return false;
                }
                match target {
                    DataTarget::Variant(_, item, _) => library
                        .variants(item)
                        .map(|variants| variants.len() > 1)
                        .unwrap_or(false),
                    _ => true,
                }
            }
            _ => false,
        }
    }

    fn command_enabled(&mut self, path: &Path, command: Command) -> bool {
        let running = self.running.is_some();
        match command {
            Command::New => self.writable() && !running,
            Command::Duplicate | Command::Rename => {
                // A Data Editor target by its path, else a macro.
                if let Some(target) = data_target_at(path) {
                    return self.data_command_may(target, command) && self.writable() && !running;
                }
                self.macro_at(path)
                    .is_some_and(|id| self.handle.library().macros().by_id(id).is_some())
                    && self.writable()
                    && !running
            }
            Command::Delete => {
                // A broken program's only command, a Data Editor
                // target's delete, a broken macro's only command,
                // and a loaded macro's delete with everything else.
                let broken_program = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field("broken-program")))
                    && self.selected_broken_program.is_some();
                if broken_program {
                    return self.writable() && !running;
                }
                if let Some(target) = data_target_at(path) {
                    return self.data_command_may(target, command) && self.writable() && !running;
                }
                // An action's delete (the Delete shortcut on the
                // tree selection): every action but the root loop,
                // which is the macro's own shape, in the selected
                // macro.
                let action_id = path.segments().iter().find_map(|segment| match segment {
                    Segment::Action(id) => Some(*id),
                    _ => None,
                });
                if let Some(action_id) = action_id {
                    let exists = self.selected_macro.is_some_and(|id| {
                        self.handle
                            .library()
                            .macros()
                            .by_id(id)
                            .is_some_and(|(_, macro_)| {
                                macro_.root.id != action_id
                                    && macro_.root.find_by_id(action_id).is_some()
                            })
                    });
                    return exists && self.writable() && !running;
                }
                // A declared variable's delete (the Variables view).
                let variable_id = path.segments().iter().find_map(|segment| match segment {
                    Segment::Variable(id) => Some(*id),
                    _ => None,
                });
                if let Some(variable_id) = variable_id {
                    let exists = self.selected_macro.is_some_and(|id| {
                        self.handle
                            .library()
                            .macros()
                            .by_id(id)
                            .is_some_and(|(_, macro_)| {
                                macro_.variable_decls.by_id(variable_id).is_some()
                            })
                    });
                    return exists && self.writable() && !running;
                }
                let loaded = self
                    .macro_at(path)
                    .is_some_and(|id| self.handle.library().macros().by_id(id).is_some());
                let broken = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field("broken")))
                    && self.selected_broken.is_some();
                (loaded || broken) && self.writable() && !running
            }
            Command::Move => self.keyboard_move(path).is_some() && self.writable() && !running,
            Command::Save => {
                if self.page == PageKind::Macros && self.macro_view == MacroCenterKind::YamlBuilder
                {
                    return self.writable() && !running && self.yaml_text != self.yaml_loaded_text;
                }
                // By path: an action's strip saves its draft, a macro's
                // strip the meta draft, a variable's strip the variable,
                // a Data Editor entity's or program's strip the data draft.
                if let Some(target) = data_target_at(path) {
                    let _ = target;
                    return self.data_draft.is_some()
                        && self.data_dirty
                        && self.writable()
                        && !running;
                }
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft.is_some() && self.draft_dirty && self.writable() && !running
                } else if has_variable {
                    self.var_draft.is_some() && self.var_dirty && self.writable() && !running
                } else {
                    self.meta_draft.is_some() && self.meta_dirty && self.writable() && !running
                }
            }
            Command::Revert => {
                if data_target_at(path).is_some() {
                    return self.data_draft.is_some();
                }
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft.is_some()
                } else if has_variable {
                    self.var_draft.is_some()
                } else {
                    self.meta_draft.is_some()
                }
            }
            Command::Undo => {
                let undo = self.undo_state();
                self.writable() && !running && undo.can_undo
            }
            Command::Redo => {
                let undo = self.undo_state();
                self.writable() && !running && undo.can_redo
            }
            Command::RunMacro => {
                !running
                    && self.macro_at(path).is_some_and(|id| {
                        self.macro_names
                            .iter()
                            .any(|(mid, _, runnable, _)| *mid == id && *runnable)
                    })
            }
            Command::StopRun => running,
            Command::DismissWarnings => self
                .problems
                .lock()
                .iter()
                .any(|p| p.severity == Severity::Warning),
        }
    }

    /// The keyboard move `path` names: an action plus a
    /// `Field("move-up")` / `Field("move-down")` segment, resolved to
    /// the adjacent slot in its own list.
    fn keyboard_move(&self, path: &Path) -> Option<sqyre_ui::TreeMove> {
        let down = path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("move-down")));
        let up = path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("move-up")));
        if down == up {
            return None;
        }
        let action_id = path.segments().iter().find_map(|segment| match segment {
            Segment::Action(id) => Some(*id),
            _ => None,
        })?;
        let root = self
            .selected_macro
            .and_then(|id| self.handle.library().macros().by_id(id))
            .map(|(_, macro_)| &macro_.root)?;
        let (to, slot) = adjacent_slot(root, action_id, down)?;
        Some(sqyre_ui::TreeMove {
            source: action_id,
            to,
            slot,
        })
    }

    fn duplicate_selected(&mut self, path: &Path) {
        let Some(id) = path
            .segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
        else {
            return;
        };
        let Some(target) = self.handle.library().target::<kind::Macro>(id) else {
            return;
        };
        let before = existing_macro_ids(self);
        let scope = Path::macro_(id);
        if self.commit_ops(vec![Op::duplicate(target)], &scope) {
            self.refresh_derived();
            select_new_macro(self, &before);
        }
    }

    fn new_macro(&mut self) {
        let before = existing_macro_ids(self);
        let scope = Path::root();
        let created = Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("New Macro"),
            MacroMeta::default(),
        );
        if self.commit_ops(vec![created], &scope) {
            self.refresh_derived();
            select_new_macro(self, &before);
        }
    }

    /// Where a new action goes: into the selected branch's children,
    /// after the selected action in its list, or at the root loop's
    /// end when nothing is selected.
    fn insert_place(&self, root: &Action) -> (sqyre_domain::TreeNodeRef, sqyre_domain::InsertSlot) {
        use sqyre_domain::{InsertSlot, TreeNodeRef};
        match self.selected_action {
            Some(selected) if root.find_by_id(selected).is_some_and(|a| a.is_branch()) => {
                (TreeNodeRef::Action(selected), InsertSlot::Last)
            }
            Some(selected) => adjacent_slot(root, selected, true).unwrap_or_else(|| {
                (
                    containing_list_of(root, selected).unwrap_or(TreeNodeRef::Action(root.id)),
                    InsertSlot::Last,
                )
            }),
            None => (TreeNodeRef::Action(root.id), InsertSlot::Last),
        }
    }

    /// Insert a blank action of `action_type` at the selected place.
    /// One commit; the new action is selected.
    fn insert_action(&mut self, action_type: sqyre_domain::ActionType) {
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        let Some(root) = self
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .map(|(_, macro_)| macro_.root.clone())
        else {
            return;
        };
        let (parent, slot) = self.insert_place(&root);
        let before: HashSet<EntityId<kind::Action>> =
            self.tree_rows.iter().map(|r| r.node.owner()).collect();
        let blank = Action::new(sqyre_domain::ActionKind::blank(action_type));
        let scope = Path::macro_(macro_id);
        let insert = Op::create::<Action>(sqyre_persist::InTree { parent, slot }, blank);
        if self.commit_ops(vec![insert], &scope) {
            self.refresh_derived();
            if let Some(row) = self
                .tree_rows
                .iter()
                .find(|r| !before.contains(&r.node.owner()))
            {
                self.selected_action = Some(row.node.owner());
            }
            self.tree_popup = None;
        }
    }

    fn move_action(&mut self, moved: sqyre_ui::TreeMove) {
        let Some(target) = self.handle.library().target::<kind::Action>(moved.source) else {
            return;
        };
        let scope = Path::action(moved.source);
        if self.commit_ops(vec![Op::move_action(target, moved.to, moved.slot)], &scope) {
            self.refresh_derived();
        }
    }

    fn run_command(&mut self, path: &Path, command: Command) {
        // Dispatch re-checks enablement: a command offered while disabled
        // (a shortcut, a palette entry, a stale menu) does nothing.
        if !self.command_enabled(path, command) {
            return;
        }
        match command {
            Command::RunMacro => self.launch_selected(),
            Command::StopRun => self.bridges.stop.raise(),
            Command::Save => {
                if self.page == PageKind::Macros && self.macro_view == MacroCenterKind::YamlBuilder
                {
                    self.apply_yaml();
                    return;
                }
                if data_target_at(path).is_some() {
                    self.save_data();
                    return;
                }
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.save_draft();
                } else if has_variable {
                    self.save_var();
                } else {
                    self.save_meta();
                }
            }
            Command::Revert => {
                if data_target_at(path).is_some() {
                    self.data_draft = None;
                    self.data_base = None;
                    self.data_dirty = false;
                    let scope = self.data_scope();
                    self.problems.lock().retain_not_at(&scope);
                    return;
                }
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
                    if let Some(id) = self.selected_action {
                        self.problems.lock().retain_not_at(&Path::action(id));
                    }
                } else if has_variable {
                    self.var_draft = None;
                    self.var_base = None;
                    self.var_dirty = false;
                    if let Some(id) = self.selected_variable {
                        self.problems.lock().retain_not_at(&variable_path(id));
                    }
                } else {
                    self.meta_draft = None;
                    self.meta_base = None;
                    self.meta_dirty = false;
                    if let Some(id) = self.selected_macro {
                        self.problems.lock().retain_not_at(&Path::macro_(id));
                    }
                }
            }
            Command::Undo => self.undo_redo(true),
            Command::Redo => self.undo_redo(false),
            Command::Rename => {
                if let Some(target) = data_target_at(path) {
                    self.rename_data(target);
                } else {
                    self.rename_selected(path);
                }
            }
            Command::Delete => self.request_delete(path),
            Command::New => {
                if self.page == PageKind::Data {
                    // The centre list's search row New makes an entity
                    // of the active tab; the program list's, a program.
                    if path
                        .segments()
                        .iter()
                        .any(|segment| matches!(segment, Segment::Named("center")))
                    {
                        self.new_data_entity(path);
                    } else {
                        self.new_program();
                    }
                    return;
                }
                // A picker pick names the type in its path; anything
                // else at the root is a new macro.
                let picked = path.segments().iter().find_map(|segment| match segment {
                    Segment::Named(name) => sqyre_domain::action_type_table()
                        .iter()
                        .find(|meta| meta.label == *name)
                        .map(|meta| meta.action_type),
                    _ => None,
                });
                match picked {
                    Some(action_type) => self.insert_action(action_type),
                    None => self.new_macro(),
                }
            }
            Command::Duplicate => {
                if let Some(target) = data_target_at(path) {
                    self.duplicate_data(target);
                } else {
                    self.duplicate_selected(path);
                }
            }
            Command::DismissWarnings => self.problems.lock().dismiss_warnings(),
            Command::Move => {
                if let Some(moved) = self.keyboard_move(path) {
                    self.move_action(moved);
                }
            }
        }
    }
}

/// The slot beside `action_id` in its own list: before its previous
/// sibling (up) or after its next one (down). `None` at either end,
/// and for the root itself, which has no containing list.
fn adjacent_slot(
    root: &Action,
    action_id: EntityId<kind::Action>,
    down: bool,
) -> Option<(sqyre_domain::TreeNodeRef, sqyre_domain::InsertSlot)> {
    use sqyre_domain::{InsertSlot, TreeNodeRef};
    fn in_list(
        list: TreeNodeRef,
        kids: &[Action],
        action_id: EntityId<kind::Action>,
        down: bool,
    ) -> Option<(TreeNodeRef, InsertSlot)> {
        let pos = kids.iter().position(|a| a.id == action_id)?;
        if down {
            kids.get(pos + 1)
                .map(|next| (list, InsertSlot::After(next.id)))
        } else {
            (pos > 0).then(|| (list, InsertSlot::Before(kids[pos - 1].id)))
        }
    }
    fn search(
        action: &Action,
        action_id: EntityId<kind::Action>,
        down: bool,
    ) -> Option<(TreeNodeRef, InsertSlot)> {
        if let Some(found) = in_list(
            TreeNodeRef::Action(action.id),
            action.children(),
            action_id,
            down,
        ) {
            return Some(found);
        }
        if let Some(kids) = action.else_children() {
            if let Some(found) = in_list(
                TreeNodeRef::ElseFolder {
                    parent_id: action.id,
                },
                kids,
                action_id,
                down,
            ) {
                return Some(found);
            }
        }
        for child in action.children() {
            if let Some(found) = search(child, action_id, down) {
                return Some(found);
            }
        }
        for child in action.else_children().unwrap_or(&[]) {
            if let Some(found) = search(child, action_id, down) {
                return Some(found);
            }
        }
        None
    }
    search(root, action_id, down)
}

/// The list holding `action_id`, from the macro root.
fn containing_list_of(
    root: &Action,
    action_id: EntityId<kind::Action>,
) -> Option<sqyre_domain::TreeNodeRef> {
    use sqyre_domain::TreeNodeRef;
    fn search(action: &Action, action_id: EntityId<kind::Action>) -> Option<TreeNodeRef> {
        if action.children().iter().any(|a| a.id == action_id) {
            return Some(TreeNodeRef::Action(action.id));
        }
        if action
            .else_children()
            .is_some_and(|kids| kids.iter().any(|a| a.id == action_id))
        {
            return Some(TreeNodeRef::ElseFolder {
                parent_id: action.id,
            });
        }
        for child in action.children() {
            if let Some(found) = search(child, action_id) {
                return Some(found);
            }
        }
        for child in action.else_children().unwrap_or(&[]) {
            if let Some(found) = search(child, action_id) {
                return Some(found);
            }
        }
        None
    }
    search(root, action_id)
}

/// Derived coordinate geometries for the walk's canvases, from
/// the library snapshot. Bucket choice mirrors the executor's
/// placement rule: the bucket recorded at the primary monitor's
/// resolution when it holds the name, else the first that does
/// (map order). Non-literal edges have no geometry (the canvas
/// stays hidden; numeric editing still works).
/// The picker options one run Prompt question offers, from the
/// library snapshot the run launched with: each kind's catalog
/// list as `Program~Name` answers (a search area also carries
/// its grid, for the cell pick).
fn build_prompt_questions(
    questions: &[sqyre_domain::PromptQuestion],
    library: &sqyre_persist::Library,
) -> Vec<PromptDisplayQuestion> {
    use sqyre_domain::PROGRAM_DELIMITER;
    let wire = |program: &str, name: &str| format!("{program}{PROGRAM_DELIMITER}{name}");
    questions
        .iter()
        .map(|question| {
            let mut options = Vec::new();
            match question.kind {
                PromptQuestionKind::Text => {}
                PromptQuestionKind::Point | PromptQuestionKind::Atlas => {
                    for (program_name, program) in library.programs().iter() {
                        let program_str = program_name.as_str();
                        match question.kind {
                            PromptQuestionKind::Point => {
                                let mut seen: Vec<String> = Vec::new();
                                for bucket in program.coordinates.values() {
                                    for (name, _) in bucket.points.iter() {
                                        let wire = wire(program_str, name.as_str());
                                        if !seen.contains(&wire) {
                                            seen.push(wire.clone());
                                            options.push(PromptOptionRow {
                                                label: wire.clone(),
                                                wire,
                                                grid: None,
                                            });
                                        }
                                    }
                                }
                            }
                            _ => {
                                for (name, _) in program.atlases.iter() {
                                    options.push(PromptOptionRow {
                                        label: format!("{} · {}", program_str, name.as_str()),
                                        wire: wire(program_str, name.as_str()),
                                        grid: None,
                                    });
                                }
                            }
                        }
                    }
                }
                PromptQuestionKind::SearchArea => {
                    for (program_name, program) in library.programs().iter() {
                        let program_str = program_name.as_str();
                        let mut seen: Vec<String> = Vec::new();
                        for bucket in program.coordinates.values() {
                            for (name, area) in bucket.search_areas.iter() {
                                let wire = wire(program_str, name.as_str());
                                if !seen.contains(&wire) {
                                    seen.push(wire.clone());
                                    options.push(PromptOptionRow {
                                        label: wire.clone(),
                                        wire,
                                        grid: Some((
                                            i32::try_from(area.rows.get()).unwrap_or(i32::MAX),
                                            i32::try_from(area.cols.get()).unwrap_or(i32::MAX),
                                        )),
                                    });
                                }
                            }
                        }
                    }
                }
                PromptQuestionKind::Item => {
                    for (program_name, program) in library.programs().iter() {
                        let program_str = program_name.as_str();
                        for (name, _) in program.items.iter() {
                            let wire = wire(program_str, name.as_str());
                            options.push(PromptOptionRow {
                                label: wire.clone(),
                                wire,
                                grid: None,
                            });
                        }
                    }
                }
            }
            PromptDisplayQuestion {
                label: question.label.clone(),
                variable: question.variable_name.as_str().to_string(),
                kind: question.kind,
                options,
            }
        })
        .collect()
}

/// How many sections a log's entries divide into (Start, when
/// entries precede the first attempt, plus one per Section).
fn log_section_count(entries: &[sqyre_ports::LogEntry]) -> usize {
    let has_start = entries
        .first()
        .is_some_and(|entry| !matches!(entry, sqyre_ports::LogEntry::Section(_)));
    entries
        .iter()
        .filter(|entry| matches!(entry, sqyre_ports::LogEntry::Section(_)))
        .count()
        + usize::from(has_start)
}

/// Revoking the portal grants marks the portal rows needed
/// again (settings-preferences.md), before the re-probe lands.
fn mark_portal_revoked(rows: &mut [sqyre_probe::PermissionRow]) {
    for row in rows.iter_mut() {
        if row.revoked_to_needed() {
            row.status = sqyre_probe::PermStatus::Needed;
            row.detail = Some("Portal grant revoked.".into());
            row.setup_steps.clear();
        }
    }
}

fn build_coord_geometries(
    library: &sqyre_persist::Library,
    data: &sqyre_persist::DataDir,
    primary: Option<Resolution>,
) -> sqyre_ui::CoordGeometries {
    use sqyre_domain::{Coordinates, NameKey};
    use sqyre_ui::{AreaGeometry, PointGeometry};

    fn pick<'a, T>(
        buckets: &'a std::collections::BTreeMap<Resolution, Coordinates>,
        primary: Option<Resolution>,
        mut at: impl FnMut(&'a Coordinates) -> Option<T>,
    ) -> Option<(Resolution, T)>
    where
        T: 'a,
    {
        let mut first = None;
        for (resolution, coordinates) in buckets {
            if let Some(found) = at(coordinates) {
                if Some(*resolution) == primary {
                    return Some((*resolution, found));
                }
                if first.is_none() {
                    first = Some((*resolution, found));
                }
            }
        }
        first
    }

    let mut geometries = sqyre_ui::CoordGeometries::new();
    for (_program_id, program_name, program) in library.programs().entries() {
        let mut area_names: Vec<(NameKey, &EntityName<kind::SearchArea>)> = Vec::new();
        let mut point_names: Vec<(NameKey, &EntityName<kind::Point>)> = Vec::new();
        for coordinates in program.coordinates.values() {
            for (_id, name, _area) in coordinates.search_areas.entries() {
                if !area_names.iter().any(|(key, _)| *key == *name.key()) {
                    area_names.push((name.key().clone(), name));
                }
            }
            for (_id, name, _point) in coordinates.points.entries() {
                if !point_names.iter().any(|(key, _)| *key == *name.key()) {
                    point_names.push((name.key().clone(), name));
                }
            }
        }
        for (_key, area_name) in &area_names {
            let Some((resolution, area)) = pick(&program.coordinates, primary, |coordinates| {
                coordinates
                    .search_areas
                    .entries()
                    .find(|(_id, name, _area)| name.key() == area_name.key())
                    .map(|(_id, _name, area)| area)
            }) else {
                continue;
            };
            let rect = (
                area.left_x.as_literal_i32(),
                area.top_y.as_literal_i32(),
                area.right_x.as_literal_i32(),
                area.bottom_y.as_literal_i32(),
            );
            let (Some(l), Some(t), Some(r), Some(b)) = rect else {
                continue;
            };
            let image = library
                .search_area_file(data, program_name.key(), area_name.key())
                .and_then(|path| std::fs::read(path).ok())
                .map(std::sync::Arc::from);
            geometries.insert_area(
                program_name,
                area_name,
                AreaGeometry {
                    monitor_size: (resolution.width.get(), resolution.height.get()),
                    rect: (l, t, r, b),
                    grid: (area.rows.get(), area.cols.get()),
                    image,
                },
            );
        }
        for (_key, point_name) in &point_names {
            let Some((resolution, point)) = pick(&program.coordinates, primary, |coordinates| {
                coordinates
                    .points
                    .entries()
                    .find(|(_id, name, _point)| name.key() == point_name.key())
                    .map(|(_id, _name, point)| point)
            }) else {
                continue;
            };
            let (Some(x), Some(y)) = (point.x.as_literal_i32(), point.y.as_literal_i32()) else {
                continue;
            };
            geometries.insert_point(
                program_name,
                point_name,
                PointGeometry {
                    monitor_size: (resolution.width.get(), resolution.height.get()),
                    point: (x, y),
                },
            );
        }
    }
    geometries
}

/// The resolution bucket the Data Editor lists points and search
/// areas in: the one recorded at the primary resolution when the
/// program has it, else the first (map order) — the executor's
/// placement pick, so the editor shows what a run would place.
fn active_bucket(
    program: &sqyre_domain::Program,
    primary: Option<Resolution>,
) -> Option<Resolution> {
    match primary {
        Some(resolution) if program.coordinates.contains_key(&resolution) => Some(resolution),
        _ => program.coordinates.keys().next().copied(),
    }
}

/// Whether `selection` still names an entity of `program` (a point
/// or search area in any bucket).
fn selection_exists(program: &sqyre_domain::Program, selection: DataSelection) -> bool {
    match selection {
        DataSelection::Item(id) => program.items.by_id(id).is_some(),
        DataSelection::Point(id) => program
            .coordinates
            .values()
            .any(|c| c.points.by_id(id).is_some()),
        DataSelection::SearchArea(id) => program
            .coordinates
            .values()
            .any(|c| c.search_areas.by_id(id).is_some()),
        DataSelection::Mask(id) => program.masks.by_id(id).is_some(),
        DataSelection::Atlas(id) => program.atlases.by_id(id).is_some(),
        DataSelection::OverlayButton(id) => program.overlay_buttons.by_id(id).is_some(),
    }
}

fn existing_macro_ids(app: &SqyreApp) -> HashSet<EntityId<kind::Macro>> {
    app.macro_names.iter().map(|(id, _, _, _)| *id).collect()
}

fn select_new_macro(app: &mut SqyreApp, before: &HashSet<EntityId<kind::Macro>>) {
    if let Some((id, _, _, _)) = app
        .macro_names
        .iter()
        .find(|(id, _, _, _)| !before.contains(id))
    {
        app.selected_macro = Some(*id);
        app.selected_action = None;
        app.draft = None;
        app.draft_base = None;
        app.draft_dirty = false;
        if let Some((name, macro_)) = app.handle.library().macros().by_id(*id) {
            app.rename_text = name.as_str().to_string();
            app.tree_rows = view::build_tree_rows(&macro_.root);
        }
    }
}

impl App for SqyreApp {
    type Root<'a> = ShellRootView<'a>;

    fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
        self.adopt_overlay_run();
        self.poll_jobs();
        self.poll_tray();
        // Here, not in `apply`: keys and picks arrive from the hook
        // and the grab, in frames that raise no intent.
        self.poll_key_record();
        self.poll_screen_pick();
        if let Some((started, events)) = self.bridges.recording.take_finished() {
            self.insert_recorded(started, &events);
        }
        let _ = self.bridges.recording.take_cancelled();
        self.sync_overlay_frame();
        // Page-shell syncs: the probe job, the chooser queue, the
        // run Prompt's drafts, and the Logs window's follow.
        self.poll_permissions();
        self.drain_fired();
        self.sync_prompt();
        self.sync_logs();
        self.sync_window_picker();
        self.poll_window_picker();
        self.sync_image_pick();
        self.poll_image_pick();
        let palette_open_now = self.palette_open && !self.palette_seen_open;
        self.palette_seen_open = self.palette_open;
        let window_open_now = self.window_picker.is_some() && !self.window_picker_seen_open;
        self.window_picker_seen_open = self.window_picker.is_some();
        self.refresh_problem_flags();
        self.ensure_draft();
        self.ensure_meta_draft();
        self.ensure_var_draft();
        self.ensure_data_draft();
        if self.data_derived_for
            != Some(DataDerivationKey {
                program: self.selected_program,
                selection: self.selected_data,
                variant: self.selected_variant,
            })
        {
            self.derive_data_images();
        }
        self.ensure_yaml_loaded();
        // The popups go with the toolbar they hang from.
        if self.page != PageKind::Macros
            || self.macro_view != MacroCenterKind::Tree
            || self.selected_macro.is_none()
            || self.bridges.recording.status().is_some()
        {
            self.tree_popup = None;
        }
        let undo = if self.running.is_some() {
            sqyre_persist::UndoState::default()
        } else {
            self.undo_state()
        };
        let selected = self.selected_macro;
        let macro_path = selected.map(Path::macro_);
        let rename_enabled = macro_path
            .as_ref()
            .is_some_and(|path| self.command_enabled(path, Command::Rename));
        let confirm_delete = self
            .pending_delete
            .as_ref()
            .map(|pending| (pending.path.clone(), pending.message.clone()));
        let broken = self.selected_broken.as_ref().and_then(|name| {
            self.handle
                .library()
                .broken_macros()
                .iter()
                .find(|b| b.name() == name)
                .map(|b| (name.as_str().to_string(), b.error().to_string()))
        });
        let broken_delete_enabled = broken.is_some()
            && macro_path.is_none()
            && self.command_enabled(&broken_path(), Command::Delete);
        let can_run = selected.is_some_and(|id| {
            self.macro_names
                .iter()
                .any(|(mid, _, runnable, _)| *mid == id && *runnable)
        });
        let dirty = self.draft_dirty;
        let (errors, warnings, first, newest_since) = {
            let problems = self.problems.lock();
            let errors = problems
                .iter()
                .filter(|p| p.severity == Severity::Error)
                .count();
            let warnings = problems
                .iter()
                .filter(|p| p.severity == Severity::Warning)
                .count();
            let newest = problems.iter().max_by_key(|p| p.since);
            (
                errors,
                warnings,
                newest.map(|p| p.message.clone()).unwrap_or_default(),
                newest.map_or(0, |p| p.since),
            )
        };
        let theme = self.current_theme();
        if self.macro_view == MacroCenterKind::Variables {
            self.runtime_snapshot = self
                .shared
                .live_vars
                .snapshot()
                .into_iter()
                .map(|(name, value)| (name.as_str().to_string(), value))
                .collect();
        }
        let yaml_can_apply = self.yaml_text != self.yaml_loaded_text && self.writable();
        let yaml_apply_path = match &self.yaml_source {
            Some(YamlSource::Loaded(id)) => Path::macro_(*id),
            Some(YamlSource::Broken(_)) => broken_path(),
            None => Path::root(),
        };
        let yaml_apply_label = if self.yaml_source.is_some() {
            "Apply"
        } else {
            "Import"
        };
        // The Delete shortcut's target, taken before the Data
        // page's draft borrow below (data_scope reads the whole
        // app, which that borrow forbids).
        let selected_path = match self.page {
            PageKind::Macros if self.macro_view == MacroCenterKind::Variables => self
                .selected_variable
                .map(variable_path)
                .or_else(|| self.selected_macro.map(Path::macro_)),
            PageKind::Macros => self
                .selected_action
                .map(Path::action)
                .or_else(|| self.selected_macro.map(Path::macro_)),
            PageKind::Data => Some(self.data_scope()),
            PageKind::Settings => None,
        };
        // The reference picker, resolved before the Data page's
        // draft borrow below (it reads the whole app, which that
        // borrow forbids). Owned data only, so it can wait in a
        // local until the form below asks for it.
        let ref_picker = if self.macro_view == MacroCenterKind::Variables {
            None
        } else {
            self.ref_picker_view()
        };
        let data_page = if self.page == PageKind::Data {
            Some({
                let program_rename_enabled = self
                    .selected_program
                    .is_some_and(|id| self.command_enabled(&program_path(id), Command::Rename));
                let entity_path = self.data_scope();
                let entity_rename_enabled = self.data_draft.as_ref().is_some_and(|draft| {
                    !matches!(draft, DataDraft::Program(_) | DataDraft::OverlayButton(_))
                }) && self
                    .command_enabled(&entity_path, Command::Rename);
                let image_actions_enabled =
                    self.writable() && self.running.is_none() && self.image_pick.is_none();
                let variant_rename_enabled = match (
                    self.selected_program,
                    self.selected_data,
                    self.selected_variant,
                ) {
                    (Some(program), Some(DataSelection::Item(item)), Some(variant)) => self
                        .command_enabled(
                            &DataTarget::Variant(program, item, variant).path(),
                            Command::Rename,
                        ),
                    _ => false,
                };
                let broken_program = self.selected_broken_program.as_ref().and_then(|name| {
                    self.handle
                        .library()
                        .broken_programs()
                        .iter()
                        .find(|b| b.name() == name)
                        .map(|b| (name.as_str().to_string(), b.error().to_string()))
                });
                let broken_delete_enabled = broken_program.is_some()
                    && self.command_enabled(&broken_program_path(), Command::Delete);
                let monitor_size = self
                    .data_bucket
                    .map_or((1, 1), |bucket| (bucket.width.get(), bucket.height.get()));
                let variant_confirm = self
                    .pending_delete
                    .as_ref()
                    .filter(|pending| {
                        matches!(pending.path.segments().last(), Some(Segment::Variant(_)))
                    })
                    .map(|pending| (pending.path.clone(), pending.message.clone()));
                let mask_remove_confirm =
                    self.pending_delete
                        .as_ref()
                        .filter(|pending| {
                            pending.path.segments().iter().any(|segment| {
                                matches!(segment, Segment::Field("mask-image-remove"))
                            })
                        })
                        .map(|pending| (pending.path.clone(), pending.message.clone()));
                let data_confirm = self
                    .pending_delete
                    .as_ref()
                    .filter(|pending| {
                        pending.path == broken_program_path()
                            || pending
                                .path
                                .segments()
                                .iter()
                                .any(|segment| matches!(segment, Segment::Program(_)))
                    })
                    .map(|pending| (pending.path.clone(), pending.message.clone()));
                // The running-program row's icon and picker,
                // resolved before the draft borrow below like the
                // reference picker (disjoint fields of `self`).
                let program_icon_view = match &self.program_icon {
                    Some(ProgramIcon::Window(icon)) => Some(ProcessIconView::Rgba(icon)),
                    Some(ProgramIcon::Saved(bytes)) => Some(ProcessIconView::Bytes(bytes)),
                    None => None,
                };
                let window_picker_view =
                    self.window_picker.as_mut().map(|picker| WindowPickerView {
                        query: &mut picker.query,
                        rows: &picker.rows,
                        loading: picker.loading,
                        error: picker.error.as_deref(),
                        fresh: window_open_now,
                    });
                let (body, program_form) = match &mut self.data_draft {
                    Some(DataDraft::Item(draft)) => (
                        DataFormBody::Item(Box::new(ItemFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            draft: Some(draft),
                            dirty: self.data_dirty,
                            variants: &self.variant_rows,
                            selected_variant: self.selected_variant,
                            renaming: &mut self.renaming_variant,
                            rename_text: &mut self.variant_rename_text,
                            variant_rename_enabled,
                            pick_enabled: image_actions_enabled,
                            image_bytes: self.item_image_bytes.clone(),
                            item_path: entity_path.clone(),
                            zoom: &mut self.item_zoom,
                            confirm_delete: variant_confirm,
                        })),
                        None,
                    ),
                    Some(DataDraft::Point(draft)) => (
                        DataFormBody::Point(Box::new(PointFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            editor: Some(sqyre_ui::PointEditor {
                                point: &mut draft.value,
                                monitor_size,
                            }),
                            path: entity_path.clone(),
                            dirty: self.data_dirty,
                        })),
                        None,
                    ),
                    Some(DataDraft::SearchArea(draft)) => (
                        DataFormBody::SearchArea(Box::new(SearchAreaFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            editor: Some(sqyre_ui::SearchAreaEditor {
                                area: &mut draft.value,
                                monitor_size,
                                image: self.area_image_bytes.clone(),
                            }),
                            path: entity_path.clone(),
                            dirty: self.data_dirty,
                        })),
                        None,
                    ),
                    Some(DataDraft::Mask(draft)) => (
                        DataFormBody::Mask(Box::new(MaskFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            editor: Some(sqyre_ui::MaskEditor {
                                mask: &mut draft.value,
                                has_image: self.mask_has_image,
                                image_bytes: self.mask_image_bytes.as_deref(),
                                preview_bytes: self.mask_preview_bytes.as_deref(),
                                zoom: &mut self.mask_zoom,
                                scrim_state: &mut self.mask_scrim,
                            }),
                            path: entity_path.clone(),
                            dirty: self.data_dirty,
                            has_image: self.mask_has_image,
                            image_actions_enabled,
                            confirm_remove: mask_remove_confirm,
                        })),
                        None,
                    ),
                    Some(DataDraft::Atlas(draft)) => (
                        DataFormBody::Atlas(Box::new(AtlasFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            draft: Some(draft),
                            dirty: self.data_dirty,
                            member_paths: &self.atlas_member_paths,
                            candidates: &self.atlas_candidates,
                            path: entity_path.clone(),
                        })),
                        None,
                    ),
                    Some(DataDraft::OverlayButton(draft)) => (
                        DataFormBody::OverlayButton(Box::new(OverlayButtonFormView {
                            draft: Some(draft),
                            dirty: self.data_dirty,
                            path: entity_path.clone(),
                            current_macro: &self.overlay_current_macro,
                            macro_pick: &mut self.overlay_macro_pick,
                        })),
                        None,
                    ),
                    Some(DataDraft::Program(draft)) => (
                        DataFormBody::None(""),
                        Some(ProgramFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                program_rename_enabled,
                            ),
                            draft: Some(draft),
                            dirty: self.data_dirty,
                            icon: program_icon_view,
                            picker: window_picker_view,
                        }),
                    ),
                    None => (
                        DataFormBody::None(match self.data_tab {
                            DataTab::Programs => "",
                            DataTab::Items => "Select an item",
                            DataTab::Points => "Select a point",
                            DataTab::SearchAreas => "Select a search area",
                            DataTab::Masks => "Select a mask",
                            DataTab::Atlases => "Select an atlas",
                            DataTab::OverlayButtons => "Select an overlay button",
                        }),
                        None,
                    ),
                };
                let tab_index = self.data_tab.entity_index().unwrap_or(0);
                let sort: Option<&mut SortDir> = match self.data_tab {
                    DataTab::Programs => None,
                    DataTab::Items => match self.settings.ui.data_editor_items_sort.effective() {
                        sqyre_domain::CatalogItemSort::NameAsc
                        | sqyre_domain::CatalogItemSort::NameDesc => Some(&mut self.items_sort),
                        _ => None,
                    },
                    _ => Some(&mut self.entity_sorts[tab_index]),
                };
                Box::new(DataPageView {
                    list: ProgramListView {
                        programs: &self.program_rows,
                        selected: self.selected_program,
                        selected_broken: self
                            .selected_broken_program
                            .as_ref()
                            .map(|name| name.as_str()),
                        query: &mut self.program_query,
                        sort: &mut self.program_sort,
                        tab: self.data_tab,
                    },
                    center: DataCenterView {
                        tab: self.data_tab,
                        rows: &self.data_rows,
                        item_icons: &self.item_icons,
                        selected_path: self
                            .selected_data
                            .zip(self.selected_program)
                            .map(|(selection, program)| selection.path(program)),
                        query: &mut self.entity_queries[tab_index],
                        sort,
                        program_selected: self.selected_program.is_some(),
                        program_form,
                        broken: broken_program,
                        broken_delete_enabled,
                        confirm_delete: data_confirm,
                    },
                    form: DataFormView { body },
                })
            })
        } else {
            None
        };
        // The Permissions rows' offered actions, derived only
        // when the section shows (portal session, shortcut state).
        let permission_views: Vec<PermissionRowView<'_>> = if self.page == PageKind::Settings
            && self.selected_section == SettingsSection::Permissions
        {
            let portal = sqyre_probe::portal_session();
            let shortcuts = sqyre_probe::system_shortcuts_button();
            self.permission_rows
                .iter()
                .map(|row| PermissionRowView {
                    row,
                    share_label: (portal && row.id == "screen_recording").then_some(
                        if row.status == sqyre_probe::PermStatus::Granted {
                            "Change shared screen"
                        } else {
                            "Share screen"
                        },
                    ),
                    show_revoke: portal && row.portal_revocable(),
                    shortcuts_label: (row.id == "global_shortcuts")
                        .then_some(shortcuts)
                        .flatten(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let prompt_pending = self.prompt_service.pending();
        let overlays = ShellOverlaysView {
            palette_open: self.palette_open,
            palette_open_now,
            palette_query: &mut self.palette_query,
            palette_rows: &self.palette_row_views,
            palette_selected: &mut self.palette_selected,
            chooser_rows: (!self.chooser_rows.is_empty()).then_some(self.chooser_rows.as_slice()),
            key_record: self.key_record.as_ref().map(|record| view::KeyRecordView {
                chord_text: if record.chord.is_empty() {
                    String::new()
                } else {
                    Chord::new(&record.chord).to_string()
                },
                can_save: !record.chord.is_empty(),
            }),
            logs_open: &mut self.logs_open,
            logs: self.logs_action.map(|action_id| LogsWindowView {
                path: Path::action(action_id).child(Segment::Named("logs")),
                title: self.logs_title.clone(),
                rows: &self.logs_rows,
                query: &mut self.logs_query,
                expanded_image: self.logs_expanded,
                zoom_states: &mut self.logs_zoom_states,
                hovered: &mut self.logs_hovered,
            }),
            replace: self
                .pending_replace
                .as_ref()
                .map(|pending| ReplacePromptView {
                    message: pending.message.clone(),
                    lines: pending.lines.clone(),
                }),
            prompt: prompt_pending.as_ref().map(|pending| RunPromptView {
                message: pending.message.clone(),
                questions: &self.prompt_questions,
                answers: &mut self.prompt_answers,
                cells: &mut self.prompt_cells,
                fresh: self.prompt_focus_pending,
            }),
            suspended: self.bridges.recording.status().is_some()
                || self.pending_delete.is_some()
                || self.pending_replace.is_some()
                || self.key_record.is_some(),
            popup_open: self.tree_popup.is_some(),
            selected_path,
            page: self.page,
        };
        // This frame's paint takes the fresh prompt's focus.
        self.prompt_focus_pending = false;
        Frame {
            root: ShellRootView {
                root: SqyreRoot {
                    toolbar: ToolbarView {
                        pages: PageKind::LANDED,
                        current: self.page,
                        selected_macro: macro_path.clone(),
                        running_macro: self
                            .running_macro
                            .as_ref()
                            .map(|name| name.as_str().to_string()),
                        can_run,
                        undo,
                        left_open: self.settings.ui.left_panel_open,
                        right_open: self.settings.ui.right_panel_open,
                    },
                    status: StatusView {
                        errors,
                        warnings,
                        first,
                        newest_since,
                        seen_since: &mut self.status_seen,
                    },
                    page: match self.page {
                        PageKind::Macros => PageView::Macros(Box::new(MacroPageView {
                            list: MacroListView {
                                macros: &self.macro_rows,
                                selected,
                                selected_broken: self
                                    .selected_broken
                                    .as_ref()
                                    .map(|name| name.as_str()),
                                query: &mut self.macro_query,
                                sort: &mut self.macro_sort,
                                collapsed: &mut self.collapsed_groups,
                                macro_view: self.macro_view,
                            },
                            center: MacroCenterView {
                                rows: &self.tree_rows,
                                selected_action: self.selected_action,
                                macro_path: macro_path.clone().unwrap_or_default(),
                                rename_text: &mut self.rename_text,
                                rename_enabled,
                                confirm_delete,
                                broken,
                                broken_delete_enabled,
                                popup: &mut self.tree_popup,
                                meta: self.meta_draft.as_mut(),
                                meta_dirty: self.meta_dirty,
                                view: self.macro_view,
                                yaml: YamlBuilderView {
                                    text: &mut self.yaml_text,
                                    apply_path: yaml_apply_path,
                                    apply_label: yaml_apply_label,
                                    can_apply: yaml_can_apply,
                                },
                                ai: AiBuilderView {
                                    draft: &mut self.ai_draft,
                                    prompt: &self.ai_prompt,
                                    import: &mut self.ai_import,
                                },
                                recording_events: self
                                    .bridges
                                    .recording
                                    .status()
                                    .map(|status| status.events),
                                variables: VariablesCenterView {
                                    declared: &self.variable_rows,
                                    selected: self.selected_variable,
                                    runtime: &self.runtime_snapshot,
                                    builtins: &self.builtin_rows,
                                },
                            },
                            form: if self.macro_view == MacroCenterKind::Variables {
                                RightFormView::Variable(VariableFormView {
                                    draft: self.var_draft.as_mut(),
                                    variable_id: self.selected_variable,
                                    dirty: self.var_dirty,
                                })
                            } else if let Some(picker) = ref_picker {
                                RightFormView::RefPicker(picker)
                            } else {
                                RightFormView::Action(ActionFormView {
                                    draft: self.draft.as_mut(),
                                    action_id: self.selected_action,
                                    dirty,
                                })
                            },
                        })),
                        PageKind::Data => PageView::Data(data_page.expect("data page built above")),
                        PageKind::Settings => PageView::Settings(SettingsPageView {
                            sections: &self.settings_sections,
                            selected: self.selected_section,
                            query: &mut self.settings_query,
                            settings: &mut self.settings,
                            panic_capturing: &mut self.panic_capturing,
                            panic_captured: &mut self.panic_captured,
                            permissions: (self.selected_section == SettingsSection::Permissions)
                                .then_some(PermissionsView {
                                    rows: permission_views,
                                    only_needed: &mut self.permissions_only_needed,
                                    probing: self.permissions_probing,
                                    error: self.permissions_error.as_deref(),
                                }),
                            permissions_missing: self
                                .permission_rows
                                .iter()
                                .any(|row| row.status == sqyre_probe::PermStatus::Needed),
                        }),
                    },
                },
                overlays,
            },
            cx: &self.cx,
            jobs: self.jobs.clone(),
            theme,
        }
    }

    fn apply(&mut self, intents: Vec<Intent>) {
        for intent in intents {
            match intent {
                Intent::Select(path) => self.select(&path),
                Intent::Open(path) => self.open_path(&path),
                Intent::Close(path) => {
                    if self
                        .pending_delete
                        .as_ref()
                        .is_some_and(|pending| pending.path == path)
                    {
                        self.pending_delete = None;
                    }
                    if path == palette_path() {
                        self.palette_open = false;
                    }
                    if self
                        .ref_picker
                        .as_ref()
                        .is_some_and(|picker| picker.path == path)
                    {
                        self.ref_picker = None;
                    }
                    if path == chooser_path() {
                        self.chooser_queue.clear();
                        self.chooser_rows.clear();
                    }
                    if self
                        .window_picker
                        .as_ref()
                        .is_some_and(|picker| window_picker_path(picker.program) == path)
                    {
                        self.window_picker = None;
                        self.window_picker_seen_open = false;
                    }
                    if path == replace_path() {
                        self.pending_replace = None;
                    }
                    if path == run_prompt_path() {
                        if let Some(pending) = self.prompt_service.pending() {
                            self.prompt_service.cancel(pending.id);
                        }
                    }
                    if path
                        .segments()
                        .iter()
                        .any(|segment| matches!(segment, Segment::Named("logs")))
                    {
                        self.logs_action = None;
                        self.logs_open = false;
                        self.logs_for = None;
                    }
                }
                Intent::Confirm(path) => {
                    if path == run_prompt_path() {
                        self.confirm_prompt();
                    } else {
                        self.confirm_delete(&path);
                    }
                }
                Intent::Run(path, command) => self.run_command(&path, command),
                Intent::Edited(path) => self.edited(&path),
                Intent::MoveAction(moved) => self.move_action(moved),
            }
        }
        // The search row's sort toggle edits `macro_sort` in place during
        // the frame; fold it back into the persisted choice here.
        self.settings.ui.macro_sort = Retained::Known(match self.macro_sort {
            SortDir::Ascending => ListSort::Ascending,
            SortDir::Descending => ListSort::Descending,
        });
        self.sync_unknown_variable_warnings();
        self.sync_variable_names();
        self.sync_target_looks();
        // Hide the window while a capture is armed
        // (`recording-input.md`): off on Android, whose one
        // window is the pick's surface.
        let hide_for_recording = HIDE_FOR_RECORDING_SUPPORTED
            && self.settings.ui.hide_app_during_recording
            && (self.bridges.screen_click.is_armed() || self.bridges.recording.is_armed());
        self.cx.set_hidden_for_recording(hide_for_recording);
        self.sync_panic_key();
        self.save_settings_if_changed();
        // A settled settings change rebuilds the Android kit (its
        // run options changed); an unchanged batch rebuilds
        // nothing.
        if !self.shell_events.kit_is_current(&self.settings) {
            let kit = self.build_kit();
            let lookup = Arc::clone(&self.lookup);
            let settings = self.settings.clone();
            self.shell_events.refresh(kit, lookup, settings);
        }
        self.sync_settings_problems();
    }

    fn jobs(&self) -> &Jobs {
        &self.jobs
    }
}

/// Android entry point, called by `android-activity` on its main
/// thread: the app-private folder is the home (there is no OS
/// home), so the app's data lives under it like the desktop
/// `~/.sqyre` does under a real home.
#[cfg(target_os = "android")]
#[expect(
    unsafe_code,
    reason = "android_main is the FFI entry NativeActivity calls by name; its no_mangle export is this crate's whole unsafe surface"
)]
#[unsafe(no_mangle)]
fn android_main(android_app: winit::platform::android::activity::AndroidApp) {
    let home = android_app
        .internal_data_path()
        .map(sqyre_persist::Home::at)
        .or_else(|| sqyre_persist::Home::from_env().ok());
    let Some(home) = home else {
        sqyre_ports::diag::note("android: could not find the home directory");
        return;
    };
    let data_dir = match home.data_dir() {
        Ok(data_dir) => data_dir,
        Err(error) => {
            sqyre_ports::diag::note(&format!(
                "android: could not resolve the data directory: {error}"
            ));
            return;
        }
    };
    let app = match SqyreApp::load(&data_dir) {
        Ok(app) => app,
        Err(error) => {
            sqyre_ports::diag::note(&format!("android: could not start: {error}"));
            return;
        }
    };
    let options = sqyre_ui::ShellOptions {
        app_id: "com.sqyre.app",
        ..sqyre_ui::ShellOptions::default()
    };
    if let Err(error) = sqyre_ui::run_android(options, app, android_app) {
        sqyre_ports::diag::note(&format!("android: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{ActionKind, ImageSearch, NameKey};
    use std::path::PathBuf;

    fn fixture_app() -> (SqyreApp, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        let app = SqyreApp::load_headless(&data).expect("app loads on an empty data dir");
        (app, dir)
    }

    #[test]
    fn load_seeds_general_through_the_door() {
        let (app, _dir) = fixture_app();
        let library = app.handle.library();
        assert!(library.program(&NameKey::of("General")).is_some());
        let general = library.program(&NameKey::of("General")).expect("General");
        let coordinates = general
            .coordinates
            .values()
            .next()
            .expect("a resolution bucket");
        assert!(coordinates
            .search_areas
            .contains(&NameKey::of(sqyre_domain::DEFAULT_SEARCH_AREA)));
    }

    #[test]
    fn settings_save_only_when_they_change() {
        let (mut app, dir) = fixture_app();
        let file = dir.path().join("data/settings.yaml");
        app.apply(vec![]);
        app.apply(vec![]);
        assert!(!file.exists(), "an unchanged settings writes nothing");
        app.macro_sort = SortDir::Descending;
        app.apply(vec![]);
        let text = std::fs::read_to_string(&file).expect("settings saved");
        assert!(text.contains("macro_sort: descending"), "{text}");
        assert_eq!(app.settings, app.settings_saved);
        app.apply(vec![]);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            text,
            "a second unchanged batch rewrites nothing"
        );
    }

    /// The tray's Hide toggle hides and shows (each time syncing the
    /// check mark), and Focus shows a hidden window: the shell's
    /// tray-hidden state and the focus request follow.
    #[test]
    fn tray_hide_toggle_and_focus_drive_the_window_hidden_state() {
        use sqyre_ports::test_support::FakeTray;
        use sqyre_ui::ViewCx as _;

        let (mut app, _dir) = fixture_app();
        let tray = std::rc::Rc::new(FakeTray::new(true));
        assert!(tray.is_active());
        app.tray = Some(tray.clone());

        tray.queue(TrayCommand::ToggleHidden);
        app.poll_tray();
        assert!(app.tray_hidden, "the toggle hid the window");
        assert!(app.cx.tray_hidden(), "the shell was told");
        assert_eq!(tray.hidden_syncs(), vec![true], "the check mark synced");

        tray.queue(TrayCommand::ToggleHidden);
        app.poll_tray();
        assert!(!app.tray_hidden, "the toggle showed it again");
        assert!(!app.cx.tray_hidden());
        assert!(app.cx.take_focus_request(), "showing focuses");
        assert!(
            !app.cx.take_focus_request(),
            "the focus request is taken once"
        );

        tray.queue(TrayCommand::ToggleHidden);
        app.poll_tray();
        tray.queue(TrayCommand::Focus);
        app.poll_tray();
        assert!(!app.tray_hidden, "Focus showed the hidden window");
        assert_eq!(tray.hidden_syncs(), vec![true, false, true, false]);
    }

    /// Quit from the tray asks the shell to close and leaves a
    /// hidden window hidden (no show-then-teardown flash).
    #[test]
    fn tray_quit_requests_close_without_showing_the_window() {
        use sqyre_ports::test_support::FakeTray;
        use sqyre_ui::ViewCx as _;

        let (mut app, _dir) = fixture_app();
        let tray = std::rc::Rc::new(FakeTray::new(true));
        app.tray = Some(tray.clone());
        tray.queue(TrayCommand::ToggleHidden);
        app.poll_tray();
        assert!(app.tray_hidden);

        tray.queue(TrayCommand::Quit);
        app.poll_tray();
        assert!(app.tray_hidden, "Quit did not show the window");
        assert!(app.cx.take_quit_request(), "the shell was asked to close");
        assert!(
            !app.cx.take_quit_request(),
            "the quit request is taken once"
        );
    }

    #[test]
    fn sort_toggle_persists_the_choice() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Sorted macros A to Z");
        harness.run_steps(2);
        let state = harness.state();
        let loaded = Settings::load(&state.data_dir).expect("settings load");
        assert_eq!(loaded.ui.macro_sort, Retained::Known(ListSort::Descending));
    }

    #[test]
    fn the_panic_key_reaches_the_bridges_on_change() {
        let (mut app, _dir) = fixture_app();
        assert_eq!(
            app.bridges.panic_key.get(),
            Some(sqyre_domain::Key::Esc),
            "the default panic key is synced at load"
        );
        app.settings.runtime.panic_key = Some(sqyre_persist::PanicKey::Unknown("xyz".into()));
        app.apply(vec![]);
        assert_eq!(
            app.bridges.panic_key.get(),
            None,
            "an unknown panic key is no panic key"
        );
    }

    #[test]
    fn an_unusable_settings_value_loads_as_written_and_is_reported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(
            data.settings_file(),
            "runtime:\n  loop_limit: 0\n  panic_key: nonsensekey\n",
        )
        .expect("settings file");
        let app = SqyreApp::load_headless(&data).expect("app loads");
        assert_eq!(app.settings.runtime.loop_limit, 0);
        let problems = app.problems.lock();
        let messages: Vec<&str> = problems.iter().map(|p| p.message.as_str()).collect();
        assert!(
            messages.iter().any(|m| m.contains("loop limit is 0")),
            "per-field problem at its walk path: {messages:?}"
        );
    }

    /// A settings save that fails says so, instead of dropping
    /// the error (settings-preferences.md).
    #[test]
    fn settings_save_failure_is_reported() {
        let (mut app, _dir) = fixture_app();
        let file = app.data_dir.settings_file();
        let _ = std::fs::remove_file(&file);
        std::fs::create_dir(&file).expect("settings path blocked by a directory");
        app.settings.runtime.panic_key = Some(sqyre_persist::PanicKey::Unknown("xyz".into()));
        app.apply(vec![]);
        let problems = app.problems.lock();
        let messages: Vec<&str> = problems.iter().map(|p| p.message.as_str()).collect();
        assert!(
            messages
                .iter()
                .any(|m| m.contains("Failed to save settings")),
            "the failed save is reported: {messages:?}"
        );
    }

    /// The panic key row shows its error until a usable key is
    /// recorded or it is turned off (settings-preferences.md).
    #[test]
    fn unknown_panic_key_row_says_so() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(data.settings_file(), "runtime:\n  panic_key: nonsensekey\n")
            .expect("settings file");
        let app = SqyreApp::load_headless(&data).expect("app loads");
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Unknown key \"nonsensekey\""),
            "the panic key row shows why it cannot be used"
        );
    }

    /// Permissions default to not-running and not-all-granted
    /// until the probes say otherwise (settings-preferences.md).
    #[test]
    fn permissions_default_to_nothing_granted_until_probed() {
        let (mut app, _dir) = fixture_app();
        app.apply(vec![
            Intent::Select(PageKind::Settings.path()),
            Intent::Select(SettingsSection::Permissions.path()),
        ]);
        // Drop the probe the visit started: nothing has reported yet.
        app.permissions_job = None;
        app.permissions_probing = false;
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(3);
        assert!(
            harness.has_label("No permission data yet"),
            "no probe has spoken yet"
        );
        assert!(
            !harness.has_label_contains("Granted"),
            "nothing is shown granted by default"
        );
    }

    #[test]
    fn frame_without_a_commit_recomputes_nothing() {
        let (mut app, _dir) = fixture_app();
        let _frame = app.frame();
        let after_first = app.recomputes;
        let _frame = app.frame();
        assert_eq!(app.recomputes, after_first);
    }

    #[test]
    fn editing_and_saving_an_action_is_one_commit() {
        let (mut app, _dir) = fixture_app();
        // Seed one macro with an Image Search action directly through
        // the door, as the builder will.
        let created =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default());
        let scope = Path::root();
        assert!(app.commit_ops(vec![created], &scope));
        app.refresh_derived();
        let macro_id = app.macro_names[0].0;
        app.selected_macro = Some(macro_id);
        app.tree_rows = {
            let (_, macro_) = app
                .handle
                .library()
                .macros()
                .by_id(macro_id)
                .expect("macro");
            view::build_tree_rows(&macro_.root)
        };
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        // Insert an Image Search into the root loop through the door.
        let target = app
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("target");
        let _ = target;
        let action = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: "Find".to_string(),
            ..Default::default()
        })));
        let insert = Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            action,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        let action_id = app.tree_rows[1].node.owner();
        app.selected_action = Some(action_id);
        app.ensure_draft();
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 42;
            }
        }
        app.recompute_draft_dirty();
        assert!(app.draft_dirty);
        app.save_draft();
        assert!(!app.draft_dirty);
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved action");
        match &saved.kind {
            ActionKind::ImageSearch(search) => assert_eq!(search.blur, 42),
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    /// An app on a temp data dir with macro "Farm" holding one named
    /// Image Search action, selected with its draft open.
    fn app_with_macro() -> (
        SqyreApp,
        tempfile::TempDir,
        EntityId<kind::Macro>,
        EntityId<kind::Action>,
    ) {
        let (mut app, dir) = fixture_app();
        let scope = Path::root();
        let created =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default());
        assert!(app.commit_ops(vec![created], &scope));
        app.refresh_derived();
        let macro_id = app.macro_names[0].0;
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let action = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: "Find".to_string(),
            ..Default::default()
        })));
        let insert = Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            action,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        app.selected_macro = Some(macro_id);
        app.tree_rows = {
            let (_, macro_) = app
                .handle
                .library()
                .macros()
                .by_id(macro_id)
                .expect("macro");
            view::build_tree_rows(&macro_.root)
        };
        let action_id = app.tree_rows[1].node.owner();
        app.selected_action = Some(action_id);
        app.ensure_draft();
        (app, dir, macro_id, action_id)
    }

    #[test]
    fn slice_page_renders_and_save_round_trips() {
        let (mut app, _dir, macro_id, action_id) = app_with_macro();
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 42;
            }
        }
        app.recompute_draft_dirty();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        assert!(harness.has_label_contains("Farm"), "macro list renders");
        assert!(harness.has_label_contains("Image Search"), "tree renders");
        assert!(harness.has_label("Save action"), "form renders");
        // The walk's number steppers are named by field.
        assert!(harness.has_label("Decrease Tolerance"), "stepper renders");
        assert!(harness.has_label("Increase Tolerance"), "stepper renders");
        harness.click_label("Save action");
        harness.run();
        let app = harness.state();
        assert!(
            !app.draft_dirty,
            "problems: {:?}",
            app.problems
                .lock()
                .iter()
                .map(|p| p.message.clone())
                .collect::<Vec<_>>()
        );
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved action");
        match &saved.kind {
            ActionKind::ImageSearch(search) => assert_eq!(search.blur, 42),
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    #[test]
    fn rename_keeps_selection() {
        let (app, _dir, macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.type_into_label("Macro name", "2");
        harness.click_label("Rename");
        harness.run();
        let app = harness.state();
        assert_eq!(
            app.selected_macro,
            Some(macro_id),
            "selection survives rename"
        );
        let (name, _) = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro still there");
        assert_ne!(name.as_str(), "Farm", "rename committed: {name}");
    }

    #[test]
    fn large_macro_frames_from_cached_rows() {
        let (mut app, _dir) = fixture_app();
        let scope = Path::root();
        let created =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Big"), MacroMeta::default());
        assert!(app.commit_ops(vec![created], &scope));
        app.refresh_derived();
        let macro_id = app.macro_names[0].0;
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let mut ops = Vec::new();
        for _ in 0..2000 {
            ops.push(Op::create::<Action>(
                sqyre_persist::InTree {
                    parent: sqyre_domain::TreeNodeRef::Action(root_id),
                    slot: sqyre_domain::InsertSlot::Last,
                },
                Action::new(ActionKind::Wait(sqyre_domain::Wait::default())),
            ));
        }
        assert!(app.commit_ops(ops, &scope));
        app.refresh_derived();
        assert_eq!(app.tree_rows.len(), 2001);
        let recomputes = app.recomputes;
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        let started = std::time::Instant::now();
        harness.run();
        harness.run();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "two frames over 2000 cached rows took {:?}",
            started.elapsed()
        );
        assert_eq!(harness.state().recomputes, recomputes);
    }

    #[test]
    fn audit_scene_macros_page_screenshot() {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        assert!(harness.has_label_contains("Farm"));
        // Rendering needs a wgpu adapter; like the old layout audit,
        // only render when asked (SQYRE_NEXT_AUDIT=1), so headless CI
        // without a GPU still runs the scene assertions above.
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("macros-page.png"))
                .expect("page renders to a screenshot");
        }
    }

    /// The nested tree audit scene (`lists.md` nesting): each level
    /// stands in from the one holding it, by the same step.
    #[test]
    fn audit_scene_nested_tree_screenshot() {
        let (mut app, _dir, _, search) = app_with_macro();
        let wait = || Action::new(ActionKind::Wait(sqyre_domain::Wait::default()));
        let test = Action::new(ActionKind::Conditional(sqyre_domain::Conditional {
            name: "Bag full".to_string(),
            subactions: vec![
                Action::new(ActionKind::Loop(sqyre_domain::Loop {
                    name: "Drop all".to_string(),
                    subactions: vec![wait(), wait()],
                    ..Default::default()
                })),
                wait(),
            ],
            ..Default::default()
        }));
        for action in [test, Action::new(ActionKind::Move(Default::default()))] {
            let insert = Op::create::<Action>(
                sqyre_persist::InTree {
                    parent: sqyre_domain::TreeNodeRef::Action(search),
                    slot: sqyre_domain::InsertSlot::Last,
                },
                action,
            );
            assert!(app.commit_ops(vec![insert], &Path::root()));
        }
        app.refresh_derived();
        tagged_macro(&mut app, "Barley", &["Crops"]);
        tagged_macro(&mut app, "Wheat", &["Crops/Grain"]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(3);
        let left = |text: &str| harness.rects_containing(text)[0][0];
        let (find, test, repeat) = (left("Image Search"), left("Bag full"), left("Drop all"));
        assert!(test > find, "the test stands in from the search");
        assert!(repeat > test, "the loop stands in from the test");
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("nested-tree.png"))
                .expect("page renders to a screenshot");
        }
    }

    /// The root audit scene: toolbar (page tab, run state, undo/redo),
    /// status line, and the Macros page, every control named.
    #[test]
    fn audit_scene_root_with_page_tabs_screenshot() {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        assert!(harness.has_label("Macros"), "the Macros page tab renders");
        assert!(harness.has_label("Run"), "the run button is named");
        assert!(harness.has_label("Undo"), "undo is named");
        assert!(harness.has_label("Redo"), "redo is named");
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("root-with-page-tabs.png"))
                .expect("root renders to a screenshot");
        }
    }

    /// The accessible-name walk over the root and the Macros page:
    /// every control a screen reader can reach has its name.
    #[test]
    fn accessible_names_over_the_root_and_macros_page() {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        // `label_rects` (not `has_label`): a field label may be borne
        // by both a summary and its form, which is still named.
        for label in [
            "Macros",
            "Run",
            "Undo",
            "Redo",
            "Search macros",
            "Sorted macros A to Z",
            "New macros",
            "Macro name",
            "Rename",
            "Blur",
            "Decrease Tolerance",
            "Increase Tolerance",
            "Search area",
            "Save action",
            "Revert action",
        ] {
            assert!(
                !harness.label_rects(label).is_empty(),
                "{label} has an accessible name"
            );
        }
        // "Name" is borne by both the macro name field's row and the
        // action form's name field; both must be named.
        assert!(
            harness.label_rects("Name").len() >= 2,
            "both Name fields are named"
        );
        // The Macros tab is labelled and clickable; selecting it keeps
        // the Macros page showing.
        harness.click_label("Macros");
        harness.run();
        assert_eq!(harness.state().page, PageKind::Macros);
        assert!(
            harness.has_label_contains("Farm"),
            "macros page still shows"
        );
    }

    /// The macro list's search row filters (subsequence) and its
    /// sort reverses the rows; the selection stays the same macro.
    #[test]
    fn macro_list_search_filters_and_sort_reverses() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        let scope = Path::root();
        let barn =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Barn"), MacroMeta::default());
        assert!(app.commit_ops(vec![barn], &scope));
        app.refresh_derived();
        app.selected_macro = Some(macro_id);

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        // Farm's list label carries its unrunnable marker, so rows
        // are found by containment.
        let barn_first = harness.rects_containing("Barn");
        let farm_first = harness.rects_containing("Farm");
        assert_eq!(barn_first.len(), 1, "Barn row renders");
        assert_eq!(farm_first.len(), 1, "Farm row renders");
        assert!(barn_first[0][1] < farm_first[0][1], "A-Z: Barn above Farm");

        harness.type_into_label("Search macros", "far");
        harness.run_steps(2);
        assert_eq!(harness.rects_containing("Farm").len(), 1);
        assert!(
            harness.rects_containing("Barn").is_empty(),
            "the filter hides Barn"
        );

        harness.state_mut().macro_query.clear();
        harness.state_mut().recompute_macro_rows();
        harness.run_steps(1);
        harness.click_label("Sorted macros A to Z");
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(
            state.selected_macro,
            Some(macro_id),
            "reversing keeps the selection on the same macro"
        );
        let barn_after = harness.rects_containing("Barn");
        let farm_after = harness.rects_containing("Farm");
        assert_eq!(barn_after.len(), 1);
        assert_eq!(farm_after.len(), 1);
        assert!(
            farm_after[0][1] < barn_after[0][1],
            "Z-A: Farm above Barn (farm {farm_after:?}, barn {barn_after:?})"
        );
    }

    /// A list row whose name does not fit is cut short in its
    /// panel, keeps its whole name as its accessible name, and
    /// hovering it shows the whole name (surfaces.md).
    #[test]
    fn a_long_list_row_is_cut_short_and_hover_shows_it_whole() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [900.0, 700.0]);
        harness.run_steps(2);
        let long = "A very long macro name that does not fit the list panel";
        {
            let state = harness.state_mut();
            tagged_macro(state, long, &[]);
        }
        harness.run_steps(2);
        let before = harness.label_rects(long).len();
        assert_eq!(before, 1, "the row alone bears the whole name");
        harness.hover_label(long);
        harness.run();
        assert!(
            harness.label_rects(long).len() > before,
            "hovering the cut row shows its whole name in a tooltip"
        );
    }

    /// The side panels close from the toolbar and their open
    /// state is saved, nothing else about them (shell.md): the
    /// list and the form leave their panels, widths stay egui's.
    #[test]
    fn side_panels_close_and_their_open_state_is_saved() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(harness.has_label("Search macros"), "the list panel shows");
        harness.click_label("Hide left panel");
        harness.run_steps(2);
        assert!(!harness.has_label("Search macros"), "the left panel closed");
        assert!(!harness.state().settings.ui.left_panel_open);
        harness.click_label("Show left panel");
        harness.run_steps(2);
        assert!(
            harness.has_label("Search macros"),
            "the left panel reopened"
        );

        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        assert!(
            !harness.label_rects("Blur").is_empty(),
            "the action form shows on the right"
        );
        harness.click_label("Hide right panel");
        harness.run_steps(2);
        assert!(
            harness.label_rects("Blur").is_empty(),
            "the right panel closed"
        );
        assert!(!harness.state().settings.ui.right_panel_open);
        harness.state_mut().refresh_derived();
        harness.run_steps(2);
        assert!(
            harness.label_rects("Blur").is_empty(),
            "the closed panel stays closed across a derived refresh"
        );
        let loaded =
            sqyre_persist::Settings::load(&harness.state().data_dir).expect("settings load");
        assert!(
            loaded.ui.left_panel_open && !loaded.ui.right_panel_open,
            "the open states persisted: left {} right {}",
            loaded.ui.left_panel_open,
            loaded.ui.right_panel_open
        );
    }

    /// The form's Disabled and Else checkboxes are edits like any
    /// other field's: each makes the draft dirty, and Save commits it
    /// (fields.md).
    #[test]
    fn an_actions_flags_make_its_form_dirty_and_save() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        let saved = |h: &sqyre_ui::test::Harness<SqyreApp>| {
            let state = h.state();
            state
                .handle
                .library()
                .macros()
                .by_id(state.selected_macro.expect("macro"))
                .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned())
                .expect("saved action")
        };
        assert!(!harness.state().draft_dirty, "a fresh form is clean");

        harness.click_checkbox_label("Disabled");
        harness.run_steps(2);
        assert!(harness.state().draft_dirty, "Disabled is an edit");
        harness.click_checkbox_label("Disabled");
        harness.run_steps(2);
        assert!(!harness.state().draft_dirty, "and undoing it is clean");
        harness.click_checkbox_label("Disabled");
        harness.run_steps(2);
        harness.click_button_label("Save action");
        harness.run_steps(2);
        assert!(saved(&harness).flags.disabled, "Save commits Disabled");
        assert!(!harness.state().draft_dirty, "a saved form is clean");

        harness.click_checkbox_label("Add else");
        harness.run_steps(2);
        assert!(harness.state().draft_dirty, "Add else is an edit");
        harness.click_button_label("Save action");
        harness.run_steps(2);
        assert!(saved(&harness).else_folder_visible(), "Save commits Else");
    }

    /// Right-clicking an action row offers Edit, Add else (while
    /// its branch is hidden), Disable and Delete; the Else
    /// folder's menu offers Disable but not Delete
    /// (action-tree.md).
    #[test]
    fn tree_row_menu_adds_else_and_toggles_disabled() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        let add_else_before = harness.label_rects("Add else").len();
        harness.secondary_click_largest_label_containing("Find");
        harness.run();
        assert!(
            harness.label_rects("Add else").len() > add_else_before,
            "the menu offers Add else beside the form's label"
        );
        assert!(!harness.label_rects("Disable").is_empty(), "and Disable");
        assert!(!harness.label_rects("Delete").is_empty(), "and Delete");
        harness.click_button_label("Add else");
        harness.run_steps(2);
        assert!(
            harness
                .state()
                .draft
                .as_ref()
                .expect("draft")
                .value
                .else_folder_visible(),
            "Add else enabled the branch on the draft"
        );
        harness
            .state_mut()
            .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        harness.run_steps(2);
        assert!(
            !harness.label_rects("Else (0)").is_empty(),
            "the Else folder row shows after saving"
        );
        harness.secondary_click_label("Else (0)");
        harness.run();
        assert!(
            !harness.label_rects("Disable").is_empty(),
            "the Else folder's menu offers Disable"
        );
        assert!(harness.label_rects("Delete").is_empty(), "but not Delete");
        harness.click_button_label("Disable");
        harness.run_steps(2);
        assert!(
            !harness
                .state()
                .draft
                .as_ref()
                .expect("draft")
                .value
                .else_folder_visible(),
            "the folder menu hid the branch again"
        );
        harness
            .state_mut()
            .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        harness.run_steps(2);
        assert!(
            harness.label_rects("Else (0)").is_empty(),
            "the hidden branch leaves the tree"
        );
        // The action row's Disable toggles the action itself.
        harness.secondary_click_largest_label_containing("Find");
        harness.run();
        harness.click_button_label("Disable");
        harness.run_steps(2);
        assert!(
            harness
                .state()
                .draft
                .as_ref()
                .expect("draft")
                .value
                .flags
                .disabled,
            "Disable marked the action disabled"
        );
    }

    /// Tree rows carry their fields' pills and tooltip
    /// (fields.md): an unset needed point pills "(unset)" and
    /// tips as "Point: (unset)"; hovering the row shows the tip.
    /// A blank detection's tip carries its Wait mode line and
    /// its Blur, and no Blur pill (tip-only fields).
    #[test]
    fn tree_rows_carry_field_pills_and_tips() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        // The fixture's blank Image Search: tip-only fields stay
        // out of its pills.
        {
            let state = harness.state();
            let row = state
                .tree_rows
                .iter()
                .find(|row| row.node == sqyre_ui::TreeNode::Action(action_id))
                .expect("image search row");
            assert!(
                row.tip
                    .iter()
                    .any(|(label, value)| label == "Wait mode" && value == "instant"),
                "wait mode line in the tip: {:?}",
                row.tip
            );
            assert!(
                row.tip
                    .iter()
                    .any(|(label, value)| label == "Blur" && value == "5"),
                "blur in the tip: {:?}",
                row.tip
            );
            assert!(
                !row.pills.iter().any(|pill| pill == "5"),
                "blur is tip-only, never a pill: {:?}",
                row.pills
            );
        }
        // Insert a blank Move: its unset Point pills "(unset)".
        harness.click_label("Add action");
        harness.run_steps(1);
        harness.click_label("Mouse Move");
        harness.run_steps(2);
        let move_id = harness.state().selected_action.expect("move inserted");
        {
            let state = harness.state();
            let row = state
                .tree_rows
                .iter()
                .find(|row| row.node == sqyre_ui::TreeNode::Action(move_id))
                .expect("move row");
            assert_eq!(row.pills, ["(unset)"], "the unset point pills");
            assert!(
                row.tip
                    .iter()
                    .any(|(label, value)| label == "Point" && value == "(unset)"),
                "and tips as unset: {:?}",
                row.tip
            );
        }
        assert!(
            !harness.has_label("Point: (unset)"),
            "no tip before the hover"
        );
        harness.hover_largest_label_containing("Move");
        harness.run();
        assert!(
            harness.has_label("Point: (unset)"),
            "hovering the row shows its fields tip"
        );
    }

    /// A tree pill holding variable references paints them as
    /// nested chips (fields.md): a Set whose value reads
    /// "{score} + {missing}" with score declared paints its row
    /// (the known chip plain, the unknown in the warning colour)
    /// without disturbing the row's derived pill text.
    #[test]
    fn tree_pills_with_variable_references_paint_as_chips() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        let target = app
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("macro target");
        let decl = sqyre_domain::VariableDecl {
            initial_value: "1".to_string(),
            ..sqyre_domain::VariableDecl::default()
        };
        let declare = Op::create::<sqyre_domain::VariableDecl>(
            sqyre_persist::InMacro {
                macro_: target,
                name: EntityName::<kind::Variable>::new("score"),
            },
            decl,
        );
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let set = Action::new(ActionKind::SetVariable(sqyre_domain::SetVariable {
            assignments: vec![sqyre_domain::VariableAssignment::new(
                "total",
                sqyre_domain::ScalarValue::String("{score} + {missing}".to_string()),
            )],
        }));
        let insert = Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            set,
        );
        assert!(app.commit_ops(vec![declare, insert], &Path::root()));
        app.refresh_derived();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(3);
        let state = harness.state();
        let row = state
            .tree_rows
            .iter()
            .find(|row| {
                row.pills
                    .iter()
                    .any(|pill| pill.contains("{score} + {missing}"))
            })
            .expect("the Set row carries the reference pill");
        assert!(
            row.pills
                .iter()
                .any(|pill| pill.contains("(unset)") || pill.contains("{score}")),
            "pill text stays the wire text: {:?}",
            row.pills
        );
        assert!(
            !harness.rects_containing("Set total").is_empty(),
            "the row painted with its chips"
        );
    }

    /// A reference field's picker button opens the picker in
    /// the right panel in place of the form; picking an option
    /// writes it into the draft and closes back to the form
    /// (shell.md).
    #[test]
    fn reference_picker_shows_in_the_right_panel_and_picks() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            tagged_macro(state, "Farm", &[]);
            tagged_macro(state, "Barn", &[]);
            state.apply(vec![Intent::Run(
                Path::root().child(Segment::Named("Run macro")),
                Command::New,
            )]);
            state.ensure_draft();
        }
        harness.run_steps(2);
        {
            let state = harness.state();
            let draft = state.draft.as_ref().expect("draft");
            match &draft.value.kind {
                ActionKind::RunMacro(run) => {
                    assert_eq!(run.macro_name.as_str(), "", "the macro field starts blank")
                }
                other => panic!("expected Run Macro, got {other:?}"),
            }
        }
        assert!(
            !harness.label_rects("Save action").is_empty(),
            "the form shows before the picker opens"
        );
        harness.click_button_label("Macro");
        harness.run_steps(2);
        assert!(
            harness.state().ref_picker.is_some(),
            "the picker opened for the field"
        );
        assert!(
            harness.label_rects("Save action").is_empty(),
            "the form left the right panel for the picker"
        );
        // "Barn" nodes: its list row first, the picker row second.
        assert_eq!(
            harness.label_rects("Barn").len(),
            2,
            "the picker row stands beside the list row"
        );
        harness.click_nth_label("Barn", 1);
        harness.run_steps(2);
        assert!(
            harness.state().ref_picker.is_none(),
            "picking closed the picker"
        );
        assert!(
            !harness.label_rects("Save action").is_empty(),
            "the form is back after the pick"
        );
        {
            let state = harness.state();
            let draft = state.draft.as_ref().expect("draft");
            match &draft.value.kind {
                ActionKind::RunMacro(run) => {
                    assert_eq!(run.macro_name.as_str(), "Barn", "the draft holds the pick")
                }
                other => panic!("expected Run Macro, got {other:?}"),
            }
        }
    }

    /// Typing an unfinished `{…` in a field opens its known
    /// variables; picking one replaces just that token
    /// (fields.md).
    #[test]
    fn brace_completion_replaces_just_the_token() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let state = harness.state_mut();
        tagged_macro(state, "Farm", &[]);
        state.apply(vec![Intent::Run(
            Path::root().child(Segment::Named("Set")),
            Command::New,
        )]);
        state.ensure_draft();
        let action_id = state.selected_action.expect("set inserted");
        {
            let draft = state.draft.as_mut().expect("draft");
            match &mut draft.value.kind {
                ActionKind::SetVariable(set) => {
                    set.assignments[0].variable_name = EntityName::<kind::Variable>::new("score");
                    set.assignments[0].value = sqyre_domain::ScalarValue::String("1".into());
                }
                other => panic!("expected Set Variable, got {other:?}"),
            }
            state.recompute_draft_dirty();
        }
        state.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            let draft = state.draft.as_mut().expect("draft after save");
            match &mut draft.value.kind {
                ActionKind::SetVariable(set) => {
                    set.assignments[0].value =
                        sqyre_domain::ScalarValue::String("plus {sco".into());
                }
                other => panic!("expected Set Variable, got {other:?}"),
            }
            state.recompute_draft_dirty();
        }
        harness.run_steps(2);
        assert!(
            harness.has_label("score"),
            "the unfinished token offers the known variable"
        );
        harness.click_button_label("score");
        harness.run_steps(2);
        let state = harness.state();
        let draft = state.draft.as_ref().expect("draft");
        match &draft.value.kind {
            ActionKind::SetVariable(set) => assert_eq!(
                set.assignments[0].value.as_display(),
                "plus {score}",
                "picking replaced just the token"
            ),
            other => panic!("expected Set Variable, got {other:?}"),
        }
    }

    /// Suggestion keys (lists.md, fields.md): with the menu
    /// open, ↑/↓ move its highlight wrapping at both ends and
    /// Enter picks the highlighted name, replacing just the
    /// token.
    #[test]
    fn brace_completion_arrows_wrap_and_enter_picks() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        let target = app
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("macro target");
        for name in ["score", "scone"] {
            let decl = sqyre_domain::VariableDecl {
                initial_value: "1".to_string(),
                ..sqyre_domain::VariableDecl::default()
            };
            let created = Op::create::<sqyre_domain::VariableDecl>(
                sqyre_persist::InMacro {
                    macro_: target,
                    name: EntityName::<kind::Variable>::new(name),
                },
                decl,
            );
            assert!(app.commit_ops(vec![created], &Path::root()));
        }
        app.refresh_derived();
        app.apply(vec![Intent::Run(
            Path::root().child(Segment::Named("Set")),
            Command::New,
        )]);
        app.ensure_draft();
        {
            let draft = app.draft.as_mut().expect("draft");
            match &mut draft.value.kind {
                ActionKind::SetVariable(set) => {
                    set.assignments[0].value =
                        sqyre_domain::ScalarValue::String("plus {sco".into());
                }
                other => panic!("expected Set Variable, got {other:?}"),
            }
            app.recompute_draft_dirty();
        }
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(3);
        assert!(harness.has_label("score"), "the menu offers score");
        assert!(harness.has_label("scone"), "and scone");
        // Highlight starts on the first offer (scone, name order):
        // down to score, down wraps back to scone, up wraps to
        // score again; Enter picks it.
        for key in [
            sqyre_ui::test::TestKey::ArrowDown,
            sqyre_ui::test::TestKey::ArrowDown,
            sqyre_ui::test::TestKey::ArrowUp,
        ] {
            harness.press_test_key(key);
            harness.run_steps(2);
        }
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
        let state = harness.state();
        let draft = state.draft.as_ref().expect("draft");
        match &draft.value.kind {
            ActionKind::SetVariable(set) => assert_eq!(
                set.assignments[0].value.as_display(),
                "plus {score}",
                "Enter picked the wrapped-to suggestion"
            ),
            other => panic!("expected Set Variable, got {other:?}"),
        }
    }

    /// The YAML builder completes `@` the same way (fields.md):
    /// an unfinished `@…` offers the known variables, and picking
    /// one replaces just that token.
    #[test]
    fn at_completion_in_the_yaml_builder_replaces_just_the_token() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        // Give the macro a known variable through a saved Set.
        harness.state_mut().apply(vec![Intent::Run(
            Path::root().child(Segment::Named("Set")),
            Command::New,
        )]);
        harness.run_steps(2);
        let set_id = harness.state().selected_action.expect("set inserted");
        {
            let state = harness.state_mut();
            let draft = state.draft.as_mut().expect("draft");
            match &mut draft.value.kind {
                ActionKind::SetVariable(set) => {
                    set.assignments[0].variable_name = EntityName::<kind::Variable>::new("score");
                    set.assignments[0].value = sqyre_domain::ScalarValue::String("1".into());
                }
                other => panic!("expected Set Variable, got {other:?}"),
            }
            state.recompute_draft_dirty();
        }
        harness
            .state_mut()
            .apply(vec![Intent::Run(Path::action(set_id), Command::Save)]);
        harness.run_steps(2);
        harness.state_mut().macro_view = MacroCenterKind::YamlBuilder;
        harness.run_steps(2);
        harness.state_mut().yaml_text = "@sco".to_string();
        harness.run_steps(2);
        assert!(
            harness.has_label("score"),
            "the unfinished `@` offers the known variable"
        );
        harness.click_button_label("score");
        harness.run_steps(2);
        assert_eq!(
            harness.state().yaml_text,
            "@score",
            "picking replaced just the token"
        );
    }

    /// The macro hotkey's Record button opens the one recorder
    /// prompt, suspended meanwhile; pressing keys shows the
    /// chord, Save writes it back to the meta form and hotkeys
    /// stay suspended until the chord is released; Cancel
    /// afterwards changes nothing (`recording-input.md`).
    #[test]
    fn key_recorder_records_the_hotkey_and_resumes_on_release() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_button_label("Hotkey");
        harness.run_steps(2);
        harness.click_button_label("Record Hotkey");
        harness.run_steps(2);
        assert!(harness.state().key_record.is_some(), "the recorder opened");
        assert!(
            harness.state().bridges.chords.is_suspended(),
            "macro hotkeys suspend while it is open"
        );
        {
            let state = harness.state_mut();
            state
                .bridges
                .chords
                .on_pressed_keys(&std::collections::HashSet::from([
                    sqyre_domain::Key::Ctrl,
                    sqyre_domain::Key::A,
                ]));
        }
        harness.run_steps(2);
        assert!(
            harness.has_label("ctrl + a"),
            "the prompt shows the chord last pressed"
        );
        harness.click_button_label("Save");
        harness.run_steps(2);
        assert!(
            harness.state().key_record.is_none(),
            "Save closed the recorder"
        );
        {
            let draft = harness.state().meta_draft.as_ref().expect("meta draft");
            assert_eq!(
                draft.value.hotkey.len(),
                2,
                "the chord went back to the meta form: {:?}",
                draft.value.hotkey
            );
            assert!(draft.value.hotkey.contains(&sqyre_domain::Key::Ctrl));
            assert!(draft.value.hotkey.contains(&sqyre_domain::Key::A));
        }
        assert!(
            harness.state().bridges.chords.is_suspended(),
            "still suspended while the saved chord is held"
        );
        {
            let state = harness.state_mut();
            state
                .bridges
                .chords
                .on_pressed_keys(&std::collections::HashSet::new());
        }
        harness.run_steps(1);
        assert!(
            !harness.state().bridges.chords.is_suspended(),
            "releasing the chord resumes hotkeys"
        );
        // Cancel discards a second recording.
        harness.click_button_label("Record Hotkey");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            state
                .bridges
                .chords
                .on_pressed_keys(&std::collections::HashSet::from([sqyre_domain::Key::F9]));
        }
        harness.run_steps(1);
        harness.click_button_label("Cancel");
        harness.run_steps(2);
        assert!(harness.state().key_record.is_none(), "Cancel closed it");
        assert!(
            !harness.state().bridges.chords.is_suspended(),
            "Cancel resumes at once"
        );
        assert_eq!(
            harness
                .state()
                .meta_draft
                .as_ref()
                .expect("meta draft")
                .value
                .hotkey
                .len(),
            2,
            "Cancel saved nothing"
        );
    }

    /// Save stays disabled until something was pressed
    /// (recording-input.md): clicking it with an empty chord keeps
    /// the recorder open; after a press it saves and closes.
    #[test]
    fn key_recorder_save_stays_disabled_until_a_key_is_pressed() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_button_label("Hotkey");
        harness.run_steps(2);
        harness.click_button_label("Record Hotkey");
        harness.run_steps(2);
        assert!(harness.state().key_record.is_some(), "the recorder opened");
        harness.click_button_label("Save");
        harness.run_steps(2);
        assert!(
            harness.state().key_record.is_some(),
            "Save with nothing pressed does nothing"
        );
        {
            let state = harness.state_mut();
            state
                .bridges
                .chords
                .on_pressed_keys(&std::collections::HashSet::from([
                    sqyre_domain::Key::Ctrl,
                    sqyre_domain::Key::A,
                ]));
        }
        harness.run_steps(2);
        harness.click_button_label("Save");
        harness.run_steps(2);
        assert!(
            harness.state().key_record.is_none(),
            "Save after a press closes the recorder"
        );
    }

    /// Single-key record shows only the newest key, and releasing
    /// keys keeps it (recording-input.md).
    #[test]
    fn key_record_single_key_keeps_only_the_newest() {
        use sqyre_domain::Key;
        let (mut app, _dir) = fixture_app();
        app.key_record = Some(KeyRecord {
            origin: KeyRecordOrigin::Meta(vec![Segment::Field("hotkey")]),
            single: true,
            chord: Vec::new(),
            prev_pressed: Vec::new(),
        });
        let press = |app: &mut SqyreApp, keys: &[Key]| {
            app.bridges
                .chords
                .on_pressed_keys(&keys.iter().copied().collect());
            app.poll_key_record();
        };
        press(&mut app, &[Key::A]);
        assert_eq!(
            app.key_record.as_ref().expect("recording").chord,
            vec![Key::A]
        );
        press(&mut app, &[Key::A, Key::B]);
        assert_eq!(
            app.key_record.as_ref().expect("recording").chord,
            vec![Key::B],
            "only the newest key shows"
        );
        press(&mut app, &[]);
        assert_eq!(
            app.key_record.as_ref().expect("recording").chord,
            vec![Key::B],
            "releasing keeps it shown"
        );
    }

    /// Every key is recordable, Esc and Enter included, and
    /// releasing keys keeps the chord shown (recording-input.md).
    #[test]
    fn key_record_records_esc_and_enter_and_keeps_the_chord_on_release() {
        use sqyre_domain::Key;
        let (mut app, _dir) = fixture_app();
        app.key_record = Some(KeyRecord {
            origin: KeyRecordOrigin::Meta(vec![Segment::Field("hotkey")]),
            single: false,
            chord: Vec::new(),
            prev_pressed: Vec::new(),
        });
        let press = |app: &mut SqyreApp, keys: &[Key]| {
            app.bridges
                .chords
                .on_pressed_keys(&keys.iter().copied().collect());
            app.poll_key_record();
        };
        press(&mut app, &[Key::Esc]);
        assert_eq!(
            app.key_record.as_ref().expect("recording").chord,
            vec![Key::Esc],
            "Esc records like any key"
        );
        press(&mut app, &[Key::Esc, Key::Enter]);
        let chord = &app.key_record.as_ref().expect("recording").chord;
        assert_eq!(
            chord.len(),
            2,
            "the chord is the keys down together: {chord:?}"
        );
        assert!(chord.contains(&Key::Esc) && chord.contains(&Key::Enter));
        press(&mut app, &[]);
        let chord = &app.key_record.as_ref().expect("recording").chord;
        assert_eq!(chord.len(), 2, "releasing keeps the chord shown: {chord:?}");
    }

    /// When two forms start a recording, the later one gets the
    /// chord and the other stops waiting (recording-input.md):
    /// the macro hotkey recorder's pressed chord is dropped when
    /// the action's continue-key recorder opens, and saving lands
    /// only the second chord, in the second form.
    #[test]
    fn a_later_key_recorder_takes_the_chord_from_the_first() {
        use sqyre_domain::Key;
        let (mut app, _dir, _macro_id, action_id) = app_with_macro();
        app.ensure_meta_draft();
        {
            let draft = app.draft.as_mut().expect("action draft");
            draft.value.kind = ActionKind::Wait(sqyre_domain::Wait::default());
        }
        let press = |app: &mut SqyreApp, keys: &[Key]| {
            app.bridges
                .chords
                .on_pressed_keys(&keys.iter().copied().collect());
            app.poll_key_record();
        };
        let meta_record = macro_settings_path()
            .child(Segment::Named("Trigger"))
            .child(Segment::Field("hotkey"))
            .child(Segment::Field("record"));
        app.open_key_record(&meta_record);
        assert!(
            app.bridges.chords.is_suspended(),
            "the first recorder suspends hotkeys"
        );
        press(&mut app, &[Key::Ctrl, Key::A]);
        assert_eq!(
            app.key_record.as_ref().expect("first recording").chord,
            vec![Key::Ctrl, Key::A],
            "the first recorder holds its chord"
        );

        app.select(&Path::action(action_id));
        let action_record = Path::root()
            .child(Segment::Named("page"))
            .child(Segment::Named("form"))
            .child(Segment::Field("continuekey"))
            .child(Segment::Field("record"));
        app.open_key_record(&action_record);
        let record = app.key_record.as_ref().expect("second recorder");
        assert!(
            matches!(record.origin, KeyRecordOrigin::Action(_)),
            "the later recorder is the one waiting"
        );
        assert!(
            record.chord.is_empty(),
            "the first recorder's chord is dropped"
        );
        assert!(
            app.bridges.chords.is_suspended(),
            "hotkeys stay suspended under the second recorder"
        );

        press(&mut app, &[Key::B]);
        app.save_key_record();
        let draft = app.draft.as_ref().expect("action draft");
        match &draft.value.kind {
            ActionKind::Wait(wait) => assert_eq!(
                wait.continue_key,
                vec![Key::B],
                "the later form got its chord"
            ),
            other => panic!("expected Wait, got {other:?}"),
        }
        let meta = app.meta_draft.as_ref().expect("meta draft");
        assert!(
            meta.value.hotkey.is_empty(),
            "the first form got nothing: {:?}",
            meta.value.hotkey
        );
    }

    /// The Hotkey popup's recorder writes the macro's hotkey, never
    /// the open action draft, and the popup waits open under the
    /// recorder's prompt, Esc and Save presses included
    /// (`recording-input.md`, `shell.md`).
    #[test]
    fn the_hotkey_popup_records_into_the_macro_and_stays_open() {
        use sqyre_domain::Key;
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        harness.click_button_label("Hotkey");
        harness.run_steps(3);
        harness.click_button_label("Record Hotkey");
        harness.run_steps(3);
        assert!(harness.state().key_record.is_some(), "the recorder opened");
        {
            let state = harness.state_mut();
            state
                .bridges
                .chords
                .on_pressed_keys(&std::collections::HashSet::from([Key::Ctrl, Key::B]));
        }
        harness.run_steps(1);
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        harness.pointer_click_largest_label_containing("ctrl + b");
        harness.run_steps(2);
        assert_eq!(harness.state().tree_popup, Some(TreePopup::Hotkey));
        harness.click_button_label("Save");
        harness.run_steps(3);
        let state = harness.state();
        assert!(state.key_record.is_none(), "Save closed the recorder");
        assert_eq!(state.tree_popup, Some(TreePopup::Hotkey));
        let meta = state.meta_draft.as_ref().expect("meta draft");
        assert_eq!(meta.value.hotkey, vec![Key::Ctrl, Key::B]);
        assert!(state.meta_dirty, "the chord is there to save");
        assert!(!state.draft_dirty, "the action draft was never the target");
    }

    /// A search-area field's pick button arms a screen pick;
    /// two clicks write a Temporary search area into the field
    /// (`recording-input.md`).
    #[test]
    fn screen_pick_area_writes_a_temporary_search_area() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        harness.click_button_label("Pick Search area on screen");
        harness.run_steps(2);
        assert!(
            harness.state().bridges.screen_click.is_armed(),
            "the pick armed"
        );
        assert!(
            harness.state().bridges.chords.is_suspended(),
            "hotkeys suspend while armed"
        );
        {
            let state = harness.state_mut();
            state.bridges.screen_click.left_press_at(10, 20);
            state.bridges.screen_click.left_press_at(110, 70);
        }
        harness.run_steps(2);
        assert!(
            !harness.state().bridges.screen_click.is_armed(),
            "the pick disarmed"
        );
        assert!(
            !harness.state().bridges.chords.is_suspended(),
            "hotkeys resumed"
        );
        let state = harness.state();
        let draft = state.draft.as_ref().expect("draft");
        match &draft.value.kind {
            ActionKind::ImageSearch(search) => assert_eq!(
                search.detection.search_area.to_wire(),
                "temporary~Rec001",
                "the picked area went into the field"
            ),
            other => panic!("expected Image Search, got {other:?}"),
        }
        harness
            .state_mut()
            .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        harness.run_steps(2);
        let state = harness.state();
        let saved = state
            .handle
            .library()
            .macros()
            .by_id(state.selected_macro.expect("macro"))
            .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned())
            .expect("saved action");
        match &saved.kind {
            ActionKind::ImageSearch(search) => assert_eq!(
                search.detection.search_area.to_wire(),
                "temporary~Rec001",
                "and saved"
            ),
            other => panic!("expected Image Search, got {other:?}"),
        }
    }

    /// A point field's pick button arms a point pick; the click
    /// writes a Temporary point into the field
    /// (`recording-input.md`).
    #[test]
    fn screen_pick_point_writes_a_temporary_point() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        tagged_macro(harness.state_mut(), "Farm", &[]);
        harness.run_steps(2);
        harness.click_label("Add action");
        harness.run_steps(1);
        harness.click_label("Mouse Move");
        harness.run_steps(2);
        harness.click_button_label("Pick Point on screen");
        harness.run_steps(2);
        assert!(
            harness.state().bridges.screen_click.is_armed(),
            "the pick armed"
        );
        {
            let state = harness.state_mut();
            state.bridges.screen_click.left_press_at(5, 6);
        }
        harness.run_steps(2);
        assert!(
            !harness.state().bridges.screen_click.is_armed(),
            "the pick disarmed"
        );
        let state = harness.state();
        let draft = state.draft.as_ref().expect("draft");
        match &draft.value.kind {
            ActionKind::Move(move_) => assert_eq!(
                move_.point.to_wire(),
                "temporary~Rec001",
                "the picked point went into the field"
            ),
            other => panic!("expected Move, got {other:?}"),
        }
    }

    /// A color sample that fails is reported on the form that
    /// asked (recording-input.md): the pick finishes, hotkeys
    /// resume, the field keeps its value, and the error lands at
    /// the asking field's path (at a spot no capture can read).
    #[test]
    fn a_failed_color_sample_is_reported_on_its_form() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        let before = {
            let draft = app.draft.as_mut().expect("draft");
            draft.value.kind = ActionKind::FindPixel(Box::default());
            match &draft.value.kind {
                ActionKind::FindPixel(find) => find.target_color.clone(),
                other => panic!("expected Find Pixel, got {other:?}"),
            }
        };
        let path = Path::root()
            .child(Segment::Named("page"))
            .child(Segment::Named("form"))
            .child(Segment::Field("targetcolor"))
            .child(Segment::Field("pick-screen"));
        app.open_screen_pick(&path);
        assert!(app.bridges.screen_click.is_armed(), "the color pick armed");
        app.bridges.screen_click.left_press_at(2_000_000, 2_000_000);
        app.poll_screen_pick();
        assert!(app.screen_pick.is_none(), "the pick finished");
        assert!(
            !app.bridges.chords.is_suspended(),
            "hotkeys resumed after the failure"
        );
        {
            let problems = app.problems.lock();
            let reported = problems
                .iter()
                .find(|problem| problem.message.contains("Could not sample the color"))
                .expect("the failed sample is reported");
            assert_eq!(reported.scope, path, "reported on the asking form's field");
        }
        let draft = app.draft.as_ref().expect("draft");
        match &draft.value.kind {
            ActionKind::FindPixel(find) => {
                assert_eq!(find.target_color, before, "the field kept its color")
            }
            other => panic!("expected Find Pixel, got {other:?}"),
        }
    }

    /// With the setting on (its default), arming a screen pick
    /// hides the window for the capture and finishing shows it
    /// again; with it off the window stays (`recording-input.md`).
    #[test]
    fn hide_during_recording_follows_the_setting_and_the_arm() {
        use sqyre_ui::ViewCx as _;
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        assert!(
            harness.state().settings.ui.hide_app_during_recording,
            "the setting defaults on"
        );
        harness.click_button_label("Pick Search area on screen");
        harness.run_steps(2);
        assert!(
            harness.state().cx.hidden_for_recording(),
            "armed with the setting on hides the window"
        );
        {
            let state = harness.state_mut();
            state.bridges.screen_click.left_press_at(10, 20);
            state.bridges.screen_click.left_press_at(110, 70);
        }
        harness.run_steps(2);
        assert!(
            !harness.state().cx.hidden_for_recording(),
            "finished shows it again"
        );
        harness.state_mut().settings.ui.hide_app_during_recording = false;
        harness.click_button_label("Pick Search area on screen");
        harness.run_steps(2);
        assert!(
            harness.state().bridges.screen_click.is_armed(),
            "armed again"
        );
        assert!(
            !harness.state().cx.hidden_for_recording(),
            "with the setting off the window stays"
        );
        {
            let state = harness.state_mut();
            state.bridges.screen_click.left_press_at(10, 20);
            state.bridges.screen_click.left_press_at(110, 70);
        }
        harness.run_steps(2);
        assert!(
            harness.state().screen_pick.is_none(),
            "a pick finishes in a visible window too"
        );
    }

    /// An Image Search's picked Sword (tagged holy, excluded by
    /// `-holy`) tints excluded in its form, and its tree tooltip
    /// lists the resolved set tinted: Sword excluded, the Gem
    /// `+rare` brings in included (`action-tree.md`).
    #[test]
    fn image_search_targets_tint_by_filter_inclusion() {
        use sqyre_ui::{TargetTint, ViewCx as _};
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let program_id = commit_program(harness.state_mut(), "Game");
        for (name, tag) in [("Sword", "holy"), ("Gem", "rare")] {
            let state = harness.state_mut();
            let target = state
                .handle
                .library()
                .target::<kind::Program>(program_id)
                .expect("program target");
            let item = Item {
                tags: vec![TagName::new(tag)],
                ..Item::default()
            };
            let op = Op::create::<Item>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::<kind::Item>::new(name),
                },
                item,
            );
            assert!(state.commit_ops(vec![op], &Path::root()));
            state.refresh_derived();
        }
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            let draft = state.draft.as_mut().expect("draft");
            match &mut draft.value.kind {
                ActionKind::ImageSearch(search) => {
                    search.targets = vec![ItemRef::parse("Game~Sword")];
                    search.target_tags = vec![
                        sqyre_domain::TagFilter::new("-holy"),
                        sqyre_domain::TagFilter::new("+rare"),
                    ];
                }
                other => panic!("expected Image Search, got {other:?}"),
            }
            state.recompute_draft_dirty();
        }
        harness
            .state_mut()
            .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        harness.run_steps(2);
        assert_eq!(
            harness.state().cx.target_looks(),
            [TargetLook {
                tint: TargetTint::Exclude,
                saved_icon: None,
            }],
            "the picked Sword tints excluded by its filter"
        );
        {
            let state = harness.state();
            let row = state
                .tree_rows
                .iter()
                .find(|row| row.node == TreeNode::Action(action_id))
                .expect("image search row");
            let shown: Vec<(&str, TargetTint)> = row
                .targets_tip
                .iter()
                .flat_map(|group| {
                    let cells = group.cells.iter();
                    std::iter::once((group.title.as_str(), group.tint))
                        .chain(cells.map(|cell| (cell.name.as_str(), cell.tint)))
                })
                .collect();
            let gem = ("Gem", TargetTint::Include);
            let sword = ("Sword", TargetTint::Exclude);
            assert_eq!(
                shown,
                [
                    ("holy", TargetTint::Exclude),
                    sword,
                    ("rare", TargetTint::Include),
                    gem,
                    ("Items", TargetTint::None),
                    gem,
                    sword,
                ],
                "a grid per filter, then the set it will search"
            );
        }
        harness.hover_largest_label_containing("Find");
        harness.run();
        assert!(
            harness.has_label("+rare (1)") && harness.has_label("Items (2)"),
            "hovering the row shows the grids"
        );
    }

    /// A field referencing a variable the macro does not know
    /// warns on the field (fields.md), and the warning never
    /// blocks the save; fixing the text clears it.
    #[test]
    fn unknown_variable_warnings_show_on_the_field_and_never_block_save() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            tagged_macro(state, "Farm", &[]);
            state.apply(vec![Intent::Run(
                Path::root().child(Segment::Named("Set")),
                Command::New,
            )]);
            state.ensure_draft();
        }
        let action_id = harness.state().selected_action.expect("inserted");
        let value_path = Path::action(action_id)
            .child(Segment::Field("assignments"))
            .child(Segment::Index(0))
            .child(Segment::Field("value"));
        let set_value = |harness: &mut sqyre_ui::test::Harness<SqyreApp>, text: &str| {
            {
                let state = harness.state_mut();
                let draft = state.draft.as_mut().expect("draft");
                match &mut draft.value.kind {
                    ActionKind::SetVariable(set) => {
                        set.assignments[0].variable_name = EntityName::<kind::Variable>::new("out");
                        set.assignments[0].value =
                            sqyre_domain::ScalarValue::String(text.to_string());
                    }
                    other => panic!("expected Set Variable, got {other:?}"),
                }
                state.recompute_draft_dirty();
            }
            harness.run_steps(1);
            harness
                .state_mut()
                .apply(vec![Intent::Edited(value_path.clone())]);
            harness.run_steps(2);
        };
        set_value(&mut harness, "{missing}");
        {
            let state = harness.state();
            let problems = state.problems.lock();
            assert!(
                problems.iter().any(|p| {
                    p.severity == sqyre_ui::Severity::Warning
                        && p.scope == value_path
                        && p.message.contains("missing")
                }),
                "the unknown variable warns on its field: {:?}",
                problems.iter().collect::<Vec<_>>()
            );
        }
        assert!(
            !harness.rects_containing("⚠").is_empty(),
            "the field shows its warning mark"
        );
        // Saving keeps the draft's text despite the warning.
        harness
            .state_mut()
            .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        harness.run_steps(2);
        {
            let state = harness.state();
            let saved = state
                .handle
                .library()
                .macros()
                .by_id(state.selected_macro.expect("macro"))
                .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned())
                .expect("saved action");
            match &saved.kind {
                ActionKind::SetVariable(set) => assert_eq!(
                    set.assignments[0].value.as_display(),
                    "{missing}",
                    "the warning never blocked the save"
                ),
                other => panic!("expected Set Variable, got {other:?}"),
            }
            assert!(
                state
                    .problems
                    .lock()
                    .iter()
                    .any(|p| p.scope == value_path && p.message.contains("missing")),
                "the warning stays on the saved field"
            );
        }
        set_value(&mut harness, "plain text");
        assert!(
            harness
                .state()
                .problems
                .lock()
                .iter()
                .all(|p| p.scope != value_path),
            "fixing the text clears the warning"
        );
    }

    /// A problem at a deep action marks its tree ancestors and its
    /// macro's list row; clearing it unmarks both (I17).
    #[test]
    fn problems_roll_up_to_tree_ancestors_and_the_list_row() {
        let (app, _dir, macro_id, action_id) = app_with_macro();
        app.problems
            .lock()
            .error(Path::action(action_id), "bad blur");
        app.problems
            .lock()
            .error(Path::macro_(macro_id), "cannot run");
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let state = harness.state();
        let flagged = state.tree_rows.iter().filter(|r| r.problem).count();
        assert!(
            flagged >= 2,
            "the action row and its ancestors are marked ({flagged})"
        );
        assert!(
            state.macro_rows.iter().any(|row| matches!(
                row,
                MacroListRow::Macro { id, problem: true, .. } if *id == macro_id
            )),
            "the macro's list row is marked"
        );
        assert!(
            harness.rects_containing("⚠").len() >= 2,
            "the marks render in the tree"
        );

        harness
            .state_mut()
            .problems
            .lock()
            .retain_not_at(&Path::action(action_id));
        harness
            .state_mut()
            .problems
            .lock()
            .retain_not_at(&Path::macro_(macro_id));
        harness.run_steps(1);
        assert!(
            harness.state().tree_rows.iter().all(|r| !r.problem),
            "clearing the problems unmarks the tree"
        );
    }

    /// Warnings dismiss from the status line; errors stay.
    #[test]
    fn status_dismisses_warnings_but_keeps_errors() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        app.problems.lock().warning(Path::root(), "careful");
        app.problems.lock().error(Path::root(), "broken");
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        // With an error present the status line shows the error;
        // dismiss is offered alongside warnings only. Clear the
        // error to reach the warnings branch.
        harness
            .state_mut()
            .problems
            .lock()
            .retain_not_at(&Path::root());
        harness
            .state_mut()
            .problems
            .lock()
            .warning(Path::root(), "later");
        harness.run_steps(1);
        assert!(harness.has_label("Dismiss warnings"));
        harness.click_label("Dismiss warnings");
        harness.run_steps(1);
        let problems = harness.state().problems.lock();
        assert!(
            problems.iter().all(|p| p.severity != Severity::Warning),
            "warnings dismissed"
        );
    }

    /// Coordinate geometries derive from the library at load:
    /// the seeded General search area resolves (its cell canvas
    /// in the walk can draw over it).
    #[test]
    fn coordinate_geometries_come_from_the_library() {
        use sqyre_domain::CoordRef;
        use sqyre_ui::ViewCx as _;

        let (app, _dir) = fixture_app();
        let coord: CoordRef<kind::SearchArea> =
            CoordRef::parse(&format!("General~{}", sqyre_domain::DEFAULT_SEARCH_AREA));
        let geometry = app
            .cx
            .area_geometry(&coord)
            .expect("seeded General area has geometry");
        assert!(geometry.rect.2 > geometry.rect.0, "rect has width");
        assert!(geometry.rect.3 > geometry.rect.1, "rect has height");
        assert!(geometry.monitor_size.0 > 0 && geometry.monitor_size.1 > 0);
    }

    /// Every node of the slice form sits inside the window: a row
    /// wider than the right panel grows the panel past its max and
    /// egui clips the row's left edge (the Search area picker's rect
    /// ran to x=1239 in a 1200-wide window).
    #[test]
    fn form_rows_fit_the_window() {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        for label in [
            "Name",
            "Blur",
            "Search area",
            "Save action",
            "Revert action",
            "Disabled",
            "Add else",
            "Macro name",
            "Rename",
        ] {
            let rects = harness.label_rects(label);
            assert!(!rects.is_empty(), "{label} renders");
            for [x0, y0, x1, y1] in rects {
                assert!(
                    x0 >= 0.0 && y0 >= 0.0 && x1 <= 1200.0 && y1 <= 800.0,
                    "{label} rect [{x0}, {y0}, {x1}, {y1}] fits the window"
                );
            }
        }
    }

    /// The enablement table (`shell.md` Commands): every command,
    /// every state — clean, dirty, running, read-only.
    #[test]
    fn command_enablement_table() {
        let (mut app, _dir, macro_id, action_id) = app_with_macro();
        let macro_path = Path::macro_(macro_id);
        let action_path = Path::action(action_id);
        // Clean draft, history present, nothing running.
        assert!(
            !app.command_enabled(&action_path, Command::Save),
            "clean-save"
        );
        assert!(
            app.command_enabled(&action_path, Command::Revert),
            "draft-revert"
        );
        assert!(app.command_enabled(&macro_path, Command::Delete), "delete");
        assert!(app.command_enabled(&macro_path, Command::Rename), "rename");
        assert!(
            app.command_enabled(&macro_path, Command::Duplicate),
            "duplicate"
        );
        assert!(app.command_enabled(&Path::root(), Command::New), "new");
        assert!(app.command_enabled(&Path::root(), Command::Undo), "undo");
        assert!(
            !app.command_enabled(&Path::root(), Command::Redo),
            "redo-empty"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::StopRun),
            "stop-idle"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::DismissWarnings),
            "no-warnings"
        );
        // Dirty draft: Save enables.
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 42;
            }
        }
        app.recompute_draft_dirty();
        assert!(
            app.command_enabled(&action_path, Command::Save),
            "dirty-save"
        );
        // While a macro runs, every command that changes it is off.
        app.running = Some(app.jobs.spawn(|| ()));
        assert!(
            !app.command_enabled(&action_path, Command::Save),
            "running-save"
        );
        assert!(
            !app.command_enabled(&macro_path, Command::Delete),
            "running-delete"
        );
        assert!(
            !app.command_enabled(&macro_path, Command::Rename),
            "running-rename"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::New),
            "running-new"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::Undo),
            "running-undo"
        );
        assert!(
            app.command_enabled(&Path::root(), Command::StopRun),
            "running-stop"
        );
        assert!(
            app.command_enabled(&action_path, Command::Revert),
            "running-revert-discards-local-edits"
        );
        app.running = None;
        // A warning enables its dismiss.
        app.problems.lock().warning(Path::root(), "careful");
        assert!(
            app.command_enabled(&Path::root(), Command::DismissWarnings),
            "warnings-dismiss"
        );
    }

    /// A read-only library (db.yaml did not load) enables no change.
    #[test]
    fn command_enablement_on_a_readonly_library() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(data.db_file(), "this is not a db\n").expect("bad db");
        let mut app = SqyreApp::load_headless(&data).expect("app opens read-only");
        assert!(!app.writable(), "no writer");
        assert!(
            !app.command_enabled(&Path::root(), Command::New),
            "readonly-new"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::Undo),
            "readonly-undo"
        );
    }

    /// A case-only change is a change: dirty is measured over wire bytes.
    #[test]
    fn a_case_only_edit_is_dirty() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.name = "find".to_string();
            }
        }
        app.recompute_draft_dirty();
        assert!(app.draft_dirty, "case-only rename counts");
    }

    /// The library changes under an open draft: the draft rebases onto
    /// the new base, keeps its edits, and says so once.
    #[test]
    fn a_draft_rebases_when_its_action_changed_elsewhere() {
        let (mut app, _dir, _macro_id, action_id) = app_with_macro();
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 99;
            }
        }
        app.recompute_draft_dirty();
        // Commit a different blur through the door, as another change would.
        let scope = Path::root();
        let target = app
            .handle
            .library()
            .target::<kind::Action>(action_id)
            .expect("target");
        let mut other = app.handle.library().draft::<Action>(target).expect("draft");
        if let ActionKind::ImageSearch(search) = &mut other.value.kind {
            search.blur = 7;
        }
        assert!(app.commit_ops(vec![Op::update(other)], &scope));
        app.refresh_derived();
        let draft = app.draft.as_ref().expect("draft kept");
        match &draft.value.kind {
            ActionKind::ImageSearch(search) => assert_eq!(search.blur, 99, "edits kept"),
            other => panic!("expected ImageSearch, got {other:?}"),
        }
        match &app.draft_base.expect("base").kind {
            ActionKind::ImageSearch(search) => {
                assert_eq!(search.blur, 7, "base is the new library value")
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
        assert!(app.draft_dirty, "still dirty against the new base");
        let warnings: Vec<String> = app
            .problems
            .lock()
            .iter()
            .filter(|p| p.severity == Severity::Warning)
            .map(|p| p.message.clone())
            .collect();
        assert!(
            warnings.iter().any(|m| m.contains("changed elsewhere")),
            "{warnings:?}"
        );
    }

    /// Delete asks first: the prompt shows the preview, Confirm commits
    /// as one step, Cancel commits nothing.
    #[test]
    fn delete_asks_before_it_commits() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        let macro_path = Path::macro_(macro_id);
        app.apply(vec![Intent::Run(macro_path.clone(), Command::Delete)]);
        assert!(app.pending_delete.is_some(), "pending after Delete");
        assert!(
            app.handle.library().macros().by_id(macro_id).is_some(),
            "nothing committed yet"
        );
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Delete macro Farm?"),
            "confirm prompt shows the preview"
        );
        harness.click_label("Cancel");
        harness.run_steps(2);
        let state = harness.state();
        assert!(state.pending_delete.is_none(), "cancel clears the pending");
        assert!(
            state.handle.library().macros().by_id(macro_id).is_some(),
            "cancel commits nothing"
        );
    }

    #[test]
    fn delete_confirm_commits_one_step() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        let macro_path = Path::macro_(macro_id);
        app.apply(vec![Intent::Run(macro_path.clone(), Command::Delete)]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Delete");
        harness.run_steps(2);
        {
            let state = harness.state();
            assert!(state.pending_delete.is_none());
            assert!(
                state.handle.library().macros().by_id(macro_id).is_none(),
                "confirmed delete committed"
            );
        }
        assert!(
            harness.state_mut().undo_state().can_undo,
            "the delete is one undo step"
        );
    }

    /// Keyboard move: Run(path + move-up, Move) swaps adjacent siblings
    /// through the same commit door as a drag.
    #[test]
    fn keyboard_move_swaps_adjacent_actions() {
        let (mut app, _dir, macro_id, _first_id) = app_with_macro();
        // Add a second named Image Search after the first.
        let scope = Path::root();
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let second = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: "Second".to_string(),
            ..Default::default()
        })));
        let insert = Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            second,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        let second_id = app.tree_rows[2].node.owner();
        let labels_before: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels_before[1].contains("Find"), "{labels_before:?}");
        assert!(labels_before[2].contains("Second"), "{labels_before:?}");
        let up_path = Path::action(second_id).child(Segment::Field("move-up"));
        assert!(
            app.command_enabled(&up_path, Command::Move),
            "move-up enabled"
        );
        app.apply(vec![Intent::Run(up_path, Command::Move)]);
        let labels_after: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels_after[1].contains("Second"), "{labels_after:?}");
        assert!(labels_after[2].contains("Find"), "{labels_after:?}");
    }

    /// Tree drag-and-drop at the app layer (action-tree.md): the
    /// drop's Move intent commits through the door as one step —
    /// the rows and the saved tree swap, and Undo puts it back.
    #[test]
    fn dragging_an_action_before_another_moves_it() {
        let (mut app, _dir, macro_id, first_id) = app_with_macro();
        let scope = Path::root();
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let second = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: "Second".to_string(),
            ..Default::default()
        })));
        let insert = Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            second,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        let second_id = app.tree_rows[2].node.owner();
        let child_ids = |app: &SqyreApp| -> Vec<EntityId<kind::Action>> {
            app.handle
                .library()
                .macros()
                .by_id(macro_id)
                .expect("macro")
                .1
                .root
                .children()
                .iter()
                .map(|child| child.id)
                .collect()
        };
        assert_eq!(child_ids(&app), vec![first_id, second_id]);

        app.apply(vec![Intent::MoveAction(sqyre_ui::TreeMove {
            source: second_id,
            to: sqyre_domain::TreeNodeRef::Action(root_id),
            slot: sqyre_domain::InsertSlot::First,
        })]);
        assert_eq!(
            child_ids(&app),
            vec![second_id, first_id],
            "the drop saved the swapped order"
        );
        let labels: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels[1].contains("Second"), "{labels:?}");
        assert!(labels[2].contains("Find"), "{labels:?}");

        app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
        assert_eq!(
            child_ids(&app),
            vec![first_id, second_id],
            "one undo puts the drag back"
        );
    }

    fn tagged_macro(app: &mut SqyreApp, name: &str, tags: &[&str]) {
        let meta = MacroMeta {
            tags: tags.iter().map(|t| TagName::new(*t)).collect(),
            ..MacroMeta::default()
        };
        let created = Op::create::<MacroMeta>(EntityName::<kind::Macro>::new(name), meta);
        assert!(app.commit_ops(vec![created], &Path::root()));
        app.refresh_derived();
    }

    /// The left panel's view-switch tabs are its pinned foot
    /// (`layout.md`): with a list far taller than the panel,
    /// the tabs still stand at the panel's bottom.
    #[test]
    fn panel_foot_tabs_stay_visible_with_a_long_list() {
        let (mut app, _dir) = fixture_app();
        for index in 0..40 {
            tagged_macro(&mut app, &format!("Macro{index}"), &[]);
        }
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let tab = harness
            .label_rect("Macro tree")
            .expect("the foot tab renders");
        let window_bottom = 800.0;
        assert!(
            tab[3] > window_bottom - 80.0,
            "foot tab sits at the panel bottom: {tab:?}"
        );
        assert!(tab[1] < tab[3], "foot tab has height: {tab:?}");
    }

    /// The macro list groups by tag path, nested, with counts; a
    /// header click collapses its subtree for the session.
    #[test]
    fn macro_list_groups_by_tag_path_and_collapses() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &["Farm"]);
        tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
        tagged_macro(&mut app, "Solo", &[]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let farm = harness.rects_containing("Farm (2)");
        let barley = harness.rects_containing("Barley");
        let wheat_header = harness.rects_containing("Wheat (1)");
        let wheat = harness.rects_containing("Wheat");
        let untagged = harness.rects_containing("Untagged");
        let solo = harness.rects_containing("Solo");
        assert_eq!(farm.len(), 1, "Farm header renders once");
        assert_eq!(barley.len(), 1, "Barley renders");
        assert_eq!(wheat_header.len(), 1, "Wheat subgroup header renders");
        assert_eq!(untagged.len(), 1, "Untagged header renders");
        assert_eq!(solo.len(), 1, "Solo renders");
        assert!(farm[0][1] < barley[0][1], "header above its rows");
        assert!(
            barley[0][1] < wheat[0][1],
            "direct row above the subgroup's row"
        );
        assert!(
            wheat_header[0][0] > farm[0][0],
            "the subgroup header indents past its group"
        );
        assert!(
            wheat[0][0] > barley[0][0],
            "the subgroup's rows indent past the group's direct rows"
        );
        assert!(untagged[0][1] < solo[0][1], "Untagged above its rows");
        assert!(solo[0][1] > wheat[0][1], "Untagged group is trailing");
        harness.click_label("Farm (2)");
        harness.run_steps(2);
        assert!(
            harness.rects_containing("Wheat").is_empty(),
            "collapsed group hides its rows"
        );
        assert!(
            harness.rects_containing("Barley").is_empty(),
            "collapse covers direct rows too"
        );
        assert_eq!(
            harness.rects_containing("Solo").len(),
            1,
            "other groups stay"
        );
    }

    /// List keys (lists.md): with a row focused, ↑/↓ move the
    /// selection over the selectable rows in the order shown,
    /// wrapping at both ends and skipping group headers; Enter
    /// opens the focused row.
    #[test]
    fn list_arrows_wrap_and_enter_opens_the_focused_row() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &["Farm"]);
        tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
        tagged_macro(&mut app, "Solo", &[]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let selected_name = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
            let state = harness.state();
            state
                .selected_macro
                .and_then(|id| state.handle.library().macros().by_id(id))
                .map(|(name, _)| name.as_str().to_string())
        };
        harness.click_label("Barley");
        harness.run_steps(2);
        assert_eq!(selected_name(&harness).as_deref(), Some("Barley"));
        // Enter opens the focused row, not the selected one:
        // select Wheat, focus Barley, press Enter.
        harness.click_label("Wheat");
        harness.run_steps(2);
        assert_eq!(selected_name(&harness).as_deref(), Some("Wheat"));
        harness.focus_label("Barley");
        harness.run_steps(1);
        assert!(
            harness.label_is_focused("Barley"),
            "the row holds the keyboard"
        );
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
        assert_eq!(
            selected_name(&harness).as_deref(),
            Some("Barley"),
            "Enter opened the focused row"
        );
        let arrow = |harness: &mut sqyre_ui::test::Harness<SqyreApp>,
                     key: sqyre_ui::test::TestKey| {
            harness.press_test_key(key);
            harness.run_steps(2);
        };
        arrow(&mut harness, sqyre_ui::test::TestKey::ArrowDown);
        assert_eq!(
            selected_name(&harness).as_deref(),
            Some("Wheat"),
            "down skips the subgroup header"
        );
        arrow(&mut harness, sqyre_ui::test::TestKey::ArrowDown);
        assert_eq!(
            selected_name(&harness).as_deref(),
            Some("Solo"),
            "down skips the Untagged header"
        );
        arrow(&mut harness, sqyre_ui::test::TestKey::ArrowDown);
        assert_eq!(
            selected_name(&harness).as_deref(),
            Some("Barley"),
            "down wraps to the first row"
        );
        arrow(&mut harness, sqyre_ui::test::TestKey::ArrowUp);
        assert_eq!(
            selected_name(&harness).as_deref(),
            Some("Solo"),
            "up wraps to the last row"
        );
    }

    /// A selection made from outside the list scrolls it into
    /// view once (lists.md): selecting the last of forty macros
    /// by command brings its row into the painted window.
    #[test]
    fn an_outside_selection_scrolls_into_view() {
        let (mut app, _dir) = fixture_app();
        for index in 0..40 {
            tagged_macro(&mut app, &format!("M{index:02}"), &[]);
        }
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(
            harness.rects_containing("M39").is_empty(),
            "the last row starts below the fold"
        );
        let last_id = harness.state().macro_names[39].0;
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::macro_(last_id))]);
        harness.run_steps(3);
        let rects = harness.rects_containing("M39");
        assert_eq!(rects.len(), 1, "the selected row painted");
        assert!(
            rects[0][1] >= 0.0 && rects[0][1] < 800.0,
            "and stands in the window: {rects:?}"
        );
        assert_eq!(
            harness.state().selected_macro,
            Some(last_id),
            "the outside selection stands"
        );
    }

    /// The grouped macro list's search row carries the
    /// expand/collapse-all toggle (lists.md): absent with no
    /// groups, reading Collapse all while every group is open and
    /// Expand all once any is closed, flipping every group a click.
    #[test]
    fn search_row_expand_and_collapse_all_toggle_every_group() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(
            !harness.has_label("Expand all") && !harness.has_label("Collapse all"),
            "no groups, no toggle"
        );
        tagged_macro(harness.state_mut(), "Barley", &["Farm"]);
        tagged_macro(harness.state_mut(), "Wheat", &["Farm/Wheat"]);
        harness.run_steps(2);
        assert!(
            harness.has_label("Collapse all"),
            "every group open: the toggle collapses all"
        );
        harness.click_label("Collapse all");
        harness.run_steps(2);
        assert!(
            harness.rects_containing("Wheat").is_empty(),
            "every group collapsed"
        );
        assert!(
            harness.has_label("Expand all"),
            "a group is closed: the toggle expands all"
        );
        harness.click_label("Expand all");
        harness.run_steps(2);
        assert!(
            !harness.rects_containing("Wheat").is_empty(),
            "every group expanded again"
        );
        assert!(harness.has_label("Collapse all"));
    }

    /// A filter opens the groups that hold a match and hides groups
    /// left with nothing (lists.md); a group-title match shows every
    /// row of the group. Clearing the filter puts the collapse back.
    #[test]
    fn filter_opens_collapsed_groups_and_hides_empty_ones() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &["Farm"]);
        tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
        tagged_macro(&mut app, "Solo", &[]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Farm (2)");
        harness.run_steps(2);
        let row = |h: &sqyre_ui::test::Harness<SqyreApp>, name: &str| {
            h.state()
                .macro_rows
                .iter()
                .any(|r| matches!(r, MacroListRow::Macro { name: n, .. } if n == name))
        };
        assert!(
            harness.rects_containing("Wheat").is_empty(),
            "collapsed group hides its rows"
        );

        harness.type_into_label("Search macros", "wheat");
        harness.run_steps(2);
        assert!(
            row(&harness, "Wheat"),
            "the filter opens the group holding the match"
        );
        assert!(!row(&harness, "Barley"), "non-matching rows stay out");
        assert!(!row(&harness, "Solo"), "Solo is filtered out");

        harness.state_mut().macro_query.clear();
        harness.state_mut().recompute_macro_rows();
        harness.type_into_label("Search macros", "farm");
        harness.run_steps(2);
        assert!(
            row(&harness, "Barley"),
            "a group-title match shows its direct rows"
        );
        assert!(row(&harness, "Wheat"), "and its subgroup rows");

        harness.state_mut().macro_query.clear();
        harness.state_mut().recompute_macro_rows();
        harness.type_into_label("Search macros", "solo");
        harness.run_steps(2);
        assert!(
            harness.rects_containing("Farm (2)").is_empty(),
            "a group left with nothing hides"
        );
        assert!(row(&harness, "Solo"), "the matching row stays");

        harness.state_mut().macro_query.clear();
        harness.state_mut().recompute_macro_rows();
        harness.run_steps(1);
        assert!(
            harness.rects_containing("Wheat").is_empty(),
            "clearing the filter puts the collapse back"
        );
    }

    /// Group open/closed state is session-only (lists.md): a fresh
    /// app over the same data dir shows the group expanded again.
    #[test]
    fn collapsed_groups_are_not_saved() {
        let (mut app, dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &["Farm"]);
        tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
        {
            let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
            harness.run_steps(2);
            harness.click_label("Farm (2)");
            harness.run_steps(2);
            assert!(
                harness.rects_containing("Wheat").is_empty(),
                "collapsed for the session"
            );
        }
        let data = DataDir::at(dir.path().join("data"));
        let app = SqyreApp::load_headless(&data).expect("app reloads");
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(
            !harness.rects_containing("Wheat").is_empty(),
            "the reopened app starts with the group expanded"
        );
    }

    #[test]
    fn audit_scene_grouped_macro_list_screenshot() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &["Farm"]);
        tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
        tagged_macro(&mut app, "Solo", &[]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        assert!(harness.has_label_contains("Farm (2)"));
        assert!(harness.has_label_contains("Untagged"));
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("macros-grouped-list.png"))
                .expect("grouped list renders to a screenshot");
        }
    }

    /// A macro that does not load sits in Untagged, opens its load
    /// error, and its only command is Delete — through the confirm.
    #[test]
    fn a_broken_macro_lists_untagged_and_deletes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(
            data.db_file(),
            "macros:\n  Good:\n    root:\n      type: loop\n      name: root\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
        )
        .expect("db");
        let app = SqyreApp::load_headless(&data).expect("app loads");
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(harness.has_label_contains("Bad"), "broken row renders");
        assert!(
            harness.has_label_contains("Untagged"),
            "in the Untagged group"
        );
        harness.click_label("Bad ⚠");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.selected_broken.is_some(),
            "selecting the row selects the broken macro"
        );
        // Selecting it opens its YAML in the YAML Builder (shell.md);
        // back in the tree view its load error and Delete show.
        assert_eq!(state.macro_view, MacroCenterKind::YamlBuilder);
        harness.click_label("Macro tree");
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("does not load"),
            "its load error shows"
        );
        harness.click_label("Delete");
        // The click lands a frame later and the modal sizes
        // invisibly on its first (egui 0.38): three frames to paint.
        harness.run_steps(3);
        assert!(
            harness.state().pending_delete.is_some(),
            "delete asks first"
        );
        assert!(harness.has_label_contains("Delete macro Bad?"));
        // The prompt's Delete and the centre's Delete share a name;
        // confirm by intent here (the prompt button itself is covered
        // by the renderer's confirm fixture and the loaded-macro flow).
        harness
            .state_mut()
            .apply(vec![Intent::Confirm(broken_path())]);
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.handle.library().broken_macros().is_empty(),
            "confirmed delete committed"
        );
        let saved = std::fs::read_to_string(data.db_file()).unwrap();
        assert!(!saved.contains("not_a_real_action"), "{saved}");
    }

    /// The meta form edits a MacroMeta draft and saves it as one commit.
    #[test]
    fn macro_meta_saves_as_one_commit() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        app.ensure_meta_draft();
        {
            let draft = app.meta_draft.as_mut().expect("meta draft");
            draft.value.global_delay = 42;
        }
        app.recompute_meta_dirty();
        assert!(app.meta_dirty);
        let path = Path::macro_(macro_id);
        assert!(
            app.command_enabled(&path, Command::Save),
            "dirty meta saves"
        );
        app.apply(vec![Intent::Run(path, Command::Save)]);
        let (_, macro_) = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro");
        assert_eq!(macro_.meta.global_delay, 42);
        assert!(!app.meta_dirty, "clean after save");
    }

    /// Each of the tree toolbar's buttons opens its own popup, one at
    /// a time, over the action's form, and Save in one saves the
    /// macro's settings (`shell.md`).
    #[test]
    fn the_tree_toolbar_opens_one_popup_at_a_time_and_saves() {
        let (app, _dir, macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        for (button, inside) in [
            ("Add action", "Mouse Move"),
            ("Hotkey", "Record Hotkey"),
            ("Tags", "Save macro"),
            ("Delays", "Increase Global delay"),
        ] {
            assert!(!harness.has_label(inside), "{button} is closed");
            harness.click_button_label(button);
            harness.run_steps(3);
            assert!(harness.has_label(inside), "{button} opened");
            assert!(harness.has_label("Save action"), "the form still shows");
            let popup = harness.label_rect(inside).expect("popup content");
            let foot = harness.label_rect("Record").expect("the toolbar");
            assert!(popup[3] <= foot[1], "{button} opens over the tree");
            if let Some(save) = harness.label_rect("Save macro") {
                assert!(save[3] <= foot[1], "{button} shows its whole Save");
            }
            if env::audit_requested() {
                let kept =
                    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
                std::fs::create_dir_all(&kept).expect("audit dir");
                harness
                    .screenshot(&kept.join(format!("tree-popup-{button}.png")))
                    .expect("page renders to a screenshot");
            }
            if button != "Delays" {
                harness.click_button_label(button);
                harness.run_steps(2);
                assert!(!harness.has_label(inside), "{button} closed again");
            }
        }
        let before = MacroMeta::default().global_delay;
        harness.click_label("Increase Global delay");
        harness.run_steps(2);
        assert!(harness.state().meta_dirty, "the edit marks the settings");
        harness.click_label("Save macro");
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(state.tree_popup, Some(TreePopup::Delays), "Save keeps it");
        let (_, macro_) = state.handle.library().macros().by_id(macro_id).unwrap();
        assert!(macro_.meta.global_delay > before, "the edited delay saved");

        harness.click_button_label("Hotkey");
        harness.run_steps(3);
        assert_eq!(harness.state().tree_popup, Some(TreePopup::Hotkey));
        assert!(
            !harness.has_label("Increase Global delay"),
            "Delays gave way"
        );
    }

    /// A press outside closes a popup and keeps its unsaved edits; a
    /// choice made in a list the popup opened does not close it, and
    /// Esc closes that list first (`shell.md`, `surfaces.md`).
    #[test]
    fn a_tree_popup_outlives_its_own_choices_and_keeps_edits_when_closed() {
        use sqyre_domain::HotkeyTrigger;
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        app.selected_action = None;
        app.draft = None;
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_button_label("Hotkey");
        harness.run_steps(3);
        harness.pointer_click_largest_label_containing("Hotkey trigger");
        harness.run_steps(3);
        assert!(harness.has_label("On release"), "the choices opened");
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(3);
        assert!(!harness.has_label("On release"), "Esc closed the choices");
        assert_eq!(harness.state().tree_popup, Some(TreePopup::Hotkey));
        harness.pointer_click_largest_label_containing("Hotkey trigger");
        harness.run_steps(3);
        harness.pointer_click_largest_label_containing("On release");
        harness.run_steps(3);
        assert_eq!(harness.state().tree_popup, Some(TreePopup::Hotkey));
        let trigger = |h: &sqyre_ui::test::Harness<SqyreApp>| {
            h.state().meta_draft.as_ref().unwrap().value.hotkey_trigger
        };
        assert_eq!(trigger(&harness), HotkeyTrigger::Release);
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(3);
        assert_eq!(harness.state().tree_popup, None, "Esc closed the popup");

        harness.click_button_label("Tags");
        harness.run_steps(3);
        harness.type_into_text_box("Tags", "farm");
        harness.run_steps(2);
        harness.pointer_click_largest_label_containing("Find");
        harness.run_steps(3);
        let state = harness.state();
        assert_eq!(state.tree_popup, None, "a press outside closed it");
        let meta = &state.meta_draft.as_ref().unwrap().value;
        assert_eq!(meta.tags, vec![sqyre_domain::TagName::new("farm")]);
        assert!(state.meta_dirty, "the edits wait to be saved");
        assert_eq!(trigger(&harness), HotkeyTrigger::Release);

        // A form that grows while open grows its popup.
        harness.state_mut().selected_action = None;
        harness.state_mut().draft = None;
        harness.run_steps(2);
        harness.click_button_label("Tags");
        harness.run_steps(3);
        for n in 0..12 {
            harness.type_into_text_box("Tags", &format!("a long tag {n},"));
            harness.run_steps(3);
        }
        let save = harness.label_rect("Save macro").expect("the strip");
        let foot = harness.label_rect("Record").expect("the toolbar");
        assert!(save[3] <= foot[1], "the strip stays in view: {save:?}");
    }

    /// Delete and Ctrl/Cmd+A wait while a toolbar popup is open, and
    /// Enter saves in the popup, not the form under it
    /// (`surfaces.md`).
    #[test]
    fn a_tree_popup_takes_the_shortcuts_and_enter() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Increase Tolerance");
        harness.run_steps(2);
        harness.click_button_label("Delays");
        harness.run_steps(3);
        harness.click_label("Increase Global delay");
        harness.run_steps(2);
        assert!(harness.state().draft_dirty && harness.state().meta_dirty);
        harness.press_test_key(sqyre_ui::test::TestKey::Delete);
        harness.run_steps(2);
        assert!(harness.state().pending_delete.is_none(), "Delete waits");
        harness.press_command_test_key(sqyre_ui::test::TestKey::A);
        harness.run_steps(2);
        assert_eq!(harness.state().tree_popup, Some(TreePopup::Delays));
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
        assert!(!harness.state().meta_dirty, "Enter saved the popup");
        assert!(harness.state().draft_dirty, "and not the form under it");
    }

    /// A left click on an action's name selects it, like one beside
    /// it (`action-tree.md`).
    #[test]
    fn clicking_an_actions_name_selects_it() {
        let (mut app, _dir, _macro_id, action_id) = app_with_macro();
        app.selected_action = None;
        app.draft = None;
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.pointer_click_largest_label_containing("Find");
        harness.run_steps(6);
        assert_eq!(harness.state().selected_action, Some(action_id));
        assert!(harness.has_label("Save action"), "its form shows");
        let root = harness.state().tree_rows[0].label.clone();
        assert!(!harness.has_label(&root), "the root is not a row");
    }

    /// Alt+ArrowDown in the tree moves the selected action beside its
    /// sibling through Command::Move, end to end.
    #[test]
    fn alt_arrow_moves_the_selected_action() {
        let (mut app, _dir, macro_id, first_id) = app_with_macro();
        let scope = Path::root();
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let second = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: "Second".to_string(),
            ..Default::default()
        })));
        let insert = Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            second,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        app.selected_macro = Some(macro_id);
        app.selected_action = Some(first_id);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.alt_arrow(true);
        harness.run_steps(2);
        let state = harness.state();
        let labels: Vec<&str> = state.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels[1].contains("Second"), "moved down: {labels:?}");
        assert!(labels[2].contains("Find"), "moved down: {labels:?}");
    }

    /// The input family through the Add Action picker: insert a Mouse
    /// Move after the selection, point it, and save it as one commit.
    #[test]
    fn add_action_picker_inserts_a_mouse_move_and_saves_it() {
        let (app, _dir, macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Add action");
        harness.run_steps(1);
        harness.click_label("Mouse Move");
        harness.run_steps(2);
        let state = harness.state();
        let labels: Vec<&str> = state.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels[1].contains("Find"), "{labels:?}");
        assert!(labels[2].contains("Move"), "{labels:?}");
        let move_id = state.selected_action.expect("new action selected");
        {
            let state = harness.state_mut();
            let draft = state.draft.as_mut().expect("move draft");
            if let ActionKind::Move(move_) = &mut draft.value.kind {
                move_.point = sqyre_domain::CoordRef::parse("General~Monitor 1 Top Left");
            } else {
                panic!("expected Move draft");
            }
            state.recompute_draft_dirty();
            assert!(state.draft_dirty);
        }
        harness.run_steps(1);
        harness.click_label("Save action");
        harness.run_steps(2);
        let state = harness.state();
        let saved = state
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(move_id)
            .expect("saved move");
        match &saved.kind {
            ActionKind::Move(move_) => {
                assert_eq!(move_.point.to_wire(), "General~Monitor 1 Top Left")
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    /// The flow family: each type inserts through the picker's
    /// dispatch (the same `New` intent its rows emit), selects, and
    /// the last one's field edit saves as one commit.
    #[test]
    fn flow_actions_insert_edit_and_save() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        type KindCheck = fn(&ActionKind) -> bool;
        let cases: [(&str, KindCheck); 8] = [
            ("Wait", |k| matches!(k, ActionKind::Wait(_))),
            ("Prompt", |k| matches!(k, ActionKind::Prompt(_))),
            ("Break / Continue", |k| matches!(k, ActionKind::LoopJump(_))),
            ("Set", |k| matches!(k, ActionKind::SetVariable(_))),
            ("Save to", |k| matches!(k, ActionKind::SaveVariable(_))),
            ("Loop", |k| matches!(k, ActionKind::Loop(_))),
            ("If", |k| matches!(k, ActionKind::Conditional(_))),
            ("Run macro", |k| matches!(k, ActionKind::RunMacro(_))),
        ];
        for (label, want) in cases {
            let path = Path::root().child(Segment::Named(label));
            app.apply(vec![Intent::Run(path, Command::New)]);
            app.ensure_draft();
            let draft = app.draft.as_ref().expect("inserted draft");
            assert!(
                want(&draft.value.kind),
                "{label} inserted, got {:?}",
                draft.value.kind
            );
        }
        // The last inserted (Run Macro) edits and saves as one commit.
        let action_id = app.selected_action.expect("run macro selected");
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::RunMacro(run) = &mut draft.value.kind {
                run.macro_name = EntityName::<kind::Macro>::new("Farm");
            }
        }
        app.recompute_draft_dirty();
        assert!(app.draft_dirty);
        app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved run macro");
        assert!(
            matches!(&saved.kind, ActionKind::RunMacro(run) if run.macro_name.as_str() == "Farm")
        );
    }

    /// The detection family beyond the slice's Image Search: OCR and
    /// Find Pixel insert through the picker dispatch and save edits.
    #[test]
    fn detection_actions_insert_edit_and_save() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        type KindCheck = fn(&ActionKind) -> bool;
        let cases: [(&str, KindCheck); 2] = [
            ("OCR", |k| matches!(k, ActionKind::Ocr(_))),
            ("Find pixel", |k| matches!(k, ActionKind::FindPixel(_))),
        ];
        for (label, want) in cases {
            let path = Path::root().child(Segment::Named(label));
            app.apply(vec![Intent::Run(path, Command::New)]);
            app.ensure_draft();
            let draft = app.draft.as_ref().expect("inserted draft");
            assert!(want(&draft.value.kind), "{label} inserted");
        }
        // The last inserted was Find Pixel; add OCR again for the edit
        // round-trip on its name field.
        let path = Path::root().child(Segment::Named("OCR"));
        app.apply(vec![Intent::Run(path, Command::New)]);
        app.ensure_draft();
        let action_id = app.selected_action.expect("ocr selected");
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::Ocr(ocr) = &mut draft.value.kind {
                ocr.name = "Read".to_string();
            }
        }
        app.recompute_draft_dirty();
        app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved ocr");
        assert!(matches!(&saved.kind, ActionKind::Ocr(ocr) if ocr.name == "Read"));
    }

    /// The iteration family: ForEachRow, ForEachCell, NavigateSelect
    /// and NavigateKey insert through the picker dispatch and save.
    #[test]
    fn iteration_actions_insert_edit_and_save() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        type KindCheck = fn(&ActionKind) -> bool;
        let cases: [(&str, KindCheck); 4] = [
            ("For each row", |k| matches!(k, ActionKind::ForEachRow(_))),
            ("For each cell", |k| matches!(k, ActionKind::ForEachCell(_))),
            ("Navigate Select", |k| {
                matches!(k, ActionKind::NavigateSelect(_))
            }),
            ("Nav Key", |k| matches!(k, ActionKind::NavigateKey(_))),
        ];
        for (label, want) in cases {
            let path = Path::root().child(Segment::Named(label));
            app.apply(vec![Intent::Run(path, Command::New)]);
            app.ensure_draft();
            let draft = app.draft.as_ref().expect("inserted draft");
            assert!(want(&draft.value.kind), "{label} inserted");
        }
        // Edit round-trip on a fresh Navigate Key's chord.
        let path = Path::root().child(Segment::Named("Nav Key"));
        app.apply(vec![Intent::Run(path, Command::New)]);
        app.ensure_draft();
        let action_id = app.selected_action.expect("navkey selected");
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::NavigateKey(key) = &mut draft.value.kind {
                key.chord = vec![sqyre_domain::Key::Esc];
            }
        }
        app.recompute_draft_dirty();
        app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved navkey");
        assert!(
            matches!(&saved.kind, ActionKind::NavigateKey(key) if key.chord == [sqyre_domain::Key::Esc]),
            "saved kind: {:?}",
            saved.kind
        );
    }

    /// Enter saves a dirty form (surfaces.md): with no field
    /// holding the keyboard it takes the strip's Save; while the
    /// search field holds the keyboard Enter stays the field's
    /// and nothing saves.
    #[test]
    fn enter_saves_a_dirty_form_when_no_field_holds_the_keyboard() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        let saved_blur = |h: &sqyre_ui::test::Harness<SqyreApp>| {
            let state = h.state();
            let saved = state
                .handle
                .library()
                .macros()
                .by_id(state.selected_macro.expect("macro"))
                .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned())
                .expect("saved action");
            match &saved.kind {
                ActionKind::ImageSearch(search) => search.blur,
                other => panic!("expected Image Search, got {other:?}"),
            }
        };
        {
            let state = harness.state_mut();
            let draft = state.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 42;
            }
            state.recompute_draft_dirty();
        }
        harness.run_steps(1);
        assert_ne!(saved_blur(&harness), 42, "dirty sits in the draft only");

        harness.type_into_label("Search macros", "x");
        harness.run_steps(1);
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
        assert_ne!(
            saved_blur(&harness),
            42,
            "Enter in the focused search field saved nothing"
        );

        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
        assert_eq!(
            saved_blur(&harness),
            42,
            "Enter with the keyboard free saved the form"
        );
    }

    /// The Variables view: declared rows (a bad Number start marked),
    /// runtime values, built-ins; editing the start to a number saves,
    /// while a non-number is refused at the strip.
    #[test]
    fn variables_view_marks_and_gates_a_number_start() {
        use sqyre_domain::VariableType;
        use sqyre_ports::RuntimeVars as _;
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        let target = app
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("target");
        let decl = sqyre_domain::VariableDecl {
            type_: VariableType::Number,
            initial_value: "abc".to_string(),
            ..sqyre_domain::VariableDecl::default()
        };
        let created = Op::create::<sqyre_domain::VariableDecl>(
            sqyre_persist::InMacro {
                macro_: target,
                name: EntityName::<kind::Variable>::new("count"),
            },
            decl,
        );
        assert!(app.commit_ops(vec![created], &Path::root()));
        app.refresh_derived();
        let row = &app.variable_rows[0];
        assert_eq!(row.name, "count");
        assert!(row.problem, "a non-number Number start is marked");
        let variable_id = row.id;
        // Publish a runtime value, as a run would.
        app.shared
            .live_vars
            .publish(&[(EntityName::<kind::Variable>::new("count"), "41".to_string())]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Variables");
        harness.run_steps(2);
        assert_eq!(harness.state().macro_view, MacroCenterKind::Variables);
        assert!(
            harness.has_label_contains("count: Number"),
            "declared row shows"
        );
        assert!(
            harness.has_label_contains("count = 41"),
            "runtime row shows"
        );
        assert!(
            harness.has_label_contains("foundX") || harness.has_label_contains("CellX"),
            "built-ins show"
        );
        harness.click_label("count: Number ⚠");
        harness.run_steps(2);
        let state = harness.state_mut();
        assert_eq!(state.selected_variable, Some(variable_id));
        state.ensure_var_draft();
        // A non-number start is refused at Save; fixing it saves.
        {
            let draft = state.var_draft.as_mut().expect("var draft");
            draft.value.initial_value = "xyz".to_string();
        }
        state.recompute_var_dirty();
        state.apply(vec![Intent::Run(variable_path(variable_id), Command::Save)]);
        let saved = state
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .variable_decls
            .by_id(variable_id)
            .map(|(_, decl)| decl.initial_value.clone());
        assert_eq!(
            saved.as_deref(),
            Some("abc"),
            "refused save kept the stored value"
        );
        {
            let draft = state.var_draft.as_mut().expect("var draft");
            draft.value.initial_value = "42".to_string();
        }
        state.recompute_var_dirty();
        state.apply(vec![Intent::Run(variable_path(variable_id), Command::Save)]);
        let saved = state
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .variable_decls
            .by_id(variable_id)
            .map(|(_, decl)| decl.initial_value.clone());
        assert_eq!(saved.as_deref(), Some("42"), "fixed start saved");
    }

    /// The YAML Builder loads the selected macro as a document;
    /// Apply commits the edited document as one step.
    #[test]
    fn yaml_builder_applies_the_edited_document() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("YAML Macro Builder");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            assert_eq!(state.macro_view, MacroCenterKind::YamlBuilder);
            assert!(
                state.yaml_text.contains("name: Farm"),
                "{}",
                state.yaml_text
            );
            assert!(
                state.yaml_text.contains("globaldelay: 0"),
                "{}",
                state.yaml_text
            );
            state.yaml_text = state.yaml_text.replace("globaldelay: 0", "globaldelay: 7");
        }
        harness.run_steps(1);
        harness.click_label("Apply");
        harness.run_steps(2);
        {
            let state = harness.state();
            // Identity is the name: the document replaced the macro
            // wholesale under the same name (a fresh internal id).
            let macro_ = state
                .handle
                .library()
                .macro_(&NameKey::of("Farm"))
                .expect("macro under its name");
            assert_eq!(macro_.meta.global_delay, 7, "edited document committed");
            let _ = macro_id;
        }
        assert!(harness.state_mut().undo_state().can_undo, "one undo step");
    }

    /// The YAML builder's Apply is click-only (surfaces.md): Enter in
    /// the builder applies nothing and keeps the edit unapplied.
    #[test]
    fn yaml_apply_ignores_enter() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("YAML Macro Builder");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            assert!(
                state.yaml_text.contains("globaldelay: 0"),
                "{}",
                state.yaml_text
            );
            state.yaml_text = state.yaml_text.replace("globaldelay: 0", "globaldelay: 7");
        }
        harness.run_steps(1);
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
        let state = harness.state();
        let macro_ = state
            .handle
            .library()
            .macro_(&NameKey::of("Farm"))
            .expect("macro under its name");
        assert_eq!(macro_.meta.global_delay, 0, "Enter applied nothing");
        assert!(
            state.yaml_text.contains("globaldelay: 7"),
            "the edit is still there, unapplied: {}",
            state.yaml_text
        );
    }

    /// Applying the YAML builder under a new name renames the macro
    /// (shell.md), as one undo step.
    #[test]
    fn yaml_apply_under_a_new_name_renames() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("YAML Macro Builder");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            assert!(
                state.yaml_text.contains("name: Farm"),
                "{}",
                state.yaml_text
            );
            state.yaml_text = state.yaml_text.replace("name: Farm", "name: Barn");
        }
        harness.run_steps(1);
        harness.click_label("Apply");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state
                .handle
                .library()
                .macro_(&NameKey::of("Barn"))
                .is_some(),
            "the macro is Barn now"
        );
        assert!(
            state
                .handle
                .library()
                .macro_(&NameKey::of("Farm"))
                .is_none(),
            "Farm is gone"
        );
    }

    /// Loading the library again clears undo (shell.md): a reload is a
    /// new library handle whose history starts empty.
    #[test]
    fn reload_clears_undo() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        assert!(app.undo_state().can_undo, "the create is one undo step");
        app.reload_library();
        assert!(
            !app.undo_state().can_undo,
            "a reload starts with empty history"
        );
        assert!(
            app.handle.library().macro_(&NameKey::of("Farm")).is_some(),
            "the macro survives the reload"
        );
    }

    /// A broken macro opens in the YAML Builder as written (selecting
    /// its row switches views); fixing the text and applying repairs it.
    #[test]
    fn yaml_builder_repairs_a_broken_macro() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(
            data.db_file(),
            "macros:\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
        )
        .expect("db");
        let app = SqyreApp::load_headless(&data).expect("app loads");
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Bad ⚠");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            assert_eq!(
                state.macro_view,
                MacroCenterKind::YamlBuilder,
                "builder opens"
            );
            assert!(
                state.yaml_text.contains("not_a_real_action"),
                "as written: {}",
                state.yaml_text
            );
            state.yaml_text = sqyre_serialize::encode_macro_document(
                &EntityName::<kind::Macro>::new("Bad"),
                &sqyre_domain::Macro::with_meta(MacroMeta::default()),
            )
            .expect("encode fixed");
        }
        harness.run_steps(1);
        harness.click_label("Apply");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.handle.library().broken_macros().is_empty(),
            "repaired"
        );
        assert!(state.handle.library().macro_(&NameKey::of("Bad")).is_some());
    }

    /// Invalid YAML is refused with a problem and commits nothing;
    /// with no macro selected the builder imports a new one.
    #[test]
    fn yaml_builder_refuses_invalid_and_imports_new() {
        let (app, _dir, macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("YAML Macro Builder");
        harness.run_steps(2);
        harness.state_mut().yaml_text = "root: [broken\n".to_string();
        harness.run_steps(1);
        harness.click_label("Apply");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.handle.library().macros().by_id(macro_id).is_some(),
            "macro untouched"
        );
        let messages: Vec<String> = state
            .problems
            .lock()
            .iter()
            .map(|p| p.message.clone())
            .collect();
        assert!(messages.iter().any(|m| m.contains("YAML:")), "{messages:?}");
        // Import: no selection (fresh app), blank text replaced by a doc.
        let (mut app2, _dir2) = fixture_app();
        app2.macro_view = MacroCenterKind::YamlBuilder;
        app2.ensure_yaml_loaded();
        app2.yaml_text = sqyre_serialize::encode_macro_document(
            &EntityName::<kind::Macro>::new("Imported"),
            &sqyre_domain::Macro::with_meta(MacroMeta::default()),
        )
        .expect("encode");
        app2.apply(vec![Intent::Run(Path::root(), Command::Save)]);
        assert!(app2
            .handle
            .library()
            .macro_(&NameKey::of("Imported"))
            .is_some());
    }

    /// The AI Builder: describe, generate a prompt naming the actions
    /// and catalog, paste a reply, import it as a new selected macro;
    /// a whole database as the reply is refused.
    #[test]
    fn ai_builder_generates_a_prompt_and_imports() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        app.macro_view = MacroCenterKind::AiBuilder;
        app.ai_draft = "Click the start button when it appears".to_string();
        app.apply(vec![Intent::Edited(
            Path::root().child(Segment::Field("ai-generate")),
        )]);
        let prompt = app.ai_prompt.clone();
        assert!(prompt.contains("Click the start button"), "{prompt}");
        assert!(prompt.contains("Mouse Move"), "action table: {prompt}");
        assert!(prompt.contains("General"), "catalog named: {prompt}");
        assert!(prompt.contains("name: <the macro's name>"), "{prompt}");
        // Import a valid reply.
        app.ai_import = sqyre_serialize::encode_macro_document(
            &EntityName::<kind::Macro>::new("Imported AI"),
            &sqyre_domain::Macro::with_meta(MacroMeta::default()),
        )
        .expect("encode");
        app.apply(vec![Intent::Edited(
            Path::root().child(Segment::Field("ai-import")),
        )]);
        assert!(
            app.handle
                .library()
                .macro_(&NameKey::of("Imported AI"))
                .is_some(),
            "imported"
        );
        assert_eq!(app.macro_view, MacroCenterKind::Tree, "shows the import");
        assert!(
            app.selected_macro.is_some_and(|id| app
                .macro_names
                .iter()
                .any(|(mid, name, _, _)| *mid == id && name == "Imported AI")),
            "import selected"
        );
        assert!(app.ai_import.is_empty(), "import text cleared");
        // A whole database is refused.
        app.macro_view = MacroCenterKind::AiBuilder;
        app.ai_import = "macros:\n  X: {}\nprograms: {}\n".to_string();
        let before = app.handle.library().macros().len();
        app.apply(vec![Intent::Edited(
            Path::root().child(Segment::Field("ai-import")),
        )]);
        assert_eq!(
            app.handle.library().macros().len(),
            before,
            "nothing imported"
        );
        let messages: Vec<String> = app
            .problems
            .lock()
            .iter()
            .map(|p| p.message.clone())
            .collect();
        assert!(
            messages.iter().any(|m| m.contains("AI import:")),
            "{messages:?}"
        );
    }

    /// A finished recording inserts its actions and their Temporary
    /// points as one commit — one undo step removes the lot.
    #[test]
    fn recording_inserts_as_one_commit() {
        use sqyre_domain::MouseButton;
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        app.bridges.recording.arm();
        app.bridges.recording.pointer_at(100, 100);
        app.bridges.recording.on_button(MouseButton::Left, true);
        app.bridges.recording.on_button(MouseButton::Left, false);
        assert!(app.bridges.recording.on_escape(), "esc finished it");
        let _frame = app.frame();
        let labels: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(
            labels.iter().any(|l| l.contains("Move")),
            "{labels:?} problems: {:?}",
            app.problems
                .lock()
                .iter()
                .map(|p| p.message.clone())
                .collect::<Vec<_>>()
        );
        assert!(labels.iter().any(|l| l.contains("Press")), "{labels:?}");
        let temporary = app
            .handle
            .library()
            .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
            .expect("temporary program seeded");
        let point_names: Vec<String> = temporary
            .coordinates
            .values()
            .flat_map(|bucket| {
                bucket
                    .points
                    .entries()
                    .map(|(_, name, _)| name.as_str().to_string())
            })
            .collect();
        assert_eq!(point_names, ["Rec001"], "{point_names:?}");
        app.undo_redo(true);
        let labels: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Loop"],
            "one undo removes the recording: {labels:?}"
        );
    }

    /// The Settings page: sections left, basic centre, advanced
    /// right; edits are live and save when settled.
    #[test]
    fn settings_page_edits_live_and_saves_when_settled() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Settings);
        for label in ["General", "Appearance", "Overlay", "Sound", "Data"] {
            assert!(harness.has_label(label), "section {label} in nav");
        }
        assert!(
            !harness.rects_containing("Loop limit").is_empty(),
            "basic field in the centre"
        );
        assert!(
            !harness.rects_containing("Worker threads").is_empty(),
            "advanced field on the right"
        );
        // A live edit saves after the batch, with no draft in between.
        {
            let state = harness.state_mut();
            state.settings.runtime.loop_limit = 5;
            state.apply(vec![]);
        }
        harness.run_steps(1);
        let state = harness.state();
        let text = std::fs::read_to_string(state.data_dir.settings_file()).expect("saved");
        assert!(text.contains("loop_limit: 5"), "{text}");
        // The panic row shows the stored key and can turn it off.
        assert!(harness.has_label_contains("Panic key"));
        harness.click_label("Turn off");
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(state.settings.runtime.panic_key, None);
        assert_eq!(state.bridges.panic_key.get(), None);
    }

    /// An unusable stored value marks its row on the Settings page.
    #[test]
    fn settings_page_marks_an_unusable_value() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(data.settings_file(), "runtime:\n  loop_limit: 0\n").expect("settings");
        let app = SqyreApp::load_headless(&data).expect("app loads");
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        assert!(
            !harness.rects_containing("⚠").is_empty(),
            "the unusable loop limit is marked"
        );
    }

    /// Settings search filters sections by everyday words; the Data
    /// section's reload reads the library from disk again.
    #[test]
    fn settings_search_and_reload() {
        let (app, dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        harness.type_into_label("Search settings", "backup");
        harness.run_steps(2);
        assert!(harness.has_label("Data"), "backup finds Data");
        assert!(!harness.has_label("Appearance"), "others filtered out");
        harness.click_label("Data");
        harness.run_steps(2);
        assert_eq!(
            harness.state().selected_section,
            SettingsSection::Data,
            "section selected"
        );
        // External edit on disk, then reload.
        let data_dir = DataDir::at(dir.path().join("data"));
        std::fs::write(
            data_dir.db_file(),
            "macros:\n  External:\n    root:\n      type: loop\n      name: root\nprograms: {}\n",
        )
        .unwrap();
        harness.state_mut().apply(vec![Intent::Edited(
            Path::root().child(Segment::Field("settings-reload")),
        )]);
        assert!(
            harness
                .state()
                .handle
                .library()
                .macro_(&NameKey::of("External"))
                .is_some(),
            "reloaded from disk"
        );
    }

    /// The settings search's "advanced" names every Advanced knob
    /// (lists.md): sections holding one stay — General first, so
    /// selected — sections with none go, and the knob itself
    /// shows in the right panel, which never collapses it.
    #[test]
    fn settings_search_for_advanced_finds_sections_holding_advanced_knobs() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        harness.type_into_label("Search settings", "advanced");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.settings_sections.contains(&SettingsSection::General),
            "General holds advanced knobs"
        );
        assert!(
            state.settings_sections.contains(&SettingsSection::Data),
            "Data holds advanced knobs"
        );
        assert!(
            !state.settings_sections.contains(&SettingsSection::Sound),
            "Sound holds none"
        );
        assert!(
            !state
                .settings_sections
                .contains(&SettingsSection::Permissions),
            "Permissions holds none"
        );
        assert_eq!(
            state.selected_section,
            SettingsSection::General,
            "the first match is selected"
        );
        assert!(
            !harness.rects_containing("Worker threads").is_empty(),
            "the advanced knob shows in the right panel"
        );
        assert!(
            !harness.has_label("Sound"),
            "Sound's nav row is filtered out"
        );
    }

    /// Owner-copy broken count for the 0d live gate: set
    /// `SQYRE_OWNER_DATA_COPY` to a copied `~/.sqyre` data dir.
    /// Create a program through the door and select its id.
    fn commit_program(app: &mut SqyreApp, name: &str) -> EntityId<kind::Program> {
        let op = Op::create::<ProgramMeta>(
            EntityName::<kind::Program>::new(name),
            ProgramMeta::default(),
        );
        assert!(app.commit_ops(vec![op], &Path::root()));
        app.refresh_derived();
        app.program_names
            .iter()
            .find(|(_, n)| n == name)
            .map(|(id, _)| *id)
            .expect("program created")
    }

    fn find_file(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
        if dir.is_dir() {
            for entry in std::fs::read_dir(dir).ok()? {
                let path = entry.ok()?.path();
                if path.is_dir() {
                    if let Some(found) = find_file(&path, name) {
                        return Some(found);
                    }
                } else if path.file_name().is_some_and(|f| f == name) {
                    return Some(path);
                }
            }
        }
        None
    }

    #[test]
    fn data_editor_new_program_and_tabs_render() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Data);
        for label in [
            "Search programs",
            "New programs",
            "Programs",
            "Items",
            "Points",
            "Search Areas",
            "Masks",
            "Atlases",
            "Overlay Buttons",
            "General",
        ] {
            assert!(
                harness.has_label(label) || harness.has_label_contains(label),
                "label {label} renders"
            );
        }
        // General was seeded and refresh selects the first program:
        // the Programs tab centre is its form.
        assert!(
            harness.has_label("Pick window"),
            "the running-program row leads the program form"
        );
        assert!(
            harness.has_label("(none)"),
            "an unbound program names no running window"
        );
        harness.click_label("New programs");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.program_names.iter().any(|(_, n)| n == "New Program"),
            "New in the search row made a program: {:?}",
            state.program_names
        );
        assert_eq!(
            state.data_rename_text, "New Program",
            "the new program is selected, its name in the row"
        );
    }

    /// Create a program bound to (`path`, `title`) through the
    /// door and select it.
    fn commit_bound_program(
        app: &mut SqyreApp,
        name: &str,
        path: &str,
        title: &str,
    ) -> EntityId<kind::Program> {
        let meta = ProgramMeta {
            process_path: path.to_string(),
            window_title: title.to_string(),
            tags: Vec::new(),
        };
        let op = Op::create::<ProgramMeta>(EntityName::<kind::Program>::new(name), meta);
        assert!(app.commit_ops(vec![op], &Path::root()));
        app.refresh_derived();
        let id = app
            .program_names
            .iter()
            .find(|(_, n)| n == name)
            .map(|(id, _)| *id)
            .expect("program created");
        select_program(app, id);
        id
    }

    /// Open the Data Editor over `app` (its selected program's
    /// Programs-tab form showing).
    fn open_data_editor(app: SqyreApp) -> sqyre_ui::test::Harness<SqyreApp> {
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness
    }

    /// Select `id` as the Data Editor's program (its draft
    /// rebuilds on the next frame).
    fn select_program(app: &mut SqyreApp, id: EntityId<kind::Program>) {
        app.selected_program = Some(id);
        app.selected_broken_program = None;
        app.selected_data = None;
        app.data_draft = None;
        app.data_base = None;
        app.data_dirty = false;
    }

    /// The selected program draft's binding.
    fn program_binding(app: &SqyreApp) -> (String, String) {
        match &app.data_draft {
            Some(DataDraft::Program(draft)) => (
                draft.value.process_path.clone(),
                draft.value.window_title.clone(),
            ),
            other => panic!("program draft open, got {}", other.is_some()),
        }
    }

    #[test]
    fn an_unbound_program_row_leads_with_the_window_glyph_and_no_folder() {
        let (mut app, _dir) = fixture_app();
        let _game = commit_program(&mut app, "Game");
        select_program(&mut app, _game);
        app.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            sqyre_ports::test_support::window("Farm Game", "farm", "/games/farm"),
        ]));
        let harness = open_data_editor(app);
        assert!(
            harness.has_label("Pick window"),
            "the leading icon is the window picker button"
        );
        assert!(harness.has_label("(none)"), "the row names no window");
        let state = harness.state();
        assert_eq!(program_binding(state), (String::new(), String::new()));
        assert!(
            state.program_icon.is_none(),
            "no loaded process icon stands for an empty binding"
        );
        assert!(
            !harness.has_label("/games/farm"),
            "no folder button stands without a process path"
        );
    }

    #[test]
    fn running_program_leads_with_the_saved_process_icon_when_bound() {
        // A 1x1 red RGBA PNG, the saved icon on disk.
        const PNG: [u8; 70] = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207,
            192, 240, 31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
            96, 130,
        ];
        let (mut app, dir) = fixture_app();
        let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let icons = dir.path().join("data/images/process");
        std::fs::create_dir_all(&icons).expect("icons folder");
        std::fs::write(icons.join("Game.png"), PNG).expect("saved icon");
        let mut harness = open_data_editor(app);
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            matches!(&state.program_icon, Some(ProgramIcon::Saved(bytes)) if bytes.as_ref() == PNG.as_slice()),
            "the saved process icon is the leading icon while bound as saved"
        );
        assert!(harness.has_label("Pick window"));
    }

    #[test]
    fn window_picker_keeps_the_window_lists_own_order() {
        use sqyre_ports::test_support::window;
        let (mut app, _dir) = fixture_app();
        let _game = commit_program(&mut app, "Game");
        select_program(&mut app, _game);
        app.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            window("Zeta Farm", "zeta", "/games/zeta"),
            window("Alpha Fish", "alpha", "/games/alpha"),
        ]));
        let mut harness = open_data_editor(app);
        harness.click_label("Pick window");
        harness.run_steps(6);
        let state = harness.state();
        let picker = state.window_picker.as_ref().expect("picker open");
        let order: Vec<usize> = picker.rows.iter().map(|row| row.window).collect();
        assert_eq!(order, vec![0, 1], "the focuser's order, not A-Z");
        let zeta = *harness
            .rects_containing("Zeta Farm")
            .first()
            .expect("zeta row paints");
        let alpha = *harness
            .rects_containing("Alpha Fish")
            .first()
            .expect("alpha row paints");
        assert!(zeta[1] < alpha[1], "zeta's row stands above alpha's");
    }

    #[test]
    fn window_picker_filter_matches_case_folding_subsequence() {
        use sqyre_ports::test_support::window;
        let (mut app, _dir) = fixture_app();
        let _game = commit_program(&mut app, "Game");
        select_program(&mut app, _game);
        app.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            window("Farm Game", "farm", "/games/farm"),
            window("Zeta Fish", "zeta", "/games/zeta"),
        ]));
        let mut harness = open_data_editor(app);
        harness.click_label("Pick window");
        harness.run_steps(6);
        harness.type_into_label("Search windows", "FRM");
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Farm Game"),
            "a case-folding subsequence keeps its row"
        );
        assert!(
            !harness.has_label_contains("Zeta Fish"),
            "the row it does not match goes"
        );
        let picker = harness
            .state()
            .window_picker
            .as_ref()
            .expect("picker still open");
        assert_eq!(picker.rows.len(), 1);
        assert_eq!(picker.rows[0].window, 0);
    }

    #[test]
    fn window_picker_pick_sets_the_draft_binding() {
        use sqyre_ports::test_support::window;
        let icon = ProcessIcon {
            width: 2,
            height: 2,
            rgba: [255, 0, 0, 255].repeat(4),
        };
        let mut farm = window("Farm Game", "farm", "/games/farm");
        farm.icon = Some(icon.clone());
        let (mut app, _dir) = fixture_app();
        let _game = commit_program(&mut app, "Game");
        select_program(&mut app, _game);
        app.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            farm.clone(),
            window("Zeta Fish", "zeta", "/games/zeta"),
        ]));
        let mut harness = open_data_editor(app);
        harness.click_label("Pick window");
        harness.run_steps(6);
        harness.click_largest_label_containing("Farm Game");
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(
            program_binding(state),
            ("/games/farm".to_string(), "Farm Game".to_string()),
            "the pick wrote the draft binding"
        );
        assert!(state.data_dirty, "the draft is dirty until Save");
        assert!(state.window_picker.is_none(), "the picker closed on pick");
        assert!(
            matches!(&state.program_icon, Some(ProgramIcon::Window(picked)) if *picked == icon),
            "the picked window's icon now leads the row"
        );
        assert!(
            harness.has_label("/games/farm"),
            "the folder appears, labelled with the path"
        );
    }

    #[test]
    fn saving_a_picked_binding_saves_the_program_icon() {
        use sqyre_ports::test_support::window;
        use sqyre_ui::ViewCx as _;
        let icon = ProcessIcon {
            width: 2,
            height: 2,
            rgba: [255, 0, 0, 255].repeat(4),
        };
        let mut farm = window("Farm Game", "farm", "/games/farm");
        farm.icon = Some(icon);
        let (mut app, dir) = fixture_app();
        let _game = commit_program(&mut app, "Game");
        select_program(&mut app, _game);
        app.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![farm]));
        let mut harness = open_data_editor(app);
        harness.click_label("Pick window");
        harness.run_steps(6);
        harness.click_largest_label_containing("Farm Game");
        harness.run_steps(2);
        harness.click_label("Save program");
        harness.run_steps(2);
        let file = dir.path().join("data/images/process/Game.png");
        let bytes = std::fs::read(&file).expect("the picked icon saved with the binding");
        let decoded = image::load_from_memory(&bytes)
            .expect("the saved icon decodes")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (2, 2));
        assert_eq!(decoded.get_pixel(0, 0).0, [255, 0, 0, 255]);
        let state = harness.state();
        assert!(
            state.cx.program_icon(&NameKey::of("Game")).is_some(),
            "the walk now reads the saved icon for Game"
        );
        harness.click_label("Undo");
        harness.run_steps(2);
        assert!(!file.exists(), "undoing the save takes the icon with it");
    }

    #[test]
    fn saving_a_binding_with_no_icon_drops_the_stale_program_icon() {
        use sqyre_ports::test_support::window;
        let (mut app, dir) = fixture_app();
        let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let icons = dir.path().join("data/images/process");
        std::fs::create_dir_all(&icons).expect("icons folder");
        std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
        app.refresh_derived();
        assert!(
            app.program_icons.contains_key(&NameKey::of("Game")),
            "the stale icon is loaded before the rebind"
        );
        app.adapters.windows =
            Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![window(
                "Zeta Fish",
                "zeta",
                "/games/zeta",
            )]));
        let mut harness = open_data_editor(app);
        harness.click_label("Pick window");
        harness.run_steps(6);
        harness.click_largest_label_containing("Zeta Fish");
        harness.run_steps(2);
        harness.click_label("Save program");
        harness.run_steps(2);
        assert!(
            !icons.join("Game.png").exists(),
            "the stale icon went with the new binding"
        );
        let state = harness.state();
        assert_eq!(
            program_binding(state),
            ("/games/zeta".to_string(), "Zeta Fish".to_string())
        );
        assert!(
            !state.program_icons.contains_key(&NameKey::of("Game")),
            "no icon stands for the new binding"
        );
    }

    #[test]
    fn window_picker_rows_carry_the_window_icon() {
        use sqyre_ports::test_support::window;
        let icon = ProcessIcon {
            width: 1,
            height: 1,
            rgba: vec![0, 255, 0, 255],
        };
        let mut farm = window("Farm Game", "farm", "/games/farm");
        farm.icon = Some(icon.clone());
        let (mut app, _dir) = fixture_app();
        let _game = commit_program(&mut app, "Game");
        select_program(&mut app, _game);
        app.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            farm,
            window("Zeta Fish", "zeta", "/games/zeta"),
        ]));
        let mut harness = open_data_editor(app);
        harness.click_label("Pick window");
        harness.run_steps(6);
        let picker = harness.state().window_picker.as_ref().expect("picker open");
        assert_eq!(
            picker.rows[0].icon,
            Some(icon),
            "the farm row carries its icon"
        );
        assert!(picker.rows[1].icon.is_none(), "the zeta row carries none");
    }

    #[test]
    fn palette_and_ref_options_carry_the_saved_program_icon() {
        use sqyre_ui::ViewCx as _;
        let (mut app, dir) = fixture_app();
        let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let _item = commit_item(&mut app, game, "Bag");
        let icons = dir.path().join("data/images/process");
        std::fs::create_dir_all(&icons).expect("icons folder");
        std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
        app.refresh_derived();
        let programs = app.cx.ref_options(EntityKind::Program);
        let game_option = programs
            .iter()
            .find(|option| option.wire == "Game")
            .expect("Game's program option");
        assert_eq!(
            game_option.saved_icon.as_deref(),
            Some(&b"icon-bytes"[..]),
            "the program option carries Game's icon"
        );
        let items = app.cx.ref_options(EntityKind::Of(ProgramEntityKind::Item));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].wire, "Game~Bag");
        assert_eq!(
            items[0].saved_icon.as_deref(),
            Some(&b"icon-bytes"[..]),
            "the item option carries its program's icon"
        );
        app.palette_query = "Game".to_string();
        app.recompute_palette_rows();
        let row = app
            .palette_row_views
            .iter()
            .find(|row| row.label == "Game")
            .expect("the program jump row");
        assert_eq!(
            row.saved_icon.as_deref(),
            Some(&b"icon-bytes"[..]),
            "the palette's program row carries the icon"
        );
    }

    /// An item's own icon stands for it in its picker option, its
    /// palette jump and its Image Search row (`fields.md`): the
    /// Original, not the first by name; a target naming a variant
    /// shows that one.
    #[test]
    fn an_items_own_icon_leads_its_option_jump_and_target_row() {
        use sqyre_ui::ViewCx as _;
        let (mut app, _dir, _macro_id, action_id) = app_with_macro();
        let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let bag = commit_item(&mut app, game, "Bag");
        commit_variant(&mut app, bag, "Original", b"original");
        commit_variant(&mut app, bag, "Gold", b"gold");
        let original = Some(&b"original"[..]);

        let items = app.cx.ref_options(EntityKind::Of(ProgramEntityKind::Item));
        assert_eq!(items[0].saved_icon.as_deref(), original);

        app.palette_query = "Bag".to_string();
        app.recompute_palette_rows();
        let mut rows = app.palette_row_views.iter();
        let row = rows.find(|row| row.label == "Bag").expect("Bag's jump");
        assert_eq!(row.saved_icon.as_deref(), original);

        app.apply(vec![Intent::Select(Path::action(action_id))]);
        app.ensure_draft();
        match &mut app.draft.as_mut().expect("draft").value.kind {
            ActionKind::ImageSearch(search) => {
                search.targets = ["Game~Bag", "Game~Bag~Gold"].map(ItemRef::parse).to_vec();
            }
            other => panic!("expected Image Search, got {other:?}"),
        }
        app.sync_target_looks();
        let looks = app.cx.target_looks();
        assert_eq!(looks[0].saved_icon.as_deref(), original);
        assert_eq!(looks[1].saved_icon.as_deref(), Some(&b"gold"[..]));
    }

    /// The item grid (`lists.md`): a cell per item, whether or not
    /// it has icons, and a click selects it.
    #[test]
    fn the_item_grid_shows_every_item_and_selects_by_click() {
        let (mut app, dir) = fixture_app();
        let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let icons = dir.path().join("data/images/icons/Game");
        std::fs::create_dir_all(&icons).expect("icons folder");
        for variant in ["Gold", "Original"] {
            std::fs::write(icons.join(format!("Bag~{variant}.png")), variant).expect("icon");
        }
        commit_item(&mut app, game, "Bag");
        commit_item(&mut app, game, "Rope");
        drop(app);
        let data = DataDir::at(dir.path().join("data"));
        let mut app = SqyreApp::load_headless(&data).expect("reloads");
        app.refresh_derived();
        let variants: Vec<Vec<&[u8]>> = app
            .item_icons
            .values()
            .filter(|variants| !variants.is_empty())
            .map(|variants| variants.iter().map(|bytes| &bytes[..]).collect())
            .collect();
        assert_eq!(variants, [[&b"Gold"[..], &b"Original"[..]]]);
        let game = app
            .program_names
            .iter()
            .find(|(_, name)| name == "Game")
            .expect("Game")
            .0;
        select_program(&mut app, game);
        app.data_tab = DataTab::Items;
        app.refresh_derived();
        let mut harness = open_data_editor(app);
        assert!(harness.has_label("Bag"));
        harness.click_label("Rope");
        harness.run_steps(2);
        let state = harness.state();
        let Some(DataSelection::Item(id)) = state.selected_data else {
            panic!("an item is selected");
        };
        let library = state.handle.library();
        let (_, program) = library.programs().by_id(game).expect("Game");
        assert_eq!(program.items.by_id(id).expect("item").0.as_str(), "Rope");
    }

    #[test]
    fn the_saved_program_icon_reaches_the_program_list_row() {
        use sqyre_ui::ViewCx as _;
        let (mut app, dir) = fixture_app();
        let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let icons = dir.path().join("data/images/process");
        std::fs::create_dir_all(&icons).expect("icons folder");
        std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
        app.refresh_derived();
        let mut harness = open_data_editor(app);
        let state = harness.state();
        assert_eq!(
            state.cx.program_icon(&NameKey::of("game")).as_deref(),
            Some(&b"icon-bytes"[..]),
            "the list row's icon lookup answers by key"
        );
        assert!(harness.has_label("Game"), "the row paints beside its icon");
        harness.click_label("Game");
        harness.run_steps(2);
        assert_eq!(harness.state().selected_program, Some(game));
    }

    #[test]
    fn tree_rows_carry_the_referenced_programs_icon() {
        let (mut app, dir) = fixture_app();
        let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let icons = dir.path().join("data/images/process");
        std::fs::create_dir_all(&icons).expect("icons folder");
        std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
        let created =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default());
        assert!(app.commit_ops(vec![created], &Path::root()));
        app.refresh_derived();
        let macro_id = app.macro_names[0].0;
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let mut move_action = Action::blank(sqyre_domain::ActionType::Move);
        if let ActionKind::Move(m) = &mut move_action.kind {
            m.point = sqyre_domain::CoordRef::parse("Game~Spawn");
        }
        let mut nav_action = Action::blank(sqyre_domain::ActionType::NavigateSelect);
        if let ActionKind::NavigateSelect(d) = &mut nav_action.kind {
            d.program = EntityName::<kind::Program>::new("Game");
        }
        let mut search_action = Action::blank(sqyre_domain::ActionType::ImageSearch);
        if let ActionKind::ImageSearch(s) = &mut search_action.kind {
            s.targets = vec![ItemRef::parse("Game~Bag")];
        }
        let mut focus_action = Action::blank(sqyre_domain::ActionType::FocusWindow);
        if let ActionKind::FocusWindow(f) = &mut focus_action.kind {
            f.process_path = "/games/farm".to_string();
            f.window_title = "Farm Game".to_string();
        }
        let wait_action = Action::blank(sqyre_domain::ActionType::Wait);
        let insert = |action: Action| {
            Op::create::<Action>(
                sqyre_persist::InTree {
                    parent: sqyre_domain::TreeNodeRef::Action(root_id),
                    slot: sqyre_domain::InsertSlot::Last,
                },
                action,
            )
        };
        assert!(app.commit_ops(
            vec![
                insert(move_action),
                insert(nav_action),
                insert(search_action),
                insert(focus_action),
                insert(wait_action),
            ],
            &Path::root()
        ));
        app.selected_macro = Some(macro_id);
        app.refresh_derived();
        let icon = Some(&b"icon-bytes"[..]);
        let rows = &app.tree_rows;
        let by_label = |label: &str| {
            rows.iter()
                .find(|row| row.label == label || row.label.starts_with(label))
                .unwrap_or_else(|| panic!("row {label:?} in {rows:?}"))
        };
        assert!(
            rows[0].program_icon.is_none(),
            "the root loop names no program"
        );
        for (label, what) in [
            ("Move Game~Spawn", "a Move to Game~Spawn"),
            ("Navigate Select", "a Navigate Select in Game"),
            ("Image Search", "an Image Search targeting Game~Bag"),
            ("Focus Farm Game", "a Focus Window bound as Game"),
        ] {
            assert_eq!(
                by_label(label).program_icon.as_deref(),
                icon,
                "{what} leads its row with Game's icon"
            );
        }
        assert!(
            by_label("Wait").program_icon.is_none(),
            "a Wait references no program and carries no icon"
        );
        assert!(
            by_label("Move General").program_icon.is_none(),
            "the blank search's own Move names unbound General, which has no icon"
        );
    }

    #[test]
    fn macro_list_group_headers_carry_their_programs_icon() {
        let (mut app, dir) = fixture_app();
        let program = Op::create::<ProgramMeta>(
            EntityName::<kind::Program>::new("Game"),
            ProgramMeta {
                process_path: "/games/farm".to_string(),
                window_title: "Farm Game".to_string(),
                tags: vec![TagName::new("Farm")],
            },
        );
        assert!(app.commit_ops(vec![program], &Path::root()));
        let icons = dir.path().join("data/images/process");
        std::fs::create_dir_all(&icons).expect("icons folder");
        std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
        let bake = Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("Bake"),
            MacroMeta {
                tags: vec![
                    TagName::new("Game"),
                    TagName::new("Game/raid"),
                    TagName::new("Farm"),
                ],
                ..MacroMeta::default()
            },
        );
        assert!(app.commit_ops(vec![bake], &Path::root()));
        app.refresh_derived();
        let group_icons = |label: &str| {
            app.macro_rows.iter().find_map(|row| match row {
                MacroListRow::Group {
                    label: group,
                    icons,
                    ..
                } if group == label => Some(icons.clone()),
                _ => None,
            })
        };
        let icon: Vec<Arc<[u8]>> = vec![Arc::from(&b"icon-bytes"[..])];
        assert_eq!(
            group_icons("Game"),
            Some(icon.clone()),
            "the group named for the program leads with its icon"
        );
        assert_eq!(
            group_icons("Farm"),
            Some(icon),
            "the group named by the program's tag leads with its icon too"
        );
        assert_eq!(
            group_icons("raid"),
            Some(Vec::new()),
            "a subgroup below the program's path carries none"
        );
    }

    #[test]
    fn window_picker_escape_closes_without_picking() {
        let (mut app, _dir) = fixture_app();
        let _game = commit_program(&mut app, "Game");
        select_program(&mut app, _game);
        app.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            sqyre_ports::test_support::window("Farm Game", "farm", "/games/farm"),
        ]));
        let mut harness = open_data_editor(app);
        harness.click_label("Pick window");
        harness.run_steps(6);
        harness.type_into_label("Search windows", "farm");
        harness.run_steps(2);
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        let state = harness.state();
        assert!(state.window_picker.is_none(), "Esc closed the picker");
        assert_eq!(program_binding(state), (String::new(), String::new()));
        assert!(!state.data_dirty, "nothing was picked");
    }

    #[test]
    fn enter_adds_each_of_a_programs_tags() {
        let (mut app, _dir) = fixture_app();
        let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let mut harness = open_data_editor(app);
        for tag in ["Big Farm", "raid"] {
            harness.type_into_text_box("Tags", tag);
            harness.press_test_key(sqyre_ui::test::TestKey::Enter);
            harness.run_steps(2);
        }
        let Some(DataDraft::Program(draft)) = &harness.state().data_draft else {
            panic!("the program draft stays open");
        };
        let tags: Vec<&str> = draft.value.tags.iter().map(TagName::as_str).collect();
        assert_eq!(tags, ["Big Farm", "raid"]);
    }

    #[test]
    fn running_program_clear_empties_the_binding() {
        let (mut app, _dir) = fixture_app();
        let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        // The saved path is the draft's base, so the draft starts clean.
        let mut harness = open_data_editor(app);
        assert!(
            harness.has_label("/games/farm"),
            "the folder stands while bound"
        );
        harness.click_label("Clear");
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(
            program_binding(state),
            (String::new(), String::new()),
            "clear emptied both fields"
        );
        assert!(state.data_dirty, "clearing is a draft edit");
        assert!(state.program_icon.is_none(), "no icon stands unbound");
        assert!(
            !harness.has_label("/games/farm"),
            "the folder goes with the path"
        );
    }

    #[test]
    fn running_program_folder_reveals_the_bound_path() {
        let (mut app, _dir) = fixture_app();
        let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let revealer = Arc::new(sqyre_ports::test_support::RecordingRevealer::new());
        app.adapters.revealer = revealer.clone();
        let mut harness = open_data_editor(app);
        harness.click_label("/games/farm");
        harness.run_steps(2);
        assert_eq!(
            revealer.revealed(),
            vec![std::path::PathBuf::from("/games/farm")],
            "the folder revealed the tooltip path"
        );
        let problems = harness.state().problems.lock();
        assert!(
            problems.at(&running_program_path(game)).count() == 0,
            "a successful reveal reports no problem"
        );
    }

    #[test]
    fn running_program_reveal_failure_is_reported_at_the_row() {
        let (mut app, _dir) = fixture_app();
        let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
        let revealer = Arc::new(sqyre_ports::test_support::RecordingRevealer::scripted(
            vec![Err(sqyre_ports::RevealError::NotFound {
                path: std::path::PathBuf::from("/games/farm"),
            })],
        ));
        app.adapters.revealer = revealer.clone();
        let mut harness = open_data_editor(app);
        harness.click_label("/games/farm");
        harness.run_steps(3);
        assert_eq!(
            revealer.revealed(),
            vec![std::path::PathBuf::from("/games/farm")],
            "the reveal was attempted at the path"
        );
        let state = harness.state();
        let problems = state.problems.lock();
        let row_path = running_program_path(game);
        let row_problems: Vec<String> = problems
            .at(&row_path)
            .map(|problem| problem.message.clone())
            .collect();
        assert!(
            row_problems
                .iter()
                .any(|message| message.contains("Could not open folder")),
            "the failure landed as a problem at the row: {row_problems:?}"
        );
        assert!(
            state.program_rows.iter().any(
                |row| matches!(row, ProgramListRow::Loaded { id, problem: true, .. } if *id == game)
            ),
            "the program's list row carries the mark too"
        );
    }

    #[test]
    fn running_program_android_package_reveals_as_app_info_path() {
        let (mut app, _dir) = fixture_app();
        let _game = commit_bound_program(&mut app, "Game", "com.example.game", "Farm Game");
        let revealer = Arc::new(sqyre_ports::test_support::RecordingRevealer::new());
        app.adapters.revealer = revealer.clone();
        let mut harness = open_data_editor(app);
        assert!(
            harness.has_label("com.example.game"),
            "the folder's tooltip path is the package"
        );
        harness.click_label("com.example.game");
        harness.run_steps(2);
        assert_eq!(
            revealer.revealed(),
            vec![std::path::PathBuf::from("com.example.game")],
            "the package reached the revealer unchanged (its App info screen)"
        );
    }

    #[test]
    fn window_picker_list_failure_is_reported_at_the_row() {
        let (mut app, _dir) = fixture_app();
        let game = commit_program(&mut app, "Game");
        select_program(&mut app, game);
        app.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::failing(
            FocusError::Unsupported,
        ));
        let mut harness = open_data_editor(app);
        harness.click_label("Pick window");
        harness.run_steps(6);
        let state = harness.state();
        let picker = state.window_picker.as_ref().expect("picker open");
        assert!(
            picker
                .error
                .as_deref()
                .is_some_and(|error| error.contains("not supported")),
            "the picker shows why the list failed: {:?}",
            picker.error
        );
        let problems = state.problems.lock();
        let row_path = running_program_path(game);
        let at_row: Vec<&str> = problems
            .at(&row_path)
            .map(|problem| problem.message.as_str())
            .collect();
        assert!(
            at_row
                .iter()
                .any(|message| message.contains("Could not list windows")),
            "and the failure is a problem at the row: {at_row:?} (all: {:?})",
            problems
                .iter()
                .map(|p| p.message.as_str())
                .collect::<Vec<_>>()
        );
    }

    /// A 1x1 red RGBA PNG, the picked file's bytes.
    const ONE_PIXEL_PNG: [u8; 70] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    /// Create item `name` in `program` through the door and select its id.
    fn commit_item(
        app: &mut SqyreApp,
        program_id: EntityId<kind::Program>,
        name: &str,
    ) -> EntityId<kind::Item> {
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let op = Op::create::<Item>(
            InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::Item>::new(name),
            },
            Item::default(),
        );
        assert!(app.commit_ops(vec![op], &Path::root()));
        app.refresh_derived();
        let library = app.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("program");
        let id = program
            .items
            .entries()
            .find(|(_, n, _)| n.as_str() == name)
            .map(|(id, _, _)| id)
            .expect("item created");
        id
    }

    /// Give `item` a variant `name` holding `bytes`, through the door.
    fn commit_variant(app: &mut SqyreApp, item_id: EntityId<kind::Item>, name: &str, bytes: &[u8]) {
        use sqyre_persist::VariantImage;
        let item_target = app
            .handle
            .library()
            .target::<kind::Item>(item_id)
            .expect("item target");
        let op = Op::create::<VariantImage>(
            InItem {
                item: item_target,
                name: EntityName::<kind::Variant>::new(name),
                overwrite: false,
            },
            VariantImage::png(bytes.to_vec()),
        );
        assert!(app.commit_ops(vec![op], &Path::root()));
        app.refresh_derived();
    }

    /// Create mask `name` with `mask` in `program` through the door.
    fn commit_mask(
        app: &mut SqyreApp,
        program_id: EntityId<kind::Program>,
        name: &str,
        mask: Mask,
    ) -> EntityId<kind::Mask> {
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let op = Op::create::<Mask>(
            InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::Mask>::new(name),
            },
            mask,
        );
        assert!(app.commit_ops(vec![op], &Path::root()));
        app.refresh_derived();
        let library = app.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("program");
        let id = program
            .masks
            .entries()
            .find(|(_, n, _)| n.as_str() == name)
            .map(|(id, _, _)| id)
            .expect("mask created");
        id
    }

    /// A file a scripted pick can answer with, outside the data dir.
    fn write_pick(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
        let incoming = dir.path().join("incoming");
        std::fs::create_dir_all(&incoming).expect("incoming folder");
        let path = incoming.join(name);
        std::fs::write(&path, bytes).expect("picked file written");
        path
    }

    /// The Data Editor on `item` of `program`, its form showing.
    fn data_editor_on_item(
        app: SqyreApp,
        program: &str,
        item: &str,
    ) -> sqyre_ui::test::Harness<SqyreApp> {
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label(program);
        harness.run_steps(2);
        harness.click_label("Items");
        harness.run_steps(2);
        harness.click_label(item);
        harness.run_steps(2);
        harness
    }

    /// The Data Editor on `mask` of `program`, its form showing.
    fn data_editor_on_mask(
        app: SqyreApp,
        program: &str,
        mask: &str,
    ) -> sqyre_ui::test::Harness<SqyreApp> {
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label(program);
        harness.run_steps(2);
        harness.click_label("Masks");
        harness.run_steps(2);
        harness.click_label(mask);
        harness.run_steps(2);
        harness
    }

    /// The problems reported exactly at `path`, as messages.
    fn problems_at(app: &SqyreApp, path: &Path) -> Vec<String> {
        app.problems
            .lock()
            .at(path)
            .map(|problem| problem.message.clone())
            .collect()
    }

    #[test]
    fn picking_an_image_creates_and_selects_a_variant_with_the_picked_bytes() {
        use sqyre_domain::StackSize;
        use sqyre_ports::test_support::ScriptedPicker;
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let item_id = commit_item(&mut app, program_id, "Bag");
        commit_variant(&mut app, item_id, "Original", b"one");
        let picked = write_pick(&dir, "gold.png", &ONE_PIXEL_PNG);
        let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(picked))]));
        app.adapters.picker = picker.clone();

        let mut harness = data_editor_on_item(app, "Game", "Bag");
        assert!(
            harness.has_label("Pick variant image"),
            "the item form offers the pick beside its variants"
        );
        harness.click_label("Pick variant image");
        harness.run_steps(6);

        let asked = picker.asked();
        assert_eq!(asked.len(), 1, "one pick asked");
        assert_eq!(asked[0].filter, FileFilter::Images, "an images pick");
        let gold_file = dir.path().join("data/images/icons/Game/Bag~gold.png");
        assert_eq!(
            std::fs::read(&gold_file).expect("the variant file was written"),
            ONE_PIXEL_PNG.to_vec(),
            "the picked bytes are the variant's"
        );
        {
            let state = harness.state();
            let names: Vec<&str> = state
                .variant_rows
                .iter()
                .map(|row| row.name.as_str())
                .collect();
            assert_eq!(names.len(), 2, "the new variant lists: {names:?}");
            assert!(names.contains(&"gold"), "gold lists: {names:?}");
            let gold_id = state
                .variant_rows
                .iter()
                .find(|row| row.name == "gold")
                .map(|row| row.id)
                .expect("gold row");
            assert_eq!(
                state.selected_variant,
                Some(gold_id),
                "the picked variant is selected afterwards"
            );
            assert_eq!(
                state.item_image_bytes.as_deref(),
                Some(&ONE_PIXEL_PNG[..]),
                "the form shows the picked image"
            );
        }
        // Saving the item's own edits leaves the variant standing.
        let item_path = DataSelection::Item(item_id).path(program_id);
        {
            let state = harness.state_mut();
            match &mut state.data_draft {
                Some(DataDraft::Item(draft)) => {
                    draft.value.stack_max =
                        StackSize::new(std::num::NonZeroU32::new(3).expect("3"));
                }
                _other => panic!("item draft open"),
            }
            state.recompute_data_dirty();
            state.apply(vec![Intent::Run(item_path.clone(), Command::Save)]);
        }
        harness.run_steps(2);
        assert!(
            harness
                .state()
                .variant_rows
                .iter()
                .any(|row| row.name == "gold"),
            "the variant survives the item's Save"
        );
        // Undo walks the Save back, then the pick's commit: the
        // variant and its file go; redo brings both back.
        {
            let state = harness.state_mut();
            state.apply(vec![
                Intent::Run(Path::root(), Command::Undo),
                Intent::Run(Path::root(), Command::Undo),
            ]);
        }
        harness.run_steps(4);
        {
            let state = harness.state();
            let names: Vec<&str> = state
                .variant_rows
                .iter()
                .map(|row| row.name.as_str())
                .collect();
            assert_eq!(names, ["Original"], "undo took the picked variant");
        }
        assert!(!gold_file.is_file(), "undo took its file");
        {
            let state = harness.state_mut();
            state.apply(vec![
                Intent::Run(Path::root(), Command::Redo),
                Intent::Run(Path::root(), Command::Redo),
            ]);
        }
        harness.run_steps(4);
        assert!(
            harness
                .state()
                .variant_rows
                .iter()
                .any(|row| row.name == "gold"),
            "redo brought the picked variant back"
        );
        assert_eq!(
            std::fs::read(&gold_file).expect("redo restored the file"),
            ONE_PIXEL_PNG.to_vec()
        );
    }

    #[test]
    fn a_first_picked_variant_is_original_with_the_picked_bytes() {
        use sqyre_ports::test_support::ScriptedPicker;
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let item_id = commit_item(&mut app, program_id, "Bag");
        let picked = write_pick(&dir, "gold.png", &ONE_PIXEL_PNG);
        let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(picked))]));
        app.adapters.picker = picker;

        let mut harness = data_editor_on_item(app, "Game", "Bag");
        harness.click_label("Pick variant image");
        harness.run_steps(6);
        let state = harness.state();
        let names: Vec<&str> = state
            .variant_rows
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names, ["Original"], "an item's first variant is Original");
        assert_eq!(
            state.selected_variant,
            state.variant_rows.first().map(|row| row.id),
            "the picked variant is selected"
        );
        assert_eq!(
            state.item_image_bytes.as_deref(),
            Some(&ONE_PIXEL_PNG[..]),
            "the variant starts from the picked image, not a blank"
        );
        let file = dir.path().join("data/images/icons/Game/Bag~Original.png");
        assert_eq!(
            std::fs::read(&file).expect("the variant file was written"),
            ONE_PIXEL_PNG.to_vec()
        );
        let _ = item_id;
    }

    #[test]
    fn picking_a_mask_image_hides_the_shape_and_removing_it_falls_back() {
        use sqyre_domain::{Percent, ScalarValue};
        use sqyre_ports::test_support::ScriptedPicker;
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let mask_id = commit_mask(&mut app, program_id, "Round", Mask::default());
        let picked = write_pick(&dir, "ring.png", &ONE_PIXEL_PNG);
        let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(picked))]));
        app.adapters.picker = picker.clone();

        let mut harness = data_editor_on_mask(app, "Game", "Round");
        assert!(harness.has_label("Centre x"), "the shape fields stand");
        assert!(
            !harness.has_label("Remove mask image"),
            "no image, no remove"
        );
        // A saved shape edit the image must not lose.
        let mask_path = DataSelection::Mask(mask_id).path(program_id);
        {
            let state = harness.state_mut();
            match &mut state.data_draft {
                Some(DataDraft::Mask(draft)) => {
                    draft.value.base = Percent(ScalarValue::Int(25));
                }
                _other => panic!("mask draft open"),
            }
            state.recompute_data_dirty();
            state.apply(vec![Intent::Run(mask_path.clone(), Command::Save)]);
        }
        harness.run_steps(2);

        harness.click_label("Pick mask image");
        harness.run_steps(6);
        let asked = picker.asked();
        assert_eq!(asked.len(), 1, "one pick asked");
        assert_eq!(asked[0].filter, FileFilter::Images, "an images pick");
        let mask_file = dir.path().join("data/images/masks/Game/Round.png");
        assert_eq!(
            std::fs::read(&mask_file).expect("the mask image was written"),
            ONE_PIXEL_PNG.to_vec()
        );
        {
            let state = harness.state();
            assert!(state.mask_has_image, "the mask has its picked image");
            assert_eq!(
                state.mask_image_bytes.as_deref(),
                Some(&ONE_PIXEL_PNG[..]),
                "the editor previews over the picked image"
            );
        }
        assert!(
            !harness.has_label("Centre x"),
            "the shape geometry hides while the image stands"
        );
        assert!(
            harness.has_label_contains("Shape settings are kept"),
            "the form says the shape settings stay"
        );
        assert!(harness.has_label("Remove mask image"));

        harness.click_label("Remove mask image");
        harness.run_steps(6);
        assert!(
            harness.has_label_contains("Remove the mask image"),
            "removing asks first"
        );
        assert!(mask_file.is_file(), "nothing removed before confirming");
        harness.click_label("Remove");
        harness.run_steps(4);
        {
            let state = harness.state();
            assert!(!state.mask_has_image, "the image is gone");
            assert_eq!(state.mask_image_bytes, None);
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            let (_, mask) = program.masks.by_id(mask_id).expect("Round kept");
            assert_eq!(
                mask.base,
                Percent(ScalarValue::Int(25)),
                "the stored shape settings survive beneath the image"
            );
        }
        assert!(!mask_file.is_file(), "the image file left with the removal");
        assert!(
            harness.has_label("Centre x"),
            "removal falls back to the shape fields"
        );
    }

    #[test]
    fn cancelling_a_variant_image_pick_changes_nothing() {
        use sqyre_ports::test_support::ScriptedPicker;
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let item_id = commit_item(&mut app, program_id, "Bag");
        commit_variant(&mut app, item_id, "Original", b"one");
        let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Cancelled)]));
        app.adapters.picker = picker.clone();

        let mut harness = data_editor_on_item(app, "Game", "Bag");
        harness.click_label("Pick variant image");
        harness.run_steps(6);
        assert_eq!(picker.asked().len(), 1, "the pick was asked");
        let state = harness.state();
        let names: Vec<&str> = state
            .variant_rows
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names, ["Original"], "cancel created nothing");
        let item_path = DataSelection::Item(item_id).path(program_id);
        assert!(
            problems_at(state, &item_path).is_empty(),
            "cancel reports nothing"
        );
        let gold = dir.path().join("data/images/icons/Game/Bag~gold.png");
        assert!(!gold.is_file());
    }

    #[test]
    fn a_cancelled_or_failed_mask_image_pick_changes_nothing() {
        use sqyre_ports::test_support::ScriptedPicker;
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let mask_id = commit_mask(&mut app, program_id, "Round", Mask::default());
        let picker = Arc::new(ScriptedPicker::new(vec![
            Ok(PickOutcome::Cancelled),
            Err(FilePickError::Unsupported),
        ]));
        app.adapters.picker = picker.clone();

        let mut harness = data_editor_on_mask(app, "Game", "Round");
        let mask_path = DataSelection::Mask(mask_id).path(program_id);
        harness.click_label("Pick mask image");
        harness.run_steps(6);
        {
            let state = harness.state();
            assert!(!state.mask_has_image, "cancel set no image");
            assert!(
                problems_at(state, &mask_path).is_empty(),
                "cancel reports nothing at the mask form"
            );
        }
        harness.click_label("Pick mask image");
        harness.run_steps(6);
        assert_eq!(picker.asked().len(), 2, "both picks were asked");
        {
            let state = harness.state();
            assert!(!state.mask_has_image, "a failed pick set no image");
            let problems = problems_at(state, &mask_path);
            assert!(
                problems.iter().any(|message| {
                    message.contains("Could not pick an image") && message.contains("not available")
                }),
                "the failure is a problem at the mask form: {problems:?}"
            );
        }
        let file = dir.path().join("data/images/masks/Game/Round.png");
        assert!(!file.is_file(), "nothing was created");
        assert!(harness.has_label("Centre x"), "the shape fields stand");
    }

    #[test]
    fn a_failed_variant_image_pick_is_a_problem_at_the_item_form_and_creates_nothing() {
        use sqyre_ports::test_support::ScriptedPicker;
        let (mut app, _dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let item_id = commit_item(&mut app, program_id, "Bag");
        commit_variant(&mut app, item_id, "Original", b"one");
        let picker = Arc::new(ScriptedPicker::new(vec![Err(FilePickError::Unsupported)]));
        app.adapters.picker = picker;

        let mut harness = data_editor_on_item(app, "Game", "Bag");
        harness.click_label("Pick variant image");
        harness.run_steps(6);
        let state = harness.state();
        let names: Vec<&str> = state
            .variant_rows
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names, ["Original"], "a failed pick created nothing");
        let item_path = DataSelection::Item(item_id).path(program_id);
        let problems = problems_at(state, &item_path);
        assert!(
            problems.iter().any(|message| {
                message.contains("Could not pick an image") && message.contains("not available")
            }),
            "the failure is a problem at the item form: {problems:?}"
        );
    }

    #[test]
    fn an_unreadable_picked_file_is_a_problem_at_the_item_form_and_creates_nothing() {
        use sqyre_ports::test_support::ScriptedPicker;
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let item_id = commit_item(&mut app, program_id, "Bag");
        commit_variant(&mut app, item_id, "Original", b"one");
        let missing = dir.path().join("incoming/gone.png");
        let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(missing))]));
        app.adapters.picker = picker;

        let mut harness = data_editor_on_item(app, "Game", "Bag");
        harness.click_label("Pick variant image");
        harness.run_steps(6);
        let state = harness.state();
        let names: Vec<&str> = state
            .variant_rows
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names, ["Original"], "an unreadable pick created nothing");
        let item_path = DataSelection::Item(item_id).path(program_id);
        let problems = problems_at(state, &item_path);
        assert!(
            problems
                .iter()
                .any(|message| message.contains("could not read")),
            "the unreadable file is a problem at the item form: {problems:?}"
        );
    }

    #[test]
    fn a_non_image_pick_is_a_problem_at_the_item_form_and_creates_nothing() {
        use sqyre_ports::test_support::ScriptedPicker;
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let item_id = commit_item(&mut app, program_id, "Bag");
        commit_variant(&mut app, item_id, "Original", b"one");
        let picked = write_pick(&dir, "notes.png", b"not an image");
        let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(picked))]));
        app.adapters.picker = picker;

        let mut harness = data_editor_on_item(app, "Game", "Bag");
        harness.click_label("Pick variant image");
        harness.run_steps(6);
        let state = harness.state();
        let names: Vec<&str> = state
            .variant_rows
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names, ["Original"], "a non-image pick created nothing");
        let item_path = DataSelection::Item(item_id).path(program_id);
        let problems = problems_at(state, &item_path);
        assert!(
            problems
                .iter()
                .any(|message| message.contains("could not decode")),
            "the non-image file is a problem at the item form: {problems:?}"
        );
    }

    #[test]
    fn data_editor_item_new_edit_save_undo_and_delete_to_trash() {
        use sqyre_domain::StackSize;
        use sqyre_persist::{InItem, VariantImage};
        let (mut app, _dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let bag = {
            let op = Op::create::<Item>(
                InProgram {
                    program: program_target,
                    at: (),
                    name: EntityName::<kind::Item>::new("Bag"),
                },
                Item::default(),
            );
            assert!(app.commit_ops(vec![op], &Path::root()));
            app.refresh_derived();
            let library = app.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            let bag_id = program
                .items
                .entries()
                .find(|(_, name, _)| name.as_str() == "Bag")
                .map(|(id, _, _)| id)
                .expect("Bag made");
            bag_id
        };
        {
            let item_target = app
                .handle
                .library()
                .target::<kind::Item>(bag)
                .expect("item target");
            let op = Op::create::<VariantImage>(
                InItem {
                    item: item_target,
                    name: EntityName::<kind::Variant>::new("Original"),
                    overwrite: false,
                },
                VariantImage::png(b"fake png bytes".as_slice()),
            );
            assert!(app.commit_ops(vec![op], &Path::root()));
            app.refresh_derived();
        }
        let icon = app
            .data_dir
            .path()
            .join("images/icons/Game/Bag~Original.png");
        assert!(icon.is_file(), "variant file written by the commit");

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Items");
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Bag"),
            "the seeded item lists on the Items tab"
        );
        // New in the centre list's search row: a blank item, selected.
        harness.click_label("New items");
        harness.run_steps(2);
        let (new_item, new_path) = {
            let state = harness.state();
            let Some(DataSelection::Item(id)) = state.selected_data else {
                panic!("new item selected, got {:?}", state.selected_data);
            };
            (id, state.data_scope())
        };
        assert_ne!(new_item, bag);
        // Edit the draft and Save as one commit.
        {
            let state = harness.state_mut();
            match &mut state.data_draft {
                Some(DataDraft::Item(draft)) => {
                    draft.value.stack_max =
                        StackSize::new(std::num::NonZeroU32::new(3).expect("3"));
                }
                _other => panic!("item draft open"),
            }
            state.recompute_data_dirty();
            assert!(state.data_dirty, "edit is dirty by wire bytes");
            state.apply(vec![Intent::Run(new_path.clone(), Command::Save)]);
        }
        harness.run_steps(2);
        {
            let state = harness.state();
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            let (_, item) = program.items.by_id(new_item).expect("new item saved");
            assert_eq!(item.stack_max.get(), 3, "Save landed as one commit");
        }
        // Undo puts the edit back.
        {
            let state = harness.state_mut();
            state.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
        }
        harness.run_steps(1);
        {
            let state = harness.state();
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            let (_, item) = program.items.by_id(new_item).expect("item after undo");
            assert_eq!(item.stack_max.get(), 1, "undo restored the default");
        }
        // Delete Bag (with its variant file): asks first, files to
        // trash in the same step, undo brings them back.
        let bag_path = DataSelection::Item(bag).path(program_id);
        {
            let state = harness.state_mut();
            state.apply(vec![Intent::Run(bag_path.clone(), Command::Delete)]);
        }
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Delete item Bag?"),
            "confirm prompt previews the delete"
        );
        assert!(icon.is_file(), "nothing moved before confirming");
        {
            let state = harness.state_mut();
            state.apply(vec![Intent::Confirm(bag_path.clone())]);
        }
        harness.run_steps(2);
        {
            let state = harness.state();
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            assert!(
                program.items.by_id(bag).is_none(),
                "confirmed delete committed"
            );
        }
        assert!(!icon.is_file(), "the variant file left with the item");
        let trash = harness.state().data_dir.path().join("trash");
        assert!(
            find_file(&trash, "Bag~Original.png").is_some(),
            "the file went to the trash"
        );
        {
            let state = harness.state_mut();
            state.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
        }
        harness.run_steps(2);
        {
            let state = harness.state();
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            assert!(program.items.by_id(bag).is_some(), "undo brought Bag back");
        }
        assert!(icon.is_file(), "undo brought the file back");
    }

    /// An icon variant is renamed from its row menu (entities.md):
    /// the menu's Rename opens the inline editor, its Rename commits,
    /// and the variant's file follows.
    #[test]
    fn data_editor_variant_renames_from_its_row_menu() {
        use sqyre_persist::{InItem, VariantImage};
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        assert!(app.commit_ops(
            vec![Op::create::<Item>(
                InProgram {
                    program: program_target,
                    at: (),
                    name: EntityName::<kind::Item>::new("Bag"),
                },
                Item::default(),
            )],
            &Path::root()
        ));
        app.refresh_derived();
        let (bag_id, bag_target) = {
            let library = app.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            let (id, _, _) = program
                .items
                .entries()
                .find(|(_, name, _)| name.as_str() == "Bag")
                .expect("Bag made");
            (id, library.target::<kind::Item>(id).expect("item target"))
        };
        for (name, bytes) in [
            ("Original", b"one".as_slice()),
            ("Gold", b"gold".as_slice()),
        ] {
            assert!(app.commit_ops(
                vec![Op::create::<VariantImage>(
                    InItem {
                        item: bag_target,
                        name: EntityName::<kind::Variant>::new(name),
                        overwrite: false,
                    },
                    VariantImage::png(bytes.to_vec()),
                )],
                &Path::root()
            ));
        }
        app.refresh_derived();
        let gold_id = app
            .handle
            .library()
            .variants(bag_id)
            .and_then(|variants| {
                variants
                    .entries()
                    .find(|(_, name, _)| name.as_str() == "Gold")
            })
            .map(|(id, _, ())| id)
            .expect("Gold variant");
        let variant_path = DataTarget::Variant(program_id, bag_id, gold_id).path();
        let gold_file = dir.path().join("data/images/icons/Game/Bag~Gold.png");
        assert!(gold_file.is_file(), "Gold's file written by the commits");

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Items");
        harness.run_steps(2);
        harness.click_label("Bag");
        harness.run_steps(2);
        assert!(
            harness.has_label("Icon variants"),
            "the item form shows variants"
        );
        harness.secondary_click_largest_label_containing("Gold");
        harness.run_steps(2);
        assert!(harness.has_label("Rename"), "the row menu offers Rename");

        // The menu's Rename only opens the inline editor; its Rename
        // commits (the same intent the editor's button emits).
        {
            let state = harness.state_mut();
            state.apply(vec![Intent::Run(variant_path.clone(), Command::Rename)]);
        }
        harness.run_steps(2);
        assert!(
            harness.has_label("Variant name"),
            "the inline rename editor opened"
        );
        {
            let state = harness.state_mut();
            state.variant_rename_text = "Shiny".to_string();
            state.apply(vec![Intent::Run(variant_path.clone(), Command::Rename)]);
        }
        harness.run_steps(2);
        let state = harness.state();
        let variants = state.handle.library().variants(bag_id).expect("variants");
        let names: Vec<String> = variants
            .iter()
            .map(|(name, ())| name.as_str().to_string())
            .collect();
        assert!(
            names.iter().any(|n| n == "Shiny") && !names.iter().any(|n| n == "Gold"),
            "Gold renamed to Shiny: {names:?}"
        );
        assert!(!gold_file.is_file(), "the old file left");
        assert!(
            dir.path()
                .join("data/images/icons/Game/Bag~Shiny.png")
                .is_file(),
            "the file followed the rename"
        );
    }

    #[test]
    fn data_editor_point_new_edit_and_save_in_its_bucket() {
        use sqyre_domain::ScalarValue;
        let (mut app, _dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let resolution = Resolution::new(
            std::num::NonZeroU32::new(800).expect("800"),
            std::num::NonZeroU32::new(600).expect("600"),
        );
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let op = Op::create::<Point>(
            InProgram {
                program: program_target,
                at: resolution,
                name: EntityName::<kind::Point>::new("Close"),
            },
            Point::default(),
        );
        assert!(app.commit_ops(vec![op], &Path::root()));
        app.refresh_derived();

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Points");
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Close"),
            "the recorded point lists in the active bucket"
        );
        harness.click_label("New points");
        harness.run_steps(2);
        let (point_path, point_id) = {
            let state = harness.state();
            let Some(DataSelection::Point(id)) = state.selected_data else {
                panic!("new point selected, got {:?}", state.selected_data);
            };
            assert_eq!(state.data_bucket, Some(resolution), "active bucket");
            (state.data_scope(), id)
        };
        {
            let state = harness.state_mut();
            match &mut state.data_draft {
                Some(DataDraft::Point(draft)) => {
                    draft.value.x = ScalarValue::Int(42);
                }
                _other => panic!("point draft open"),
            }
            state.recompute_data_dirty();
            state.apply(vec![Intent::Run(point_path, Command::Save)]);
        }
        harness.run_steps(2);
        let state = harness.state();
        let library = state.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let point = program
            .coordinates
            .get(&resolution)
            .and_then(|coordinates| coordinates.points.by_id(point_id))
            .map(|(_, point)| point)
            .expect("point saved in its bucket");
        assert_eq!(point.x, ScalarValue::Int(42));
    }

    /// Game with point Close and a 1x1 search area Tiny in one
    /// bucket, and atlas Grid already holding Close.
    fn commit_atlas_game(
        app: &mut SqyreApp,
    ) -> (
        EntityId<kind::Program>,
        Resolution,
        EntityId<kind::Point>,
        EntityId<kind::SearchArea>,
    ) {
        let program_id = commit_program(app, "Game");
        let resolution = Resolution::new(
            std::num::NonZeroU32::new(800).expect("800"),
            std::num::NonZeroU32::new(600).expect("600"),
        );
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let point_op = Op::create::<Point>(
            InProgram {
                program: program_target,
                at: resolution,
                name: EntityName::<kind::Point>::new("Close"),
            },
            Point::default(),
        );
        assert!(app.commit_ops(vec![point_op], &Path::root()));
        let tiny = SearchArea {
            left_x: sqyre_domain::ScalarValue::Int(0),
            top_y: sqyre_domain::ScalarValue::Int(0),
            right_x: sqyre_domain::ScalarValue::Int(1),
            bottom_y: sqyre_domain::ScalarValue::Int(1),
            ..SearchArea::default()
        };
        let area_op = Op::create::<SearchArea>(
            InProgram {
                program: program_target,
                at: resolution,
                name: EntityName::<kind::SearchArea>::new("Tiny"),
            },
            tiny,
        );
        assert!(app.commit_ops(vec![area_op], &Path::root()));
        let atlas_op = Op::create::<Atlas>(
            InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::Atlas>::new("Grid"),
            },
            Atlas {
                members: vec![sqyre_domain::AtlasMember {
                    target: sqyre_domain::AtlasTarget::Point(EntityName::<kind::Point>::new(
                        "Close",
                    )),
                    enabled: true,
                }],
            },
        );
        assert!(app.commit_ops(vec![atlas_op], &Path::root()));
        app.refresh_derived();
        let library = app.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let bucket = program
            .coordinates
            .get(&resolution)
            .expect("the recorded bucket");
        let point_id = bucket.points.id(&NameKey::of("Close")).expect("Close id");
        let tiny_id = bucket
            .search_areas
            .id(&NameKey::of("Tiny"))
            .expect("Tiny id");
        (program_id, resolution, point_id, tiny_id)
    }

    /// The atlas add list offers every non-member of the active
    /// bucket, 1x1 areas included, and Edit opens the member's own
    /// tab (data-editor-forms.md).
    #[test]
    fn atlas_candidates_offer_every_non_member_and_edit_opens_its_tab() {
        let (mut app, _dir) = fixture_app();
        let (_program_id, _resolution, point_id, tiny_id) = commit_atlas_game(&mut app);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Atlases");
        harness.run_steps(2);
        harness.click_label("Grid");
        harness.run_steps(2);
        assert!(
            !harness.rects_containing("Add search area Tiny").is_empty(),
            "the 1x1 search area is offered"
        );
        assert!(
            harness.rects_containing("Add point Close").is_empty(),
            "the existing member is not offered again"
        );
        harness.click_label("Edit point Close");
        harness.run_steps(2);
        assert_eq!(harness.state().data_tab, DataTab::Points);
        assert_eq!(
            harness.state().selected_data,
            Some(DataSelection::Point(point_id))
        );
        harness.click_label("Atlases");
        harness.run_steps(2);
        harness.click_label("Grid");
        harness.run_steps(2);
        harness.click_label("Edit search area Tiny");
        harness.run_steps(2);
        assert_eq!(harness.state().data_tab, DataTab::SearchAreas);
        assert_eq!(
            harness.state().selected_data,
            Some(DataSelection::SearchArea(tiny_id))
        );
    }

    /// Removing an atlas member edits the draft only: the saved
    /// atlas and the point itself stay until Save, and the search
    /// area or point remains in the catalog after it
    /// (data-editor-forms.md).
    #[test]
    fn atlas_member_remove_touches_only_the_draft() {
        let (mut app, _dir) = fixture_app();
        let (program_id, resolution, _point_id, _tiny_id) = commit_atlas_game(&mut app);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Atlases");
        harness.run_steps(2);
        harness.click_label("Grid");
        harness.run_steps(2);
        harness.click_label("Remove point Close");
        harness.run_steps(2);
        {
            let state = harness.state();
            match &state.data_draft {
                Some(DataDraft::Atlas(draft)) => {
                    assert!(
                        draft.value.members.is_empty(),
                        "the draft no longer holds the member"
                    );
                }
                _other => panic!("atlas draft open"),
            }
            assert!(state.data_dirty, "removing dirties the atlas draft");
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            let (_, _, atlas) = program
                .atlases
                .entries()
                .find(|(_, name, _)| name.as_str() == "Grid")
                .expect("Grid atlas");
            assert_eq!(atlas.members.len(), 1, "the saved atlas is untouched");
        }
        {
            let state = harness.state_mut();
            let path = state.data_scope();
            state.apply(vec![Intent::Run(path, Command::Save)]);
        }
        harness.run_steps(2);
        let state = harness.state();
        let library = state.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (_, _, atlas) = program
            .atlases
            .entries()
            .find(|(_, name, _)| name.as_str() == "Grid")
            .expect("Grid atlas");
        assert!(atlas.members.is_empty(), "Save landed the removal");
        let bucket = program
            .coordinates
            .get(&resolution)
            .expect("the recorded bucket");
        assert!(
            bucket.points.id(&NameKey::of("Close")).is_some(),
            "the point itself remains in the program"
        );
    }

    #[test]
    fn data_editor_atlas_adds_a_member_from_the_active_bucket() {
        let (mut app, _dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let resolution = Resolution::new(
            std::num::NonZeroU32::new(800).expect("800"),
            std::num::NonZeroU32::new(600).expect("600"),
        );
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let point_op = Op::create::<Point>(
            InProgram {
                program: program_target,
                at: resolution,
                name: EntityName::<kind::Point>::new("Close"),
            },
            Point::default(),
        );
        assert!(app.commit_ops(vec![point_op], &Path::root()));
        let atlas_op = Op::create::<Atlas>(
            InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::Atlas>::new("Grid"),
            },
            Atlas::default(),
        );
        assert!(app.commit_ops(vec![atlas_op], &Path::root()));
        app.refresh_derived();

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Atlases");
        harness.run_steps(2);
        harness.click_label("Grid");
        harness.run_steps(2);
        assert!(
            !harness.rects_containing("point Close").is_empty(),
            "the active bucket's non-member is offered"
        );
        harness.click_label("Add point Close");
        harness.run_steps(2);
        let atlas_path = {
            let state = harness.state_mut();
            match &state.data_draft {
                Some(DataDraft::Atlas(draft)) => {
                    assert_eq!(draft.value.members.len(), 1, "member added to the draft");
                    assert!(state.data_dirty, "adding dirties the atlas draft");
                }
                _other => panic!("atlas draft open"),
            }
            let path = state.data_scope();
            state.apply(vec![Intent::Run(path.clone(), Command::Save)]);
            path
        };
        harness.run_steps(2);
        let state = harness.state();
        let library = state.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (_, _, atlas) = program
            .atlases
            .entries()
            .find(|(_, name, _)| name.as_str() == "Grid")
            .expect("Grid atlas");
        assert_eq!(atlas.members.len(), 1, "Save landed the member");
        assert_eq!(
            atlas.members[0].target,
            sqyre_domain::AtlasTarget::Point(EntityName::<kind::Point>::new("Close"))
        );
        let _ = atlas_path;
        assert!(
            harness.label_rects("Add point Close").is_empty(),
            "a member is no longer offered"
        );
    }

    #[test]
    fn data_editor_overlay_button_names_first_free_macro() {
        let (mut app, _dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        for macro_name in ["Farm", "Bake"] {
            let op = Op::create::<MacroMeta>(
                EntityName::<kind::Macro>::new(macro_name),
                MacroMeta::default(),
            );
            assert!(app.commit_ops(vec![op], &Path::root()));
        }
        app.refresh_derived();

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Overlay Buttons");
        harness.run_steps(2);
        harness.click_label("New overlay buttons");
        harness.run_steps(2);
        {
            let state = harness.state();
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            assert!(
                program.overlay_buttons.contains(&NameKey::of("Bake")),
                "the button is named after the first macro (name order) without one"
            );
        }
        // Give the button a distinctive field, so the rename below
        // must carry it over to be provable.
        {
            let state = harness.state_mut();
            let library = state.handle.library().clone();
            let button_id = library
                .program(&NameKey::of("Game"))
                .unwrap()
                .overlay_buttons
                .id(&NameKey::of("Bake"))
                .unwrap();
            let target = library.target(button_id).unwrap();
            let mut draft = library
                .draft::<sqyre_domain::OverlayButton>(target)
                .unwrap();
            draft.value.x = 42.0;
            assert!(state.commit_ops(vec![Op::update(draft)], &Path::root()));
            state.refresh_derived();
        }
        harness.run_steps(2);
        // Choosing another macro in its form points the button at it:
        // delete + create in one commit, fields carried over.
        {
            let state = harness.state_mut();
            state.page = PageKind::Data;
            state.data_tab = DataTab::OverlayButtons;
            state.overlay_macro_pick = Some("Farm".to_string());
            let path = Path::root()
                .child(sqyre_ui::Segment::Named("form"))
                .child(sqyre_ui::Segment::Field("overlay-macro"));
            state.edited(&path);
        }
        harness.run_steps(2);
        {
            let state = harness.state();
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            assert!(
                !program.overlay_buttons.contains(&NameKey::of("Bake")),
                "the old button is gone"
            );
            assert!(
                program.overlay_buttons.contains(&NameKey::of("Farm")),
                "the button follows the picked macro"
            );
            let farm_button = program
                .overlay_buttons
                .get(&NameKey::of("Farm"))
                .expect("Farm's button");
            assert_eq!(farm_button.x, 42.0, "its fields carried over");
        }
        // Bake is free again after the rename: New gives it a button.
        harness.click_label("New overlay buttons");
        harness.run_steps(2);
        {
            let state = harness.state();
            let library = state.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            assert!(
                program.overlay_buttons.contains(&NameKey::of("Bake")),
                "New named the now-free macro"
            );
        }
        // Every macro has one now: New creates nothing and says so.
        harness.click_label("New overlay buttons");
        harness.run_steps(2);
        let state = harness.state();
        let problems = state.problems.lock();
        assert!(
            problems.iter().any(|p| p
                .message
                .contains("Every macro already has an overlay button")),
            "the refusal is reported"
        );
    }

    /// Choosing a macro that already has a button in the program
    /// is a rename onto a taken name (data-editor-forms.md): the
    /// Overwrite/Clear prompt asks first, and Cancel keeps both
    /// buttons.
    #[test]
    fn overlay_button_pick_onto_a_taken_macro_asks_first() {
        let (mut app, _dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        for macro_name in ["Farm", "Bake"] {
            let op = Op::create::<MacroMeta>(
                EntityName::<kind::Macro>::new(macro_name),
                MacroMeta::default(),
            );
            assert!(app.commit_ops(vec![op], &Path::root()));
        }
        app.refresh_derived();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Overlay Buttons");
        harness.run_steps(2);
        harness.click_label("New overlay buttons");
        harness.run_steps(2);
        harness.click_label("New overlay buttons");
        harness.run_steps(2);
        harness.click_label("Farm");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            state.overlay_macro_pick = Some("Bake".to_string());
            let path = Path::root()
                .child(sqyre_ui::Segment::Named("form"))
                .child(sqyre_ui::Segment::Field("overlay-macro"));
            state.edited(&path);
        }
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.pending_replace.is_some(),
            "the taken name asks before anything changes"
        );
        assert!(
            state
                .pending_replace
                .as_ref()
                .expect("pending replace")
                .message
                .contains("already exists"),
            "the prompt names the taken name: {}",
            state.pending_replace.as_ref().expect("pending").message
        );
        harness.click_label("Cancel");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.pending_replace.is_none(),
            "Cancel dismissed the prompt"
        );
        let library = state.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        assert!(
            program.overlay_buttons.contains(&NameKey::of("Farm")),
            "Farm's button stays"
        );
        assert!(
            program.overlay_buttons.contains(&NameKey::of("Bake")),
            "Bake's button stays"
        );
    }

    /// Renaming a macro onto a taken name asks first
    /// (entities.md): the prompt lists the references Clear
    /// clears (a Run Macro naming the holder, unmarked — Overwrite
    /// keeps it), Enter chooses Overwrite, and the taker-over
    /// keeps its own identity under the taken name.
    #[test]
    fn renaming_a_macro_onto_a_taken_name_asks_and_enter_overwrites() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        tagged_macro(&mut app, "Bake", &[]);
        tagged_macro(&mut app, "Caller", &[]);
        app.refresh_derived();
        let farm_id = app
            .macro_names
            .iter()
            .find(|(_, n, _, _)| n == "Farm")
            .expect("Farm")
            .0;
        let bake_id = app
            .macro_names
            .iter()
            .find(|(_, n, _, _)| n == "Bake")
            .expect("Bake")
            .0;
        let caller_id = app
            .macro_names
            .iter()
            .find(|(_, n, _, _)| n == "Caller")
            .expect("Caller")
            .0;
        let caller_root = app
            .handle
            .library()
            .macros()
            .by_id(caller_id)
            .expect("Caller macro")
            .1
            .root
            .id;
        let run = Action::new(ActionKind::RunMacro(sqyre_domain::RunMacro {
            macro_name: EntityName::<kind::Macro>::new("Bake"),
        }));
        let insert = Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(caller_root),
                slot: sqyre_domain::InsertSlot::Last,
            },
            run,
        );
        assert!(app.commit_ops(vec![insert], &Path::root()));
        app.refresh_derived();

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            state.selected_macro = Some(farm_id);
            state.rename_text = "bake".to_string();
            state.apply(vec![Intent::Run(Path::macro_(farm_id), Command::Rename)]);
        }
        harness.run_steps(2);
        let state = harness.state();
        let pending = state.pending_replace.as_ref().expect("the prompt opens");
        assert!(
            pending.message.contains("Macro “bake” already exists"),
            "the question: {}",
            pending.message
        );
        assert!(
            pending
                .lines
                .iter()
                .any(|line| line.contains("Caller") && !line.contains("Overwrite clears")),
            "the kept reference is listed unmarked: {:?}",
            pending.lines
        );
        assert!(
            state.handle.library().macros().by_id(bake_id).is_some(),
            "nothing changed yet"
        );
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
        let state = harness.state();
        assert!(state.pending_replace.is_none(), "Enter answered");
        let library = state.handle.library();
        assert_eq!(
            library.macros().id(&NameKey::of("bake")),
            Some(farm_id),
            "the taker-over keeps its identity under the taken name"
        );
        assert!(
            library.macros().by_id(bake_id).is_none(),
            "the replaced macro is gone"
        );
        let caller = library
            .macro_(&NameKey::of("Caller"))
            .expect("Caller stays");
        let kept = caller.root.children()[0].kind.clone();
        match kept {
            ActionKind::RunMacro(run) => assert_eq!(
                run.macro_name.key(),
                &NameKey::of("bake"),
                "the reference now names the taker-over"
            ),
            other => panic!("expected Run Macro, got {other:?}"),
        }
    }

    /// Renaming a program onto a taken name marks the references
    /// Overwrite would clear (entities.md): a Move to a point the
    /// survivor also has is kept unmarked; a search to an area it
    /// lacks is marked "(Overwrite clears it too)".
    #[test]
    fn renaming_a_program_onto_a_taken_name_marks_what_overwrite_clears() {
        use sqyre_domain::Resolution;
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        app.refresh_derived();
        let game_id = commit_program(&mut app, "Game");
        let other_id = commit_program(&mut app, "Other");
        let resolution = Resolution::new(
            std::num::NonZeroU32::new(800).expect("800"),
            std::num::NonZeroU32::new(600).expect("600"),
        );
        let game_target = app
            .handle
            .library()
            .target::<kind::Program>(game_id)
            .expect("Game target");
        let other_target = app
            .handle
            .library()
            .target::<kind::Program>(other_id)
            .expect("Other target");
        let ops = vec![
            Op::create::<Point>(
                sqyre_persist::InProgram {
                    program: game_target,
                    at: resolution,
                    name: EntityName::<kind::Point>::new("Close"),
                },
                Point::default(),
            ),
            Op::create::<SearchArea>(
                sqyre_persist::InProgram {
                    program: game_target,
                    at: resolution,
                    name: EntityName::<kind::SearchArea>::new("Inv"),
                },
                SearchArea::default(),
            ),
            Op::create::<Point>(
                sqyre_persist::InProgram {
                    program: other_target,
                    at: resolution,
                    name: EntityName::<kind::Point>::new("Close"),
                },
                Point::default(),
            ),
        ];
        assert!(app.commit_ops(ops, &Path::root()));
        let farm_id = app.macro_names[0].0;
        let farm_root = app
            .handle
            .library()
            .macros()
            .by_id(farm_id)
            .expect("Farm")
            .1
            .root
            .id;
        let move_close = Action::new(ActionKind::Move(sqyre_domain::Move {
            point: sqyre_domain::CoordRef::parse("Game~Close"),
            ..sqyre_domain::Move::default()
        }));
        let search_inv = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            detection: sqyre_domain::DetectionBranch {
                search_area: sqyre_domain::CoordRef::parse("Game~Inv"),
                ..sqyre_domain::DetectionBranch::default()
            },
            ..ImageSearch::default()
        })));
        let inserts = vec![
            Op::create::<Action>(
                sqyre_persist::InTree {
                    parent: sqyre_domain::TreeNodeRef::Action(farm_root),
                    slot: sqyre_domain::InsertSlot::Last,
                },
                move_close,
            ),
            Op::create::<Action>(
                sqyre_persist::InTree {
                    parent: sqyre_domain::TreeNodeRef::Action(farm_root),
                    slot: sqyre_domain::InsertSlot::Last,
                },
                search_inv,
            ),
        ];
        assert!(app.commit_ops(inserts, &Path::root()));
        app.refresh_derived();

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            state.data_rename_text = "game".to_string();
            state.apply(vec![Intent::Run(program_path(other_id), Command::Rename)]);
        }
        harness.run_steps(2);
        let state = harness.state();
        let pending = state.pending_replace.as_ref().expect("the prompt opens");
        assert!(
            pending.message.contains("Program “game” already exists"),
            "the question: {}",
            pending.message
        );
        assert!(
            pending.lines.iter().any(|line| line.contains("Mouse Move")
                && line.contains("Point")
                && !line.contains("Overwrite clears")),
            "the kept point reference is unmarked: {:?}",
            pending.lines
        );
        assert!(
            pending
                .lines
                .iter()
                .any(|line| line.contains("Image Search")
                    && line.contains("Overwrite clears it too")),
            "the cleared area reference is marked: {:?}",
            pending.lines
        );
        harness.click_label("Cancel");
        harness.run_steps(2);
        let state = harness.state();
        assert!(state.pending_replace.is_none(), "Cancel dismissed it");
        assert!(
            state.handle.library().programs().by_id(game_id).is_some(),
            "Cancel changed nothing"
        );
    }

    /// Deleting a macro lists its overlay buttons with the
    /// references it clears (entities.md).
    #[test]
    fn deleting_a_macro_lists_its_overlay_buttons() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        tagged_macro(&mut app, "Caller", &[]);
        app.refresh_derived();
        let farm_id = app
            .macro_names
            .iter()
            .find(|(_, n, _, _)| n == "Farm")
            .expect("Farm")
            .0;
        let caller_id = app
            .macro_names
            .iter()
            .find(|(_, n, _, _)| n == "Caller")
            .expect("Caller")
            .0;
        let program_id = commit_program(&mut app, "Game");
        let caller_root = app
            .handle
            .library()
            .macros()
            .by_id(caller_id)
            .expect("Caller macro")
            .1
            .root
            .id;
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let run = Action::new(ActionKind::RunMacro(sqyre_domain::RunMacro {
            macro_name: EntityName::<kind::Macro>::new("Farm"),
        }));
        let ops = vec![
            Op::create::<Action>(
                sqyre_persist::InTree {
                    parent: sqyre_domain::TreeNodeRef::Action(caller_root),
                    slot: sqyre_domain::InsertSlot::Last,
                },
                run,
            ),
            Op::create::<OverlayButton>(
                sqyre_persist::InProgram {
                    program: program_target,
                    at: (),
                    name: EntityName::<kind::OverlayButton>::new("Farm"),
                },
                OverlayButton::default(),
            ),
        ];
        assert!(app.commit_ops(ops, &Path::root()));
        app.refresh_derived();

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness
            .state_mut()
            .apply(vec![Intent::Run(Path::macro_(farm_id), Command::Delete)]);
        harness.run_steps(2);
        let state = harness.state();
        let pending = state.pending_delete.as_ref().expect("delete asks");
        assert!(
            pending.message.contains("overlay button “Farm”"),
            "the button is listed: {}",
            pending.message
        );
        assert!(
            pending.message.contains("Run macro: Macro"),
            "the cleared Run Macro is listed: {}",
            pending.message
        );
    }

    /// A YAML apply under a taken name asks first like every
    /// rename (entities.md, shell.md): Overwrite lands the
    /// document under the taken name in the source's place.
    #[test]
    fn yaml_apply_onto_a_taken_name_asks_before_landing() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        tagged_macro(&mut app, "Barn", &[]);
        app.refresh_derived();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Farm");
        harness.run_steps(2);
        harness.click_label("YAML Macro Builder");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            state.yaml_text = state.yaml_text.replace("name: Farm", "name: Barn");
        }
        harness.run_steps(1);
        harness.click_label("Apply");
        harness.run_steps(2);
        let state = harness.state();
        assert!(state.pending_replace.is_some(), "the taken name asks first");
        assert!(
            state
                .handle
                .library()
                .macro_(&NameKey::of("Farm"))
                .is_some(),
            "nothing landed yet"
        );
        harness.click_label("Overwrite");
        harness.run_steps(2);
        let state = harness.state();
        assert!(state.pending_replace.is_none(), "the prompt answered");
        assert!(
            state
                .handle
                .library()
                .macro_(&NameKey::of("Barn"))
                .is_some(),
            "the document landed under Barn"
        );
        assert!(
            state
                .handle
                .library()
                .macro_(&NameKey::of("Farm"))
                .is_none(),
            "Farm's place was taken over"
        );
    }

    /// A search area's saved example image is derived for its
    /// canvases (data-editor-forms.md): selecting the area reads
    /// its image bytes for the editor, and the walk's geometry
    /// for the area carries the same image under its grid.
    #[test]
    fn a_search_areas_saved_image_reaches_its_canvases() {
        use sqyre_domain::Resolution;
        use sqyre_ui::ViewCx as _;
        let (mut app, dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let resolution = Resolution::new(
            std::num::NonZeroU32::new(800).expect("800"),
            std::num::NonZeroU32::new(600).expect("600"),
        );
        let image_dir = dir.path().join("data/images/SearchAreas/Game");
        std::fs::create_dir_all(&image_dir).expect("image dir");
        std::fs::write(image_dir.join("Inv.png"), b"area-bytes").expect("image file");
        let created = Op::create::<SearchArea>(
            sqyre_persist::InProgram {
                program: target,
                at: resolution,
                name: EntityName::<kind::SearchArea>::new("Inv"),
            },
            SearchArea::default(),
        );
        assert!(app.commit_ops(vec![created], &Path::root()));
        app.refresh_derived();
        let area_id = app
            .handle
            .library()
            .program(&NameKey::of("Game"))
            .expect("program")
            .coordinates
            .values()
            .next()
            .expect("bucket")
            .search_areas
            .entries()
            .next()
            .map(|(id, _, _)| id)
            .expect("area id");

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            state.selected_program = Some(program_id);
            state.selected_data = Some(DataSelection::SearchArea(area_id));
        }
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(
            state.area_image_bytes.as_ref().map(|v| v.as_slice()),
            Some(&b"area-bytes"[..]),
            "the editor's canvas image derived from disk"
        );
        let coord = sqyre_domain::CoordRef::Entity(sqyre_domain::AreaTarget {
            area: sqyre_domain::EntityRef::new("Game", "Inv"),
            cells: None,
        });
        let geometry = state.cx.area_geometry(&coord).expect("the area's geometry");
        assert_eq!(
            geometry.image.as_ref().map(|v| v.as_slice()),
            Some(&b"area-bytes"[..]),
            "the walk's cell canvas carries the same image"
        );
    }

    /// The Quick Access Hub can be disabled; with it off, the
    /// overlay snapshot carries no hub (data-editor-forms.md).
    #[test]
    fn hub_button_can_be_disabled() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("General");
        harness.run_steps(2);
        harness.click_label("Overlay Buttons");
        harness.run_steps(2);
        harness.click_label("Quick Access Hub");
        harness.run_steps(2);
        harness.click_checkbox_label("Enabled");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            match &state.data_draft {
                Some(DataDraft::OverlayButton(draft)) => {
                    assert!(!draft.value.enabled, "the hub draft is disabled");
                }
                _other => panic!("hub draft open"),
            }
            let path = state.data_scope();
            state.apply(vec![Intent::Run(path, Command::Save)]);
        }
        harness.run_steps(2);
        let state = harness.state();
        let snapshot = state
            .overlay_snapshot
            .as_ref()
            .expect("the overlay snapshot is built");
        assert!(snapshot.hub.is_empty(), "no hub reaches the overlay");
        let library = state.handle.library().clone();
        let general = library.program(&NameKey::of("General")).expect("General");
        let (_, _, hub) = general
            .overlay_buttons
            .entries()
            .find(|(_, name, _)| name.as_str() == "Quick Access Hub")
            .expect("the hub button");
        assert!(!hub.enabled, "Save landed the disable");
    }

    #[test]
    fn data_editor_mask_form_edits_its_shape() {
        let (mut app, _dir) = fixture_app();
        let program_id = commit_program(&mut app, "Game");
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let op = Op::create::<Mask>(
            InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::Mask>::new("Round"),
            },
            Mask::default(),
        );
        assert!(app.commit_ops(vec![op], &Path::root()));
        app.refresh_derived();

        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Game");
        harness.run_steps(2);
        harness.click_label("Masks");
        harness.run_steps(2);
        harness.click_label("Round");
        harness.run_steps(2);
        assert!(
            !harness.label_rects("Inverse").is_empty(),
            "the mask form renders"
        );
        let mask_path = {
            let state = harness.state_mut();
            match &mut state.data_draft {
                Some(DataDraft::Mask(draft)) => {
                    draft.value.inverse = true;
                }
                _other => panic!("mask draft open"),
            }
            state.recompute_data_dirty();
            let path = state.data_scope();
            state.apply(vec![Intent::Run(path.clone(), Command::Save)]);
            path
        };
        let _ = mask_path;
        harness.run_steps(2);
        let state = harness.state();
        let library = state.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (_, _, mask) = program
            .masks
            .entries()
            .find(|(_, name, _)| name.as_str() == "Round")
            .expect("Round mask");
        assert!(mask.inverse, "the shape edit saved");
    }

    #[test]
    fn data_editor_command_enablement_follows_kind_and_fixed_names() {
        use sqyre_persist::VariantImage;
        let (mut app, _dir) = fixture_app();
        let general_id = app
            .program_names
            .iter()
            .find(|(_, n)| n == "General")
            .map(|(id, _)| *id)
            .expect("General seeded");
        let general_path = program_path(general_id);
        assert!(
            !app.command_enabled(&general_path, Command::Rename),
            "General cannot be renamed"
        );
        assert!(
            !app.command_enabled(&general_path, Command::Delete),
            "General cannot be deleted"
        );
        assert!(
            app.command_enabled(&general_path, Command::Duplicate),
            "General can be duplicated"
        );

        let program_id = commit_program(&mut app, "Game");
        let program_target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let item_op = Op::create::<Item>(
            InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::Item>::new("Bag"),
            },
            Item::default(),
        );
        assert!(app.commit_ops(vec![item_op], &Path::root()));
        app.refresh_derived();
        let (bag_id, item_target) = {
            let library = app.handle.library().clone();
            let (_, program) = library.programs().by_id(program_id).expect("Game");
            let (id, _, _) = program
                .items
                .entries()
                .find(|(_, name, _)| name.as_str() == "Bag")
                .expect("Bag");
            (id, library.target::<kind::Item>(id).expect("item target"))
        };
        let variant_op = Op::create::<VariantImage>(
            sqyre_persist::InItem {
                item: item_target,
                name: EntityName::<kind::Variant>::new("Original"),
                overwrite: false,
            },
            VariantImage::png(b"fake png bytes".as_slice()),
        );
        assert!(app.commit_ops(vec![variant_op], &Path::root()));
        app.refresh_derived();
        let variant_id = app
            .handle
            .library()
            .variants(bag_id)
            .and_then(|variants| variants.entries().next())
            .map(|(id, _, ())| id)
            .expect("Original variant");
        let variant_path = DataTarget::Variant(program_id, bag_id, variant_id).path();
        assert!(
            !app.command_enabled(&variant_path, Command::Rename),
            "Original cannot be renamed"
        );
        assert!(
            !app.command_enabled(&variant_path, Command::Delete),
            "an item's last variant cannot be deleted"
        );
        let bag_path = DataSelection::Item(bag_id).path(program_id);
        assert!(
            app.command_enabled(&bag_path, Command::Rename),
            "an ordinary item can be renamed"
        );
        assert!(
            app.command_enabled(&bag_path, Command::Duplicate),
            "an ordinary item can be duplicated"
        );
    }

    #[test]
    fn data_editor_items_sort_toggle_persists_the_name_order() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Items");
        harness.run_steps(2);
        harness.click_label("Sorted items A to Z");
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(
            state.settings.ui.data_editor_items_sort.effective(),
            sqyre_domain::CatalogItemSort::NameDesc,
            "the toggle folds back into the persisted choice"
        );
        let loaded = Settings::load(&state.data_dir).expect("settings load");
        assert_eq!(
            loaded.ui.data_editor_items_sort,
            state.settings.ui.data_editor_items_sort
        );
    }

    /// The Data Editor audit scene: program list with tabs, an
    /// entity list centre, an entity form right.
    #[test]
    fn audit_scene_data_editor_screenshot() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.click_label("Search Areas");
        harness.run_steps(2);
        assert!(harness.has_label("Data Editor"), "the page tab renders");
        assert!(
            harness.has_label_contains("Monitor 1 Center Square"),
            "General's seeded search area lists"
        );
        assert!(
            !harness.rects_containing("Select a search area").is_empty()
                || harness.has_label_contains("Select a search area"),
            "the right panel prompts for a selection"
        );
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("data-editor.png"))
                .expect("page renders to a screenshot");
        }
    }

    /// Startup prunes trash past the keep window and keeps the
    /// recent (page-shell Startup).
    #[test]
    fn load_prunes_old_trash_and_keeps_recent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        let now = std::time::SystemTime::now();
        let now_secs = now
            .duration_since(std::time::UNIX_EPOCH)
            .expect("now")
            .as_secs();
        let old = data
            .path()
            .join("trash/1-11111111-2222-3333-4444-555555555555");
        let recent = data.path().join(format!(
            "trash/{now_secs}-11111111-2222-3333-4444-555555555555"
        ));
        std::fs::create_dir_all(&old).expect("old trash");
        std::fs::create_dir_all(&recent).expect("recent trash");
        let _app = SqyreApp::load_headless(&data).expect("app loads");
        assert!(!old.exists(), "the old entry was pruned");
        assert!(recent.exists(), "the recent entry stayed");
    }

    /// The palette lists commands A–Z with no query, adds jumps
    /// with one, and leaves out every mutating command while a
    /// macro runs (shell.md, lists.md).
    #[test]
    fn palette_rows_are_commands_then_jumps_a_to_z() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        app.palette_query.clear();
        app.recompute_palette_rows();
        let labels: Vec<&str> = app
            .palette_filtered
            .iter()
            .map(|&index| app.palette_entries[index].label.as_str())
            .collect();
        assert!(labels.contains(&"New Macro"), "commands show: {labels:?}");
        assert!(
            !labels.contains(&"Farm"),
            "no jumps with no query: {labels:?}"
        );
        let mut sorted = labels.clone();
        sorted.sort_by_key(|label| label.to_lowercase());
        assert_eq!(labels, sorted, "listed A–Z: {labels:?}");
        app.palette_query = "far".into();
        app.recompute_palette_rows();
        let labels: Vec<&str> = app
            .palette_filtered
            .iter()
            .map(|&index| app.palette_entries[index].label.as_str())
            .collect();
        assert!(labels.contains(&"Farm"), "the jump appears: {labels:?}");
        let job = app.jobs.spawn(|| ());
        app.running = Some(job);
        app.rebuild_palette();
        assert!(
            !app.palette_entries
                .iter()
                .any(|entry| entry.label == "New Macro"),
            "mutating commands leave the palette while running"
        );
        app.running = None;
    }

    /// Ctrl/Cmd+K opens the palette, a query filters it like
    /// every list, and Enter picks by the same path as a tab.
    #[test]
    fn palette_opens_filters_and_picks() {
        let (app, _dir, macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.press_command_test_key(sqyre_ui::test::TestKey::K);
        harness.run_steps(2);
        assert!(harness.state().palette_open, "Ctrl+K opened the palette");
        assert!(harness.has_label("Search commands"), "its search shows");
        assert!(
            harness.has_label_contains("Add Action"),
            "commands show (the first windowful)"
        );
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("command-palette.png"))
                .expect("page renders to a screenshot");
        }
        harness.type_into_label("Search commands", "far");
        harness.run_steps(2);
        assert!(
            harness.has_label("Farm — Macro"),
            "the jump shows as a palette row"
        );
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
        let state = harness.state();
        assert!(!state.palette_open, "picking closed the palette");
        assert_eq!(
            state.selected_macro,
            Some(macro_id),
            "the pick selected the macro"
        );
        assert_eq!(state.page, PageKind::Macros);
    }

    /// Esc on a page with nothing open returns to the macro page:
    /// the last step of the cascade (surfaces.md).
    #[test]
    fn esc_on_a_page_with_nothing_open_returns_to_the_macros_page() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Settings);
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        assert_eq!(
            harness.state().page,
            PageKind::Macros,
            "Esc went back to the macro page"
        );
    }

    /// Esc clears a typed list query before leaving the page
    /// (surfaces.md): on Macros the filter empties and the rows
    /// return; on Settings and the Data Editor the same press
    /// stays put, and only the next Esc (query empty) goes back.
    #[test]
    fn esc_clears_the_page_list_query_before_leaving_the_page() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &[]);
        tagged_macro(&mut app, "Wheat", &[]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.type_into_label("Search macros", "wheat");
        harness.run_steps(2);
        assert!(
            harness.rects_containing("Barley").is_empty()
                && !harness.rects_containing("Wheat").is_empty()
                && harness.state().macro_query == "wheat",
            "the filter holds Barley back"
        );
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(state.macro_query, "", "Esc cleared the macro query");
        assert_eq!(state.page, PageKind::Macros, "and stayed on the page");

        harness.click_label("Settings");
        harness.run_steps(2);
        harness.type_into_label("Search settings", "panic");
        harness.run_steps(2);
        assert_eq!(harness.state().settings_query, "panic");
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(state.settings_query, "", "Esc cleared the settings query");
        assert_eq!(
            state.page,
            PageKind::Settings,
            "and did not leave the page yet"
        );
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        assert_eq!(
            harness.state().page,
            PageKind::Macros,
            "the next Esc, query empty, goes back"
        );

        harness.click_label("Data Editor");
        harness.run_steps(2);
        harness.type_into_label("Search programs", "zzz");
        harness.run_steps(2);
        assert_eq!(harness.state().program_query, "zzz");
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(state.program_query, "", "Esc cleared the program query");
        assert_eq!(state.page, PageKind::Data, "and stayed on the page");
    }

    /// A shell shortcut does nothing while a text field holds
    /// focus (surfaces.md): undo and Delete wait for the field;
    /// the palette toggle does not.
    #[test]
    fn shell_shortcuts_wait_behind_a_focused_field_but_the_palette_toggle_does_not() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        let barn =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Barn"), MacroMeta::default());
        assert!(app.commit_ops(vec![barn], &Path::root()));
        app.refresh_derived();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.type_into_label("Search macros", "x");
        harness.run_steps(2);
        harness.press_command_test_key(sqyre_ui::test::TestKey::Z);
        harness.run_steps(2);
        assert!(
            harness
                .state()
                .handle
                .library()
                .macros()
                .id(&NameKey::of("Barn"))
                .is_some(),
            "undo did not act behind the focused field"
        );
        harness.press_test_key(sqyre_ui::test::TestKey::Delete);
        harness.run_steps(2);
        assert!(
            harness.state().pending_delete.is_none(),
            "Delete did not act behind the focused field"
        );
        // The palette toggle is the exception to the focus gate
        // (surfaces.md): it acts behind the focused field, and
        // again from its own search field to close.
        harness.press_command_test_key(sqyre_ui::test::TestKey::K);
        harness.run_steps(2);
        assert!(
            harness.state().palette_open,
            "Ctrl+K opened the palette behind the focused field"
        );
        harness.press_command_test_key(sqyre_ui::test::TestKey::K);
        harness.run_steps(2);
        assert!(
            !harness.state().palette_open,
            "Ctrl+K closed the palette from its own search field"
        );
    }

    /// A type-to-filter surface focuses its search when it
    /// appears (surfaces.md).
    #[test]
    fn palette_search_is_focused_when_it_appears() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.press_command_test_key(sqyre_ui::test::TestKey::K);
        harness.run_steps(2);
        assert!(harness.state().palette_open, "Ctrl+K opened the palette");
        assert!(
            harness.label_is_focused("Search commands"),
            "its search holds focus"
        );
    }

    /// Reversing a grouped list reverses its groups too; the
    /// trailing group stays at the end and the selection stays
    /// selected (lists.md).
    #[test]
    fn grouped_reversal_keeps_the_trailing_group_and_the_selection() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &["Farm"]);
        tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
        tagged_macro(&mut app, "Plum", &["Orchard"]);
        tagged_macro(&mut app, "Solo", &[]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let farm_before = harness.rects_containing("Farm (2)");
        let orchard_before = harness.rects_containing("Orchard (1)");
        assert_eq!(farm_before.len(), 1, "Farm header renders");
        assert_eq!(orchard_before.len(), 1, "Orchard header renders");
        assert!(
            farm_before[0][1] < orchard_before[0][1],
            "A-Z: Farm's group above Orchard's"
        );
        harness.click_label("Solo");
        harness.run_steps(2);
        let selected = harness.state().selected_macro;
        assert!(selected.is_some(), "Solo is selected");
        harness.click_label("Sorted macros A to Z");
        harness.run_steps(2);
        assert_eq!(
            harness.state().selected_macro,
            selected,
            "reversing keeps the selection"
        );
        let farm = harness.rects_containing("Farm (2)");
        let orchard = harness.rects_containing("Orchard (1)");
        let untagged = harness.rects_containing("Untagged");
        assert_eq!(farm.len(), 1, "Farm header renders");
        assert_eq!(orchard.len(), 1, "Orchard header renders");
        assert_eq!(untagged.len(), 1, "Untagged header renders");
        assert!(
            orchard[0][1] < farm[0][1],
            "Z-A: Orchard's group now sits above Farm's ({orchard:?} vs {farm:?})"
        );
        assert!(
            untagged[0][1] > farm[0][1],
            "Untagged stays trailing ({untagged:?} vs {farm:?})"
        );
    }

    /// A list with its own order keeps it: runtime variables show
    /// in snapshot order, not name order (lists.md).
    #[test]
    fn runtime_variables_keep_their_snapshot_order() {
        use sqyre_ports::RuntimeVars as _;
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        app.shared.live_vars.publish(&[
            (EntityName::<kind::Variable>::new("zeta"), "1".to_string()),
            (EntityName::<kind::Variable>::new("alpha"), "2".to_string()),
            (EntityName::<kind::Variable>::new("mid"), "3".to_string()),
        ]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Variables");
        harness.run_steps(2);
        let zeta = harness.rects_containing("zeta =");
        let alpha = harness.rects_containing("alpha =");
        let mid = harness.rects_containing("mid =");
        assert_eq!(zeta.len(), 1, "zeta row renders");
        assert_eq!(alpha.len(), 1, "alpha row renders");
        assert_eq!(mid.len(), 1, "mid row renders");
        assert!(
            zeta[0][1] < alpha[0][1] && alpha[0][1] < mid[0][1],
            "snapshot order kept, not A-Z ({zeta:?} {alpha:?} {mid:?})"
        );
    }

    /// An empty list says what it would hold; a filter that
    /// matches nothing says so (lists.md).
    #[test]
    fn empty_and_no_match_states_say_so() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(harness.has_label("No macros yet"), "the empty list says so");
        harness.type_into_label("Search macros", "farm");
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("No match for"),
            "the filter that matches nothing says so"
        );
    }

    /// The toolbar's page tabs stand in page order on one row,
    /// and the status line under it shows the newest problem
    /// (shell.md).
    #[test]
    fn toolbar_tabs_are_in_page_order_and_the_status_line_shows() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        app.problems
            .lock()
            .error(Path::action(action_id), "bad blur");
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let topmost = |label: &str| {
            harness
                .label_rects(label)
                .into_iter()
                .min_by(|a, b| a[1].total_cmp(&b[1]))
                .unwrap_or_else(|| panic!("{label} tab renders"))
        };
        let macros = topmost("Macros");
        let data = topmost("Data Editor");
        let settings = topmost("Settings");
        assert!(
            (macros[1] - data[1]).abs() < 2.0 && (data[1] - settings[1]).abs() < 2.0,
            "the tabs share one toolbar row ({macros:?} {data:?} {settings:?})"
        );
        assert!(
            macros[0] < data[0] && data[0] < settings[0],
            "Macros, Data Editor, Settings in that order"
        );
        let status = harness.rects_containing("bad blur");
        assert_eq!(status.len(), 1, "the status line shows the newest problem");
        assert!(
            status[0][1] > macros[3],
            "the status line sits under the toolbar"
        );
        assert!(
            status[0][3] < macros[3] + 40.0,
            "the status line is the strip directly under the toolbar, \
             not a bottom panel ({status:?} vs toolbar bottom {})",
            macros[3]
        );
    }

    /// The toolbar opens with the brand shield at its left end,
    /// on the page tabs' row and in their box; clicking it opens
    /// the command palette (shell.md).
    #[test]
    fn brand_button_opens_the_palette() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let topmost = |label: &str| {
            harness
                .label_rects(label)
                .into_iter()
                .min_by(|a, b| a[1].total_cmp(&b[1]))
                .unwrap_or_else(|| panic!("{label} renders"))
        };
        let brand = topmost("Sqyre");
        let macros = topmost("Macros");
        assert!(
            brand[0] < macros[0],
            "the brand stands left of the page tabs ({brand:?} vs {macros:?})"
        );
        assert!(
            (brand[1] - macros[1]).abs() < 2.0,
            "the brand shares the tabs' row ({brand:?} vs {macros:?})"
        );
        assert!(
            ((brand[3] - brand[1]) - (macros[3] - macros[1])).abs() < 2.0,
            "the brand fills the one button box ({brand:?} vs {macros:?})"
        );
        harness.click_button_label("Sqyre");
        harness.run_steps(4);
        assert!(harness.state().palette_open, "the brand opened the palette");
        assert!(harness.has_label("Search commands"), "its search shows");
        // While a macro runs, the shield's S animates: frames keep
        // coming at the spinner's pace instead of the window going idle.
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        assert!(!harness.state().palette_open, "Esc closed the palette");
        // A run job parked until released below, so the run (and
        // the brand's animation) survives the frames that follow.
        let (released_tx, released_rx) = std::sync::mpsc::channel::<()>();
        let job = harness.state().jobs.spawn(move || {
            let _ = released_rx.recv();
        });
        let state = harness.state_mut();
        state.running = Some(job);
        state.running_macro = Some(EntityName::new("Farm"));
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Running Farm"),
            "the run cluster names the running macro"
        );
        assert!(
            harness.repaint_delay() < std::time::Duration::from_secs(1),
            "the brand's S keeps repainting at its pace while running: {:?}",
            harness.repaint_delay()
        );
        drop(released_tx);
    }

    /// Leaving a page closes its Logs window first, and settings
    /// saving keeps running on other pages (shell.md).
    #[test]
    fn leaving_a_page_closes_its_logs_and_polling_keeps_running() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.state_mut().logs_open = true;
        harness.click_label("Settings");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Settings);
        assert!(
            !harness.state().logs_open,
            "leaving the page closed its Logs window"
        );
        harness.click_label("Data Editor");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Data);
        let state = harness.state_mut();
        state.settings.runtime.panic_key = Some(sqyre_persist::PanicKey::Unknown("xyz".into()));
        state.apply(vec![]);
        let loaded = Settings::load(&state.data_dir).expect("settings load");
        assert!(
            matches!(
                &loaded.runtime.panic_key,
                Some(sqyre_persist::PanicKey::Unknown(name)) if name == "xyz"
            ),
            "the setting saved while the Data Editor page shows: {:?}",
            loaded.runtime.panic_key
        );
    }

    /// Capture polling keeps running on every page (shell.md): a
    /// screen pick armed on Macros finishes while Settings shows —
    /// the clicks land in the asking field and hotkeys resume.
    #[test]
    fn capture_polling_keeps_running_on_another_page() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::action(action_id))]);
        harness.run_steps(2);
        harness.click_button_label("Pick Search area on screen");
        harness.run_steps(2);
        assert!(
            harness.state().bridges.screen_click.is_armed(),
            "the pick armed on the Macros page"
        );
        // The window is hidden while the capture is armed, so the
        // tab cannot be clicked; show the other page as it would.
        harness.state_mut().show_page(PageKind::Settings);
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Settings);
        {
            let state = harness.state_mut();
            state.bridges.screen_click.left_press_at(10, 20);
            state.bridges.screen_click.left_press_at(110, 70);
        }
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            !state.bridges.screen_click.is_armed(),
            "the pick finished while Settings showed"
        );
        assert!(!state.bridges.chords.is_suspended(), "hotkeys resumed");
        let draft = state.draft.as_ref().expect("draft");
        match &draft.value.kind {
            ActionKind::ImageSearch(search) => assert_eq!(
                search.detection.search_area.to_wire(),
                "temporary~Rec001",
                "the finished pick landed in its field"
            ),
            other => panic!("expected Image Search, got {other:?}"),
        }
    }

    /// Selecting a declared variable edits it on the right
    /// (shell.md): before the pick the right panel asks for a
    /// selection; after it, the variable's form shows instead.
    #[test]
    fn a_declared_variables_form_shows_on_the_right() {
        use sqyre_domain::VariableType;
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        let target = app
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("target");
        let decl = sqyre_domain::VariableDecl {
            type_: VariableType::Text,
            initial_value: "3".to_string(),
            ..sqyre_domain::VariableDecl::default()
        };
        let created = Op::create::<sqyre_domain::VariableDecl>(
            sqyre_persist::InMacro {
                macro_: target,
                name: EntityName::<kind::Variable>::new("count"),
            },
            decl,
        );
        assert!(app.commit_ops(vec![created], &Path::root()));
        app.refresh_derived();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Variables");
        harness.run_steps(2);
        assert_eq!(harness.state().macro_view, MacroCenterKind::Variables);
        assert!(
            harness.has_label("Select a variable"),
            "the right panel waits for a selection"
        );
        assert!(
            harness.rects_containing("Initial value").is_empty(),
            "no variable form yet"
        );
        harness.click_label("count: Text");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.selected_variable.is_some(),
            "the declared row selected the variable"
        );
        let draft = state.var_draft.as_ref().expect("variable draft");
        assert_eq!(
            draft.value.initial_value, "3",
            "the form edits the declaration"
        );
        assert!(
            !harness.has_label("Select a variable"),
            "the form replaced the prompt"
        );
        assert!(
            !harness.rects_containing("Initial value").is_empty(),
            "the variable's form shows on the right"
        );
    }

    /// Leaving a page closes every surface of the page it leaves —
    /// the palette, the chooser, Add Action, a delete confirm and an
    /// egui row menu — and coming back reopens none (surfaces.md).
    #[test]
    fn leaving_a_page_closes_its_surfaces_and_coming_back_reopens_none() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.secondary_click_largest_label_containing("Farm");
        harness.run_steps(2);
        assert!(harness.has_label("Duplicate"), "the row menu opens");
        {
            let state = harness.state_mut();
            state.palette_open = true;
            state.tree_popup = Some(TreePopup::AddAction);
            state
                .chooser_queue
                .push(EntityName::<kind::Macro>::new("Farm"));
            state
                .chooser_rows
                .push(ChooserRow::Macro("Farm".to_string()));
            state.pending_delete = Some(PendingDelete {
                path: Path::root(),
                message: "Delete Farm?".to_string(),
            });
            state.logs_open = true;
        }
        harness.click_label("Settings");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Settings);
        {
            let state = harness.state();
            assert!(!state.palette_open, "leaving closed the palette");
            assert!(state.tree_popup.is_none(), "leaving closed Add Action");
            assert!(
                state.chooser_queue.is_empty() && state.chooser_rows.is_empty(),
                "leaving closed the chooser"
            );
            assert!(
                state.pending_delete.is_none(),
                "leaving cancelled the delete confirm"
            );
            assert!(!state.logs_open, "leaving closed Logs");
        }
        harness.click_label("Macros");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Macros);
        assert!(
            !harness.has_label("Duplicate"),
            "the row menu does not reopen on return"
        );
        let state = harness.state();
        assert!(
            !state.palette_open && state.tree_popup.is_none() && state.pending_delete.is_none(),
            "no surface reopened on return"
        );
    }

    /// The AI Macro Builder is one of the four centre views,
    /// switched at the left panel's foot (shell.md).
    #[test]
    fn ai_builder_tab_click_shows_the_ai_view() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("AI Macro Builder");
        harness.run_steps(2);
        assert_eq!(harness.state().macro_view, MacroCenterKind::AiBuilder);
    }

    /// A Built-in row reads `name — description` (shell.md).
    #[test]
    fn builtin_rows_read_name_dash_description() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Variables");
        harness.run_steps(2);
        assert!(
            harness.has_label("StackMax — Max stack depth for the matched image (Image Search)"),
            "the built-in row reads name, dash, description"
        );
        assert!(
            harness.has_label("monitor1Width — Display width in pixels (set at macro start)"),
            "monitor built-ins read the same way"
        );
    }

    /// With a query, the palette also jumps to program entities,
    /// not only macros (shell.md).
    #[test]
    fn palette_query_jumps_to_a_program_entity() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.press_command_test_key(sqyre_ui::test::TestKey::K);
        harness.run_steps(2);
        harness.type_into_label("Search commands", "Monitor 1 Center");
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Monitor 1 Center Square"),
            "General's center-square search area is offered as a jump"
        );
    }

    /// Two macros on one chord are offered in one chooser;
    /// picking one launches it (page-shell, overlay-buttons.md).
    #[test]
    fn a_shared_chord_opens_the_chooser_and_picking_launches() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        let scope = Path::root();
        let meta = MacroMeta {
            hotkey: vec![sqyre_domain::Key::F1],
            ..MacroMeta::default()
        };
        assert!(app.commit_ops(
            vec![Op::create::<MacroMeta>(
                EntityName::<kind::Macro>::new("Mine"),
                meta
            )],
            &scope
        ));
        // Farm gets the same chord as Mine.
        let farm_id = app
            .handle
            .library()
            .macros()
            .id(&NameKey::of("Farm"))
            .expect("Farm");
        let farm_target = app
            .handle
            .library()
            .target::<kind::Macro>(farm_id)
            .expect("target");
        let mut farm_draft = app
            .handle
            .library()
            .draft::<MacroMeta>(farm_target)
            .expect("draft");
        farm_draft.value.hotkey = vec![sqyre_domain::Key::F1];
        assert!(app.commit_ops(vec![Op::update(farm_draft)], &scope));
        app.refresh_derived();
        app.fired_queue.lock().push(EntityName::new("Farm"));
        app.fired_queue.lock().push(EntityName::new("Mine"));
        app.fired_queue.lock().push(EntityName::new("Farm"));
        app.drain_fired();
        assert!(
            app.running.is_none(),
            "a shared chord waits for the chooser, not a launch"
        );
        let headers: Vec<&str> = app
            .chooser_rows
            .iter()
            .filter_map(|row| match row {
                ChooserRow::Header(label) => Some(label.as_str()),
                ChooserRow::Macro(_) => None,
            })
            .collect();
        assert_eq!(headers.len(), 1, "one group: {:?}", app.chooser_rows);
        let macros: Vec<&str> = app
            .chooser_rows
            .iter()
            .filter_map(|row| match row {
                ChooserRow::Macro(name) => Some(name.as_str()),
                ChooserRow::Header(_) => None,
            })
            .collect();
        assert_eq!(macros, ["Farm", "Mine"], "each once, in queue order");
        let pick = app
            .chooser_rows
            .iter()
            .position(|row| matches!(row, ChooserRow::Macro(name) if name == "Mine"))
            .expect("Mine row");
        app.edited(&chooser_path().child(Segment::Index(pick)));
        assert_eq!(
            app.running_macro.as_ref().map(|name| name.as_str()),
            Some("Mine"),
            "picking launched it"
        );
    }

    /// A chord firing one macro launches it directly, with no
    /// chooser in between (overlay-buttons.md).
    #[test]
    fn a_lone_chord_fire_launches_directly() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        app.fired_queue.lock().push(EntityName::new("Farm"));
        app.drain_fired();
        assert_eq!(
            app.running_macro.as_ref().map(|name| name.as_str()),
            Some("Farm")
        );
        assert!(app.chooser_rows.is_empty(), "no chooser for one macro");
    }

    /// A run prompt replaced by the next prompt focuses its
    /// answer again (surfaces.md): the surface stays open across
    /// prompts, and each fresh prompt's first text field takes
    /// the keyboard without a click.
    #[test]
    fn a_replaced_run_prompt_focuses_its_answer_again() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let prompt = app.prompt_service.clone();
        let jobs = app.jobs.clone();
        let text_question = |label: &str| sqyre_domain::PromptQuestion {
            label: label.into(),
            variable_name: EntityName::new(label),
            kind: PromptQuestionKind::Text,
        };
        use sqyre_ports::RunPrompt as _;
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        let shown = |harness: &mut sqyre_ui::test::Harness<SqyreApp>, needle: &str| {
            for _ in 0..20 {
                harness.run_steps(2);
                if harness.has_label_contains(needle) {
                    return;
                }
            }
            panic!("prompt {needle:?} never showed");
        };
        // First prompt: its answer field takes focus on its own.
        let stop = sqyre_ports::StopSignal::never();
        let first_prompt = prompt.clone();
        let first = text_question("First");
        let job1 = jobs.spawn(move || first_prompt.ask("Pick first", &[first], &stop));
        shown(&mut harness, "Pick first");
        assert!(
            harness.label_is_focused("Answer for First"),
            "the first prompt's answer holds focus"
        );
        harness.type_into_label("Answer for First", "one");
        harness.run_steps(2);
        harness.click_label("Confirm");
        harness.run_steps(2);
        let settled = loop {
            if let Some(outcome) =
                jobs.drain::<Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>>(job1)
            {
                break outcome.expect("first prompt asks");
            }
            harness.run_steps(1);
        };
        assert_eq!(
            settled,
            sqyre_ports::PromptOutcome::Answered(vec!["one".into()])
        );

        // The next prompt replaces it on the same surface: the
        // new answer field takes focus again, untouched.
        let stop = sqyre_ports::StopSignal::never();
        let second_prompt = prompt.clone();
        let second = text_question("Second");
        let job2 = jobs.spawn(move || second_prompt.ask("Pick second", &[second], &stop));
        shown(&mut harness, "Pick second");
        assert!(
            harness.label_is_focused("Answer for Second"),
            "the replaced prompt's answer holds focus again"
        );
        let pending_id = harness
            .state()
            .prompt_service
            .pending()
            .expect("pending")
            .id;
        harness.state_mut().prompt_service.cancel(pending_id);
        harness.run_steps(2);
        let settled = loop {
            if let Some(outcome) =
                jobs.drain::<Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>>(job2)
            {
                break outcome.expect("second prompt asks");
            }
            harness.run_steps(1);
        };
        assert_eq!(settled, sqyre_ports::PromptOutcome::Cancelled);
    }

    /// A Prompt answer typed on the surface reaches the waiting
    /// run (waiting-actions.md, page-shell).
    #[test]
    fn a_prompt_answer_reaches_the_waiting_run() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let prompt = app.prompt_service.clone();
        let jobs = app.jobs.clone();
        let question = sqyre_domain::PromptQuestion {
            label: "Note".into(),
            variable_name: EntityName::new("Note"),
            kind: PromptQuestionKind::Text,
        };
        use sqyre_ports::RunPrompt as _;
        let stop = sqyre_ports::StopSignal::never();
        let job = jobs.spawn(move || prompt.ask("Pick a note", &[question], &stop));
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        for _ in 0..20 {
            harness.run_steps(2);
            if harness.has_label_contains("Pick a note") {
                break;
            }
        }
        assert!(
            harness.has_label_contains("Pick a note"),
            "the prompt surface shows the question"
        );
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("run-prompt.png"))
                .expect("page renders to a screenshot");
        }
        // Confirm stays disabled while the answer is empty.
        harness.type_into_label("Answer for Note", "hello");
        harness.run_steps(2);
        harness.click_label("Confirm");
        harness.run_steps(2);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let outcome = loop {
            if let Some(outcome) =
                jobs.drain::<Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>>(job)
            {
                break outcome.expect("prompt asks");
            }
            assert!(std::time::Instant::now() < deadline, "prompt never settled");
            harness.run_steps(1);
        };
        assert_eq!(
            outcome,
            sqyre_ports::PromptOutcome::Answered(vec!["hello".into()])
        );
    }

    /// One Prompt with a point, a search-area (with its cells), an
    /// item list and an atlas question: each section paints its
    /// picker's model, Confirm stays disabled until every answer
    /// is non-empty, and each answer is one string in its kind's
    /// form (waiting-actions.md). Clicks use bounded frames: the
    /// four scroll sections never settle.
    #[test]
    fn prompt_pickers_answer_every_kind() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        let program_id = commit_program(&mut app, "Game");
        let resolution = Resolution::new(
            std::num::NonZeroU32::new(800).expect("800"),
            std::num::NonZeroU32::new(600).expect("600"),
        );
        let target = app
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let ops = vec![
            Op::create::<Point>(
                InProgram {
                    program: target,
                    at: resolution,
                    name: EntityName::<kind::Point>::new("Close"),
                },
                Point::default(),
            ),
            Op::create::<SearchArea>(
                InProgram {
                    program: target,
                    at: resolution,
                    name: EntityName::<kind::SearchArea>::new("Grid"),
                },
                SearchArea::default(),
            ),
            Op::create::<Item>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::<kind::Item>::new("Sword"),
                },
                Item::default(),
            ),
            Op::create::<Item>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::<kind::Item>::new("Gem"),
                },
                Item::default(),
            ),
            Op::create::<Atlas>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::<kind::Atlas>::new("Grid"),
                },
                Atlas::default(),
            ),
        ];
        assert!(app.commit_ops(ops, &Path::root()));
        app.refresh_derived();

        let prompt = app.prompt_service.clone();
        let jobs = app.jobs.clone();
        let question =
            |label: &str, variable: &str, kind: PromptQuestionKind| sqyre_domain::PromptQuestion {
                label: label.into(),
                variable_name: EntityName::new(variable),
                kind,
            };
        let questions = vec![
            question("Where", "Spot", PromptQuestionKind::Point),
            question("Area", "Area", PromptQuestionKind::SearchArea),
            question("Loot", "Loot", PromptQuestionKind::Item),
            question("Map", "Map", PromptQuestionKind::Atlas),
        ];
        use sqyre_ports::RunPrompt as _;
        let stop = sqyre_ports::StopSignal::never();
        let job = jobs.spawn(move || prompt.ask("Pick one", &questions, &stop));
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        for _ in 0..20 {
            harness.run_steps(2);
            if harness.has_label_contains("Pick one") {
                break;
            }
        }
        assert!(harness.has_label_contains("Pick one"), "the prompt shows");
        // Confirm does nothing while any answer is empty.
        harness.click_label_after_steps("Confirm", 2);
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Pick one"),
            "Confirm stayed disabled with empty answers"
        );
        harness.click_label_after_steps("Game~Close", 2);
        harness.run_steps(2);
        harness.click_label_after_steps("Game~Grid", 2);
        harness.run_steps(2);
        harness.click_label_after_steps("Cell 1,1", 2);
        harness.run_steps(2);
        harness.click_label_after_steps("Game~Sword", 2);
        harness.run_steps(2);
        harness.click_label_after_steps("Game~Gem", 2);
        harness.run_steps(2);
        harness.click_label_after_steps("Game · Grid", 2);
        harness.run_steps(2);
        harness.click_label_after_steps("Confirm", 2);
        harness.run_steps(2);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let outcome = loop {
            if let Some(outcome) =
                jobs.drain::<Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>>(job)
            {
                break outcome.expect("prompt asks");
            }
            assert!(std::time::Instant::now() < deadline, "prompt never settled");
            harness.run_steps(1);
        };
        assert_eq!(
            outcome,
            sqyre_ports::PromptOutcome::Answered(vec![
                "Game~Close".into(),
                "Game~Grid@1,1-1,1".into(),
                "Game~Sword\nGame~Gem".into(),
                "Game~Grid".into(),
            ])
        );
    }

    /// The Logs window follows its action: sections collapse,
    /// finds pin, and Clear empties it (action-logs.md).
    #[test]
    fn logs_window_sections_finds_and_clear() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        use sqyre_ports::{ActionLogger, DesktopRect, LogEntry, LogFind};
        app.shared
            .log
            .log(action_id, LogEntry::Section("Attempt 1".into()));
        app.shared
            .log
            .log(action_id, LogEntry::Text("looking".into()));
        app.shared.log.log(
            action_id,
            LogEntry::Finds {
                text: "found:".into(),
                finds: vec![LogFind {
                    label: "Find #1".into(),
                    detail: None,
                    screen: DesktopRect::new(10, 20, 30, 40),
                    context: None,
                }],
            },
        );
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.state_mut().apply(vec![Intent::Open(
            Path::action(action_id).child(Segment::Named("logs")),
        )]);
        harness.run_steps(3);
        assert!(
            harness.has_label_contains("Attempt 1"),
            "the attempt section shows"
        );
        assert!(harness.has_label("looking"), "its lines show");
        assert!(
            harness.has_label("Find #1 screen (10,20)-(40,60)"),
            "the find row shows"
        );
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("logs-window.png"))
                .expect("page renders to a screenshot");
        }
        harness.click_label("Find #1 screen (10,20)-(40,60)");
        harness.run_steps(2);
        assert_eq!(
            harness.state().logs_pinned,
            Some((2, 0)),
            "the find pinned (entry 2, find 0)"
        );
        harness.click_label("Attempt 1 (2)");
        harness.run_steps(2);
        assert!(
            !harness.has_label("looking"),
            "collapsing the section hides its lines"
        );
        harness.click_label("Clear log");
        harness.run_steps(2);
        assert!(
            harness.has_label("No logs yet"),
            "Clear emptied the log: {:?}",
            harness.state().logs_rows
        );
    }

    /// With lines before the first attempt and two attempts, only
    /// Start and the latest attempt start open (action-logs.md).
    #[test]
    fn logs_window_only_start_and_the_latest_attempt_start_open() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        use sqyre_ports::{ActionLogger, LogEntry};
        app.shared
            .log
            .log(action_id, LogEntry::Text("booting".into()));
        app.shared
            .log
            .log(action_id, LogEntry::Section("Attempt 1".into()));
        app.shared
            .log
            .log(action_id, LogEntry::Text("first look".into()));
        app.shared
            .log
            .log(action_id, LogEntry::Section("Attempt 2".into()));
        app.shared
            .log
            .log(action_id, LogEntry::Text("second look".into()));
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.state_mut().apply(vec![Intent::Open(
            Path::action(action_id).child(Segment::Named("logs")),
        )]);
        harness.run_steps(3);
        assert!(harness.has_label_contains("Start"), "the Start group shows");
        assert!(harness.has_label("booting"), "Start's lines are open");
        assert!(
            harness.has_label("second look"),
            "the latest attempt is open"
        );
        assert!(
            !harness.has_label("first look"),
            "the earlier attempt starts collapsed"
        );
    }

    /// Clicking a log image expands it to its zoom view, and
    /// clicking again collapses it (action-logs.md).
    #[test]
    fn logs_image_click_expands_it() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        use sqyre_ports::{ActionLogger, LogEntry, LogImage};
        app.shared
            .log
            .log(action_id, LogEntry::Section("Attempt 1".into()));
        app.shared.log.log(
            action_id,
            LogEntry::Image(
                LogImage::from_rgba("region".into(), 2, 2, vec![255; 16]).expect("2x2 RGBA"),
            ),
        );
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.state_mut().apply(vec![Intent::Open(
            Path::action(action_id).child(Segment::Named("logs")),
        )]);
        harness.run_steps(3);
        assert_eq!(harness.state().logs_expanded, None, "nothing expanded yet");
        harness.click_largest_label_containing("region");
        harness.run_steps(2);
        assert_eq!(
            harness.state().logs_expanded,
            Some(0),
            "the image expanded to its zoom view"
        );
    }

    /// Hovering a log thumbnail or a find row shows the shared
    /// tooltip preview: the image with its marks, the hovered find
    /// on top and its screen rect in words (action-logs.md).
    #[test]
    fn logs_hover_shows_the_image_tooltip() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        use sqyre_ports::{ActionLogger, DesktopRect, FindContext, LogEntry, LogFind, LogImage};
        let image = LogImage::from_rgba("region".into(), 4, 2, vec![255; 32]).expect("4x2 RGBA");
        app.shared
            .log
            .log(action_id, LogEntry::Section("Attempt 1".into()));
        app.shared
            .log
            .log(action_id, LogEntry::Image(image.clone()));
        app.shared.log.log(
            action_id,
            LogEntry::Finds {
                text: "found:".into(),
                finds: vec![LogFind {
                    label: "Find #1".into(),
                    detail: None,
                    screen: DesktopRect::new(10, 20, 30, 40),
                    context: Some(FindContext::Image {
                        image: std::sync::Arc::new(image),
                        rect: DesktopRect::new(1, 0, 2, 2),
                    }),
                }],
            },
        );
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.state_mut().apply(vec![Intent::Open(
            Path::action(action_id).child(Segment::Named("logs")),
        )]);
        harness.run_steps(3);
        let before = harness.label_rects("region").len();
        assert!(!harness.has_label_contains("30×40"), "no tooltip yet");
        harness.hover_largest_label_containing("region");
        harness.run();
        assert!(
            harness.label_rects("region").len() > before,
            "hovering the thumbnail shows its tooltip caption"
        );
        harness.hover_label("Find #1 screen (10,20)-(40,60)");
        harness.run();
        assert!(
            harness.has_label_contains("30×40"),
            "hovering the find shows its screen rect in the tooltip"
        );
        harness.hover_largest_label_containing("region");
        harness.run();
        assert!(
            !harness.has_label_contains("30×40"),
            "the find tooltip leaves with the hover"
        );
    }

    /// Hovering a find row outlines it on the desktop and marks
    /// it hot in its image's zoom view (action-logs.md): the
    /// hovered find is the outlined one, its rect rides the
    /// image row as `hot`, and pinning it keeps both after the
    /// hover leaves.
    #[test]
    fn hovering_a_find_outlines_it_and_marks_it_in_the_zoom() {
        let (app, _dir, _macro_id, action_id) = app_with_macro();
        use sqyre_ports::{ActionLogger, DesktopRect, FindContext, LogEntry, LogFind, LogImage};
        let image = LogImage::from_rgba("region".into(), 4, 2, vec![255; 32]).expect("4x2 RGBA");
        app.shared
            .log
            .log(action_id, LogEntry::Section("Attempt 1".into()));
        app.shared
            .log
            .log(action_id, LogEntry::Image(image.clone()));
        app.shared.log.log(
            action_id,
            LogEntry::Finds {
                text: "found:".into(),
                finds: vec![LogFind {
                    label: "Find #1".into(),
                    detail: None,
                    screen: DesktopRect::new(10, 20, 30, 40),
                    context: Some(FindContext::Image {
                        image: std::sync::Arc::new(image),
                        rect: DesktopRect::new(1, 0, 2, 2),
                    }),
                }],
            },
        );
        let hot_rect = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
            harness.state().logs_rows.iter().find_map(|row| match row {
                LogDisplayRow::Image { hot, .. } => *hot,
                _ => None,
            })
        };
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.state_mut().apply(vec![Intent::Open(
            Path::action(action_id).child(Segment::Named("logs")),
        )]);
        harness.run_steps(3);
        assert_eq!(harness.state().logs_hovered, None, "nothing hovered yet");
        assert_eq!(hot_rect(&harness), None, "no find marked hot yet");

        harness.hover_label("Find #1 screen (10,20)-(40,60)");
        harness.run_steps(2);
        assert_eq!(
            harness.state().logs_hovered,
            Some((2, 0)),
            "the hovered find is tracked for its desktop outline"
        );
        assert_eq!(
            hot_rect(&harness),
            Some(DesktopRect::new(1, 0, 2, 2)),
            "its rect rides the image row for the zoom view"
        );

        harness.hover_largest_label_containing("region");
        harness.run_steps(2);
        assert_eq!(
            harness.state().logs_hovered,
            None,
            "the outline leaves with the hover when nothing is pinned"
        );

        harness.hover_label("Find #1 screen (10,20)-(40,60)");
        harness.run_steps(2);
        harness.click_label("Find #1 screen (10,20)-(40,60)");
        harness.run_steps(2);
        assert_eq!(
            harness.state().logs_pinned,
            Some((2, 0)),
            "the find pinned on click"
        );
        harness.hover_largest_label_containing("region");
        harness.run_steps(2);
        assert_eq!(harness.state().logs_hovered, None, "hover left");
        assert_eq!(
            hot_rect(&harness),
            Some(DesktopRect::new(1, 0, 2, 2)),
            "the pinned find stays marked hot in the zoom view"
        );
    }

    /// While macro recording captures, the hub fan snaps shut
    /// (recording-input.md); the buttons themselves clear through
    /// the empty snapshot sync (overlay crate test).
    #[test]
    fn capturing_snaps_the_hub_fan_shut() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let state = harness.state_mut();
        state.hub_fan_expanded = true;
        state.bridges.recording.arm();
        assert!(state.bridges.recording.is_armed(), "recording is armed");
        harness.run_steps(2);
        assert!(
            !harness.state().hub_fan_expanded,
            "the fan snapped shut while capturing"
        );
        assert!(
            harness.state().bridges.recording.is_armed(),
            "the frame did not consume the recording"
        );
    }

    /// Revoking the portal grants marks the portal rows needed
    /// again (settings-preferences.md).
    #[test]
    fn revoke_marks_portal_rows_needed() {
        let mut rows = vec![
            sqyre_probe::PermissionRow {
                id: "screen_recording".into(),
                title: "Screen recording".into(),
                summary: String::new(),
                status: sqyre_probe::PermStatus::Granted,
                detail: None,
                setup_steps: vec!["step".into()],
                copy_command: None,
            },
            sqyre_probe::PermissionRow {
                id: "global_hotkeys".into(),
                title: "Global hotkeys".into(),
                summary: String::new(),
                status: sqyre_probe::PermStatus::Granted,
                detail: None,
                setup_steps: Vec::new(),
                copy_command: None,
            },
        ];
        mark_portal_revoked(&mut rows);
        assert_eq!(rows[0].status, sqyre_probe::PermStatus::Needed);
        assert_eq!(
            rows[1].status,
            sqyre_probe::PermStatus::Granted,
            "non-portal rows are untouched"
        );
    }

    /// The Permissions section shows the probe's rows, warns in
    /// the nav while one is needed, and "Only needed" filters to
    /// the rows still requiring action (settings-preferences.md).
    #[test]
    fn permissions_section_rows_and_only_needed() {
        let (mut app, _dir) = fixture_app();
        app.apply(vec![
            Intent::Select(PageKind::Settings.path()),
            Intent::Select(SettingsSection::Permissions.path()),
        ]);
        // The visit started a real probe; drop its job so this
        // test's injected rows are the ones that show.
        app.permissions_job = None;
        app.permissions_probing = false;
        app.permission_rows = vec![
            sqyre_probe::PermissionRow {
                id: "screen_recording".into(),
                title: "Screen recording".into(),
                summary: "Capture the desktop.".into(),
                status: sqyre_probe::PermStatus::Granted,
                detail: None,
                setup_steps: Vec::new(),
                copy_command: None,
            },
            sqyre_probe::PermissionRow {
                id: "automation_input".into(),
                title: "Desktop automation".into(),
                summary: "Move the mouse.".into(),
                status: sqyre_probe::PermStatus::Needed,
                detail: Some("Allow Remote Interaction.".into()),
                setup_steps: Vec::new(),
                copy_command: None,
            },
        ];
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(3);
        assert!(
            harness.has_label("Screen recording — Granted"),
            "the granted row shows"
        );
        assert!(
            harness.has_label("Desktop automation — Needed"),
            "the needed row shows"
        );
        assert!(
            harness.has_label_contains("Permissions ⚠"),
            "the nav row warns while one is needed"
        );
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("settings-permissions.png"))
                .expect("page renders to a screenshot");
        }
        harness.click_label("Only needed");
        harness.run_steps(2);
        assert!(
            !harness.has_label("Screen recording — Granted"),
            "Only needed hid the granted row"
        );
        assert!(
            harness.has_label("Desktop automation — Needed"),
            "the needed row stayed"
        );
    }

    /// Shell shortcuts: Delete asks before deleting the
    /// selection, and Ctrl/Cmd+Z undoes (surfaces.md, shell.md).
    #[test]
    fn shell_shortcuts_delete_and_undo() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.press_test_key(sqyre_ui::test::TestKey::Delete);
        harness.run_steps(2);
        assert!(
            harness.state().pending_delete.is_some(),
            "Delete asked before deleting the selected action"
        );
        harness.click_label("Cancel");
        harness.run_steps(2);
        assert!(
            harness.state().pending_delete.is_none(),
            "Cancel dismissed the confirm"
        );
        harness.press_command_test_key(sqyre_ui::test::TestKey::Z);
        harness.run_steps(2);
        assert_eq!(
            harness.state().macro_names.len(),
            1,
            "Ctrl+Z undid the insert, not the macro"
        );
    }

    /// The running mark follows the run, not the selection:
    /// selecting another macro mid-run keeps the mark, and Stop
    /// acts on the run (S8, page-shell step 4).
    #[test]
    fn selecting_another_macro_mid_run_keeps_the_running_mark() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        let scope = Path::root();
        assert!(app.commit_ops(
            vec![Op::create::<MacroMeta>(
                EntityName::<kind::Macro>::new("Mine"),
                MacroMeta::default(),
            )],
            &scope
        ));
        app.refresh_derived();
        let mine_id = app
            .handle
            .library()
            .macros()
            .id(&NameKey::of("Mine"))
            .expect("Mine");
        let job = app.jobs.spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(30));
        });
        app.running = Some(job);
        app.running_macro = Some(EntityName::<kind::Macro>::new("Farm"));
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Running Farm"),
            "the mark shows on the running macro"
        );
        assert!(harness.has_label("Stop"), "the Stop button shows");
        // Driven by intent, not click: the spinner never settles,
        // so a click's run-to-settle would exceed its step budget.
        harness
            .state_mut()
            .apply(vec![Intent::Select(Path::macro_(mine_id))]);
        harness.run_steps(2);
        assert_eq!(
            harness.state().selected_macro,
            Some(mine_id),
            "Mine is selected now"
        );
        assert!(
            harness.has_label_contains("Running Farm"),
            "selecting another macro kept the mark on the run"
        );
        harness
            .state_mut()
            .apply(vec![Intent::Run(Path::root(), Command::StopRun)]);
        harness.run_steps(2);
        assert!(
            harness.state().bridges.stop.signal().is_stopped(),
            "Stop acted on the run, not the selection"
        );
    }

    /// Hotkey and toolbar launches of a macro that cannot run
    /// give the same error (I4 at the app's layer, page-shell
    /// step 4): one launch function, one `RunKit`.
    #[test]
    fn toolbar_and_hotkey_launches_of_an_invalid_macro_give_the_same_error() {
        use sqyre_domain::VariableType;
        let mut messages = Vec::new();
        for origin in [Launch::Toolbar, Launch::Hotkey] {
            let (mut app, _dir) = fixture_app();
            tagged_macro(&mut app, "Bad", &[]);
            let macro_id = app.macro_names[0].0;
            assert!(
                app.macro_names[0].2,
                "Bad starts out runnable: {:?}",
                app.macro_names
            );
            let target = app
                .handle
                .library()
                .target::<kind::Macro>(macro_id)
                .expect("target");
            let decl = sqyre_domain::VariableDecl {
                type_: VariableType::Number,
                initial_value: "abc".to_string(),
                ..sqyre_domain::VariableDecl::default()
            };
            assert!(app.commit_ops(
                vec![Op::create::<sqyre_domain::VariableDecl>(
                    sqyre_persist::InMacro {
                        macro_: target,
                        name: EntityName::<kind::Variable>::new("count"),
                    },
                    decl,
                )],
                &Path::root()
            ));
            app.refresh_derived();
            assert!(
                !app.macro_names[0].2,
                "the bad Number start makes it unrunnable"
            );
            app.launch_named(&EntityName::<kind::Macro>::new("Bad"), origin);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                app.poll_jobs();
                if app.running.is_none() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the launch job never settled"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let scope = Path::macro_(macro_id);
            let found: Vec<String> = app
                .problems
                .lock()
                .iter()
                .filter(|problem| problem.scope == scope)
                .map(|problem| problem.message.clone())
                .collect();
            assert_eq!(found.len(), 1, "one launch error at the macro: {found:?}");
            messages.push(found.into_iter().next().expect("one message"));
        }
        assert_eq!(
            messages[0], messages[1],
            "toolbar and hotkey surface the same error: {messages:?}"
        );
        assert!(
            messages[0].contains("Bad"),
            "the error names the macro: {}",
            messages[0]
        );
    }

    /// The Android kit is rebuilt only on a commit or a settled
    /// settings change — never per frame (8a: no frame without a
    /// change rebuilds the kit).
    #[test]
    fn android_kit_rebuilds_only_on_commit_or_settings_change() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        let built = harness
            .state()
            .shell_events
            .kit_generation()
            .expect("a kit was built at load");
        harness.run_steps(3);
        assert_eq!(
            harness.state().shell_events.kit_generation(),
            Some(built),
            "frames without a change rebuild nothing"
        );
        tagged_macro(harness.state_mut(), "Kit", &[]);
        assert_eq!(
            harness.state().shell_events.kit_generation(),
            Some(built + 1),
            "a commit rebuilds the kit once"
        );
        harness.state_mut().macro_sort = SortDir::Descending;
        harness.state_mut().apply(vec![]);
        assert_eq!(
            harness.state().shell_events.kit_generation(),
            Some(built + 2),
            "a settled settings change rebuilds the kit once"
        );
        harness.run_steps(2);
        assert_eq!(
            harness.state().shell_events.kit_generation(),
            Some(built + 2),
            "and frames after that rebuild nothing"
        );
    }

    /// An overlay button tap launches through the kit snapshot
    /// (the one `RunKit::launch` path, `Launch::Overlay`), the
    /// next frame adopts it as the running run, and the shell's
    /// Stop ends it (8a).
    #[test]
    fn overlay_button_launches_through_the_kit_and_stop_ends_it() {
        use sqyre_domain::{Millis, ScalarValue, Wait, WaitMode};
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Slow", &[]);
        let macro_id = app
            .handle
            .library()
            .macros()
            .id(&NameKey::of("Slow"))
            .expect("Slow");
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let wait = Action::new(ActionKind::Wait(Wait {
            mode: WaitMode::Timed,
            time: Millis(ScalarValue::Int(30_000)),
            ..Wait::default()
        }));
        assert!(app.commit_ops(
            vec![Op::create::<Action>(
                sqyre_persist::InTree {
                    parent: sqyre_domain::TreeNodeRef::Action(root_id),
                    slot: sqyre_domain::InsertSlot::Last,
                },
                wait,
            )],
            &Path::root()
        ));
        app.refresh_derived();

        app.shell_events.request_overlay_run("Slow");
        let active = app.shell_events.active().expect("the tap launched a run");
        assert!(active.overlay, "the run came from an overlay button");
        {
            let _frame = app.frame();
        }
        assert_eq!(
            app.running,
            Some(active.job),
            "the frame adopted the tap's job"
        );
        assert_eq!(
            app.running_macro.as_ref().map(|name| name.as_str()),
            Some("Slow")
        );
        assert_eq!(app.running_macro_id, Some(macro_id));

        // A foreground launch refuses while the tap's run flies,
        // like every other origin.
        app.launch_named(&EntityName::<kind::Macro>::new("Slow"), Launch::Toolbar);
        assert_eq!(app.running, Some(active.job), "still the tap's run");

        app.shell_events.request_stop();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            app.poll_jobs();
            if app.running.is_none() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the overlay run never settled after Stop"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!app.shell_events.is_running(), "the run deregistered");
    }

    /// An overlay tap on a macro that cannot run surfaces the
    /// same launch error as the toolbar's, at the macro's path.
    #[test]
    fn overlay_button_on_an_unrunnable_macro_reports_through_the_kit() {
        use sqyre_domain::VariableType;
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Bad", &[]);
        let macro_id = app.macro_names[0].0;
        let target = app
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("target");
        let decl = sqyre_domain::VariableDecl {
            type_: VariableType::Number,
            initial_value: "abc".to_string(),
            ..sqyre_domain::VariableDecl::default()
        };
        assert!(app.commit_ops(
            vec![Op::create::<sqyre_domain::VariableDecl>(
                sqyre_persist::InMacro {
                    macro_: target,
                    name: EntityName::<kind::Variable>::new("count"),
                },
                decl,
            )],
            &Path::root()
        ));
        app.refresh_derived();

        app.shell_events.request_overlay_run("Bad");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            {
                let _frame = app.frame();
            }
            if app.running.is_none() && !app.shell_events.is_running() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the overlay launch never settled"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let scope = Path::macro_(macro_id);
        let found: Vec<String> = app
            .problems
            .lock()
            .iter()
            .filter(|problem| problem.scope == scope)
            .map(|problem| problem.message.clone())
            .collect();
        assert_eq!(found.len(), 1, "one launch error at the macro: {found:?}");
        assert!(
            found[0].contains("Bad"),
            "the error names the macro: {}",
            found[0]
        );
    }

    #[test]
    fn owner_copy_broken_count() {
        let Some(path) = env::owner_data_copy() else {
            return;
        };
        let handle = LibraryHandle::load(&DataDir::at(&path));
        let library = handle.library();
        println!(
            "owner copy: {} macros, {} broken macros, {} programs, {} broken programs",
            library.macros().len(),
            library.broken_macros().len(),
            library.programs().len(),
            library.broken_programs().len()
        );
        for broken in library.broken_macros() {
            println!("broken macro: {} ({})", broken.name(), broken.error());
        }
        for broken in library.broken_programs() {
            println!("broken program: {}", broken.name());
        }
    }
}
